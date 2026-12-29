use crate::{
    model::{self, Node, Row},
    theme::Palette,
    treemap,
};
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};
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
    pub fn title(self) -> &'static str {
        match self {
            Self::Largest => "Largest first",
            Self::Smallest => "Smallest first",
            Self::Name => "Name A–Z",
            Self::NameReverse => "Name Z–A",
        }
    }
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
pub fn title(ui: &mut egui::Ui, t: impl Into<String>, p: Palette) {
    ui.label(
        RichText::new(t.into())
            .font(crate::theme::heading(20.0))
            .color(p.text),
    );
}
pub fn primary(ui: &mut egui::Ui, text: &str, enabled: bool, p: Palette) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).color(p.accent_ink).strong())
            .fill(p.accent)
            .stroke(Stroke::NONE)
            .min_size(Vec2::new(92.0, 34.0)),
    )
}
pub fn flat(ui: &mut egui::Ui, t: &str) -> egui::Response {
    ui.add(egui::Button::new(t).frame(false))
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
pub fn table(
    ui: &mut egui::Ui,
    rows: &[Row],
    selected: Option<&[usize]>,
    total: u64,
    p: Palette,
    filtered: bool,
    sort: &mut Sort,
    location: &str,
) -> Option<Action> {
    let mut action = None;
    let h = 39.0;
    let width = ui.available_width().max(200.0);
    let columns = columns(width - 10.0);
    let (header, _) = ui.allocate_exact_size(Vec2::new(width, 31.0), Sense::hover());
    let paint = ui.painter();
    paint.rect_filled(header, 0.0, p.surface);
    paint.line_segment(
        [header.left_bottom(), header.right_bottom()],
        Stroke::new(1.0_f32, p.line),
    );
    let base = header.left();
    // Header labels are real sort controls, with explicit current ordering in the toolbar.
    let name_rect = Rect::from_min_max(
        Pos2::new(base + 12.0, header.top()),
        Pos2::new(base + columns.name_right, header.bottom()),
    );
    let name = ui.interact(name_rect, ui.id().with("sort_name"), Sense::click());
    name.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Sort by name"));
    clipped_text(
        paint,
        name_rect,
        "Name",
        12.5,
        if name.hovered() { p.text } else { p.muted },
    );
    if name.clicked() {
        *sort = if *sort == Sort::Name {
            Sort::NameReverse
        } else {
            Sort::Name
        };
    }
    let size_rect = Rect::from_min_max(
        Pos2::new(base + columns.name_right, header.top()),
        Pos2::new(base + columns.size_right, header.bottom()),
    );
    let size = ui.interact(size_rect, ui.id().with("sort_size"), Sense::click());
    size.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Sort by size"));
    paint.text(
        Pos2::new(base + columns.size_right, header.center().y),
        Align2::RIGHT_CENTER,
        "Size",
        FontId::proportional(12.5),
        if size.hovered() { p.text } else { p.muted },
    );
    if size.clicked() {
        *sort = if *sort == Sort::Largest {
            Sort::Smallest
        } else {
            Sort::Largest
        };
    }
    paint.text(
        Pos2::new(base + columns.share_right, header.center().y),
        Align2::RIGHT_CENTER,
        "Share",
        FontId::proportional(12.5),
        p.muted,
    );
    if rows.is_empty() {
        ui.add_space(32.0);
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
        return None;
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .id_salt(("explorer_rows", location))
            .auto_shrink([false, false])
            .show_rows(ui, h, rows.len(), |ui, range| {
                for i in range {
                    let row = &rows[i];
                    let (r, resp) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
                    #[cfg(test)]
                    if i == 0 {
                        ui.ctx()
                            .data_mut(|d| d.insert_temp(egui::Id::new("qa_first_row"), r));
                    }
                    let active = selected == Some(row.indices.as_slice());
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::SelectableLabel,
                            true,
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
                    if active || resp.has_focus() {
                        paint.rect_filled(r.shrink2(Vec2::new(1.0, 1.0)), 3.0, p.selected);
                        if resp.has_focus() {
                            paint.rect_stroke(
                                r.shrink(1.0),
                                3.0,
                                Stroke::new(1.0_f32, p.accent),
                                StrokeKind::Inside,
                            );
                        }
                    } else if resp.hovered() {
                        paint.rect_filled(r.shrink2(Vec2::new(1.0, 1.0)), 3.0, p.hover);
                    }
                    paint.line_segment(
                        [r.left_bottom(), r.right_bottom()],
                        Stroke::new(0.6_f32, p.line),
                    );
                    let c = columns_for(r.width());
                    let x = r.left();
                    let y = r.center().y;
                    icon(
                        paint,
                        x + 13.0,
                        y,
                        row.has_children,
                        if active { p.accent } else { p.muted },
                    );
                    let nrect = Rect::from_min_max(
                        Pos2::new(x + 40.0, r.top()),
                        Pos2::new(x + c.name_right - 8.0, r.bottom()),
                    );
                    clipped_text(paint, nrect, &row.name, 15.0, p.text);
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
                    let enter = resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if resp.double_clicked() || enter {
                        action = Some(Action::Activate(row.indices.clone()));
                    } else if resp.clicked() {
                        resp.request_focus();
                        action = Some(Action::Select(row.indices.clone()));
                    }
                }
            });
    });
    action
}
fn columns_for(width: f32) -> Columns {
    columns(width)
}
pub fn map(
    ui: &mut egui::Ui,
    node: &Node,
    focus: &[usize],
    selected: Option<&[usize]>,
    p: Palette,
    max_height: f32,
) -> Option<Action> {
    title(ui, "Storage map", p);
    label(ui, "Area represents bytes of the current folder.", p);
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
                    if selected { 2.0_f32 } else { 1.0_f32 },
                    if selected { p.accent } else { ink },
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
    label(
        ui,
        "Double-click a folder to open it; hidden detail is scanned on demand.",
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
    ui.separator();
    let Some((node, indices)) = selected.and_then(|i| root.at(i).map(|n| (n, i))) else {
        label(
            ui,
            "Select an entry to inspect its path and exact bytes.",
            p,
        );
        return None;
    };
    ui.label(
        RichText::new(node.label())
            .strong()
            .size(17.0)
            .color(p.text),
    );
    ui.label(
        RichText::new(model::bytes(node.size))
            .font(crate::theme::heading(24.0))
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
}
