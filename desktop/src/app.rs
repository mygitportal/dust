use crate::{
    model::{self, Row},
    scanner::{self, Options, ResultData},
};
use eframe::egui::{self, Align, Color32, FontId, Frame, Layout, RichText, Stroke, Vec2};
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

const BG: Color32 = Color32::from_rgb(20, 23, 28);
const PANEL: Color32 = Color32::from_rgb(25, 30, 37);
const EDGE: Color32 = Color32::from_rgb(47, 55, 65);
const INK: Color32 = Color32::from_rgb(225, 233, 240);
const MUTED: Color32 = Color32::from_rgb(151, 163, 178);
const ACCENT: Color32 = Color32::from_rgb(113, 218, 194);
const AMBER: Color32 = Color32::from_rgb(240, 189, 109);
const COLORS: [Color32; 7] = [
    ACCENT,
    Color32::from_rgb(105, 159, 216),
    Color32::from_rgb(168, 153, 221),
    Color32::from_rgb(222, 174, 107),
    Color32::from_rgb(93, 160, 162),
    Color32::from_rgb(201, 139, 155),
    Color32::from_rgb(137, 170, 113),
];

struct Job {
    cancel: Arc<AtomicBool>,
    receiver: mpsc::Receiver<Result<ResultData, String>>,
    handle: thread::JoinHandle<()>,
    started: Instant,
}

