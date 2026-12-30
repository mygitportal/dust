use crate::{
    model::{self, Node, Row},
    theme::Palette,
    treemap,
};
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};

/// Both tables share one row rhythm so the two modes read as one application.
pub const ROW_H: f32 = 32.0;
pub const HEADER_H: f32 = 28.0;
pub const EXPLORER_LIST: &str = "explorer_list";
pub const FILE_LIST: &str = "file_list";
pub const VERSION: &str = concat!("Dust Desktop ", env!("CARGO_PKG_VERSION"));

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Select(Vec<usize>),
    Open(Vec<usize>),
    Activate(Vec<usize>),
    Back,
    Forward,
    Scan(String),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Largest,
    Smallest,
    Name,
    NameReverse,
}
impl Sort {
    pub fn apply(self, rows: &mut [Row]) {
        match self {
            Self::Largest => {
                rows.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)))
            }
            Self::Smallest => {
                rows.sort_by(|a, b| a.bytes.cmp(&b.bytes).then_with(|| a.path.cmp(&b.path)))
            }
            Self::Name => rows.sort_by(|a, b| {
                a.name
                    .to_lowercase()
                    .cmp(&b.name.to_lowercase())
                    .then_with(|| a.path.cmp(&b.path))
            }),
            Self::NameReverse => rows.sort_by(|a, b| {
                b.name
                    .to_lowercase()
                    .cmp(&a.name.to_lowercase())
                    .then_with(|| a.path.cmp(&b.path))
            }),
        }
    }
}
pub fn label(ui: &mut egui::Ui, t: impl Into<String>, p: Palette) {
    ui.label(RichText::new(t.into()).size(13.0).color(p.muted));
}
pub fn caption(ui: &mut egui::Ui, t: impl Into<String>, p: Palette) -> egui::Response {
    ui.add(egui::Label::new(RichText::new(t.into()).size(12.0).color(p.muted)).truncate())
}
pub fn title(ui: &mut egui::Ui, t: impl Into<String>, p: Palette) {
    ui.label(
        RichText::new(t.into())
            .font(crate::theme::heading(18.0))
            .color(p.text),
    );
}
pub fn section(ui: &mut egui::Ui, t: impl Into<String>, p: Palette) {
    ui.label(
        RichText::new(t.into())
            .font(crate::theme::heading(15.0))
            .color(p.text),
    );
}
pub fn primary(ui: &mut egui::Ui, text: &str, enabled: bool, p: Palette) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).color(p.accent_ink).strong())
            .fill(p.accent)
            .stroke(Stroke::NONE)
            .min_size(Vec2::new(96.0, 30.0)),
    )
}
/// A toolbar command: text only, framed while hovered, pressed or focused.
pub fn command(ui: &mut egui::Ui, text: &str, enabled: bool, tip: &str) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(text)
            .frame_when_inactive(false)
            .min_size(Vec2::new(0.0, 30.0)),
    )
    .on_hover_text(tip)
    .on_disabled_hover_text(tip)
}
/// Width a framed button needs for `text`, for planning one-row toolbars.
pub fn button_width(ui: &egui::Ui, text: &str) -> f32 {
    let w = ui.fonts(|f| {
        f.layout_no_wrap(text.to_owned(), FontId::proportional(14.0), Color32::WHITE)
            .size()
            .x
    });
    w + ui.spacing().button_padding.x * 2.0
}
/// Screen readers and UI Automation set a field's whole value, which egui's TextEdit ignores.
/// Call before adding the field with the same `id`; returns true when the text changed.
pub fn accept_value(ui: &egui::Ui, id: egui::Id, text: &mut String) -> bool {
    use egui::accesskit::{Action, ActionData};
    let mut changed = false;
    ui.input(|i| {
        for r in i.accesskit_action_requests(id, Action::SetValue) {
            if let Some(ActionData::Value(v)) = &r.data {
                *text = v.to_string();
                changed = true;
            }
        }
    });
    changed
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Back,
    Forward,
    Up,
    Refresh,
}
fn glyph(painter: &egui::Painter, c: Pos2, g: Glyph, color: Color32) {
    let s = Stroke::new(1.6_f32, color);
    let line = |a: [f32; 2], b: [f32; 2]| {
        painter.line_segment([c + Vec2::from(a), c + Vec2::from(b)], s);
    };
    match g {
        Glyph::Back => {
            line([6.0, 0.0], [-6.0, 0.0]);
            line([-6.0, 0.0], [-1.5, -4.5]);
            line([-6.0, 0.0], [-1.5, 4.5]);
        }
        Glyph::Forward => {
            line([-6.0, 0.0], [6.0, 0.0]);
            line([6.0, 0.0], [1.5, -4.5]);
            line([6.0, 0.0], [1.5, 4.5]);
        }
        Glyph::Up => {
            line([0.0, 6.0], [0.0, -6.0]);
            line([0.0, -6.0], [-4.5, -1.5]);
            line([0.0, -6.0], [4.5, -1.5]);
        }
        Glyph::Refresh => {
            let (start, sweep) = (-40.0_f32, 280.0_f32);
            let pts: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let a = (start + sweep * i as f32 / 24.0).to_radians();
                    c + Vec2::new(a.cos(), a.sin()) * 5.5
                })
                .collect();
            let end = pts[pts.len() - 1];
            painter.add(egui::Shape::line(pts, s));
            let a = (start + sweep).to_radians();
            let t = Vec2::new(-a.sin(), a.cos());
            let n = Vec2::new(a.cos(), a.sin());
            painter.add(egui::Shape::convex_polygon(
                vec![
                    end + t * 3.5,
                    end - t * 1.5 - n * 3.5,
                    end - t * 1.5 + n * 3.5,
                ],
                color,
                Stroke::NONE,
            ));
        }
    }
}
/// Square navigation button with a code-drawn arrow, an accessible name and its shortcut.
pub fn nav(
    ui: &mut egui::Ui,
    g: Glyph,
    enabled: bool,
    name: &str,
    keys: &str,
    p: Palette,
) -> egui::Response {
    let resp = ui
        .add_enabled_ui(enabled, |ui| {
            ui.allocate_response(Vec2::splat(30.0), Sense::click())
        })
        .inner;
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, resp.enabled(), name));
    let r = resp.rect;
    let painter = ui.painter();
    if resp.enabled() && resp.is_pointer_button_down_on() {
        painter.rect_filled(r, 5.0, p.selected);
    } else if resp.enabled() && resp.hovered() {
        painter.rect_filled(r, 5.0, p.hover);
    }
    if resp.has_focus() {
        painter.rect_stroke(r, 5.0, Stroke::new(2.0_f32, p.accent), StrokeKind::Inside);
    }
    let color = if resp.enabled() {
        p.text
    } else {
        p.muted.gamma_multiply(0.5)
    };
    glyph(painter, r.center(), g, color);
    let tip = format!("{name} ({keys})");
    resp.on_hover_text(tip.as_str()).on_disabled_hover_text(tip)
}
/// Top-level mode tab. The accent underline marks the active mode.
pub fn tab(
    ui: &mut egui::Ui,
    text: &str,
    selected: bool,
    enabled: bool,
    height: f32,
    p: Palette,
) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        FontId::proportional(14.0),
        Color32::PLACEHOLDER,
    );
    let size = Vec2::new(galley.size().x + 26.0, height);
    let resp = ui
        .add_enabled_ui(enabled, |ui| ui.allocate_response(size, Sense::click()))
        .inner;
    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            resp.enabled(),
            selected,
            text,
        )
    });
    let r = resp.rect;
    let painter = ui.painter();
    if resp.enabled() && resp.hovered() && !selected {
        painter.rect_filled(r.shrink2(Vec2::new(0.0, 7.0)), 5.0, p.hover);
    }
    if resp.has_focus() {
        painter.rect_stroke(
            r.shrink2(Vec2::new(0.0, 7.0)),
            5.0,
            Stroke::new(2.0_f32, p.accent),
            StrokeKind::Inside,
        );
    }
    let color = if !resp.enabled() {
        p.muted.gamma_multiply(0.6)
    } else if selected {
        p.text
    } else {
        p.muted
    };
    painter.galley(r.center() - galley.size() * 0.5, galley, color);
    if selected {
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(r.left() + 6.0, r.bottom() - 2.0),
                Pos2::new(r.right() - 6.0, r.bottom()),
            ),
            0.0,
            p.accent,
        );
    }
    resp
}
/// A place in the side list. It uses the same selection marker as table rows.
pub fn place(
    ui: &mut egui::Ui,
    text: &str,
    active: bool,
    enabled: bool,
    p: Palette,
) -> egui::Response {
    let size = Vec2::new(ui.available_width(), 30.0);
    let resp = ui
        .add_enabled_ui(enabled, |ui| ui.allocate_response(size, Sense::click()))
        .inner;
    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            resp.enabled(),
            active,
            text,
        )
    });
    let r = resp.rect;
    let painter = ui.painter();
    if active {
        painter.rect_filled(r, 4.0, p.selected);
        painter.rect_filled(
            Rect::from_min_size(
                r.min + Vec2::new(0.0, 6.0),
                Vec2::new(3.0, r.height() - 12.0),
            ),
            1.5,
            p.accent,
        );
    } else if resp.enabled() && resp.hovered() {
        painter.rect_filled(r, 4.0, p.hover);
    }
    if resp.has_focus() {
        painter.rect_stroke(r, 4.0, Stroke::new(2.0_f32, p.accent), StrokeKind::Inside);
    }
    clipped_text(
        painter,
        Rect::from_min_max(r.min + Vec2::new(12.0, 0.0), r.max - Vec2::new(6.0, 0.0)),
        text,
        14.0,
        if resp.enabled() { p.text } else { p.muted },
    );
    resp
}
/// Status line: `right` is laid out from the right edge and stays visible; `left` truncates.
pub fn status(
    ui: &mut egui::Ui,
    right: impl FnOnce(&mut egui::Ui),
    left: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 20.0;
        ui.spacing_mut().button_padding = Vec2::new(6.0, 1.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            right(ui);
            ui.add_space(16.0);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), left);
        });
    });
}
/// A short warning in the status line. Clicking it opens the fix or the details.
pub fn warn_link(ui: &mut egui::Ui, text: &str, tip: &str, p: Palette) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).size(12.0).color(p.warn)).frame_when_inactive(false),
    )
    .on_hover_text(tip)
}
pub fn chevron(ui: &mut egui::Ui, p: Palette) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 20.0), Sense::hover());
    let c = r.center();
    let s = Stroke::new(1.3_f32, p.muted);
    ui.painter()
        .line_segment([c + Vec2::new(-2.0, -4.0), c + Vec2::new(2.0, 0.0)], s);
    ui.painter()
        .line_segment([c + Vec2::new(2.0, 0.0), c + Vec2::new(-2.0, 4.0)], s);
}
/// A parent folder in a breadcrumb trail. Long names truncate at `max_w` so the current folder keeps its room.
pub fn crumb(ui: &mut egui::Ui, text: &str, tip: &str, max_w: f32, p: Palette) -> egui::Response {
    ui.scope(|ui| {
        ui.set_max_width(max_w);
        ui.add(
            egui::Button::new(RichText::new(text).color(p.muted))
                .frame_when_inactive(false)
                .truncate()
                .min_size(Vec2::new(0.0, 26.0)),
        )
    })
    .inner
    .on_hover_text(tip)
}
/// Give a value control (such as a DragValue) the visible label as its accessible name.
pub fn name_value(resp: &egui::Response, name: &str, value: f64) {
    resp.widget_info(|| {
        let mut info = egui::WidgetInfo::new(egui::WidgetType::DragValue);
        info.label = Some(name.to_owned());
        info.value = Some(value);
        info
    });
}
fn caret(painter: &egui::Painter, c: Pos2, ascending: bool, color: Color32) {
    let pts = if ascending {
        vec![
            c + Vec2::new(0.0, -2.5),
            c + Vec2::new(4.0, 2.0),
            c + Vec2::new(-4.0, 2.0),
        ]
    } else {
        vec![
            c + Vec2::new(-4.0, -2.0),
            c + Vec2::new(4.0, -2.0),
            c + Vec2::new(0.0, 2.5),
        ]
    };
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}
/// Sortable column heading. `inset` left-aligns the label; `None` right-aligns it.
/// `sorted` is `Some(ascending)` for the active column.
pub fn header_cell(
    ui: &egui::Ui,
    rect: Rect,
    id: egui::Id,
    text: &str,
    inset: Option<f32>,
    sorted: Option<bool>,
    p: Palette,
) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            format!("Sort by {}", text.to_lowercase()),
        )
    });
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, 3.0, p.hover);
    }
    if resp.has_focus() {
        painter.rect_stroke(
            rect,
            3.0,
            Stroke::new(2.0_f32, p.accent),
            StrokeKind::Inside,
        );
    }
    let color = if resp.hovered() || sorted.is_some() {
        p.text
    } else {
        p.muted
    };
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        FontId::proportional(12.5),
        Color32::PLACEHOLDER,
    );
    let (w, h) = (galley.size().x, galley.size().y);
    let y = rect.center().y;
    let (x, caret_x) = match inset {
        Some(left) => (rect.left() + left, rect.left() + left + w + 9.0),
        None => (rect.right() - 8.0 - w, rect.right() - 8.0 - w - 9.0),
    };
    painter
        .with_clip_rect(rect)
        .galley(Pos2::new(x, y - h * 0.5), galley, color);
    if let Some(ascending) = sorted {
        caret(painter, Pos2::new(caret_x, y), ascending, color);
    }
    resp
}
/// Selected rows get a fill plus an accent edge, so selection is not carried by hue alone.
pub fn paint_row(
    painter: &egui::Painter,
    r: Rect,
    selected: bool,
    hovered: bool,
    focused: bool,
    p: Palette,
) {
    if selected {
        painter.rect_filled(r, 0.0, p.selected);
        painter.rect_filled(
            Rect::from_min_size(r.min, Vec2::new(3.0, r.height())),
            0.0,
            p.accent,
        );
    } else if hovered {
        painter.rect_filled(r, 0.0, p.hover);
    }
    if focused {
        painter.rect_stroke(
            r.shrink(1.0),
            2.0,
            Stroke::new(1.5_f32, p.accent),
            StrokeKind::Inside,
        );
    }
    painter.line_segment(
        [r.left_bottom(), r.right_bottom()],
        Stroke::new(0.6_f32, p.line),
    );
}

