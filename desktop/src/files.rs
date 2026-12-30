// Native directory browsing, independent from Dust's depth and entry limits.
use crate::{
    file_ops as ops, model,
    theme::{self, Palette},
    view::{self, Glyph},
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
    for result in fs::read_dir(&path).map_err(|e| format!("Cannot open {}: {e}", path.display()))? {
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
#[derive(Clone)]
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
const FILE_LIST: &str = view::FILE_LIST;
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
    /// Row that keyboard movement starts from; the focus ring sits here.
    cursor: Option<PathBuf>,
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
    let Some(t) = t else {
        return "Unknown".into();
    };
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
            cursor: None,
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
        self.cursor = None;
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
                ResultMsg::Listed(t, Ok(l)) => {
                    self.apply_listing(t, l);
                    if let Some(l) = &self.current {
                        theme::cover(
                            ctx,
                            l.rows
                                .iter()
                                .map(|e| e.name.as_str())
                                .chain([self.address.as_str()]),
                        );
                    }
                }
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
        self.cursor = Some(path.to_path_buf());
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
    /// Keyboard movement: plain keys select one row, Shift extends from the anchor.
    fn step_to(&mut self, i: usize, extend: bool, visible: &[Entry]) {
        let path = visible[i].path.clone();
        if extend {
            let from = self
                .anchor
                .as_ref()
                .and_then(|a| visible.iter().position(|e| &e.path == a))
                .unwrap_or(i);
            self.selection = visible[from.min(i)..=from.max(i)]
                .iter()
                .map(|e| e.path.clone())
                .collect();
            if self.anchor.is_none() {
                self.anchor = Some(path.clone());
            }
        } else {
            self.selection.clear();
            self.selection.insert(path.clone());
            self.anchor = Some(path.clone());
        }
        self.cursor = Some(path);
    }
    /// The ".." row: a click puts the cursor there, opening goes up. It never joins the
    /// selection, so select-all, the clipboard and recycle never reach the parent folder.
    fn up_row(
        &mut self,
        ui: &mut egui::Ui,
        up: &Path,
        width: f32,
        focused: bool,
        busy: bool,
        p: Palette,
    ) -> Option<Action> {
        let active = self.cursor.as_deref() == Some(up) && self.selection.is_empty();
        match view::up_row(ui, width, (20.0, 36.0), active, focused, !busy, p)? {
            view::Up::Open => Some(Action::Go(up.to_path_buf(), Travel::New)),
            view::Up::Select => {
                // A Ctrl or Shift click must not drop a selection the user is building.
                if ui.input(|i| i.modifiers.is_none()) {
                    self.selection.clear();
                    self.anchor = None;
                    self.cursor = Some(up.to_path_buf());
                }
                view::focus_list(ui, egui::Id::new(FILE_LIST));
                None
            }
        }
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
                    ui.label("Name");view::accept_value(ui,egui::Id::new("file_name_input"),&mut self.name_input);let edit=ui.add(egui::TextEdit::singleline(&mut self.name_input).id(egui::Id::new("file_name_input")).desired_width(410.0));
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
        // A modal owns input; commands behind it must not look or act available.
        let can_operate = self.can_mutate() && self.dialog.is_none();
        let one = selected.len() == 1;
        let current = self.path().map(Path::to_path_buf);
        // The ".." row leads to the folder above. It can hold the cursor, never the selection.
        let up = current
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        let offset = usize::from(up.is_some());
        let on_up = up.is_some() && self.cursor == up;
        let ready = !busy && self.current.is_some() && self.dialog.is_none();
        let list_id = egui::Id::new(FILE_LIST);
        let text_focus = ctx.memory(|m| {
            m.has_focus(egui::Id::new("file_address")) || m.has_focus(egui::Id::new("file_filter"))
        });
        // Enter opens the selection only when the list is the focus target, never a focused button.
        let list_keys = ctx.memory(|m| m.has_focus(list_id) || m.focused().is_none());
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
            let up_only = on_up && self.selection.is_empty();
            if list_keys && (one || up_only) && key(egui::Modifiers::NONE, egui::Key::Enter) {
                action = if up_only {
                    up.clone().map(|p| Action::Go(p, Travel::New))
                } else {
                    Some(Action::Open(selected[0].path.clone()))
                };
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
            let cursor = if on_up {
                Some(0)
            } else {
                self.cursor
                    .as_ref()
                    .and_then(|c| visible.iter().position(|e| &e.path == c))
                    .map(|i| i + offset)
            };
            let rows = visible.len() + offset;
            if let Some((i, extend)) = view::list_step(ctx, list_id, rows, cursor) {
                if i >= offset {
                    self.step_to(i - offset, extend, &visible);
                    view::reveal(ctx, list_id, i);
                } else if !extend {
                    self.selection.clear();
                    self.anchor = None;
                    self.cursor = up.clone();
                    view::reveal(ctx, list_id, 0);
                } else if !on_up && !visible.is_empty() {
                    // A Shift range stops at the first entry; ".." is never selected.
                    self.step_to(0, true, &visible);
                    view::reveal(ctx, list_id, offset);
                }
            }
        }
        // Location bar: same order as Analyze storage, plus Refresh for live listings.
        egui::TopBottomPanel::top("files_toolbar")
            .frame(Frame::NONE.fill(p.surface).inner_margin(egui::Margin {
                left: 16,
                right: 16,
                top: 7,
                bottom: 5,
            }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let back = self.back.last().cloned();
                    let forward = self.forward.last().cloned();
                    let parent = current
                        .as_ref()
                        .and_then(|p| p.parent())
                        .map(Path::to_path_buf);
                    let nav = |ui: &mut egui::Ui, g, enabled: bool, name, keys| {
                        view::nav(ui, g, !busy && enabled, name, keys, p).clicked()
                    };
                    if nav(ui, Glyph::Back, back.is_some(), "Back", "Alt+Left") {
                        action = back.map(|p| Action::Go(p, Travel::Back));
                    }
                    if nav(
                        ui,
                        Glyph::Forward,
                        forward.is_some(),
                        "Forward",
                        "Alt+Right",
                    ) {
                        action = forward.map(|p| Action::Go(p, Travel::Forward));
                    }
                    if nav(ui, Glyph::Up, parent.is_some(), "Up", "Alt+Up") {
                        action = parent.map(|p| Action::Go(p, Travel::New));
                    }
                    if nav(ui, Glyph::Refresh, current.is_some(), "Refresh", "F5") {
                        action = current.clone().map(|p| Action::Go(p, Travel::Refresh));
                    }
                    ui.add_space(4.0);
                    let go_w = view::button_width(ui, "Go");
                    let w = (ui.available_width() - go_w - ui.spacing().item_spacing.x).max(120.0);
                    if !busy && self.dialog.is_none() {
                        view::accept_value(ui, egui::Id::new("file_address"), &mut self.address);
                    }
                    let e = ui.add_enabled(
                        !busy,
                        egui::TextEdit::singleline(&mut self.address)
                            .id(egui::Id::new("file_address"))
                            .margin(egui::Margin::symmetric(8, 4))
                            .min_size(Vec2::new(w, 30.0))
                            .vertical_align(Align::Center)
                            // egui adds the 2 x 8 px margin to this width.
                            .desired_width(w - 16.0)
                            .font(egui::TextStyle::Monospace)
                            .hint_text("Folder path"),
                    );
                    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::L)) {
                        e.request_focus();
                    }
                    if ui
                        .add_enabled(!busy, egui::Button::new("Go"))
                        .on_hover_text("Open the typed path (Enter, Ctrl+L to edit)")
                        .clicked()
                        || e.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        action = Some(Action::Go(PathBuf::from(&self.address), Travel::New));
                    }
                });
                ui.add_space(4.0);
                self.commands(ui, p, ready, can_operate, one, &mut action);
            });
        egui::TopBottomPanel::bottom("files_status")
            .frame(
                Frame::NONE
                    .fill(p.surface)
                    .inner_margin(egui::Margin::symmetric(16, 5)),
            )
            .show(ctx, |ui| {
                let right = if busy { "Working…" } else { view::VERSION };
                view::status(
                    ui,
                    |ui| {
                        view::caption(ui, right, p);
                    },
                    |ui| {
                        let mut text = format!(
                            "{} {} · {} selected",
                            visible.len(),
                            if visible.len() == 1 { "item" } else { "items" },
                            self.selection.len()
                        );
                        if let Some(c) = &self.clipboard {
                            text += &format!(
                                " · {} {} in Dust clipboard",
                                c.paths.len(),
                                if c.cut { "cut" } else { "copied" }
                            );
                        }
                        view::caption(ui, text, p);
                    },
                );
            });
        let narrow = ctx.screen_rect().width() < 900.0;
        egui::SidePanel::left("places")
            .exact_width(if narrow { 148.0 } else { 172.0 })
            .resizable(false)
            .frame(
                Frame::NONE
                    .fill(p.surface)
                    .inner_margin(egui::Margin::symmetric(8, 12)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let heading = |ui: &mut egui::Ui, text: &str| {
                    ui.add_space(2.0);
                    ui.label(RichText::new(text).size(12.0).color(p.muted).strong());
                    ui.add_space(2.0);
                };
                heading(ui, "Places");
                let at_home = current.as_deref() == Some(self.home.as_path());
                if view::place(ui, "Home", at_home, !busy, p)
                    .on_hover_text(self.home.display().to_string())
                    .clicked()
                {
                    action = Some(Action::Go(self.home.clone(), Travel::New));
                }
                ui.add_space(10.0);
                heading(ui, "Drives");
                egui::ScrollArea::vertical()
                    .id_salt("drives")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for d in &self.drives {
                            let active =
                                !at_home && current.as_ref().is_some_and(|p| p.starts_with(d));
                            if view::place(ui, &d.display().to_string(), active, !busy, p).clicked()
                            {
                                action = Some(Action::Go(d.clone(), Travel::New));
                            }
                        }
                    });
            });
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(p.canvas).inner_margin(egui::Margin {
                left: 16,
                right: 16,
                top: 8,
                bottom: 4,
            }))
            .show(ctx, |ui| {
                // The breadcrumb is the heading: the current folder is the last, larger segment.
                ui.horizontal(|ui| {
                    let gap = ui.spacing().item_spacing.x;
                    let hidden_w = view::button_width(ui, "Hidden") + 14.0;
                    let crumb_w = (ui.available_width() - 190.0 - hidden_w - gap * 3.0).max(120.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(crumb_w, 32.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_width(crumb_w);
                            egui::ScrollArea::horizontal()
                                .id_salt("file_crumbs")
                                .stick_to_right(true)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        ui.spacing_mut().button_padding.x = 6.0;
                                        let crumbs = breadcrumbs(current.as_deref());
                                        if crumbs.is_empty() {
                                            view::title(ui, "Files", p);
                                        }
                                        let last = crumbs.len().saturating_sub(1);
                                        for (i, (name, path)) in crumbs.into_iter().enumerate() {
                                            if i > 0 {
                                                view::chevron(ui, p);
                                            }
                                            if i == last {
                                                if i > 0 {
                                                    ui.add_space(4.0);
                                                }
                                                ui.label(
                                                    RichText::new(name)
                                                        .font(theme::heading(17.0))
                                                        .color(p.text),
                                                );
                                            } else if view::crumb(
                                                ui,
                                                &name,
                                                &path.display().to_string(),
                                                180.0,
                                                p,
                                            )
                                            .clicked()
                                            {
                                                action = Some(Action::Go(path, Travel::New));
                                            }
                                        }
                                    });
                                });
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .checkbox(&mut self.hidden, "Hidden")
                            .on_hover_text("Show hidden and system items")
                            .changed()
                        {
                            self.selection.clear();
                            self.anchor = None;
                            self.cursor = None;
                            ctx.request_repaint();
                        }
                        let set = self.dialog.is_none()
                            && view::accept_value(
                                ui,
                                egui::Id::new("file_filter"),
                                &mut self.filter,
                            );
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut self.filter)
                                .id(egui::Id::new("file_filter"))
                                .margin(egui::Margin::symmetric(8, 4))
                                .min_size(Vec2::new(190., 30.))
                                .vertical_align(Align::Center)
                                .desired_width(174.0)
                                .hint_text("Filter this folder"),
                        );
                        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F)) {
                            r.request_focus();
                        }
                        if r.changed() || set {
                            self.selection.clear();
                            self.anchor = None;
                            self.cursor = None;
                            ctx.request_repaint();
                        }
                    });
                });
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
                ui.add_space(4.0);
                let w = ui.available_width();
                let show_modified = w >= 680.0;
                let show_type = w >= 510.0;
                let size_w = 105.0;
                let type_w = if show_type { 128.0 } else { 0.0 };
                let mod_w = if show_modified { 115.0 } else { 0.0 };
                let name_w = (w - size_w - type_w - mod_w - 6.0).max(100.0);
                let (header, _) =
                    ui.allocate_exact_size(Vec2::new(w, view::HEADER_H), Sense::hover());
                ui.painter().line_segment(
                    [header.left_bottom(), header.right_bottom()],
                    Stroke::new(1.0_f32, p.line),
                );
                let mut x = header.left();
                for (sort, text, width, inset) in [
                    (Sort::Name, "Name", name_w, Some(36.0)),
                    (Sort::Type, "Type", type_w, Some(4.0)),
                    (Sort::Size, "Size", size_w, None),
                    (Sort::Modified, "Modified", mod_w, Some(8.0)),
                ] {
                    if width <= 0.0 {
                        continue;
                    }
                    let rect = Rect::from_min_size(
                        Pos2::new(x, header.top()),
                        Vec2::new(width, header.height()),
                    );
                    x += width;
                    let sorted = (self.sort == sort).then_some(!self.descending);
                    let id = ui.id().with(("files_sort", text));
                    if view::header_cell(ui, rect, id, text, inset, sorted, p).clicked() {
                        if self.sort == sort {
                            self.descending = !self.descending;
                        } else {
                            self.sort = sort;
                            self.descending = false;
                        }
                        ctx.request_repaint();
                    }
                }
                let note = if current.is_none() {
                    "Choose a drive or folder."
                } else if self.filter.is_empty() {
                    "No visible items in this folder. Create a folder or turn on Hidden."
                } else {
                    "No matching items. Clear the filter."
                };
                let empty = visible.is_empty() && !busy;
                if empty && up.is_none() {
                    ui.add_space(20.0);
                    view::label(ui, note, p);
                    return;
                }
                let list_focused = view::list_focus(ui, list_id, "Files in this folder");
                let cursor = if up.is_some() && self.cursor == up {
                    Some(0)
                } else {
                    self.cursor
                        .as_ref()
                        .and_then(|c| visible.iter().position(|e| &e.path == c))
                        .map(|i| i + offset)
                };
                if let (true, Some(up)) = (empty, up.as_deref()) {
                    // Keep the way up visible above the empty-folder note.
                    let focused = list_focused && cursor == Some(0);
                    if let Some(a) = self.up_row(ui, up, w - 6., focused, busy, p) {
                        action = Some(a);
                    }
                    ui.add_space(16.0);
                    view::label(ui, note, p);
                    return;
                }
                view::rows(
                    ui,
                    list_id,
                    ("file_rows", current.clone()),
                    visible.len() + offset,
                    |ui, i| {
                        if let (0, Some(up)) = (i, up.as_deref()) {
                            let focused = list_focused && cursor == Some(0);
                            if let Some(a) = self.up_row(ui, up, w - 6., focused, busy, p) {
                                action = Some(a);
                            }
                            return;
                        }
                        let e = &visible[i - offset];
                        let is_selected = self.selection.contains(&e.path);
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(w - 6., view::ROW_H), Sense::hover());
                        let r = ui.interact(
                            rect,
                            ui.make_persistent_id(("file", &e.path)),
                            Sense::CLICK,
                        );
                        #[cfg(test)]
                        if i == offset {
                            self.first_row = Some(rect);
                        }
                        let size = if e.dir || e.link {
                            String::new()
                        } else {
                            model::bytes(e.size)
                        };
                        r.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::SelectableLabel,
                                true,
                                is_selected,
                                [e.name.as_str(), &e.kind(), &size]
                                    .iter()
                                    .filter(|s| !s.is_empty())
                                    .copied()
                                    .collect::<Vec<_>>()
                                    .join(", "),
                            )
                        });
                        let paint = ui.painter();
                        view::paint_row(
                            paint,
                            rect,
                            is_selected,
                            r.hovered(),
                            list_focused && cursor == Some(i),
                            p,
                        );
                        let center = rect.center().y;
                        view::icon(
                            paint,
                            rect.left() + 12.,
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
                        view::clipped_text(paint, col(36., name_w - 36.), &e.name, 14., color);
                        let mut x = name_w;
                        if show_type {
                            view::clipped_text(
                                paint,
                                col(x + 4., type_w - 4.),
                                &e.kind(),
                                13.,
                                p.muted,
                            );
                            x += type_w;
                        }
                        paint.with_clip_rect(col(x, size_w)).text(
                            Pos2::new(left + x + size_w - 8., center),
                            egui::Align2::RIGHT_CENTER,
                            size,
                            egui::FontId::monospace(12.5),
                            p.text,
                        );
                        x += size_w;
                        if show_modified && e.modified.is_some() {
                            view::clipped_text(
                                paint,
                                col(x + 8., mod_w - 8.),
                                &age(e.modified),
                                12.5,
                                p.muted,
                            );
                        }
                        if !busy && r.clicked() {
                            self.select(&e.path, &visible, ctx.input(|i| i.modifiers));
                            view::focus_list(ui, list_id);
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
                                    ("Cut", safe, Action::Copy(true)),
                                    ("Copy", safe, Action::Copy(false)),
                                    ("Rename", safe && n == 1, Action::Rename),
                                    ("Recycle", safe, Action::Recycle),
                                    ("Properties", n == 1, Action::Properties),
                                    ("Copy path", true, Action::CopyPath),
                                    ("Analyze storage", e.dir && n == 1, Action::Analyze),
                                ] {
                                    if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                                        action = Some(a);
                                        ui.close();
                                    }
                                }
                            });
                        }
                        r.on_hover_text(e.path.display().to_string());
                    },
                );
            });
        let result = action.and_then(|a| self.handle(ctx, a));
        self.prompt(ctx, p);
        result
    }
    /// One row of grouped commands. Groups that do not fit move into "More" from the right.
    fn commands(
        &self,
        ui: &mut egui::Ui,
        p: Palette,
        ready: bool,
        can_operate: bool,
        one: bool,
        action: &mut Option<Action>,
    ) {
        let paste = self.clipboard.is_some() && ready && cfg!(windows);
        let groups: Vec<Vec<(&str, bool, Action, &str)>> = vec![
            vec![(
                "New folder",
                ready,
                Action::NewFolder,
                "Create a folder here (Ctrl+Shift+N)",
            )],
            vec![
                (
                    "Cut",
                    can_operate,
                    Action::Copy(true),
                    "Cut to the Dust clipboard (Ctrl+X)",
                ),
                (
                    "Copy",
                    can_operate,
                    Action::Copy(false),
                    "Copy to the Dust clipboard (Ctrl+C)",
                ),
                (
                    "Paste",
                    paste,
                    Action::Paste,
                    "Paste into this folder (Ctrl+V)",
                ),
            ],
            vec![
                (
                    "Rename",
                    can_operate && one,
                    Action::Rename,
                    "Rename the selected item (F2)",
                ),
                (
                    "Recycle",
                    can_operate,
                    Action::Recycle,
                    "Move the selection to the Recycle Bin (Delete)",
                ),
                (
                    "Properties",
                    ready && one,
                    Action::Properties,
                    "Details of the selected item (Alt+Enter)",
                ),
            ],
            vec![
                (
                    "Copy path",
                    ready,
                    Action::CopyPath,
                    "Copy the text path to the system clipboard",
                ),
                (
                    "Open in Explorer",
                    ready && cfg!(windows),
                    Action::External,
                    "Open this folder in Windows Explorer",
                ),
            ],
        ];
        let gap = ui.spacing().item_spacing.x;
        let sep = 6.0 + gap;
        let widths: Vec<f32> = groups
            .iter()
            .map(|g| g.iter().map(|c| view::button_width(ui, c.0) + gap).sum())
            .collect();
        let primary = view::button_width(ui, "Analyze storage").max(96.0) + gap;
        let more = view::button_width(ui, "More") + gap + sep;
        let mut inline = groups.len();
        while inline > 1 {
            let used = widths[..inline].iter().sum::<f32>()
                + sep * (inline - 1) as f32
                + if inline < groups.len() { more } else { 0.0 }
                + primary;
            if used <= ui.available_width() {
                break;
            }
            inline -= 1;
        }
        ui.horizontal(|ui| {
            for (n, group) in groups[..inline].iter().enumerate() {
                if n > 0 {
                    ui.separator();
                }
                for (text, enabled, a, tip) in group {
                    if view::command(ui, text, *enabled, tip).clicked() {
                        *action = Some(a.clone());
                    }
                }
            }
            if inline < groups.len() {
                ui.separator();
                egui::containers::menu::MenuButton::from_button(
                    egui::Button::new("More")
                        .frame_when_inactive(false)
                        .min_size(Vec2::new(0.0, 30.0)),
                )
                .ui(ui, |ui| {
                    for group in &groups[inline..] {
                        for (text, enabled, a, tip) in group {
                            if ui
                                .add_enabled(*enabled, egui::Button::new(*text))
                                .on_hover_text(*tip)
                                .clicked()
                            {
                                *action = Some(a.clone());
                                ui.close();
                            }
                        }
                    }
                });
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if view::primary(ui, "Analyze storage", ready, p)
                    .on_hover_text("Measure the selected folder, or this folder, with Dust")
                    .clicked()
                {
                    *action = Some(Action::Analyze);
                }
            });
        });
    }
}