pub struct App {
    path: String,
    options: Options,
    result: Option<ResultData>,
    job: Option<Job>,
    picker: Option<mpsc::Receiver<Option<PathBuf>>>,
    error: Option<String>,
    focus: Vec<usize>,
    selected: Option<Vec<usize>>,
    search: String,
    rows: Vec<Row>,
    light: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        style(&cc.egui_ctx, false);
        let path = std::env::args_os()
            .nth(1)
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir())
            .unwrap_or_else(|| PathBuf::from("."))
            .to_string_lossy()
            .into_owned();
        Self {
            path,
            options: Options::default(),
            result: None,
            job: None,
            picker: None,
            error: None,
            focus: vec![],
            selected: None,
            search: String::new(),
            rows: vec![],
            light: false,
        }
    }
    fn refresh(&mut self) {
        self.rows = self
            .result
            .as_ref()
            .map(|r| model::rows(&r.root, &self.focus, &self.search))
            .unwrap_or_default();
    }
    fn navigate(&mut self, indices: Vec<usize>) {
        self.focus = indices;
        self.selected = None;
        self.search.clear();
        self.refresh();
    }
    fn start(&mut self, ctx: &egui::Context) {
        if self.job.is_some() {
            return;
        }
        let engine = match scanner::engine_path() {
            Ok(p) => p,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        if self.path.trim().is_empty() {
            self.error = Some("Choose a directory first.".into());
            return;
        }
        self.error = None;
        let path = PathBuf::from(&self.path);
        let options = self.options.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        let handle = thread::spawn(move || {
            let result = scanner::scan(&engine, &path, options, token);
            let _ = sender.send(result);
            ctx.request_repaint();
        });
        self.job = Some(Job {
            cancel,
            receiver,
            handle,
            started: Instant::now(),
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
                Ok(data) => {
                    self.path = data.path.to_string_lossy().into_owned();
                    self.result = Some(data);
                    self.error = None;
                    self.navigate(vec![]);
                }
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

fn style(ctx: &egui::Context, light: bool) {
    let mut visuals = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    if !light {
        visuals.panel_fill = BG;
        visuals.window_fill = PANEL;
        visuals.extreme_bg_color = Color32::from_rgb(16, 19, 23);
        visuals.override_text_color = Some(INK);
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, EDGE);
        visuals.widgets.inactive.bg_fill = PANEL;
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(42, 54, 61);
        visuals.selection.bg_fill = Color32::from_rgb(29, 77, 71);
        visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    }
    ctx.set_visuals(visuals);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(10.0, 10.0);
        s.spacing.button_padding = Vec2::new(12.0, 7.0);
        s.spacing.interact_size.y = 30.0;
    });
}
fn accent(light: bool) -> Color32 {
    if light {
        Color32::from_rgb(0, 104, 88)
    } else {
        ACCENT
    }
}
fn muted(light: bool) -> Color32 {
    if light {
        Color32::from_rgb(80, 92, 107)
    } else {
        MUTED
    }
}
fn small(ui: &mut egui::Ui, text: impl Into<String>, light: bool) {
    ui.label(RichText::new(text.into()).small().color(muted(light)));
}
fn primary(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(
            RichText::new(text)
                .color(Color32::from_rgb(11, 35, 30))
                .strong(),
        )
        .fill(ACCENT)
        .min_size(Vec2::new(ui.available_width(), 36.0)),
    )
}
fn metric(ui: &mut egui::Ui, label: &str, value: String, light: bool) {
    ui.vertical(|ui| {
        small(ui, label, light);
        ui.label(RichText::new(value).size(25.0).strong());
    });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.render(ctx);
    }
}
impl App {
    fn render(&mut self, ctx: &egui::Context) {
        self.poll();
        if self.job.is_some() || self.picker.is_some() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        let busy = self.job.is_some();
        let light = self.light;
        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("◈").size(24.0).color(accent(light)));
                ui.label(RichText::new("DUST").size(23.0).strong());
                ui.label(RichText::new("DESKTOP").size(13.0).color(muted(light)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button(if light { "Dark mode" } else { "Light mode" })
                        .clicked()
                    {
                        self.light = !self.light;
                        style(ctx, self.light);
                    }
                    small(ui, "v0.1  ·  Read-only", light);
                });
            });
        });
        egui::SidePanel::left("scan_options").resizable(true).default_width(300.0).min_width(250.0).max_width(420.0).show(ctx,|ui|{
            ui.add_space(10.0);ui.heading("Scan storage");small(ui,"Choose one folder or drive.",light);ui.separator();
            ui.add_enabled_ui(!busy,|ui|{
                ui.label(RichText::new("Location").strong());
                ui.add(egui::TextEdit::singleline(&mut self.path).desired_width(f32::INFINITY).hint_text("D:\\ or /home"));
                if ui.add_enabled(self.picker.is_none(),egui::Button::new("Browse folder…")).clicked(){self.choose_folder(ctx);}
                ui.add_space(8.0);ui.label(RichText::new("Size accounting").strong());
                ui.radio_value(&mut self.options.apparent,false,"Allocated disk usage");ui.radio_value(&mut self.options.apparent,true,"Apparent file size");
                small(ui,"Allocated size measures filesystem blocks. Apparent size measures file length.",light);
                ui.checkbox(&mut self.options.same_filesystem,"Stay on the same filesystem");
                ui.add_space(8.0);ui.label(RichText::new("Result detail").strong());
                ui.add(egui::Slider::new(&mut self.options.depth,1..=20).text("Depth"));
                ui.add(egui::Slider::new(&mut self.options.limit,500..=25_000).step_by(500.0).text("Entries"));
                small(ui,"Dust still scans the target. Limits bound the displayed tree, not the disk traversal.",light);
            });
            ui.add_space(10.0);
            if busy {
                let job=self.job.as_ref().unwrap();
                ui.horizontal(|ui|{ui.spinner();ui.label(format!("Scanning · {:.1}s",job.started.elapsed().as_secs_f32()));});
                if ui.button("Cancel scan").clicked(){job.cancel.store(true,Ordering::Relaxed);}
            }else if primary(ui,"Scan now",self.picker.is_none()).clicked(){self.start(ctx);}
            ui.add_space(12.0);ui.separator();
            small(ui,"LOCAL ONLY · No uploads, deletion, or elevated access. Symbolic links are not followed by default.",light);
            if let Some(e)=&self.error{ui.add_space(10.0);ui.label(RichText::new(e).color(if light{Color32::DARK_RED}else{AMBER}).size(13.0));if self.result.is_some(){small(ui,"Showing the previous successful scan.",light);}}
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            let Some(result) = self.result.as_ref() else {
                ui.add_space(70.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("◈").size(72.0).color(accent(light)));
                    ui.label(
                        RichText::new("See where your storage goes.")
                            .size(27.0)
                            .strong(),
                    );
                    ui.add_space(6.0);
                    small(
                        ui,
                        "Scan a folder to reveal its largest files and directories.",
                        light,
                    );
                    ui.add_space(14.0);
                    ui.label("Powered by the original Rust Dust engine.");
                });
                return;
            };
            let root = &result.root;
            let current = root.at(&self.focus).unwrap_or(root);
            let mut next_focus: Option<Vec<usize>> = None;
            let mut next_selection: Option<Vec<usize>> = None;
            let mut rescan: Option<String> = None;
            let mut refresh = false;
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Root").clicked() {
                    next_focus = Some(vec![]);
                }
                for i in 0..self.focus.len() {
                    ui.label("/");
                    let prefix = &self.focus[..=i];
                    if let Some(node) = root.at(prefix) {
                        if ui.button(node.label()).clicked() {
                            next_focus = Some(prefix.to_vec());
                        }
                    }
                }
                if !self.focus.is_empty() && ui.button("Up").clicked() {
                    next_focus = Some(self.focus[..self.focus.len() - 1].to_vec());
                }
            });
            ui.label(
                RichText::new(&current.name)
                    .color(muted(light))
                    .monospace()
                    .size(12.0),
            );
            if busy {
                small(ui, "New scan running — showing previous result.", light);
            }
            if !result.warning.is_empty() {
                ui.label(
                    RichText::new("Partial scan · Dust reported warnings").color(if light {
                        Color32::DARK_RED
                    } else {
                        AMBER
                    }),
                )
                .on_hover_text(&result.warning);
            }
            Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    metric(ui, "SCANNED ROOT", model::bytes(root.size), light);
                    ui.add_space(18.0);
                    metric(ui, "CURRENT FOLDER", model::bytes(current.size), light);
                    ui.add_space(18.0);
                    metric(
                        ui,
                        "DISPLAYED TREE",
                        format!("{} entries", root.count()),
                        light,
                    );
                });
                small(
                    ui,
                    format!(
                        "{}  ·  {:.2}s  ·  depth {}  ·  limit {}",
                        if result.options.apparent {
                            "Apparent size"
                        } else {
                            "Allocated size"
                        },
                        result.elapsed.as_secs_f64(),
                        result.options.depth,
                        result.options.limit
                    ),
                    light,
                );
                let children = &current.children;
                let width = ui.available_width();
                if !children.is_empty() && current.size > 0 {
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(width, 20.0), egui::Sense::hover());
                    ui.painter().rect_filled(
                        rect,
                        4.0,
                        if light {
                            Color32::from_rgb(213, 220, 224)
                        } else {
                            EDGE
                        },
                    );
                    let mut x = rect.left();
                    for (i, child) in children.iter().take(7).enumerate() {
                        let w = (width * model::fraction(child.size, current.size))
                            .min(rect.right() - x)
                            .max(0.0);
                        if w > 0.0 {
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(
                                    egui::pos2(x, rect.top()),
                                    Vec2::new(w, 20.0),
                                ),
                                1.0,
                                COLORS[i],
                            );
                            x += w;
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        for (i, child) in children.iter().take(7).enumerate() {
                            ui.colored_label(COLORS[i], "■");
                            ui.label(RichText::new(child.label()).small())
                                .on_hover_text(format!(
                                    "{} · {}",
                                    child.name,
                                    model::bytes(child.size)
                                ));
                        }
                        small(ui, "Grey: other / not displayed", light);
                    });
                }
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Contents").size(18.0).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.search)
                                .hint_text("Search shown descendants")
                                .desired_width(235.0),
                        )
                        .changed()
                    {
                        refresh = true;
                        self.selected = None;
                    }
                });
            });
            small(
                ui,
                if self.search.trim().is_empty() {
                    format!(
                        "{} visible entries · largest first · double-click a branch",
                        self.rows.len()
                    )
                } else {
                    format!(
                        "{} matches · descendants can overlap (do not sum)",
                        self.rows.len()
                    )
                },
                light,
            );
            let selected_node = self.selected.as_ref().and_then(|indices| root.at(indices));
            if let Some(node) = selected_node {
                ui.horizontal(|ui| {
                    if ui.button("Copy path").clicked() {
                        ctx.copy_text(node.name.clone());
                    }
                    if ui
                        .add_enabled(!busy, egui::Button::new("Scan selected directory"))
                        .clicked()
                    {
                        rescan = Some(node.name.clone());
                    }
                    if ui.button("Clear selection").clicked() {
                        self.selected = None;
                    }
                });
            }
            ui.separator();
            let available = ui.available_width();
            let name_w = (available - 260.0).max(110.0);
            let bar_w = 100.0;
            ui.horizontal(|ui| {
                ui.add_sized(
                    [name_w, 20.0],
                    egui::Label::new(RichText::new("NAME").small().color(muted(light))),
                );
                ui.add_sized(
                    [100.0, 20.0],
                    egui::Label::new(RichText::new("SIZE").small().color(muted(light))),
                );
                ui.add_sized(
                    [bar_w, 20.0],
                    egui::Label::new(RichText::new("% OF VIEW").small().color(muted(light))),
                );
            });
            let row_height = 30.0;
            let total = current.size;
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show_rows(ui, row_height, self.rows.len(), |ui, range| {
                    for i in range {
                        let row = &self.rows[i];
                        ui.horizontal(|ui| {
                            let picked = self.selected.as_ref() == Some(&row.indices);
                            let arrow = if row.has_children { "▸ " } else { "  " };
                            let response = ui
                                .add_sized(
                                    [name_w, row_height],
                                    egui::Button::new(RichText::new(format!(
                                        "{arrow}{}",
                                        row.name
                                    )))
                                    .selected(picked)
                                    .truncate(),
                                )
                                .on_hover_text(&row.path);
                            if response.clicked() {
                                next_selection = Some(row.indices.clone());
                            }
                            if response.double_clicked() && row.has_children {
                                next_focus = Some(row.indices.clone());
                            }
                            ui.add_sized(
                                [100.0, 24.0],
                                egui::Label::new(
                                    RichText::new(model::bytes(row.bytes))
                                        .font(FontId::monospace(13.0)),
                                ),
                            );
                            let frac = model::fraction(row.bytes, total);
                            ui.add(
                                egui::ProgressBar::new(frac)
                                    .desired_width(bar_w)
                                    .fill(accent(light))
                                    .text(format!("{:.1}%", frac * 100.0)),
                            );
                        });
                    }
                });
            if let Some(indices) = next_selection {
                self.selected = Some(indices);
            }
            if let Some(indices) = next_focus {
                self.navigate(indices);
            } else if refresh {
                self.refresh();
            }
            if let Some(path) = rescan {
                self.path = path;
                self.start(ctx);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headless_egui_views() {
        let ctx = egui::Context::default();
        style(&ctx, false);
        let mut app = App {
            path: "/fixture".into(),
            options: Options::default(),
            result: None,
            job: None,
            picker: None,
            error: None,
            focus: vec![],
            selected: None,
            search: String::new(),
            rows: vec![],
            light: false,
        };
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1200.0, 790.0),
            )),
            ..Default::default()
        };
        assert!(!ctx.run(input(), |ctx| app.render(ctx)).shapes.is_empty());
        let root=serde_json::from_str(r#"{"name":"/fixture","size":"4096B","children":[{"name":"/fixture/a","size":"2048B","children":[{"name":"/fixture/a/b.txt","size":"1024B","children":[]}]}]}"#).unwrap();
        app.result = Some(ResultData {
            root,
            path: PathBuf::from("/fixture"),
            warning: "partial demo".into(),
            elapsed: Duration::from_millis(20),
            options: Options::default(),
        });
        app.refresh();
        assert_eq!(app.rows.len(), 1);
        assert!(!ctx.run(input(), |ctx| app.render(ctx)).shapes.is_empty());
        app.navigate(vec![0]);
        assert_eq!(app.rows[0].name, "b.txt");
        app.search = "missing".into();
        app.refresh();
        assert!(app.rows.is_empty());
        app.light = true;
        style(&ctx, true);
        assert!(!ctx.run(input(), |ctx| app.render(ctx)).shapes.is_empty());
    }
}