#[derive(Clone, Copy, Default)]
struct ListView {
    offset: f32,
    height: f32,
    reveal: Option<usize>,
}
impl ListView {
    fn target(&self, i: usize) -> Option<f32> {
        let top = i as f32 * ROW_H;
        let bottom = top + ROW_H;
        if top < self.offset {
            Some(top)
        } else if self.height > 0.0 && bottom > self.offset + self.height {
            Some(bottom - self.height)
        } else {
            None
        }
    }
}
/// A table is one focus stop; rows are click targets inside it.
/// Returns whether the list has keyboard focus this frame.
pub fn list_focus(ui: &egui::Ui, id: egui::Id, name: &str) -> bool {
    let list = ui.interact(
        ui.available_rect_before_wrap(),
        id,
        Sense::focusable_noninteractive(),
    );
    list.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, name));
    list.has_focus()
}
/// Arrow keys are taken out of the frame's input while a list has focus, before egui would
/// use them to move focus to a neighbouring control; `list_step` reads them back.
/// Call from `eframe::App::raw_input_hook`, before the frame starts.
pub fn hold_list_keys(ctx: &egui::Context, raw: &mut egui::RawInput) {
    let lists = [egui::Id::new(EXPLORER_LIST), egui::Id::new(FILE_LIST)];
    ctx.data_mut(|d| {
        for id in lists {
            d.remove::<Vec<egui::Event>>(id.with("held_keys"));
        }
    });
    let Some(id) = ctx.memory(|m| m.focused()).filter(|f| lists.contains(f)) else {
        return;
    };
    let mut held = vec![];
    raw.events.retain(|e| {
        let egui::Event::Key { key, modifiers, .. } = e else {
            return true;
        };
        let arrow = matches!(
            key,
            egui::Key::ArrowUp
                | egui::Key::ArrowDown
                | egui::Key::ArrowLeft
                | egui::Key::ArrowRight
        );
        if arrow && !(modifiers.alt || modifiers.ctrl || modifiers.command) {
            held.push(e.clone());
            return false;
        }
        true
    });
    ctx.data_mut(|d| d.insert_temp(id.with("held_keys"), held));
}
/// Arrow keys, Home/End and Page Up/Down for a list that has focus, or when nothing else does.
/// Returns the new row and whether Shift was held.
pub fn list_step(
    ctx: &egui::Context,
    id: egui::Id,
    len: usize,
    current: Option<usize>,
) -> Option<(usize, bool)> {
    let held = ctx
        .data_mut(|d| d.remove_temp::<Vec<egui::Event>>(id.with("held_keys")))
        .unwrap_or_default();
    let active = ctx.memory(|m| m.has_focus(id) || m.focused().is_none());
    if len == 0 || (!active && held.is_empty()) {
        return None;
    }
    let page = ctx
        .data(|d| d.get_temp::<ListView>(id.with("view")))
        .map_or(10, |v| {
            ((v.height / ROW_H) as usize).saturating_sub(1).max(1)
        });
    let last = len - 1;
    let mut cur = current;
    let mut step = None;
    // True when the event moved the selection and must not reach other widgets.
    let mut apply = |e: &egui::Event| -> bool {
        let egui::Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = e
        else {
            return false;
        };
        if modifiers.alt || modifiers.ctrl || modifiers.command {
            return false;
        }
        let next = match key {
            egui::Key::ArrowDown => cur.map_or(0, |c| (c + 1).min(last)),
            egui::Key::ArrowUp => cur.map_or(0, |c| c.saturating_sub(1)),
            egui::Key::PageDown => cur.map_or(0, |c| (c + page).min(last)),
            egui::Key::PageUp => cur.map_or(0, |c| c.saturating_sub(page)),
            egui::Key::Home => 0,
            egui::Key::End => last,
            _ => return false,
        };
        cur = Some(next);
        step = Some((next, modifiers.shift));
        true
    };
    for e in &held {
        apply(e);
    }
    if active {
        ctx.input_mut(|i| i.events.retain(|e| !apply(e)));
    }
    step
}
/// Scroll a virtualized list so `index` is visible on the next frame.
pub fn reveal(ctx: &egui::Context, id: egui::Id, index: usize) {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<ListView>(id.with("view"))
            .reveal = Some(index)
    });
}
/// Give a list keyboard focus from a click.
pub fn focus_list(ui: &egui::Ui, id: egui::Id) {
    ui.memory_mut(|m| m.request_focus(id));
}
/// Virtualized rows with keyboard reveal support.
pub fn rows(
    ui: &mut egui::Ui,
    id: egui::Id,
    salt: impl std::hash::Hash,
    len: usize,
    mut add_row: impl FnMut(&mut egui::Ui, usize),
) {
    let key = id.with("view");
    let mut view = ui.data(|d| d.get_temp::<ListView>(key)).unwrap_or_default();
    let mut area = egui::ScrollArea::vertical()
        .id_salt(salt)
        .auto_shrink([false, false]);
    if let Some(target) = view.reveal.take().and_then(|i| view.target(i)) {
        area = area.vertical_scroll_offset(target.max(0.0));
    }
    let out = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            area.show_rows(ui, ROW_H, len, |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for i in range {
                    add_row(ui, i);
                }
            })
        })
        .inner;
    view.offset = out.state.offset.y;
    view.height = out.inner_rect.height();
    ui.data_mut(|d| d.insert_temp(key, view));
}
pub(crate) fn clipped_text(
    painter: &egui::Painter,
    rect: Rect,
    text: &str,
    size: f32,
    color: Color32,
) {
    if rect.width() <= 2.0 {
        return;
    }
    let mut job = egui::text::LayoutJob::simple(
        text.to_owned(),
        FontId::proportional(size),
        color,
        rect.width(),
    );
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = painter.layout_job(job);
    painter.with_clip_rect(rect).galley(
        Pos2::new(rect.left(), rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
}
pub(crate) fn icon(painter: &egui::Painter, x: f32, y: f32, branch: bool, color: Color32) {
    let s = Stroke::new(1.4_f32, color);
    if branch {
        let pts = [
            Pos2::new(x, y - 6.0),
            Pos2::new(x + 6.0, y - 6.0),
            Pos2::new(x + 8.0, y - 3.0),
            Pos2::new(x + 17.0, y - 3.0),
            Pos2::new(x + 17.0, y + 7.0),
            Pos2::new(x, y + 7.0),
            Pos2::new(x, y - 6.0),
        ];
        painter.add(egui::Shape::line(pts.to_vec(), s));
    } else {
        painter.rect_stroke(
            Rect::from_min_max(Pos2::new(x + 3.0, y - 7.0), Pos2::new(x + 14.0, y + 7.0)),
            1.0,
            s,
            StrokeKind::Inside,
        );
        painter.line_segment(
            [Pos2::new(x + 6.0, y - 2.0), Pos2::new(x + 11.0, y - 2.0)],
            s,
        );
    }
}
/// Fixed useful columns. Name absorbs available space instead of recentering on wide displays.
#[derive(Clone, Copy, Debug)]
struct Columns {
    size_right: f32,
    share_right: f32,
    bar_left: f32,
    bar_width: f32,
    name_right: f32,
}
fn columns(width: f32) -> Columns {
    let bar_width = if width >= 540.0 {
        (width * 0.15).clamp(72.0, 145.0)
    } else if width >= 410.0 {
        55.0
    } else {
        0.0
    };
    let share_right = width - 12.0;
    let bar_left = share_right - 57.0 - bar_width;
    let size_right = bar_left - 18.0;
    let name_right = size_right - 108.0;
    Columns {
        size_right,
        share_right,
        bar_left,
        bar_width,
        name_right,
    }
}
/// Analyzer table. `parent` adds a ".." row that opens the parent folder inside the scan.
#[allow(clippy::too_many_arguments)]
pub fn table(
    ui: &mut egui::Ui,
    rows: &[Row],
    parent: Option<&[usize]>,
    selected: Option<&[usize]>,
    total: u64,
    p: Palette,
    filtered: bool,
    busy: bool,
    sort: &mut Sort,
    location: &str,
) -> Option<Action> {
    let mut action = None;
    let list_id = egui::Id::new(EXPLORER_LIST);
    let width = ui.available_width().max(200.0);
    let cols = columns(width - 10.0);
    let (header, _) = ui.allocate_exact_size(Vec2::new(width, HEADER_H), Sense::hover());
    ui.painter().line_segment(
        [header.left_bottom(), header.right_bottom()],
        Stroke::new(1.0_f32, p.line),
    );
    let base = header.left();
    let name_rect = Rect::from_min_max(
        Pos2::new(base, header.top()),
        Pos2::new(base + cols.name_right, header.bottom()),
    );
    let name_sorted = match sort {
        Sort::Name => Some(true),
        Sort::NameReverse => Some(false),
        _ => None,
    };
    if header_cell(
        ui,
        name_rect,
        ui.id().with("sort_name"),
        "Name",
        Some(40.0),
        name_sorted,
        p,
    )
    .clicked()
    {
        *sort = if *sort == Sort::Name {
            Sort::NameReverse
        } else {
            Sort::Name
        };
    }
    let size_rect = Rect::from_min_max(
        Pos2::new(base + cols.name_right, header.top()),
        Pos2::new(base + cols.size_right + 8.0, header.bottom()),
    );
    let size_sorted = match sort {
        Sort::Smallest => Some(true),
        Sort::Largest => Some(false),
        _ => None,
    };
    if header_cell(
        ui,
        size_rect,
        ui.id().with("sort_size"),
        "Size",
        None,
        size_sorted,
        p,
    )
    .clicked()
    {
        *sort = if *sort == Sort::Largest {
            Sort::Smallest
        } else {
            Sort::Largest
        };
    }
    ui.painter().text(
        Pos2::new(base + cols.share_right, header.center().y),
        Align2::RIGHT_CENTER,
        "Share",
        FontId::proportional(12.5),
        p.muted,
    );
    if rows.is_empty() && parent.is_none() {
        ui.add_space(24.0);
        empty_note(ui, filtered, p);
        return None;
    }
    let offset = usize::from(parent.is_some());
    let list_focused = list_focus(ui, list_id, "Folder contents");
    let cursor = match selected {
        Some(s) if Some(s) == parent => Some(0),
        Some(s) => rows.iter().position(|r| r.indices == s).map(|i| i + offset),
        None => None,
    }
    .unwrap_or(0);
    if let (true, Some(parent)) = (rows.is_empty(), parent) {
        // Keep the way up visible above the empty-folder note.
        if let Some(a) = parent_row(ui, parent, selected, list_focused, list_id, p) {
            action = Some(a);
        }
        ui.add_space(16.0);
        empty_note(ui, filtered, p);
        return action;
    }
    self::rows(
        ui,
        list_id,
        ("explorer_rows", location),
        rows.len() + offset,
        |ui, i| {
            if let (0, Some(parent)) = (i, parent) {
                let focused = list_focused && cursor == 0;
                if let Some(a) = parent_row(ui, parent, selected, focused, list_id, p) {
                    action = Some(a);
                }
                return;
            }
            let row = &rows[i - offset];
            let (r, resp) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::CLICK);
            #[cfg(test)]
            if i == offset {
                ui.ctx()
                    .data_mut(|d| d.insert_temp(egui::Id::new("qa_first_row"), r));
            }
            let active = selected == Some(row.indices.as_slice());
            resp.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::SelectableLabel,
                    true,
                    active,
                    format!(
                        "{}, {}, {:.1} percent",
                        row.name,
                        model::bytes(row.bytes),
                        model::fraction(row.bytes, total) * 100.0
                    ),
                )
            });
            let resp = resp.on_hover_text(format!("{}\n{} bytes", row.path, row.bytes));
            let paint = ui.painter();
            paint_row(
                paint,
                r,
                active,
                resp.hovered(),
                list_focused && i == cursor,
                p,
            );
            let c = columns(r.width());
            let x = r.left();
            let y = r.center().y;
            icon(
                paint,
                x + 14.0,
                y,
                row.has_children,
                if active { p.accent } else { p.muted },
            );
            let nrect = Rect::from_min_max(
                Pos2::new(x + 40.0, r.top()),
                Pos2::new(x + c.name_right - 8.0, r.bottom()),
            );
            clipped_text(paint, nrect, &row.name, 14.0, p.text);
            paint.text(
                Pos2::new(x + c.size_right, y),
                Align2::RIGHT_CENTER,
                model::bytes(row.bytes),
                FontId::monospace(13.0),
                p.text,
            );
            let frac = model::fraction(row.bytes, total);
            if c.bar_width > 0.0 {
                let bar = Rect::from_min_size(
                    Pos2::new(x + c.bar_left, y - 3.0),
                    Vec2::new(c.bar_width, 6.0),
                );
                paint.rect_filled(bar, 2.0, p.track);
                if frac > 0.0 {
                    paint.rect_filled(
                        Rect::from_min_size(bar.min, Vec2::new(bar.width() * frac, 6.0)),
                        2.0,
                        p.bar,
                    );
                }
            }
            paint.text(
                Pos2::new(x + c.share_right, y),
                Align2::RIGHT_CENTER,
                format!("{:.1}%", frac * 100.0),
                FontId::monospace(12.0),
                p.muted,
            );
            if resp.double_clicked() {
                action = Some(Action::Activate(row.indices.clone()));
            } else if resp.clicked() {
                focus_list(ui, list_id);
                action = Some(Action::Select(row.indices.clone()));
            }
            resp.context_menu(|ui| {
                if row.has_children && ui.button("Open folder").clicked() {
                    action = Some(Action::Open(row.indices.clone()));
                    ui.close();
                }
                if ui
                    .add_enabled(!busy, egui::Button::new("Scan as folder"))
                    .clicked()
                {
                    action = Some(Action::Scan(row.path.clone()));
                    ui.close();
                }
                if ui.button("Copy path").clicked() {
                    ui.ctx().copy_text(row.path.clone());
                    ui.close();
                }
            });
        },
    );
    action
}
fn empty_note(ui: &mut egui::Ui, filtered: bool, p: Palette) {
    title(
        ui,
        if filtered {
            "No matching entries"
        } else {
            "No displayed children"
        },
        p,
    );
    label(
        ui,
        if filtered {
            "Try a different name or clear the search."
        } else {
            "This may be a file, an empty folder, or the display limit. Go up or scan the path with more detail."
        },
        p,
    );
}
/// The ".." row: the parent folder inside the scan, opened like any other folder.
fn parent_row(
    ui: &mut egui::Ui,
    parent: &[usize],
    selected: Option<&[usize]>,
    focused: bool,
    list_id: egui::Id,
    p: Palette,
) -> Option<Action> {
    let width = ui.available_width();
    let active = selected == Some(parent);
    match up_row(ui, width, (22.0, 40.0), active, focused, true, p)? {
        Up::Open => Some(Action::Open(parent.to_vec())),
        Up::Select => {
            focus_list(ui, list_id);
            Some(Action::Select(parent.to_vec()))
        }
    }
}
/// What the user did on a ".." row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Up {
    Select,
    Open,
}
/// The ".." row both lists start with. `inset` is the arrow centre and the name start, so the
/// row lines up with the list's own icons and names. Disabled rows show but take no clicks.
pub fn up_row(
    ui: &mut egui::Ui,
    width: f32,
    inset: (f32, f32),
    active: bool,
    focused: bool,
    enabled: bool,
    p: Palette,
) -> Option<Up> {
    let sense = if enabled {
        Sense::CLICK
    } else {
        Sense::hover()
    };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(width, ROW_H), sense);
    #[cfg(test)]
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new("qa_parent_row"), r));
    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            enabled,
            active,
            "Parent folder",
        )
    });
    let resp = resp.on_hover_text("Parent folder (Alt+Up)");
    let paint = ui.painter();
    paint_row(paint, r, active, resp.hovered(), focused, p);
    glyph(
        paint,
        Pos2::new(r.left() + inset.0, r.center().y),
        Glyph::Up,
        if active { p.accent } else { p.muted },
    );
    clipped_text(
        paint,
        Rect::from_min_max(
            Pos2::new(r.left() + inset.1, r.top()),
            Pos2::new(r.right() - 8.0, r.bottom()),
        ),
        "..",
        14.0,
        p.text,
    );
    let mut action = None;
    if resp.double_clicked() {
        action = Some(Up::Open);
    } else if resp.clicked() {
        action = Some(Up::Select);
    }
    if enabled {
        resp.context_menu(|ui| {
            if ui.button("Open parent folder").clicked() {
                action = Some(Up::Open);
                ui.close();
            }
        });
    }
    action
}
pub fn map(
    ui: &mut egui::Ui,
    node: &Node,
    focus: &[usize],
    selected: Option<&[usize]>,
    p: Palette,
    max_height: f32,
) -> Option<Action> {
    section(ui, "Storage map", p);
    caption(
        ui,
        "Area is proportional to bytes in the current folder.",
        p,
    );
    ui.add_space(2.0);
    let w = ui.available_width().max(140.0);
    let (r, _) = ui.allocate_exact_size(
        Vec2::new(w, (w * 0.76).min(max_height).max(115.0)),
        Sense::hover(),
    );
    let mut action = None;
    let Some(cells) = treemap::layout(node, r) else {
        ui.painter().rect_filled(r, 4.0, p.surface);
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            "Cannot reconcile child sizes",
            FontId::proportional(14.0),
            p.warn,
        );
        return None;
    };
    if cells.is_empty() {
        ui.painter().rect_filled(r, 3.0, p.surface);
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            "No bytes to map",
            FontId::proportional(14.0),
            p.muted,
        );
        return None;
    }
    for (i, cell) in cells.iter().enumerate() {
        let tile = cell.rect.shrink(1.0);
        if !tile.is_positive() {
            continue;
        }
        let mut target = focus.to_vec();
        let (name, _branch) = if let Some(index) = cell.child {
            target.push(index);
            let child = &node.children[index];
            (child.label(), !child.children.is_empty())
        } else {
            ("Other / not displayed", false)
        };
        let selected = cell.child.is_some() && selected == Some(target.as_slice());
        let resp = ui.interact(
            cell.rect,
            ui.id().with(("map", i, focus)),
            if cell.child.is_some() {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        if cell.child.is_some() {
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    true,
                    format!("{name}, {}", model::bytes(cell.bytes)),
                )
            });
        }
        let resp = resp.on_hover_text(format!(
            "{name}\n{} · {:.1}%",
            model::bytes(cell.bytes),
            model::fraction(cell.bytes, node.size) * 100.0
        ));
        let fill = if cell.child.is_none() {
            p.track
        } else {
            p.map[i % p.map.len()]
        };
        let ink = if cell.child.is_none() {
            p.muted
        } else {
            p.map_text
        };
        let painter = ui.painter();
        painter.rect_filled(tile, 2.0, fill);
        if selected || resp.hovered() || resp.has_focus() {
            painter.rect_stroke(
                tile,
                2.0,
                Stroke::new(
                    if selected || resp.has_focus() {
                        2.0_f32
                    } else {
                        1.0_f32
                    },
                    if selected || resp.has_focus() {
                        p.accent
                    } else {
                        ink
                    },
                ),
                StrokeKind::Inside,
            );
        }
        if tile.width() > 60.0 && tile.height() > 31.0 {
            let inner = tile.shrink(9.0);
            let line = Rect::from_min_size(inner.min, Vec2::new(inner.width(), 17.0));
            clipped_text(painter, line, name, 14.0, ink);
            if tile.height() > 53.0 && tile.width() > 94.0 {
                painter.with_clip_rect(inner).text(
                    inner.left_top() + Vec2::new(0.0, 22.0),
                    Align2::LEFT_TOP,
                    model::bytes(cell.bytes),
                    FontId::monospace(12.0),
                    ink,
                );
            }
        }
        let enter = resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if cell.child.is_some() {
            if resp.double_clicked() || enter {
                action = Some(Action::Activate(target));
            } else if resp.clicked() {
                resp.request_focus();
                action = Some(Action::Select(target));
            }
        }
    }
    caption(
        ui,
        "Double-click a folder to open it. Undisplayed detail is scanned when opened.",
        p,
    );
    action
}
pub fn details(
    ui: &mut egui::Ui,
    current: &Node,
    root: &Node,
    selected: Option<&[usize]>,
    busy: bool,
    p: Palette,
) -> Option<Action> {
    ui.add_space(4.0);
    ui.separator();
    let Some((node, indices)) = selected.and_then(|i| root.at(i).map(|n| (n, i))) else {
        label(
            ui,
            "Select an entry to inspect its path and exact bytes.",
            p,
        );
        return None;
    };
    ui.add(
        egui::Label::new(
            RichText::new(node.label())
                .font(crate::theme::heading(15.0))
                .color(p.text),
        )
        .truncate(),
    );
    ui.label(
        RichText::new(model::bytes(node.size))
            .font(crate::theme::heading(22.0))
            .color(p.text),
    );
    label(
        ui,
        format!(
            "{} bytes · {:.1}% of current folder",
            node.size,
            model::fraction(node.size, current.size) * 100.0
        ),
        p,
    );
    ui.add(
        egui::Label::new(
            RichText::new(node.name.clone())
                .monospace()
                .color(p.muted)
                .size(12.0),
        )
        .wrap(),
    );
    ui.add_space(2.0);
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        if ui.button("Copy path").clicked() {
            ui.ctx().copy_text(node.name.clone());
        }
        if !node.children.is_empty() && ui.button("Open folder").clicked() {
            action = Some(Action::Open(indices.to_vec()));
        }
        if ui
            .add_enabled(!busy, egui::Button::new("Scan as folder"))
            .on_hover_text("Starts a fresh scan if this path is an accessible directory")
            .clicked()
        {
            action = Some(Action::Scan(node.name.clone()));
        }
    });
    action
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn columns_never_overlap() {
        for w in [280., 390., 420., 540., 800., 1500.] {
            let c = columns(w);
            assert!(c.name_right > 0.);
            assert!(c.name_right < c.size_right);
            assert!(c.size_right < c.bar_left);
            assert!(c.bar_left + c.bar_width < c.share_right);
            assert!(c.share_right < w);
        }
    }
    #[test]
    fn list_view_reveals_rows_outside_the_viewport() {
        let v = ListView {
            offset: 320.0,
            height: 320.0,
            reveal: None,
        };
        assert_eq!(v.target(5), Some(5.0 * ROW_H));
        assert_eq!(v.target(12), None);
        assert_eq!(v.target(25), Some(26.0 * ROW_H - 320.0));
    }
}