/// Clickable ancestors of `path`, root first. A drive root is shown as `C:`.
fn breadcrumbs(path: Option<&Path>) -> Vec<(String, PathBuf)> {
    let Some(path) = path else {
        return vec![];
    };
    let mut out: Vec<(String, PathBuf)> = path
        .ancestors()
        .map(|a| {
            let name = a
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| {
                    let s = a.to_string_lossy();
                    let t = s.trim_end_matches(['\\', '/']);
                    if t.is_empty() {
                        s.into_owned()
                    } else {
                        t.to_owned()
                    }
                });
            (name, a.to_path_buf())
        })
        .collect();
    out.reverse();
    out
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
    fn arrow_keys_move_and_extend_selection() {
        let t = tempfile::tempdir().unwrap();
        for n in ["a", "b", "c", "d"] {
            fs::write(t.path().join(n), n).unwrap();
        }
        let mut x = Files::default();
        x.apply_listing(Travel::New, list(t.path().into()).unwrap());
        x.drives = vec![t.path().into()];
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply(&ctx, true);
        let key = |key, shift: bool| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: if shift {
                egui::Modifiers::SHIFT
            } else {
                egui::Modifiers::NONE
            },
        };
        let frame = |x: &mut Files, events: Vec<egui::Event>| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320., 700.))),
                    events,
                    ..Default::default()
                },
                |c| {
                    x.render(c, Palette::new(true));
                },
            );
        };
        let names = |x: &Files| {
            x.selection
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        frame(&mut x, vec![]);
        frame(&mut x, vec![key(egui::Key::ArrowDown, false)]);
        assert!(x.selection.is_empty(), "the first row is ..");
        assert_eq!(x.cursor.as_deref(), t.path().parent());
        frame(&mut x, vec![key(egui::Key::ArrowDown, false)]);
        assert_eq!(names(&x), ["a"]);
        frame(&mut x, vec![key(egui::Key::ArrowDown, false)]);
        assert_eq!(names(&x), ["b"]);
        frame(
            &mut x,
            vec![
                key(egui::Key::ArrowDown, true),
                key(egui::Key::ArrowDown, true),
            ],
        );
        assert_eq!(names(&x), ["b", "c", "d"]);
        // A Shift range stops at the first entry instead of taking in "..".
        frame(&mut x, vec![key(egui::Key::Home, true)]);
        assert_eq!(names(&x), ["a", "b"]);
        frame(&mut x, vec![key(egui::Key::Home, false)]);
        assert!(x.selection.is_empty());
        assert_eq!(x.cursor.as_deref(), t.path().parent());
        frame(&mut x, vec![key(egui::Key::End, false)]);
        assert_eq!(names(&x), ["d"]);
    }
    #[test]
    fn parent_row_goes_up_and_never_joins_the_selection() {
        let t = tempfile::tempdir().unwrap();
        let inner = t.path().join("Folder A");
        fs::create_dir(&inner).unwrap();
        for n in ["a", "b"] {
            fs::write(inner.join(n), n).unwrap();
        }
        let mut x = Files::default();
        x.apply_listing(Travel::New, list(inner.clone()).unwrap());
        x.drives = vec![t.path().into()];
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply(&ctx, true);
        let frame = |x: &mut Files, time: f64, events: Vec<egui::Event>, mods| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320., 700.))),
                    time: Some(time),
                    modifiers: mods,
                    events,
                    ..Default::default()
                },
                |c| {
                    x.render(c, Palette::new(true));
                },
            );
        };
        let key = |key, modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let none = egui::Modifiers::NONE;
        let settle = |x: &mut Files| {
            let end = std::time::Instant::now() + Duration::from_secs(3);
            while x.busy() && std::time::Instant::now() < end {
                x.poll(&ctx);
                thread::sleep(Duration::from_millis(5));
            }
        };
        frame(&mut x, 0.0, vec![], none);
        frame(&mut x, 0.05, vec![], none);
        let up = ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::new("qa_parent_row")))
            .expect("a .. row above the entries");
        assert!(up.bottom() <= x.first_row.unwrap().top() + 0.5);
        // Home puts the cursor on ".."; Shift cannot select it, Ctrl+A selects only entries.
        frame(&mut x, 0.1, vec![key(egui::Key::Home, none)], none);
        assert_eq!(x.cursor.as_deref(), Some(t.path()));
        frame(
            &mut x,
            0.15,
            vec![key(egui::Key::ArrowUp, egui::Modifiers::SHIFT)],
            none,
        );
        assert!(x.selection.is_empty());
        assert_eq!(x.cursor.as_deref(), Some(t.path()));
        frame(
            &mut x,
            0.2,
            vec![key(egui::Key::A, egui::Modifiers::CTRL)],
            none,
        );
        assert_eq!(
            x.selection,
            BTreeSet::from([inner.join("a"), inner.join("b")])
        );
        // A Ctrl click on ".." keeps the selection; Enter with a selection does not go up.
        let pos = up.left_center() + Vec2::new(90.0, 0.0);
        let btn = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::CTRL,
        };
        let ctrl = egui::Modifiers::CTRL;
        frame(
            &mut x,
            0.3,
            vec![egui::Event::PointerMoved(pos), btn(true)],
            ctrl,
        );
        frame(&mut x, 0.33, vec![btn(false)], ctrl);
        assert!(
            ctx.memory(|m| m.has_focus(egui::Id::new(FILE_LIST))),
            "the click landed"
        );
        assert_eq!(x.selection.len(), 2);
        frame(&mut x, 0.4, vec![key(egui::Key::Enter, none)], none);
        assert!(!x.busy() && x.path() == Some(inner.as_path()));
        // Enter on ".." alone opens the parent folder.
        frame(&mut x, 0.5, vec![key(egui::Key::Home, none)], none);
        assert!(x.selection.is_empty());
        frame(&mut x, 0.55, vec![key(egui::Key::Enter, none)], none);
        settle(&mut x);
        assert_eq!(x.path(), Some(t.path()), "{}", x.error);
        // So does a double-click.
        x.apply_listing(Travel::New, list(inner.clone()).unwrap());
        frame(&mut x, 1.0, vec![], none);
        frame(&mut x, 1.05, vec![], none);
        let btn = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: none,
        };
        frame(
            &mut x,
            1.1,
            vec![egui::Event::PointerMoved(pos), btn(true)],
            none,
        );
        frame(&mut x, 1.13, vec![btn(false)], none);
        frame(&mut x, 1.2, vec![btn(true)], none);
        frame(&mut x, 1.23, vec![btn(false)], none);
        settle(&mut x);
        assert_eq!(x.path(), Some(t.path()), "{}", x.error);
    }
    #[test]
    fn parent_row_shows_in_an_empty_folder_but_not_at_a_root() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().ancestors().last().unwrap().to_path_buf();
        let empty = Listing {
            path: root.clone(),
            rows: vec![],
            index: HashMap::new(),
            warning: String::new(),
        };
        for (listing, expected) in [(list(t.path().into()).unwrap(), true), (empty, false)] {
            let mut x = Files::default();
            x.apply_listing(Travel::New, listing);
            let ctx = egui::Context::default();
            theme::install_fonts(&ctx);
            let _ = ctx.run(egui::RawInput::default(), |c| {
                x.render(c, Palette::new(true));
            });
            let shown = ctx
                .data(|d| d.get_temp::<Rect>(egui::Id::new("qa_parent_row")))
                .is_some();
            assert_eq!(shown, expected, "{}", x.address);
        }
        assert!(root.parent().is_none());
    }
    #[test]
    fn breadcrumbs_start_at_the_root() {
        let p = std::env::temp_dir().join("Folder A").join("B");
        let c = breadcrumbs(Some(&p));
        assert_eq!(c.last().unwrap(), &("B".to_owned(), p.clone()));
        assert_eq!(c[c.len() - 2].0, "Folder A");
        assert!(c[0].0 == "/" || !c[0].0.ends_with(['\\', '/']));
        assert!(breadcrumbs(None).is_empty());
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
