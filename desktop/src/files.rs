// Native directory browsing, independent from Dust's depth and entry limits.
use crate::{
    file_ops as ops, model,
    theme::{self, Palette},
    view,
};
use eframe::egui::{self, Align, Frame, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
    time::{Duration, SystemTime},
};

#[derive(Clone, Debug)]
struct Entry {
    path: PathBuf,
    name: String,
    dir: bool,
    link: bool,
    hidden: bool,
    size: u64,
    modified: Option<SystemTime>,
    readonly: bool,
}
impl Entry {
    fn kind(&self) -> String {
        if self.link {
            "Link / junction".into()
        } else if self.dir {
            "Folder".into()
        } else {
            self.path
                .extension()
                .and_then(|e| e.to_str())
                .filter(|e| !e.is_empty())
                .map(|e| format!("{} file", e.to_ascii_uppercase()))
                .unwrap_or_else(|| "File".into())
        }
    }
}
struct Listing {
    path: PathBuf,
    rows: Vec<Entry>,
    index: HashMap<PathBuf, usize>,
    warning: String,
}
fn list(path: PathBuf) -> Result<Listing, String> {
    ops::directory(&path)?;
    let mut rows = vec![];
    let mut skipped = 0;
    for result in fs::read_dir(&path).map_err(|e| e.to_string())? {
        let Ok(item) = result else {
            skipped += 1;
            continue;
        };
        let p = item.path();
        let Ok(m) = fs::symlink_metadata(&p) else {
            skipped += 1;
            continue;
        };
        let link = ops::linked(&m) || !(m.is_dir() || m.is_file());
        rows.push(Entry {
            path: p.clone(),
            name: item.file_name().to_string_lossy().into_owned(),
            dir: m.is_dir() && !link,
            link,
            hidden: ops::hidden(&p, &m),
            size: m.len(),
            modified: m.modified().ok(),
            readonly: m.permissions().readonly(),
        });
    }
    rows.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.path.cmp(&b.path))
    });
    let index = rows
        .iter()
        .enumerate()
        .map(|(i, e)| (e.path.clone(), i))
        .collect();
    Ok(Listing {
        path,
        rows,
        index,
        warning: if skipped > 0 {
            format!("{skipped} entries could not be read. Check permissions.")
        } else {
            String::new()
        },
    })
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Name,
    Size,
    Modified,
    Type,
}
#[derive(Clone, Copy)]
enum Travel {
    New,
    Back,
    Forward,
    Refresh,
}
enum ResultMsg {
    Listed(Travel, Result<Listing, String>),
    Operation(Result<(), String>, bool, String),
}
#[derive(Clone)]
struct Clipboard {
    paths: Vec<PathBuf>,
    cut: bool,
}
#[derive(Clone)]
enum Dialog {
    NewFolder,
    Rename(PathBuf),
    Recycle(Vec<PathBuf>),
    Properties(Entry),
    Open(PathBuf),
}
enum Action {
    Open(PathBuf),
    Go(PathBuf, Travel),
    Copy(bool),
    Paste,
    Rename,
    NewFolder,
    Recycle,
    Properties,
    CopyPath,
    Analyze,
    External,
}
type FilterKey = (String, bool, Sort, bool);
pub struct Files {
    visible_cache: Option<(FilterKey, Arc<Vec<Entry>>)>,
    #[cfg(test)]
    first_row: Option<Rect>,
    current: Option<Listing>,
    address: String,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    selection: BTreeSet<PathBuf>,
    anchor: Option<PathBuf>,
    clipboard: Option<Clipboard>,
    filter: String,
    hidden: bool,
    sort: Sort,
    descending: bool,
    drives: Vec<PathBuf>,
    home: PathBuf,
    worker: Option<mpsc::Receiver<ResultMsg>>,
    mutating: bool,
    dialog: Option<Dialog>,
    name_input: String,
    error: String,
    notice: String,
    pub dirty: bool,
}

fn age(t: Option<SystemTime>) -> String {
    let Some(t) = t else { return "—".into() };
    let Ok(d) = SystemTime::now().duration_since(t) else {
        return "Future".into();
    };
    let secs = d.as_secs();
    if secs < 60 {
        "Just now".into()
    } else if secs < 3600 {
        format!("{} min ago", secs / 60)
    } else if secs < 86400 {
        format!("{} h ago", secs / 3600)
    } else {
        format!("{} d ago", secs / 86400)
    }
}

