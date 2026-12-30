use crate::{
    model::{self, Row},
    navigation::{History, Visit},
    scanner::{self, Options, ResultData},
};
use crate::{
    theme::{self, Palette},
    view::{self, Action, Glyph, Sort},
};
use eframe::egui::{self, Align, Frame, Layout, RichText, Vec2};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

struct Job {
    cancel: Arc<AtomicBool>,
    receiver: mpsc::Receiver<Result<ResultData, String>>,
    handle: thread::JoinHandle<()>,
    started: Instant,
    target: PathBuf,
}

pub struct App {
    path: String,
    files_mode: bool,
    files: crate::files::Files,
    stale: bool,
    options: Options,
    result: Option<Arc<ResultData>>,
    history: History,
    #[cfg(test)]
    test_engine: Option<PathBuf>,
    job: Option<Job>,
    picker: Option<mpsc::Receiver<Option<PathBuf>>>,
    error: Option<String>,
    focus: Vec<usize>,
    selected: Option<Vec<usize>>,
    search: String,
    rows: Vec<Row>,
    theme: egui::ThemePreference,
    styled_dark: Option<bool>,
    options_open: bool,
    map_visible: bool,
    compact_map: bool,
    sort: Sort,
    /// Scan result whose names were checked for missing glyphs.
    fonts_for: usize,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_theme(egui::ThemePreference::System);
        theme::install_fonts(&cc.egui_ctx);
        let path = std::env::args_os()
            .nth(1)
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir())
            .unwrap_or_else(|| PathBuf::from("."))
            .to_string_lossy()
            .into_owned();
        Self {
            path,
            files_mode: false,
            files: Default::default(),
            stale: false,
            options: Options::default(),
            result: None,
            history: History::default(),
            #[cfg(test)]
            test_engine: None,
            job: None,
            picker: None,
            error: None,
            focus: vec![],
            selected: None,
            search: String::new(),
            rows: vec![],
            theme: egui::ThemePreference::System,
            styled_dark: None,
            options_open: false,
            map_visible: true,
            compact_map: false,
            sort: Sort::Largest,
            fonts_for: 0,
        }
    }
    fn refresh(&mut self) {
        self.rows = self
            .result
            .as_ref()
            .map(|r| model::rows(&r.root, &self.focus, &self.search))
            .unwrap_or_default();
        self.sort.apply(&mut self.rows);
    }
    fn visit(&self) -> Option<Visit> {
        Some(Visit {
            result: self.result.as_ref()?.clone(),
            focus: self.focus.clone(),
            selected: self.selected.clone(),
            search: self.search.clone(),
        })
    }
    fn restore(&mut self, visit: Visit) {
        self.path = visit.path();
        self.result = Some(visit.result);
        self.focus = visit.focus;
        self.selected = visit.selected;
        self.search = visit.search;
        self.error = None;
        self.compact_map = false;
        self.refresh();
    }
    fn navigate(&mut self, indices: Vec<usize>) {
        let Some(mut current) = self.visit() else {
            return;
        };
        if current.result.root.at(&indices).is_none() {
            return;
        }
        if current.focus == indices {
            self.path = current.path();
            return;
        }
        self.history.record(current.clone());
        current.focus = indices;
        current.selected = None;
        current.search.clear();
        self.restore(current);
    }
    fn commit_scan(&mut self, data: ResultData) {
        if self.stale {
            self.history = History::default();
            self.stale = false;
        } else if let Some(previous) = self.visit() {
            // Refreshing the same folder must not create a duplicate Back step.
            if PathBuf::from(previous.path()) != data.path {
                self.history.record(previous);
            }
        }
        self.restore(Visit {
            result: Arc::new(data),
            focus: vec![],
            selected: None,
            search: String::new(),
        });
    }
    fn history_back(&mut self) {
        if self.job.is_none() {
            if let Some(current) = self.visit() {
                if let Some(target) = self.history.back(current) {
                    self.restore(target);
                }
            }
        }
    }
    fn history_forward(&mut self) {
        if self.job.is_none() {
            if let Some(current) = self.visit() {
                if let Some(target) = self.history.forward(current) {
                    self.restore(target);
                }
            }
        }
    }
    fn start(&mut self, ctx: &egui::Context) {
        self.start_at(ctx, self.path.clone(), false);
    }
    fn start_at(&mut self, ctx: &egui::Context, path: String, from_entry: bool) {
        if self.job.is_some() {
            return;
        }
        if path.trim().is_empty() {
            self.error = Some("Choose a directory first.".into());
            return;
        }
        if from_entry && path.contains('\u{fffd}') {
            self.error=Some("This path may contain a name Dust could not represent exactly. Browse to the original folder instead.".into());
            return;
        }
        #[cfg(test)]
        let engine = self
            .test_engine
            .clone()
            .map(Ok)
            .unwrap_or_else(scanner::engine_path);
        #[cfg(not(test))]
        let engine = scanner::engine_path();
        let engine = match engine {
            Ok(p) => p,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        self.error = None;
        self.options_open = false;
        let path = PathBuf::from(path);
        let target = path.clone();
        let options = self.options.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        let handle = thread::spawn(move || {
            let result = if from_entry {
                scanner::scan_entry(&engine, &path, options, token)
            } else {
                scanner::scan(&engine, &path, options, token)
            };
            let _ = sender.send(result);
            ctx.request_repaint();
        });
        self.job = Some(Job {
            cancel,
            receiver,
            handle,
            started: Instant::now(),
            target,
        });
    }
    fn choose_folder(&mut self, ctx: &egui::Context) {
        if self.picker.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let path = PathBuf::from(&self.path);
        thread::spawn(move || {
            let selection = rfd::FileDialog::new()
                .set_directory(path)
                .set_title("Select a folder to scan")
                .pick_folder();
            let _ = tx.send(selection);
            ctx.request_repaint();
        });
        self.picker = Some(rx);
    }
    fn poll(&mut self) {
        if let Some(picker) = &self.picker {
            match picker.try_recv() {
                Ok(selection) => {
                    self.picker = None;
                    if let Some(path) = selection {
                        self.path = path.to_string_lossy().into_owned();
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.picker = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let result = self
            .job
            .as_ref()
            .and_then(|job| match job.receiver.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err("Scan worker exited unexpectedly".into()))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            });
        if let Some(result) = result {
            if let Some(job) = self.job.take() {
                let _ = job.handle.join();
            }
            match result {
                Ok(data) => self.commit_scan(data),
                Err(e) => self.error = Some(e),
            }
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel.store(true, Ordering::Relaxed);
            let _ = job.handle.join();
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.render(ctx);
    }
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        view::hold_list_keys(ctx, raw_input);
    }
}
impl App {
    fn apply_action(&mut self, a: Action, ctx: &egui::Context) {
        match a {
            Action::Select(i) => self.selected = Some(i),
            Action::Open(i) => self.navigate(i),
            Action::Activate(i) => {
                if let Some(node) = self.result.as_ref().and_then(|r| r.root.at(&i)) {
                    if !node.children.is_empty() {
                        self.navigate(i);
                    } else if self.job.is_none() {
                        let path = node.name.clone();
                        self.start_at(ctx, path, true);
                    }
                }
            }
            Action::Scan(path) => self.start_at(ctx, path, true),
            Action::Back => self.history_back(),
            Action::Forward => self.history_forward(),
        }
    }
    /// The analyzer folder as a real path, if Dust could represent its name exactly.
    fn current_folder(&self) -> Option<PathBuf> {
        self.result
            .as_ref()
            .and_then(|r| r.root.at(&self.focus))
            .map(|n| n.name.clone())
            .filter(|name| !name.contains('\u{fffd}'))
            .map(PathBuf::from)
    }
    /// Breadcrumb trail ending in the open folder's name, at most `width` wide.
    fn folder_title(
        &self,
        ui: &mut egui::Ui,
        root: &model::Node,
        width: f32,
        p: Palette,
    ) -> Option<Action> {
        let mut action = None;
        let current = root.at(&self.focus).unwrap_or(root);
        // Only the content width is used, so the size can follow the name directly.
        ui.allocate_ui_with_layout(
            Vec2::new(width, 30.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().button_padding.x = 6.0;
                let depth = self.focus.len();
                // Long trails keep the scan root and the two nearest parents.
                let levels: Vec<Option<usize>> = if depth > 3 {
                    vec![Some(0), None, Some(depth - 2), Some(depth - 1)]
                } else {
                    (0..depth).map(Some).collect()
                };
                let crumb_w = (width * 0.22).clamp(56.0, 180.0);
                for level in levels {
                    match level {
                        Some(k) => {
                            let node = root.at(&self.focus[..k]).unwrap_or(root);
                            if view::crumb(ui, node.label(), &node.name, crumb_w, p).clicked() {
                                action = Some(Action::Open(self.focus[..k].to_vec()));
                            }
                        }
                        None => {
                            ui.label(RichText::new("…").color(p.muted));
                        }
                    }
                    view::chevron(ui, p);
                }
                if depth > 0 {
                    ui.add_space(4.0);
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(current.label())
                            .font(theme::heading(16.0))
                            .color(p.text),
                    )
                    .truncate(),
                )
                .on_hover_text(&current.name);
            },
        );
        action
    }
    /// Search box with Clear. Returns true when the rows must be rebuilt.
    fn search_field(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) -> bool {
        let mut refresh = false;
        let search_id = ui.make_persistent_id("dust_search");
        let set = view::accept_value(ui, search_id, &mut self.search);
        let response = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .id(search_id)
                .hint_text("Search displayed descendants")
                .desired_width(214.0)
                .min_size(Vec2::new(230.0, 30.0))
                .margin(egui::Margin::symmetric(8, 4))
                .vertical_align(Align::Center),
        );
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F)) {
            response.request_focus();
        }
        if response.changed() || set {
            self.selected = None;
            refresh = true;
        }
        if !self.search.is_empty() && ui.button("Clear").clicked() {
            self.search.clear();
            self.selected = None;
            refresh = true;
        }
        refresh
    }
    fn render(&mut self, ctx: &egui::Context) {
        self.poll();
        self.files.poll(ctx);
        if self.files.dirty {
            self.files.dirty = false;
            self.stale = self.result.is_some();
            self.history = History::default();
        }
        if self.files.mutating() && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        let dark = match self.theme {
            egui::ThemePreference::Dark => true,
            egui::ThemePreference::Light => false,
            egui::ThemePreference::System => {
                ctx.system_theme().unwrap_or(egui::Theme::Dark) == egui::Theme::Dark
            }
        };
        if self.styled_dark != Some(dark) {
            theme::apply(ctx, dark);
            self.styled_dark = Some(dark);
        }
        let p = Palette::new(dark);
        if let Some(result) = &self.result {
            let id = Arc::as_ptr(result) as usize;
            if self.fonts_for != id {
                self.fonts_for = id;
                fn walk<'a>(n: &'a model::Node, out: &mut Vec<&'a str>) {
                    out.push(&n.name);
                    n.children.iter().for_each(|c| walk(c, out));
                }
                let mut names = vec![];
                walk(&result.root, &mut names);
                theme::cover(ctx, names);
            }
        }
        self.top_bar(ctx, p);
        if self.files_mode {
            if let Some(path) = self.files.render(ctx, p) {
                self.files_mode = false;
                self.path = path.to_string_lossy().into_owned();
                self.start(ctx);
            }
            return;
        }
        self.analyzer(ctx, p);
    }
    /// One 44 px bar for both modes: name, the two mode tabs, and the theme choice.
    fn top_bar(&mut self, ctx: &egui::Context, p: Palette) {
        egui::TopBottomPanel::top("mode_switch")
            .exact_height(44.0)
            .frame(
                Frame::NONE
                    .fill(p.surface)
                    .inner_margin(egui::Margin::symmetric(16, 0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        RichText::new("Dust Desktop")
                            .font(theme::heading(16.0))
                            .color(p.text),
                    );
                    ui.add_space(12.0);
                    let h = ui.available_height();
                    if view::tab(
                        ui,
                        "Analyze storage",
                        !self.files_mode,
                        !self.files.mutating(),
                        h,
                        p,
                    )
                    .clicked()
                    {
                        self.files_mode = false;
                    }
                    let can_switch = self.job.is_none() && self.picker.is_none();
                    if view::tab(ui, "File manager", self.files_mode, can_switch, h, p).clicked()
                        && !self.files_mode
                    {
                        self.files_mode = true;
                        let target = self.current_folder();
                        self.files.enter(
                            ctx,
                            if self.files.has_location() {
                                None
                            } else {
                                target
                            },
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let old = self.theme;
                        let current = match self.theme {
                            egui::ThemePreference::System => "System theme",
                            egui::ThemePreference::Dark => "Dark",
                            egui::ThemePreference::Light => "Light",
                        };
                        let combo = egui::ComboBox::from_id_salt("main_theme")
                            .width(118.0)
                            .selected_text(current)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.theme,
                                    egui::ThemePreference::System,
                                    "System theme",
                                );
                                ui.selectable_value(
                                    &mut self.theme,
                                    egui::ThemePreference::Light,
                                    "Light",
                                );
                                ui.selectable_value(
                                    &mut self.theme,
                                    egui::ThemePreference::Dark,
                                    "Dark",
                                );
                            })
                            .response;
                        combo.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::ComboBox,
                                true,
                                format!("Theme, {current}"),
                            )
                        });
                        if self.theme != old {
                            ctx.set_theme(self.theme);
                            self.styled_dark = None;
                            ctx.request_repaint();
                        }
                    });
                });
            });
    }
    fn analyzer(&mut self, ctx: &egui::Context, p: Palette) {
        let busy = self.job.is_some();
        let list_id = egui::Id::new(view::EXPLORER_LIST);
        let mut pending = None;
        let parent = (!self.focus.is_empty()).then(|| self.focus[..self.focus.len() - 1].to_vec());
        if !busy && self.picker.is_none() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowLeft)) {
                pending = Some(Action::Back);
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowRight)) {
                pending = Some(Action::Forward);
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowUp)) {
                pending = parent.clone().map(Action::Open).or(pending);
            }
            let offset = usize::from(parent.is_some());
            let cursor = match &self.selected {
                Some(s) if Some(s) == parent.as_ref() => Some(0),
                Some(s) => self
                    .rows
                    .iter()
                    .position(|r| &r.indices == s)
                    .map(|i| i + offset),
                None => None,
            };
            if let Some((i, _)) = view::list_step(ctx, list_id, self.rows.len() + offset, cursor) {
                let target = if i < offset {
                    parent.clone().unwrap_or_default()
                } else {
                    self.rows[i - offset].indices.clone()
                };
                pending = Some(Action::Select(target));
                view::reveal(ctx, list_id, i);
            }
            // Same rule as the arrows: the list has focus, or nothing does. This runs before the
            // path field, so Enter that submits a scan there is never also taken here.
            if ctx.memory(|m| m.has_focus(list_id) || m.focused().is_none())
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
                && let Some(s) = self.selected.clone()
            {
                pending = Some(Action::Activate(s));
            }
        }
        if busy || self.picker.is_some() {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::O)) && !busy {
            self.choose_folder(ctx);
        }
        // Location bar: same order as File manager, with the scan action where Go sits there.
        egui::TopBottomPanel::top("dust_toolbar")
            .frame(
                Frame::NONE
                    .fill(p.surface)
                    .inner_margin(egui::Margin::symmetric(16, 7)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let back = !busy && self.history.can_back();
                    if view::nav(ui, Glyph::Back, back, "Back", "Alt+Left", p).clicked() {
                        pending = Some(Action::Back);
                    }
                    let forward = !busy && self.history.can_forward();
                    if view::nav(ui, Glyph::Forward, forward, "Forward", "Alt+Right", p).clicked() {
                        pending = Some(Action::Forward);
                    }
                    let up = !busy && parent.is_some();
                    if view::nav(ui, Glyph::Up, up, "Up", "Alt+Up", p).clicked() {
                        pending = parent.clone().map(Action::Open);
                    }
                    ui.add_space(4.0);
                    let gap = ui.spacing().item_spacing.x;
                    let action_w = view::button_width(ui, "Cancel scan").max(96.0);
                    let right = view::button_width(ui, "Browse…")
                        + action_w
                        + view::button_width(ui, "Scan options")
                        + gap * 3.0;
                    let field_w = (ui.available_width() - right).max(120.0);
                    if !busy {
                        view::accept_value(ui, egui::Id::new("scan_path"), &mut self.path);
                    }
                    let response = ui.add_enabled(
                        !busy,
                        egui::TextEdit::singleline(&mut self.path)
                            .id(egui::Id::new("scan_path"))
                            // egui adds the 2 x 8 px margin to this width.
                            .desired_width(field_w - 16.0)
                            .min_size(Vec2::new(field_w, 30.0))
                            .margin(egui::Margin::symmetric(8, 4))
                            .vertical_align(Align::Center)
                            .hint_text("Type a folder or drive path")
                            .font(egui::TextStyle::Monospace),
                    );
                    let submit =
                        response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui
                        .add_enabled(
                            !busy && self.picker.is_none(),
                            egui::Button::new("Browse…"),
                        )
                        .on_hover_text("Choose a folder (Ctrl+O)")
                        .clicked()
                    {
                        self.choose_folder(ctx);
                    }
                    if let Some(job) = &self.job {
                        let cancelling = job.cancel.load(Ordering::Relaxed);
                        if ui
                            .add_enabled(
                                !cancelling,
                                egui::Button::new(if cancelling {
                                    "Cancelling…"
                                } else {
                                    "Cancel scan"
                                })
                                .min_size(Vec2::new(action_w, 30.0)),
                            )
                            .clicked()
                        {
                            job.cancel.store(true, Ordering::Relaxed);
                        }
                    } else if view::primary(
                        ui,
                        "Scan folder",
                        self.picker.is_none() && !self.path.trim().is_empty(),
                        p,
                    )
                    .on_hover_text("Measure this path with Dust (Enter in the path field)")
                    .clicked()
                        || submit
                    {
                        self.start(ctx);
                    }
                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new("Scan options").selected(self.options_open),
                        )
                        .on_hover_text("Measure, depth and entry limit for the next scan")
                        .clicked()
                    {
                        self.options_open = !self.options_open;
                    }
                });
                if self.options_open {
                    ui.add_space(6.0);
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        view::label(ui, "Measure", p);
                        ui.radio_value(&mut self.options.apparent, false, "Allocated blocks");
                        ui.radio_value(&mut self.options.apparent, true, "Apparent size");
                        ui.separator();
                        ui.checkbox(&mut self.options.same_filesystem, "Same filesystem");
                        ui.separator();
                        ui.label("Display depth");
                        let depth = ui.add(egui::DragValue::new(&mut self.options.depth).range(1..=20));
                        view::name_value(&depth, "Display depth", self.options.depth as f64);
                        ui.label("Maximum entries");
                        let limit = ui.add(
                            egui::DragValue::new(&mut self.options.limit)
                                .speed(500.0)
                                .range(500..=25_000),
                        );
                        view::name_value(&limit, "Maximum entries", self.options.limit as f64);
                    });
                    view::caption(
                        ui,
                        "Display limits do not limit disk traversal. Settings apply to the next scan.",
                        p,
                    );
                }
            });
        let mut refresh = false;
        let mut manage = false;
        let old_sort = self.sort;
        let wide = ctx.screen_rect().width() - 32.0 >= 1040.0;
        let limit_reached = self
            .result
            .as_ref()
            .is_some_and(|r| r.root.count().saturating_sub(1) >= r.options.limit);
        // Scan facts on the left; warnings stay visible next to the version on the right.
        egui::TopBottomPanel::bottom("status")
            .frame(
                Frame::NONE
                    .fill(p.surface)
                    .inner_margin(egui::Margin::symmetric(16, 4)),
            )
            .show(ctx, |ui| {
                view::status(
                    ui,
                    |ui| {
                        view::caption(ui, view::VERSION, p);
                        if let Some(result) = &self.result {
                            let lines = result
                                .warning
                                .lines()
                                .filter(|l| !l.trim().is_empty())
                                .count();
                            if lines > 0 {
                                ui.add_space(8.0);
                                let text = format!(
                                    "{lines} Dust {}",
                                    if lines == 1 { "warning" } else { "warnings" }
                                );
                                egui::containers::menu::MenuButton::from_button(
                                    egui::Button::new(RichText::new(text).size(12.0).color(p.warn))
                                        .frame_when_inactive(false),
                                )
                                .ui(ui, |ui| {
                                    ui.set_max_width(560.0);
                                    view::caption(
                                        ui,
                                        "Partial scan: totals can miss what Dust could not read.",
                                        p,
                                    );
                                    egui::ScrollArea::vertical()
                                        .max_height(220.0)
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&result.warning).size(12.5),
                                                )
                                                .wrap(),
                                            );
                                        });
                                });
                            }
                        }
                        if limit_reached {
                            ui.add_space(8.0);
                            if view::warn_link(
                                ui,
                                "Display limit reached",
                                "Some entries are not shown. Raise Maximum entries in Scan options and scan again.",
                                p,
                            )
                            .clicked()
                            {
                                self.options_open = true;
                            }
                        }
                    },
                    |ui| {
                        if let Some(job) = &self.job {
                            let stopping = job.cancel.load(Ordering::Relaxed);
                            ui.label(
                                RichText::new(if stopping { "Stopping scan" } else { "Scanning" })
                                    .size(12.0)
                                    .color(p.accent)
                                    .strong(),
                            );
                            view::caption(
                                ui,
                                format!(
                                    "{:.1} s · {}{}",
                                    job.started.elapsed().as_secs_f32(),
                                    job.target.display(),
                                    if self.result.is_some() {
                                        " · previous result shown"
                                    } else {
                                        ""
                                    }
                                ),
                                p,
                            );
                        } else if let Some(result) = &self.result {
                            let root = &result.root;
                            let facts = format!(
                                "{} · {:.2} s scan · depth {} · limit {}",
                                if result.options.apparent {
                                    "Apparent size"
                                } else {
                                    "Allocated blocks"
                                },
                                result.elapsed.as_secs_f64(),
                                result.options.depth,
                                result.options.limit
                            );
                            let text = if self.search.trim().is_empty() {
                                format!(
                                    "{} shown · {} in result · {facts}",
                                    root.at(&self.focus).map_or(0, |n| n.children.len()),
                                    root.count().saturating_sub(1)
                                )
                            } else {
                                format!(
                                    "{} matches, parent and child sizes overlap · {facts}",
                                    self.rows.len()
                                )
                            };
                            view::caption(ui, text, p);
                        } else {
                            view::caption(ui, "Ready to scan a local folder or drive.", p);
                        }
                    },
                );
            });
        // One summary line for the open folder, below the list and the map.
        if let Some(result) = self.result.clone() {
            egui::TopBottomPanel::bottom("folder_info")
                .frame(
                    Frame::NONE
                        .fill(p.surface)
                        .inner_margin(egui::Margin::symmetric(16, 6)),
                )
                .show(ctx, |ui| {
                    let root = &result.root;
                    let current = root.at(&self.focus).unwrap_or(root);
                    let size = model::bytes(current.size);
                    let share = if self.focus.is_empty() {
                        "· scoped storage usage".to_owned()
                    } else {
                        format!(
                            "· {:.1}% of scanned root",
                            model::fraction(current.size, root.size) * 100.0
                        )
                    };
                    let gap = ui.spacing().item_spacing.x;
                    let measure = |ui: &egui::Ui, text: &str, font: egui::FontId| {
                        ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font, p.text).size().x)
                    };
                    let facts_w = measure(ui, &size, theme::heading(16.0))
                        + measure(ui, &share, egui::FontId::proportional(12.0))
                        + gap * 2.0
                        + 8.0;
                    let manage_w = view::button_width(ui, "Open in File manager") + gap + 8.0;
                    let toggle_w = if wide {
                        view::button_width(ui, "Storage map")
                    } else {
                        view::button_width(ui, "Contents") + view::button_width(ui, "Storage map")
                    };
                    let clear_w = if self.search.is_empty() {
                        0.0
                    } else {
                        view::button_width(ui, "Clear") + gap
                    };
                    let controls_w = toggle_w + 230.0 + clear_w + gap * 3.0;
                    let open_folder = |ui: &mut egui::Ui, manage: &mut bool| {
                        if view::command(
                            ui,
                            "Open in File manager",
                            !busy && !current.name.contains('\u{fffd}'),
                            "Browse and manage this folder in File manager",
                        )
                        .clicked()
                        {
                            *manage = true;
                        }
                    };
                    let facts = |ui: &mut egui::Ui| {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(&size)
                                .font(theme::heading(16.0))
                                .color(p.text),
                        );
                        view::caption(ui, share.clone(), p);
                    };
                    if wide {
                        ui.horizontal(|ui| {
                            let title_w =
                                (ui.available_width() - facts_w - manage_w - controls_w).max(120.0);
                            if let Some(a) = self.folder_title(ui, root, title_w, p) {
                                pending = Some(a);
                            }
                            facts(ui);
                            ui.add_space(8.0);
                            open_folder(ui, &mut manage);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                refresh |= self.search_field(ctx, ui);
                                if ui
                                    .add(
                                        egui::Button::new("Storage map").selected(self.map_visible),
                                    )
                                    .on_hover_text("Show or hide the storage map")
                                    .clicked()
                                {
                                    self.map_visible = !self.map_visible;
                                }
                            });
                        });
                    } else {
                        ui.horizontal(|ui| {
                            let title_w = (ui.available_width() - facts_w).max(120.0);
                            if let Some(a) = self.folder_title(ui, root, title_w, p) {
                                pending = Some(a);
                            }
                            facts(ui);
                        });
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.compact_map, false, "Contents");
                            ui.selectable_value(&mut self.compact_map, true, "Storage map");
                            ui.add_space(8.0);
                            open_folder(ui, &mut manage);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                refresh |= self.search_field(ctx, ui);
                            });
                        });
                    }
                });
        }
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(p.canvas).inner_margin(egui::Margin {
                left: 16,
                right: 16,
                top: 10,
                bottom: 6,
            }))
            .show(ctx, |ui| {
                if let Some(error) = self.error.as_ref() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Scan did not complete").strong().color(p.error));
                        ui.label(RichText::new(error).color(p.text).size(13.0));
                    });
                    view::label(
                        ui,
                        if self.result.is_some() {
                            "Previous result is still displayed. Select a folder and try again."
                        } else {
                            "Check the folder path and access permissions, then try again."
                        },
                        p,
                    );
                    ui.separator();
                }
                if self.stale {
                    ui.label(
                        RichText::new(
                            "File manager changed the filesystem. This is a previous scan; scan again for current usage.",
                        )
                        .color(p.warn),
                    );
                    ui.separator();
                }
                let Some(result) = self.result.clone() else {
                    ui.add_space((ui.available_height() * 0.16).clamp(24.0, 96.0));
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(if busy {
                                "Scanning your location"
                            } else {
                                "Find the folders taking up space"
                            })
                            .font(theme::heading(24.0))
                            .color(p.text),
                        );
                        ui.add_space(4.0);
                        view::label(
                            ui,
                            if busy {
                                "Dust is reading filesystem metadata. Large drives can take a while."
                            } else {
                                "Choose a folder or enter its path above, then select Scan folder."
                            },
                            p,
                        );
                        if !busy {
                            ui.add_space(12.0);
                            if ui
                                .add_enabled(
                                    self.picker.is_none(),
                                    egui::Button::new("Choose a folder…")
                                        .min_size(Vec2::new(160.0, 32.0)),
                                )
                                .clicked()
                            {
                                self.choose_folder(ctx);
                            }
                        }
                    });
                    return;
                };
                let root = &result.root;
                let current = root.at(&self.focus).unwrap_or(root);
                let filtered = !self.search.trim().is_empty();
                let selected = self.selected.clone();
                let selected = selected.as_deref();
                let remaining = ui.available_height();
                let map_height = (remaining - if selected.is_some() { 265.0 } else { 135.0 })
                    .clamp(120.0, 340.0);
                let table_only = if wide {
                    !self.map_visible
                } else {
                    !self.compact_map
                };
                if !wide && self.compact_map {
                    egui::ScrollArea::vertical()
                        .id_salt("compact_map")
                        .show(ui, |ui| {
                            if let Some(a) =
                                view::map(ui, current, &self.focus, selected, p, map_height)
                            {
                                pending = Some(a);
                            }
                            if let Some(a) = view::details(ui, current, root, selected, busy, p) {
                                pending = Some(a);
                            }
                        });
                } else if table_only {
                    // Selection actions live in each row's context menu when the inspector is hidden.
                    if let Some(a) = view::table(
                        ui,
                        &self.rows,
                        parent.as_deref(),
                        selected,
                        current.size,
                        p,
                        filtered,
                        busy,
                        &mut self.sort,
                        &current.name,
                    ) {
                        pending = Some(a);
                    }
                } else {
                    let height = ui.available_height().max(185.0);
                    let total = ui.available_width();
                    let map_w = (total * 0.34).clamp(308.0, 490.0);
                    let table_w = total - map_w - 25.0;
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            Vec2::new(table_w, height),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(table_w);
                                if let Some(a) = view::table(
                                    ui,
                                    &self.rows,
                                    parent.as_deref(),
                                    selected,
                                    current.size,
                                    p,
                                    filtered,
                                    busy,
                                    &mut self.sort,
                                    &current.name,
                                ) {
                                    pending = Some(a);
                                }
                            },
                        );
                        ui.separator();
                        ui.allocate_ui_with_layout(
                            Vec2::new(map_w, height),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(map_w);
                                egui::ScrollArea::vertical()
                                    .id_salt("map_details")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        if let Some(a) = view::map(
                                            ui,
                                            current,
                                            &self.focus,
                                            selected,
                                            p,
                                            map_height,
                                        ) {
                                            pending = Some(a);
                                        }
                                        if let Some(a) =
                                            view::details(ui, current, root, selected, busy, p)
                                        {
                                            pending = Some(a);
                                        }
                                    });
                            },
                        );
                    });
                }
            });
        if manage && let Some(path) = self.current_folder() {
            self.files_mode = true;
            self.files.enter(ctx, Some(path));
        }
        // Re-sort first so a header click is never lost when another action lands in the same frame.
        if refresh || self.sort != old_sort {
            self.refresh();
        }
        if let Some(action) = pending {
            self.apply_action(action, ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Node;
    fn fixture() -> Node {
        let g = 1024u64.pow(3);
        let row = |name: &str, size: u64, kids: Vec<Node>| Node {
            name: format!("/demo/{name}"),
            size: g * size,
            children: kids,
        };
        Node {
            name: "/demo/Workspace".into(),
            size: 210 * g,
            children: vec![
                row(
                    "Project archives",
                    128,
                    vec![
                        row("Archive 2025", 72, vec![]),
                        row("Archive 2024", 46, vec![]),
                    ],
                ),
                row("Build cache", 40, vec![row("Packages", 18, vec![])]),
                row("Media library", 25, vec![]),
                row("Backups", 9, vec![]),
                row("Documents", 4, vec![]),
                row("Exports", 2, vec![]),
            ],
        }
    }
    fn app() -> App {
        App {
            path: "/demo/Workspace".into(),
            files_mode: false,
            files: Default::default(),
            stale: false,
            options: Options::default(),
            result: None,
            history: History::default(),
            test_engine: None,
            job: None,
            picker: None,
            error: None,
            focus: vec![],
            selected: None,
            search: String::new(),
            rows: vec![],
            theme: egui::ThemePreference::Dark,
            styled_dark: None,
            options_open: false,
            map_visible: true,
            compact_map: false,
            sort: Sort::Largest,
            fonts_for: 0,
        }
    }
    fn input(w: f32, h: f32) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h))),
            ..Default::default()
        }
    }
    #[test]
    fn headless_views_and_navigation() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut app = app();
        assert!(
            !ctx.run(input(1200., 790.), |c| app.render(c))
                .shapes
                .is_empty()
        );
        app.result = Some(Arc::new(ResultData {
            root: fixture(),
            path: PathBuf::from("/demo/Workspace"),
            warning: String::new(),
            elapsed: Duration::from_millis(20),
            options: Options::default(),
        }));
        app.refresh();
        assert_eq!(app.rows.len(), 6);
        assert!(
            !ctx.run(input(1500., 900.), |c| app.render(c))
                .shapes
                .is_empty()
        );
        app.apply_action(Action::Select(vec![0]), &ctx);
        assert_eq!(app.selected, Some(vec![0]));
        app.apply_action(Action::Open(vec![0]), &ctx);
        assert_eq!(app.rows.len(), 2);
        app.sort = Sort::Smallest;
        app.refresh();
        assert_eq!(app.rows[0].name, "Archive 2024");
        app.search = "missing".into();
        app.refresh();
        assert!(app.rows.is_empty());
        app.theme = egui::ThemePreference::Light;
        ctx.set_theme(app.theme);
        app.options_open = true;
        assert!(
            !ctx.run(input(900., 650.), |c| app.render(c))
                .shapes
                .is_empty()
        );
        app.compact_map = true;
        assert!(
            !ctx.run(input(900., 650.), |c| app.render(c))
                .shapes
                .is_empty()
        );
    }
    #[test]
    fn click_row_then_keyboard_enter() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut app = app();
        app.result = Some(Arc::new(ResultData {
            root: fixture(),
            path: PathBuf::from("/demo/Workspace"),
            warning: String::new(),
            elapsed: Duration::from_millis(25),
            options: Options::default(),
        }));
        app.refresh();
        for _ in 0..3 {
            let _ = ctx.run(input(1320., 850.), |c| app.render(c));
        }
        let rect = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("qa_first_row")))
            .unwrap();
        let pos = rect.left_center() + Vec2::new(90.0, 0.0);
        let mut raw = input(1320., 850.);
        raw.events = vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let _ = ctx.run(raw, |c| app.render(c));
        let mut raw = input(1320., 850.);
        raw.events = vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }];
        let _ = ctx.run(raw, |c| app.render(c));
        assert_eq!(app.selected, Some(vec![0]));
        let mut raw = input(1320., 850.);
        raw.events = vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }];
        let _ = ctx.run(raw, |c| app.render(c));
        assert_eq!(app.focus, vec![0]);
        assert_eq!(app.rows.len(), 2);
    }
    #[test]
    fn arrow_keys_select_rows_without_a_mouse() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut app = app();
        app.commit_scan(result_for(fixture(), PathBuf::from("/demo/Workspace")));
        let _ = ctx.run(input(1320., 850.), |c| app.render(c));
        for (row, key) in [
            (0, egui::Key::ArrowDown),
            (1, egui::Key::ArrowDown),
            (0, egui::Key::ArrowUp),
            (5, egui::Key::End),
        ] {
            let mut raw = input(1320., 850.);
            raw.events = vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }];
            let _ = ctx.run(raw, |c| app.render(c));
            assert_eq!(
                app.selected.as_deref(),
                Some(app.rows[row].indices.as_slice())
            );
        }
        // After a click the list has focus; arrows must keep moving the selection
        // instead of moving focus to the controls in the summary bar below.
        for _ in 0..2 {
            let _ = ctx.run(input(1320., 850.), |c| app.render(c));
        }
        let rect = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("qa_first_row")))
            .unwrap();
        let pos = rect.left_center() + Vec2::new(90.0, 0.0);
        for pressed in [true, false] {
            let mut raw = input(1320., 850.);
            raw.events = vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ];
            let _ = ctx.run(raw, |c| app.render(c));
        }
        for row in [1, 2, 3] {
            let mut raw = input(1320., 850.);
            raw.events = vec![egui::Event::Key {
                key: egui::Key::ArrowDown,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }];
            // eframe calls this hook before every frame.
            view::hold_list_keys(&ctx, &mut raw);
            let _ = ctx.run(raw, |c| app.render(c));
            assert_eq!(
                app.selected.as_deref(),
                Some(app.rows[row].indices.as_slice())
            );
        }
    }
    #[test]
    fn parent_row_opens_the_folder_above() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut app = app();
        app.commit_scan(result_for(fixture(), PathBuf::from("/demo/Workspace")));
        app.navigate(vec![0]);
        for _ in 0..3 {
            let _ = ctx.run(input(1320., 850.), |c| app.render(c));
        }
        let rect = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("qa_parent_row")))
            .expect("a parent row inside the scan");
        let first = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("qa_first_row")))
            .unwrap();
        assert!(
            rect.bottom() <= first.top() + 0.5,
            "the parent row comes first"
        );
        // Arrow keys reach the parent row too; Enter then goes up.
        let mut raw = input(1320., 850.);
        raw.events = vec![egui::Event::Key {
            key: egui::Key::Home,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }];
        let _ = ctx.run(raw, |c| app.render(c));
        assert_eq!(app.selected, Some(vec![]));
        let mut raw = input(1320., 850.);
        raw.events = vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }];
        let _ = ctx.run(raw, |c| app.render(c));
        assert_eq!(app.focus, Vec::<usize>::new());
        assert_eq!(app.path, "/demo/Workspace");
        // Double-clicking the parent row also goes up.
        app.navigate(vec![0]);
        for _ in 0..3 {
            let _ = ctx.run(input(1320., 850.), |c| app.render(c));
        }
        let pos = rect.left_center() + Vec2::new(90.0, 0.0);
        for pressed in [true, false, true, false] {
            let mut raw = input(1320., 850.);
            raw.events = vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ];
            let _ = ctx.run(raw, |c| app.render(c));
        }
        assert_eq!(app.focus, Vec::<usize>::new());
    }
    fn result_for(root: Node, path: PathBuf) -> ResultData {
        ResultData {
            root,
            path,
            warning: String::new(),
            elapsed: Duration::ZERO,
            options: Options::default(),
        }
    }
    fn double_click_first_row(ctx: &egui::Context, app: &mut App) {
        for _ in 0..3 {
            let _ = ctx.run(input(1320., 850.), |c| app.render(c));
        }
        let rect = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("qa_first_row")))
            .unwrap();
        let pos = rect.left_center() + Vec2::new(90.0, 0.0);
        for pressed in [true, false, true, false] {
            let mut raw = input(1320., 850.);
            raw.events = vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ];
            let _ = ctx.run(raw, |c| app.render(c));
        }
    }
    fn alt_key(ctx: &egui::Context, app: &mut App, key: egui::Key) {
        let mut modifiers = egui::Modifiers::ALT;
        modifiers.alt = true;
        for pressed in [true, false] {
            let mut raw = input(1320., 850.);
            raw.modifiers = modifiers;
            raw.events = vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            }];
            let _ = ctx.run(raw, |c| app.render(c));
        }
    }
    #[test]
    fn double_click_and_alt_back_forward() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut app = app();
        app.commit_scan(result_for(fixture(), PathBuf::from("/demo/Workspace")));
        double_click_first_row(&ctx, &mut app);
        assert_eq!(app.focus, vec![0]);
        assert_eq!(app.path, "/demo/Project archives");
        assert!(app.history.can_back());
        assert_eq!(app.rows.len(), 2);
        alt_key(&ctx, &mut app, egui::Key::ArrowLeft);
        assert_eq!(app.focus, Vec::<usize>::new());
        assert_eq!(app.path, "/demo/Workspace");
        assert_eq!(app.selected, Some(vec![0]));
        alt_key(&ctx, &mut app, egui::Key::ArrowRight);
        assert_eq!(app.focus, vec![0]);
        assert_eq!(app.path, "/demo/Project archives");
        app.history_back();
        app.navigate(vec![1]);
        assert!(!app.history.can_forward());
        assert_eq!(app.path, "/demo/Build cache");
    }
    #[test]
    fn leaf_opens_real_folder_and_back_restores_without_rescan() {
        let Some(engine) = std::env::var_os("DUST_TEST_ENGINE") else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let child = dir.path().join("hidden detail");
        std::fs::create_dir(&child).unwrap();
        std::fs::write(child.join("sample.txt"), vec![1; 1234]).unwrap();
        let file = dir.path().join("do not launch.txt");
        std::fs::write(&file, b"not a folder").unwrap();
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut app = app();
        app.test_engine = Some(PathBuf::from(engine));
        let root = Node {
            name: dir.path().to_string_lossy().into_owned(),
            size: 2000,
            children: vec![
                Node {
                    name: child.to_string_lossy().into_owned(),
                    size: 1500,
                    children: vec![],
                },
                Node {
                    name: file.to_string_lossy().into_owned(),
                    size: 10,
                    children: vec![],
                },
            ],
        };
        app.commit_scan(result_for(root, dir.path().to_path_buf()));
        let old = app.result.as_ref().unwrap().clone();
        double_click_first_row(&ctx, &mut app);
        let deadline = Instant::now() + Duration::from_secs(15);
        while app.job.is_some() && Instant::now() < deadline {
            app.poll();
            thread::sleep(Duration::from_millis(15));
        }
        assert!(app.job.is_none());
        assert!(app.error.is_none(), "{:?}", app.error);
        assert_eq!(PathBuf::from(&app.path), child);
        assert!(app.rows.iter().any(|r| r.name == "sample.txt"));
        let new = app.result.as_ref().unwrap().clone();
        app.history_back();
        assert!(Arc::ptr_eq(app.result.as_ref().unwrap(), &old));
        assert_eq!(PathBuf::from(&app.path), dir.path());
        app.history_forward();
        assert!(Arc::ptr_eq(app.result.as_ref().unwrap(), &new));
        app.history_back();
        app.apply_action(Action::Activate(vec![1]), &ctx);
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.job.is_some() && Instant::now() < deadline {
            app.poll();
            thread::sleep(Duration::from_millis(15));
        }
        assert!(app.error.as_deref().unwrap().contains("Not a folder"));
        assert!(Arc::ptr_eq(app.result.as_ref().unwrap(), &old));
        assert_eq!(PathBuf::from(&app.path), dir.path());
        assert!(app.history.can_forward());
    }
    #[test]
    fn export_preview_if_requested() {
        let Ok(dir) = std::env::var("DUST_PREVIEW_DIR") else {
            return;
        };
        use serde_json::json;
        use std::{collections::BTreeMap, fs};
        for (name, w, h, light, narrow, selected) in [
            ("wide-dark", 1600., 900., false, false, true),
            ("wide-light", 1500., 850., true, false, false),
            ("narrow-dark", 900., 650., false, true, true),
            ("narrow-map", 900., 700., true, true, false),
            ("files-dark", 1320., 800., false, false, true),
            ("files-light-narrow", 780., 650., true, true, false),
            ("inside-dark", 1600., 900., false, false, false),
        ] {
            let context = egui::Context::default();
            theme::install_fonts(&context);
            let mut app = app();
            app.theme = if light {
                egui::ThemePreference::Light
            } else {
                egui::ThemePreference::Dark
            };
            context.set_theme(app.theme);
            app.compact_map = name == "narrow-map";
            app.options_open = name == "narrow-dark";
            app.result = Some(Arc::new(ResultData {
                root: fixture(),
                path: PathBuf::from("/demo/Workspace"),
                warning: String::new(),
                elapsed: Duration::from_secs_f32(2.34),
                options: Options::default(),
            }));
            app.refresh();
            if selected {
                app.selected = Some(vec![0]);
            }
            if name == "inside-dark" {
                // A subfolder view with Dust warnings and a reached display limit.
                let options = Options {
                    limit: 5,
                    ..Options::default()
                };
                app.result = Some(Arc::new(ResultData {
                    root: fixture(),
                    path: PathBuf::from("/demo/Workspace"),
                    warning: "Did not have permissions for all directories\nNo such file or directory: /demo/Workspace/tmp".into(),
                    elapsed: Duration::from_secs_f32(2.34),
                    options,
                }));
                app.navigate(vec![0]);
            }
            if name.starts_with("files-") {
                app.files_mode = true;
                app.files.preview_fixture();
            }
            let folder = PathBuf::from(&dir).join(name);
            fs::create_dir_all(&folder).unwrap();
            let mut textures: BTreeMap<String, (usize, usize, Vec<u8>)> = BTreeMap::new();
            let mut meshes = vec![];
            for _ in 0..3 {
                let output = context.run(input(w, h), |c| app.render(c));
                for (id, delta) in output.textures_delta.set {
                    let key = format!("{id:?}");
                    let egui::ImageData::Color(image) = delta.image;
                    let [iw, ih] = image.size;
                    let rgba: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                    if let Some([x, y]) = delta.pos {
                        let (tw, _, bytes) = textures.get_mut(&key).unwrap();
                        for row in 0..ih {
                            let start = ((y + row) * *tw + x) * 4;
                            bytes[start..start + iw * 4]
                                .copy_from_slice(&rgba[row * iw * 4..(row + 1) * iw * 4]);
                        }
                    } else {
                        textures.insert(key, (iw, ih, rgba));
                    }
                }
                meshes=context.tessellate(output.shapes,output.pixels_per_point).into_iter().filter_map(|primitive|{if let egui::epaint::Primitive::Mesh(mesh)=primitive.primitive{Some(json!({"clip":[primitive.clip_rect.min.x,primitive.clip_rect.min.y,primitive.clip_rect.max.x,primitive.clip_rect.max.y],"texture":format!("{:?}",mesh.texture_id),"vertices":mesh.vertices.iter().map(|v|json!([v.pos.x,v.pos.y,v.uv.x,v.uv.y,v.color.to_array()])).collect::<Vec<_>>(),"indices":mesh.indices}))}else{None}}).collect();
            }
            let mut info = vec![];
            for (n, (key, (tw, th, bytes))) in textures.into_iter().enumerate() {
                let file = format!("texture-{n}.rgba");
                fs::write(folder.join(&file), bytes).unwrap();
                info.push(json!({"key":key,"w":tw,"h":th,"file":file}));
            }
            fs::write(
                folder.join("draw.json"),
                serde_json::to_vec(
                    &json!({"w":w,"h":h,"meshes":meshes,"textures":info,"narrow":narrow}),
                )
                .unwrap(),
            )
            .unwrap();
        }
    }
}