impl Default for Files {
    fn default() -> Self {
        let home = std::env::home_dir()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")));
        Self {
            current: None,
            visible_cache: None,
            #[cfg(test)]
            first_row: None,
            address: String::new(),
            back: vec![],
            forward: vec![],
            selection: BTreeSet::new(),
            anchor: None,
            clipboard: None,
            filter: String::new(),
            hidden: false,
            sort: Sort::Name,
            descending: false,
            drives: vec![],
            home,
            worker: None,
            mutating: false,
            dialog: None,
            name_input: String::new(),
            error: String::new(),
            notice: String::new(),
            dirty: false,
        }
    }
}
impl Files {
    pub fn has_location(&self) -> bool {
        self.current.is_some()
    }
    pub fn busy(&self) -> bool {
        self.worker.is_some()
    }
    pub fn mutating(&self) -> bool {
        self.mutating
    }
    pub fn enter(&mut self, ctx: &egui::Context, path: Option<PathBuf>) {
        if self.drives.is_empty() {
            self.drives = ops::drives();
        }
        if let Some(p) = path {
            self.go(ctx, p, Travel::New)
        } else if self.current.is_none() && !self.busy() {
            self.go(ctx, self.home.clone(), Travel::New);
        }
    }
    fn path(&self) -> Option<&Path> {
        self.current.as_ref().map(|l| l.path.as_path())
    }
    fn go(&mut self, ctx: &egui::Context, p: PathBuf, travel: Travel) {
        if self.busy() {
            return;
        }
        if p.as_os_str().is_empty() {
            self.error = "Enter a folder path.".into();
            return;
        }
        // Relative addresses resolve against the actual current folder, never CWD after startup.
        let p = if p.is_absolute() {
            p
        } else {
            self.path().unwrap_or(&self.home).join(p)
        };
        let p = match std::path::absolute(&p) {
            Ok(p) => p,
            Err(e) => {
                self.error = e.to_string();
                return;
            }
        };
        if matches!(travel, Travel::New) && self.path() == Some(p.as_path()) {
            return;
        }
        self.error.clear();
        self.notice.clear();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let r = list(p);
            let _ = tx.send(ResultMsg::Listed(travel, r));
            ctx.request_repaint();
        });
        self.worker = Some(rx);
    }
    fn push(stack: &mut Vec<PathBuf>, p: PathBuf) {
        if stack.last() != Some(&p) {
            stack.push(p);
        }
        if stack.len() > 96 {
            stack.remove(0);
        }
    }
    fn apply_listing(&mut self, travel: Travel, l: Listing) {
        let old = self.current.take().map(|l| l.path);
        if let Some(p) = old {
            if p != l.path {
                match travel {
                    Travel::New => {
                        Self::push(&mut self.back, p);
                        self.forward.clear();
                    }
                    Travel::Back => {
                        self.back.pop();
                        Self::push(&mut self.forward, p);
                    }
                    Travel::Forward => {
                        self.forward.pop();
                        Self::push(&mut self.back, p);
                    }
                    Travel::Refresh => {}
                }
            }
        }
        self.address = l.path.to_string_lossy().into_owned();
        self.current = Some(l);
        self.visible_cache = None;
        self.selection.clear();
        self.anchor = None;
        if !matches!(travel, Travel::Refresh) {
            self.filter.clear();
        }
    }
    fn operation(
        &mut self,
        ctx: &egui::Context,
        label: &str,
        mutating: bool,
        f: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        if self.busy() {
            return;
        }
        self.error.clear();
        self.notice = format!("{label}…");
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let label = label.to_owned();
        thread::spawn(move || {
            let r = f();
            let _ = tx.send(ResultMsg::Operation(r, mutating, label));
            ctx.request_repaint();
        });
        self.worker = Some(rx);
        self.mutating = mutating;
    }
    pub fn poll(&mut self, ctx: &egui::Context) {
        let result = self.worker.as_ref().and_then(|r| match r.try_recv() {
            Ok(m) => Some(m),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(ResultMsg::Operation(
                Err("File worker stopped unexpectedly.".into()),
                self.mutating,
                "Operation".into(),
            )),
        });
        if let Some(r) = result {
            self.worker = None;
            self.mutating = false;
            match r {
                ResultMsg::Listed(t, Ok(l)) => self.apply_listing(t, l),
                ResultMsg::Listed(_, Err(e)) => {
                    self.error = e;
                    if let Some(l) = &self.current {
                        self.address = l.path.to_string_lossy().into_owned();
                    }
                }
                ResultMsg::Operation(r, mutating, label) => {
                    let ok = r.is_ok();
                    let notice = if ok {
                        format!("{label} completed.")
                    } else {
                        String::new()
                    };
                    let err = r.err().unwrap_or_default();
                    if mutating {
                        self.dirty = true;
                        // Clear cut clipboard even after partial/aborted move; don't retry stale items.
                        if label == "Move" {
                            self.clipboard = None;
                        }
                        if let Some(p) = self.path().map(Path::to_path_buf) {
                            self.go(ctx, p, Travel::Refresh);
                        }
                    }
                    self.notice = notice;
                    self.error = err;
                }
            }
        }
        if self.busy() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }
    fn visible(&mut self) -> Arc<Vec<Entry>> {
        let key = (self.filter.clone(), self.hidden, self.sort, self.descending);
        if let Some((previous, rows)) = &self.visible_cache {
            if previous == &key {
                return rows.clone();
            }
        }
        let query = self.filter.to_lowercase();
        let mut rows: Vec<_> = self
            .current
            .iter()
            .flat_map(|l| &l.rows)
            .filter(|e| (self.hidden || !e.hidden) && e.name.to_lowercase().contains(&query))
            .cloned()
            .collect();
        if self.sort != Sort::Name || self.descending {
            rows.sort_by(|a, b| {
                let k = match self.sort {
                    Sort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    Sort::Size => a.size.cmp(&b.size),
                    Sort::Modified => a.modified.cmp(&b.modified),
                    Sort::Type => a.kind().cmp(&b.kind()),
                };
                b.dir
                    .cmp(&a.dir)
                    .then_with(|| if self.descending { k.reverse() } else { k })
                    .then_with(|| a.path.cmp(&b.path))
            });
        }
        let rows = Arc::new(rows);
        self.visible_cache = Some((key, rows.clone()));
        rows
    }
    fn selected(&self) -> Vec<Entry> {
        let Some(l) = &self.current else {
            return vec![];
        };
        self.selection
            .iter()
            .filter_map(|p| l.index.get(p).and_then(|i| l.rows.get(*i)))
            .cloned()
            .collect()
    }
    fn select(&mut self, path: &Path, visible: &[Entry], mods: egui::Modifiers) {
        if mods.shift {
            let first = self
                .anchor
                .as_ref()
                .and_then(|a| visible.iter().position(|e| &e.path == a));
            let last = visible.iter().position(|e| e.path == path);
            if let (Some(a), Some(b)) = (first, last) {
                if !mods.ctrl {
                    self.selection.clear();
                }
                self.selection
                    .extend(visible[a.min(b)..=a.max(b)].iter().map(|e| e.path.clone()));
                return;
            }
        }
        if mods.ctrl || mods.command {
            if !self.selection.remove(path) {
                self.selection.insert(path.to_path_buf());
            }
        } else {
            self.selection.clear();
            self.selection.insert(path.to_path_buf());
        }
        self.anchor = Some(path.to_path_buf());
    }
    fn can_mutate(&self) -> bool {
        cfg!(windows)
            && !self.busy()
            && !self.selection.is_empty()
            && self.current.as_ref().is_some_and(|l| {
                self.selection.iter().all(|p| {
                    l.index
                        .get(p)
                        .and_then(|i| l.rows.get(*i))
                        .is_some_and(|e| !e.link)
                })
            })
    }
    #[cfg(test)]
    pub fn preview_fixture(&mut self) {
        let path = PathBuf::from("/demo/Workspace");
        let rows = vec![
            ("Archive 2025", true, 0),
            ("Build cache", true, 0),
            ("Documents", true, 0),
            ("Media", true, 0),
            ("backup-2026-12-29.sql", false, 4_299_000_000),
            ("report.xlsx", false, 587_000),
            ("readme.txt", false, 582),
            ("workspace.zip", false, 71_442_000),
        ]
        .into_iter()
        .map(|(name, dir, size)| Entry {
            path: path.join(name),
            name: name.into(),
            dir,
            link: false,
            hidden: false,
            size,
            modified: Some(SystemTime::now() - Duration::from_secs(3600 * 4)),
            readonly: false,
        })
        .collect::<Vec<_>>();
        let index = rows
            .iter()
            .enumerate()
            .map(|(i, e)| (e.path.clone(), i))
            .collect();
        self.apply_listing(
            Travel::New,
            Listing {
                path: path.clone(),
                rows,
                index,
                warning: String::new(),
            },
        );
        self.drives = vec![PathBuf::from("/demo"), PathBuf::from("/data")];
        self.selection.insert(path.join("Documents"));
    }
    fn handle(&mut self, ctx: &egui::Context, action: Action) -> Option<PathBuf> {
        if self.busy() {
            return None;
        }
        let selected = self.selected();
        let one = selected.first().filter(|_| selected.len() == 1);
        match action {
            Action::Open(p) => {
                if let Some(e) = self
                    .current
                    .iter()
                    .flat_map(|l| &l.rows)
                    .find(|e| e.path == p)
                {
                    if e.link {
                        self.error="Links and junctions are not followed. Enter the intended physical folder path instead.".into();
                    } else if e.dir {
                        self.go(ctx, p, Travel::New);
                    } else if cfg!(windows) {
                        self.dialog = Some(Dialog::Open(p));
                    }
                }
            }
            Action::Go(p, t) => self.go(ctx, p, t),
            Action::Copy(cut) => {
                if self.can_mutate() {
                    self.clipboard = Some(Clipboard {
                        paths: selected.iter().map(|e| e.path.clone()).collect(),
                        cut,
                    });
                    self.notice = format!(
                        "{} item(s) {}. Navigate to a destination, then Paste.",
                        selected.len(),
                        if cut { "cut" } else { "copied" }
                    );
                }
            }
            Action::Paste => {
                if let (Some(c), Some(dest)) =
                    (self.clipboard.clone(), self.path().map(Path::to_path_buf))
                {
                    self.operation(ctx, if c.cut { "Move" } else { "Copy" }, true, move || {
                        ops::transfer(&c.paths, &dest, c.cut)
                    });
                }
            }
            Action::Rename => {
                if self.can_mutate() {
                    if let Some(e) = one {
                        if e.path.file_name().and_then(|n| n.to_str()).is_none() {
                            self.error =
                                "Name cannot be represented exactly. Rename in Windows Explorer."
                                    .into();
                        } else {
                            self.name_input = e.name.clone();
                            self.dialog = Some(Dialog::Rename(e.path.clone()));
                        }
                    }
                }
            }
            Action::NewFolder => {
                if self.path().is_some() {
                    self.name_input.clear();
                    self.dialog = Some(Dialog::NewFolder);
                }
            }
            Action::Recycle => {
                if self.can_mutate() {
                    self.dialog = Some(Dialog::Recycle(
                        selected.iter().map(|e| e.path.clone()).collect(),
                    ));
                }
            }
            Action::Properties => {
                if let Some(e) = one {
                    self.dialog = Some(Dialog::Properties(e.clone()));
                }
            }
            Action::CopyPath => {
                let value = if selected.is_empty() {
                    self.address.clone()
                } else {
                    selected
                        .iter()
                        .map(|e| e.path.display().to_string())
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                ctx.copy_text(value);
                self.notice = "Path copied to system clipboard.".into();
            }
            Action::Analyze => {
                return one
                    .filter(|e| e.dir)
                    .map(|e| e.path.clone())
                    .or_else(|| self.path().map(Path::to_path_buf))
                    .filter(|p| p.to_str().is_some());
            }
            Action::External => {
                if let Some(p) = self.path().map(Path::to_path_buf) {
                    self.operation(ctx, "Open Explorer", false, move || ops::open(&p));
                }
            }
        }
        None
    }
    fn prompt(&mut self, ctx: &egui::Context, p: Palette) {
        let Some(dialog) = self.dialog.clone() else {
            return;
        };
        let mut dismiss = false;
        let mut confirm = false;
        let title = match dialog {
            Dialog::NewFolder => "New folder",
            Dialog::Rename(_) => "Rename",
            Dialog::Recycle(_) => "Move to Recycle Bin",
            Dialog::Properties(_) => "Properties",
            Dialog::Open(_) => "Open file",
        };
        egui::Modal::new(egui::Id::new("file_dialog")).show(ctx,|ui|{
            ui.set_width(430.0);view::title(ui,title,p);ui.add_space(6.0);
            match &dialog{
                Dialog::NewFolder|Dialog::Rename(_)=>{
                    if let Dialog::Rename(path)=&dialog {ui.add(egui::Label::new(path.display().to_string()).wrap());}
                    ui.label("Name");let edit=ui.add(egui::TextEdit::singleline(&mut self.name_input).desired_width(410.0));
                    if !edit.has_focus()&&!ctx.memory(|m|m.focused().is_some()){edit.request_focus();}
                    if edit.lost_focus()&&ui.input(|i|i.key_pressed(egui::Key::Enter)){confirm=true;}
                }
                Dialog::Recycle(paths)=>{
                    ui.label(format!("Send {} selected item(s) to the Windows Recycle Bin?",paths.len()));
                    egui::ScrollArea::vertical().max_height(160.0).show(ui,|ui|{for path in paths{ui.add(egui::Label::new(path.display().to_string()).wrap());}});
                    ui.label(RichText::new("Fixed local volumes only. If Windows cannot recycle an item, cancel any permanent-delete prompt. Dust has no permanent-delete command.").color(p.warn));
                }
                Dialog::Open(path)=>{
                    ui.label("Open this file using its Windows file association? Only open files you trust.");
                    ui.add(egui::Label::new(path.display().to_string()).wrap());
                }
                Dialog::Properties(e)=>{
                    ui.add(egui::Label::new(RichText::new(&e.name).strong()).wrap());ui.separator();
                    for (k,v) in [("Path",e.path.display().to_string()),("Type",e.kind()),("Size",if e.dir{"Use Analyze storage for recursive allocated size".into()}else if e.link{"Not measured".into()}else{format!("{} ({} bytes, apparent)",model::bytes(e.size),e.size)}),("Modified",age(e.modified)),("Read-only",if e.readonly{"Yes".into()}else{"No".into()}),("Hidden",if e.hidden{"Yes".into()}else{"No".into()})]{
                        ui.label(RichText::new(k).small().color(p.muted));ui.add(egui::Label::new(v).wrap());
                    }
                }
            }
            ui.add_space(7.0);ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                if matches!(dialog,Dialog::Properties(_)){if ui.button("Close").clicked(){dismiss=true;}}
                else{
                    let label=match dialog{Dialog::Recycle(_)=>"Recycle",Dialog::Open(_)=>"Open",Dialog::Rename(_)=>"Rename",_=>"Create"};
                    if view::primary(ui,label,true,p).clicked(){confirm=true;}
                    if ui.button("Cancel").clicked(){dismiss=true;}
                }
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            dismiss = true;
        }
        if dismiss {
            self.dialog = None;
            return;
        }
        if !confirm {
            return;
        }
        self.dialog = None;
        match dialog {
            Dialog::NewFolder => {
                if let Some(parent) = self.path().map(Path::to_path_buf) {
                    let name = self.name_input.clone();
                    self.operation(ctx, "Create folder", true, move || {
                        ops::new_folder(&parent, &name)
                    });
                }
            }
            Dialog::Rename(path) => {
                let name = self.name_input.clone();
                self.operation(ctx, "Rename", true, move || ops::rename(&path, &name));
            }
            Dialog::Recycle(paths) => {
                self.operation(ctx, "Recycle", true, move || ops::recycle(&paths))
            }
            Dialog::Open(path) => self.operation(ctx, "Open file", false, move || ops::open(&path)),
            Dialog::Properties(_) => {}
        }
    }

    pub fn render(&mut self, ctx: &egui::Context, p: Palette) -> Option<PathBuf> {
        self.poll(ctx);
        let busy = self.busy();
        let mut action = None;
        let visible = self.visible();
        let selected = self.selected();
        let can_operate = self.can_mutate();
        let one = selected.len() == 1;
        let current = self.path().map(Path::to_path_buf);
        let ready = !busy && self.current.is_some() && self.dialog.is_none();
        let text_focus = ctx.memory(|m| {
            m.has_focus(egui::Id::new("file_address")) || m.has_focus(egui::Id::new("file_filter"))
        });
        if ready && !text_focus {
            let key = |mods, key| ctx.input_mut(|i| i.consume_key(mods, key));
            if key(egui::Modifiers::CTRL, egui::Key::A) {
                self.selection = visible.iter().map(|e| e.path.clone()).collect();
            }
            if key(egui::Modifiers::CTRL, egui::Key::C) {
                action = Some(Action::Copy(false));
            }
            if key(egui::Modifiers::CTRL, egui::Key::X) {
                action = Some(Action::Copy(true));
            }
            if key(egui::Modifiers::CTRL, egui::Key::V) && self.clipboard.is_some() {
                action = Some(Action::Paste);
            }
            if key(egui::Modifiers::NONE, egui::Key::F2) {
                action = Some(Action::Rename);
            }
            if key(egui::Modifiers::NONE, egui::Key::Delete) {
                action = Some(Action::Recycle);
            }
            if key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::N) {
                action = Some(Action::NewFolder);
            }
            if key(egui::Modifiers::ALT, egui::Key::Enter) {
                action = Some(Action::Properties);
            }
            if key(egui::Modifiers::NONE, egui::Key::Enter) && one {
                action = Some(Action::Open(selected[0].path.clone()));
            }
            if key(egui::Modifiers::ALT, egui::Key::ArrowLeft) {
                if let Some(p) = self.back.last() {
                    action = Some(Action::Go(p.clone(), Travel::Back));
                }
            }
            if key(egui::Modifiers::ALT, egui::Key::ArrowRight) {
                if let Some(p) = self.forward.last() {
                    action = Some(Action::Go(p.clone(), Travel::Forward));
                }
            }
            if key(egui::Modifiers::ALT, egui::Key::ArrowUp) {
                if let Some(p) = self.path().and_then(Path::parent) {
                    action = Some(Action::Go(p.to_path_buf(), Travel::New));
                }
            }
            if key(egui::Modifiers::NONE, egui::Key::F5) {
                if let Some(p) = &current {
                    action = Some(Action::Go(p.clone(), Travel::Refresh));
                }
            }
        }
        egui::TopBottomPanel::top("files_toolbar")
            .frame(
                Frame::NONE
                    .fill(p.surface)
                    .inner_margin(egui::Margin::symmetric(20, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (label, enabled, tip) in [
                        ("Back", !self.back.is_empty(), "Alt+Left"),
                        ("Forward", !self.forward.is_empty(), "Alt+Right"),
                        (
                            "Up",
                            current.as_ref().and_then(|p| p.parent()).is_some(),
                            "Alt+Up",
                        ),
                        ("Refresh", current.is_some(), "F5"),
                    ] {
                        if ui
                            .add_enabled(!busy && enabled, egui::Button::new(label))
                            .on_hover_text(tip)
                            .clicked()
                        {
                            action = match label {
                                "Back" => self
                                    .back
                                    .last()
                                    .map(|p| Action::Go(p.clone(), Travel::Back)),
                                "Forward" => self
                                    .forward
                                    .last()
                                    .map(|p| Action::Go(p.clone(), Travel::Forward)),
                                "Up" => current
                                    .as_ref()
                                    .and_then(|p| p.parent())
                                    .map(|p| Action::Go(p.to_path_buf(), Travel::New)),
                                _ => current.clone().map(|p| Action::Go(p, Travel::Refresh)),
                            };
                        }
                    }
                    let w = (ui.available_width() - 57.0).max(120.0);
                    let e = ui.add_enabled(
                        !busy,
                        egui::TextEdit::singleline(&mut self.address)
                            .id(egui::Id::new("file_address"))
                            .margin(egui::Margin::symmetric(8, 6))
                            .min_size(Vec2::new(w, 32.0))
                            .vertical_align(Align::Center)
                            .desired_width(w)
                            .font(egui::TextStyle::Monospace)
                            .hint_text("Folder path"),
                    );
                    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::L)) {
                        e.request_focus();
                    }
                    if ui.add_enabled(!busy, egui::Button::new("Go")).clicked()
                        || e.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        action = Some(Action::Go(PathBuf::from(&self.address), Travel::New));
                    }
                });
                ui.add_space(3.0);
                ui.horizontal_wrapped(|ui| {
                    let clipboard_ready = self.clipboard.is_some() && ready && cfg!(windows);
                    for (label, enabled, a, tip) in [
                        ("New folder", ready, Action::NewFolder, "Ctrl+Shift+N"),
                        (
                            "Copy",
                            can_operate,
                            Action::Copy(false),
                            "Ctrl+C (Dust clipboard)",
                        ),
                        (
                            "Cut",
                            can_operate,
                            Action::Copy(true),
                            "Ctrl+X (Dust clipboard)",
                        ),
                        ("Paste", clipboard_ready, Action::Paste, "Ctrl+V"),
                        ("Rename", can_operate && one, Action::Rename, "F2"),
                        ("Recycle", can_operate, Action::Recycle, "Delete"),
                        ("Properties", ready && one, Action::Properties, "Alt+Enter"),
                        (
                            "Copy path",
                            ready,
                            Action::CopyPath,
                            "Copy text path to system clipboard",
                        ),
                    ] {
                        if ui
                            .add_enabled(enabled, egui::Button::new(label))
                            .on_hover_text(tip)
                            .clicked()
                        {
                            action = Some(a);
                        }
                    }
                    if view::primary(ui, "Analyze storage", ready, p)
                        .on_hover_text("Scan the selected folder, or the current folder")
                        .clicked()
                    {
                        action = Some(Action::Analyze);
                    }
                });
            });
        egui::TopBottomPanel::bottom("files_status")
            .frame(
                Frame::NONE
                    .fill(p.surface)
                    .inner_margin(egui::Margin::symmetric(20, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    view::label(
                        ui,
                        format!(
                            "{} shown · {} selected",
                            visible.len(),
                            self.selection.len()
                        ),
                        p,
                    );
                    if let Some(c) = &self.clipboard {
                        ui.separator();
                        view::label(
                            ui,
                            format!(
                                "{} {} in Dust clipboard",
                                c.paths.len(),
                                if c.cut { "cut" } else { "copied" }
                            ),
                            p,
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        view::label(ui, if busy { "Working…" } else { "Files  /  v0.4" }, p);
                    });
                });
            });
        egui::SidePanel::left("places")
            .exact_width(178.0)
            .resizable(false)
            .frame(
                Frame::NONE
                    .fill(p.surface)
                    .inner_margin(egui::Margin::symmetric(15, 15)),
            )
            .show(ctx, |ui| {
                ui.label(RichText::new("PLACES").size(12.0).color(p.muted).strong());
                ui.add_space(5.0);
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new("Home").min_size(Vec2::new(140.0, 33.0)),
                    )
                    .clicked()
                {
                    action = Some(Action::Go(self.home.clone(), Travel::New));
                }
                ui.add_space(8.0);
                ui.separator();
                ui.label(RichText::new("DRIVES").size(12.0).color(p.muted).strong());
                egui::ScrollArea::vertical()
                    .max_height((ui.available_height() - 90.0).max(80.0))
                    .show(ui, |ui| {
                        for d in &self.drives {
                            let active = current.as_ref().is_some_and(|p| p.starts_with(d));
                            if ui
                                .add_enabled(
                                    !busy,
                                    egui::Button::new(d.display().to_string())
                                        .selected(active)
                                        .min_size(Vec2::new(140.0, 33.0)),
                                )
                                .clicked()
                            {
                                action = Some(Action::Go(d.clone(), Travel::New));
                            }
                        }
                    });
                ui.add_space(8.0);
                if ui
                    .add_enabled(
                        ready && cfg!(windows),
                        egui::Button::new("Open in Explorer"),
                    )
                    .clicked()
                {
                    action = Some(Action::External);
                }
            });
        egui::CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(p.canvas)
                    .inner_margin(egui::Margin::symmetric(20, 14)),
            )
            .show(ctx, |ui| {
                if !self.error.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&self.error).color(p.error)).wrap());
                }
                if !self.notice.is_empty() {
                    view::label(ui, self.notice.clone(), p);
                }
                if let Some(l) = &self.current {
                    if !l.warning.is_empty() {
                        ui.label(RichText::new(&l.warning).color(p.warn));
                    }
                }
                if busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        view::label(
                            ui,
                            if self.mutating {
                                "Windows is managing the file operation. Review any system dialogs."
                            } else {
                                "Loading folder…"
                            },
                            p,
                        );
                    });
                }
                ui.horizontal(|ui| {
                    let name = current
                        .as_ref()
                        .map(|p| {
                            p.file_name()
                                .unwrap_or(p.as_os_str())
                                .to_string_lossy()
                                .into_owned()
                        })
                        .unwrap_or_else(|| "Files".into());
                    ui.add(
                        egui::Label::new(RichText::new(name).font(theme::heading(24.0))).truncate(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.checkbox(&mut self.hidden, "Hidden").changed() {
                            self.selection.clear();
                            self.anchor = None;
                            ctx.request_repaint();
                        }
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut self.filter)
                                .id(egui::Id::new("file_filter"))
                                .margin(egui::Margin::symmetric(7, 5))
                                .min_size(Vec2::new(185., 30.))
                                .vertical_align(Align::Center)
                                .desired_width(185.0)
                                .hint_text("Filter this folder"),
                        );
                        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F)) {
                            r.request_focus();
                        }
                        if r.changed() {
                            self.selection.clear();
                            self.anchor = None;
                            ctx.request_repaint();
                        }
                    });
                });
                ui.separator();
                let w = ui.available_width();
                let show_modified = w >= 680.0;
                let show_type = w >= 510.0;
                let size_w = 105.;
                let type_w = if show_type { 128. } else { 0. };
                let mod_w = if show_modified { 115. } else { 0. };
                let name_w = (w - size_w - type_w - mod_w - 18.).max(100.);
                let mut heading = |ui: &mut egui::Ui, label: &str, sort: Sort, width: f32| {
                    let marker = if self.sort == sort {
                        if self.descending { " ↓" } else { " ↑" }
                    } else {
                        ""
                    };
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(width, 29.), Sense::click());
                    let painter = ui.painter();
                    if response.hovered() {
                        painter.rect_filled(rect, 3., p.hover);
                    }
                    let (anchor, align) = match sort {
                        Sort::Name => (
                            Pos2::new(rect.left() + 36., rect.center().y),
                            egui::Align2::LEFT_CENTER,
                        ),
                        Sort::Size => (
                            Pos2::new(rect.right() - 10., rect.center().y),
                            egui::Align2::RIGHT_CENTER,
                        ),
                        _ => (
                            Pos2::new(rect.left() + 3., rect.center().y),
                            egui::Align2::LEFT_CENTER,
                        ),
                    };
                    painter.text(
                        anchor,
                        align,
                        format!("{label}{marker}"),
                        egui::FontId::proportional(13.),
                        p.muted,
                    );
                    if response.clicked() {
                        ctx.request_repaint();
                        if self.sort == sort {
                            self.descending = !self.descending;
                        } else {
                            self.sort = sort;
                            self.descending = false;
                        }
                    }
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.;
                    heading(ui, "Name", Sort::Name, name_w);
                    if show_type {
                        heading(ui, "Type", Sort::Type, type_w);
                    }
                    heading(ui, "Size", Sort::Size, size_w);
                    if show_modified {
                        heading(ui, "Modified", Sort::Modified, mod_w);
                    }
                });
                if visible.is_empty() && !busy {
                    ui.add_space(25.0);
                    view::label(
                        ui,
                        if current.is_none() {
                            "Choose a drive or folder."
                        } else if self.filter.is_empty() {
                            "No visible items in this folder. Create a folder or enable Hidden."
                        } else {
                            "No matching items. Clear the filter."
                        },
                        p,
                    );
                    return;
                }
                ui.spacing_mut().item_spacing.y = 0.;
                egui::ScrollArea::vertical()
                    .id_salt(("file_rows", current.clone()))
                    .auto_shrink([false, false])
                    .show_rows(ui, 34.0, visible.len(), |ui, range| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        for i in range {
                            let e = &visible[i];
                            let is_selected = self.selection.contains(&e.path);
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(w - 6., 34.), Sense::hover());
                            let r = ui.interact(
                                rect,
                                ui.make_persistent_id(("file", &e.path)),
                                Sense::click(),
                            );
                            #[cfg(test)]
                            if i == 0 {
                                self.first_row = Some(rect);
                            }
                            let selected_fill = if is_selected {
                                p.selected
                            } else if r.hovered() {
                                p.hover
                            } else {
                                p.canvas
                            };
                            let paint = ui.painter();
                            paint.rect_filled(rect, 3., selected_fill);
                            if is_selected {
                                paint.rect_filled(
                                    Rect::from_min_size(rect.min, Vec2::new(3., rect.height())),
                                    0.,
                                    p.accent,
                                );
                            }
                            let center = rect.center().y;
                            view::icon(
                                paint,
                                rect.left() + 10.,
                                center,
                                e.dir,
                                if e.dir { p.accent } else { p.muted },
                            );
                            let color = if self
                                .clipboard
                                .as_ref()
                                .is_some_and(|c| c.cut && c.paths.contains(&e.path))
                            {
                                p.muted
                            } else {
                                p.text
                            };
                            let left = rect.left();
                            let col = |x: f32, width: f32| {
                                Rect::from_min_max(
                                    Pos2::new(left + x, rect.top()),
                                    Pos2::new(left + x + width - 8., rect.bottom()),
                                )
                            };
                            view::clipped_text(paint, col(36., name_w - 30.), &e.name, 14., color);
                            let mut x = name_w;
                            if show_type {
                                view::clipped_text(paint, col(x, type_w), &e.kind(), 13., p.muted);
                                x += type_w + 3.;
                            }
                            let size = if e.dir || e.link {
                                "—".into()
                            } else {
                                model::bytes(e.size)
                            };
                            paint.with_clip_rect(col(x, size_w)).text(
                                Pos2::new(left + x + size_w - 10., center),
                                egui::Align2::RIGHT_CENTER,
                                size,
                                egui::FontId::proportional(13.),
                                p.text,
                            );
                            x += size_w + 3.;
                            if show_modified {
                                view::clipped_text(
                                    paint,
                                    col(x, mod_w),
                                    &age(e.modified),
                                    12.,
                                    p.muted,
                                );
                            }
                            paint.line_segment(
                                [rect.left_bottom(), rect.right_bottom()],
                                Stroke::new(0.5_f32, p.line),
                            );
                            if !busy && r.clicked() {
                                self.select(&e.path, &visible, ctx.input(|i| i.modifiers));
                            }
                            if !busy && r.double_clicked() {
                                action = Some(Action::Open(e.path.clone()));
                            }
                            if !busy && r.secondary_clicked() && !self.selection.contains(&e.path) {
                                self.select(&e.path, &visible, egui::Modifiers::NONE);
                            }
                            if !busy {
                                r.clone().context_menu(|ui| {
                                    let n = self.selection.len();
                                    let safe = self.can_mutate();
                                    if ui
                                        .add_enabled(!e.link && n == 1, egui::Button::new("Open"))
                                        .clicked()
                                    {
                                        action = Some(Action::Open(e.path.clone()));
                                        ui.close();
                                    }
                                    for (label, enabled, a) in [
                                        ("Copy", safe, Action::Copy(false)),
                                        ("Cut", safe, Action::Copy(true)),
                                        ("Rename", safe && n == 1, Action::Rename),
                                        ("Copy path", true, Action::CopyPath),
                                        ("Analyze storage", e.dir && n == 1, Action::Analyze),
                                        ("Properties", n == 1, Action::Properties),
                                        ("Recycle", safe, Action::Recycle),
                                    ] {
                                        if ui
                                            .add_enabled(enabled, egui::Button::new(label))
                                            .clicked()
                                        {
                                            action = Some(a);
                                            ui.close();
                                        }
                                    }
                                });
                            }
                            r.on_hover_text(e.path.display().to_string());
                        }
                    });
            });
        let result = action.and_then(|a| self.handle(ctx, a));
        self.prompt(ctx, p);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_directory_and_history() {
        let t = tempfile::tempdir().unwrap();
        let a = t.path().join("Folder A");
        let b = t.path().join("Folder B");
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        fs::write(a.join("SQL.txt"), b"abc").unwrap();
        fs::write(a.join(".hidden"), b"secret").unwrap();
        let mut x = Files::default();
        x.apply_listing(Travel::New, list(t.path().into()).unwrap());
        assert_eq!(x.visible().len(), 2);
        x.apply_listing(Travel::New, list(a.clone()).unwrap());
        assert_eq!(x.back, [t.path()]);
        #[cfg(unix)]
        assert_eq!(x.visible().len(), 1);
        x.hidden = true;
        assert_eq!(x.visible().len(), 2);
        x.filter = "sql".into();
        assert_eq!(x.visible()[0].size, 3);
        x.apply_listing(Travel::Back, list(t.path().into()).unwrap());
        assert_eq!(x.forward, [a.clone()]);
        x.apply_listing(Travel::New, list(b.clone()).unwrap());
        assert!(x.forward.is_empty());
        assert_eq!(x.path(), Some(b.as_path()));
        let l = list(b.join("missing"));
        assert!(l.is_err());
        assert_eq!(x.path(), Some(b.as_path()));
    }
    #[cfg(windows)]
    #[test]
    fn denied_folder_and_junction_listing_opt_in() {
        if std::env::var_os("DUST_NATIVE_SMOKE").is_none() {
            return;
        }
        let t = tempfile::tempdir().unwrap();
        let denied = t.path().join("denied");
        fs::create_dir(&denied).unwrap();
        fs::write(denied.join("inside.txt"), b"x").unwrap();
        let junction = t.path().join("junction");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junction)
            .arg(&denied)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let user = std::env::var("USERNAME").unwrap();
        let acl = |args: &[&str]| {
            std::process::Command::new("icacls")
                .arg(&denied)
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        };
        assert!(acl(&["/deny", &format!("{user}:(OI)(CI)(RD)")]));
        let listed = list(denied.clone());
        assert!(acl(&["/remove:d", &user]));
        let error = listed.err().expect("a denied folder must not list");
        eprintln!("denied listing: {error}");
        let parent = list(t.path().into()).unwrap();
        let link = parent.rows.iter().find(|e| e.name == "junction").unwrap();
        assert!(link.link && !link.dir);
        let mut x = Files::default();
        x.apply_listing(Travel::New, parent);
        let ctx = egui::Context::default();
        x.handle(&ctx, Action::Open(junction));
        assert!(x.error.contains("not followed"), "{}", x.error);
        assert!(!x.busy());
    }
    #[test]
    fn range_selection_and_clipboard_safety() {
        let t = tempfile::tempdir().unwrap();
        for n in ["a", "b", "c"] {
            fs::write(t.path().join(n), n).unwrap();
        }
        let mut x = Files::default();
        x.apply_listing(Travel::New, list(t.path().into()).unwrap());
        let v = x.visible();
        x.select(&v[0].path, &v, egui::Modifiers::NONE);
        x.select(&v[2].path, &v, egui::Modifiers::SHIFT);
        assert_eq!(x.selection.len(), 3);
        x.select(&v[1].path, &v, egui::Modifiers::CTRL);
        assert_eq!(x.selection.len(), 2);
        x.filter = "b".into();
        assert_eq!(x.visible().len(), 1);
    }
    #[test]
    fn headless_file_view() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir(temp.path().join("Work")).unwrap();
        fs::write(temp.path().join("example.txt"), b"hi").unwrap();
        let mut x = Files::default();
        x.apply_listing(Travel::New, list(temp.path().into()).unwrap());
        x.drives = vec![temp.path().into()];
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply(&ctx, true);
        for w in [780., 1320.] {
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, 700.))),
                    ..Default::default()
                },
                |c| {
                    x.render(c, Palette::new(true));
                },
            );
            assert!(!out.shapes.is_empty());
        }
    }
    #[test]
    fn pointer_double_click_opens_folder_and_back_refreshes_live() {
        let temp = tempfile::tempdir().unwrap();
        let nested = temp.path().join("Folder A");
        fs::create_dir(&nested).unwrap();
        fs::write(nested.join("child.txt"), b"data").unwrap();
        let mut x = Files::default();
        x.apply_listing(Travel::New, list(temp.path().into()).unwrap());
        x.drives = vec![temp.path().into()];
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply(&ctx, true);
        let frame = |x: &mut Files, time: f64, events: Vec<egui::Event>| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320., 700.))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |c| {
                    x.render(c, Palette::new(true));
                },
            );
        };
        frame(&mut x, 0., vec![]);
        frame(&mut x, 0.05, vec![]);
        let pos = x.first_row.unwrap().center();
        let btn = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut x, 0.1, vec![egui::Event::PointerMoved(pos), btn(true)]);
        frame(&mut x, 0.13, vec![btn(false)]);
        frame(&mut x, 0.2, vec![btn(true)]);
        frame(&mut x, 0.23, vec![btn(false)]);
        let end = std::time::Instant::now() + Duration::from_secs(3);
        while x.busy() && std::time::Instant::now() < end {
            x.poll(&ctx);
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(x.path(), Some(nested.as_path()), "{}", x.error);
        assert!(x.visible().iter().any(|e| e.name == "child.txt"));
        fs::write(temp.path().join("new.txt"), b"new").unwrap();
        frame(
            &mut x,
            0.3,
            vec![egui::Event::Key {
                key: egui::Key::ArrowLeft,
                physical_key: Some(egui::Key::ArrowLeft),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::ALT,
            }],
        );
        let end = std::time::Instant::now() + Duration::from_secs(3);
        while x.busy() && std::time::Instant::now() < end {
            x.poll(&ctx);
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(x.path(), Some(temp.path()));
        assert!(x.visible().iter().any(|e| e.name == "new.txt"));
    }
}
