use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Vec2};
#[derive(Clone, Copy)]
pub struct Palette {
    pub canvas: Color32,
    pub surface: Color32,
    pub field: Color32,
    /// Structural rules and row dividers. Decorative only, so below 3:1 on purpose.
    pub line: Color32,
    /// Control boundaries (fields, checkboxes, outlined buttons): at least 3:1 against every surface.
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_ink: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub warn: Color32,
    pub error: Color32,
    pub bar: Color32,
    pub track: Color32,
    pub map: [Color32; 4],
    pub map_text: Color32,
}
const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
impl Palette {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                canvas: rgb(24, 27, 30),
                surface: rgb(31, 35, 38),
                field: rgb(21, 24, 26),
                line: rgb(54, 59, 62),
                border: rgb(112, 119, 120),
                text: rgb(232, 234, 231),
                muted: rgb(162, 170, 169),
                accent: rgb(232, 183, 105),
                accent_ink: rgb(39, 28, 15),
                hover: rgb(45, 50, 53),
                selected: rgb(58, 50, 38),
                warn: rgb(241, 188, 105),
                error: rgb(244, 147, 140),
                bar: rgb(124, 145, 145),
                track: rgb(48, 55, 57),
                map: [
                    rgb(87, 112, 112),
                    rgb(65, 91, 93),
                    rgb(51, 69, 72),
                    rgb(75, 84, 85),
                ],
                map_text: rgb(250, 253, 251),
            }
        } else {
            Self {
                canvas: rgb(247, 247, 244),
                surface: rgb(255, 255, 252),
                field: rgb(255, 255, 253),
                line: rgb(218, 222, 218),
                border: rgb(128, 136, 134),
                text: rgb(32, 40, 38),
                muted: rgb(85, 98, 96),
                // 4.8:1 on the selected fill, so a selected toggle's accent label passes AA.
                accent: rgb(142, 92, 26),
                accent_ink: rgb(255, 255, 250),
                hover: rgb(234, 238, 233),
                selected: rgb(247, 234, 211),
                warn: rgb(130, 80, 10),
                error: rgb(156, 44, 43),
                bar: rgb(72, 103, 105),
                track: rgb(226, 232, 228),
                map: [
                    rgb(65, 91, 93),
                    rgb(81, 109, 110),
                    rgb(51, 69, 72),
                    rgb(75, 84, 85),
                ],
                map_text: rgb(255, 255, 252),
            }
        }
    }
}
pub fn apply(ctx: &egui::Context, dark: bool) {
    let p = Palette::new(dark);
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.canvas;
    v.window_fill = p.surface;
    v.extreme_bg_color = p.field;
    v.text_edit_bg_color = Some(p.field);
    v.weak_text_color = Some(p.muted);
    v.faint_bg_color = p.hover;
    v.warn_fg_color = p.warn;
    v.error_fg_color = p.error;
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.window_corner_radius = CornerRadius::same(6);
    v.menu_corner_radius = CornerRadius::same(5);
    v.window_shadow = egui::epaint::Shadow::NONE;
    v.popup_shadow = egui::epaint::Shadow::NONE;
    v.selection.bg_fill = p.selected;
    // Focused fields use this stroke; 2 px keeps the keyboard position visible.
    v.selection.stroke = Stroke::new(2.0_f32, p.accent);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.bg_fill = p.surface;
        w.weak_bg_fill = p.surface;
        w.bg_stroke = Stroke::new(1.0_f32, p.border);
        w.corner_radius = CornerRadius::same(5);
        w.fg_stroke = Stroke::new(1.0_f32, p.text);
        w.expansion = 0.0;
    }
    // Separators read the noninteractive stroke, so rules stay quiet.
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.line);
    v.widgets.hovered.bg_fill = p.hover;
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.active.bg_fill = p.selected;
    v.widgets.active.weak_bg_fill = p.selected;
    v.widgets.active.bg_stroke = Stroke::new(2.0_f32, p.accent);
    v.widgets.open.bg_fill = p.hover;
    v.widgets.open.weak_bg_fill = p.hover;
    v.widgets.inactive.bg_fill = p.field;
    v.widgets.inactive.weak_bg_fill = p.surface;
    let t = if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_visuals_of(t, v);
    ctx.style_mut_of(t, |s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(10.0, 5.0);
        s.spacing.interact_size = Vec2::new(32.0, 30.0);
        s.spacing.combo_width = 120.0;
        s.animation_time = 0.0;
        s.text_styles
            .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
        s.text_styles.insert(
            TextStyle::Button,
            FontId::new(14.0, FontFamily::Proportional),
        );
        s.text_styles.insert(
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        );
        s.text_styles.insert(
            TextStyle::Heading,
            FontId::new(20.0, FontFamily::Proportional),
        );
        s.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(13.0, FontFamily::Monospace),
        );
    });
}

/// Prefer the host's native UI typeface without bundling or redistributing a proprietary font.
/// Native font reads are restricted to these known installed font filenames.
pub fn install_fonts(ctx: &egui::Context) {
    let candidates = if cfg!(windows) {
        let base = std::env::var_os("WINDIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"))
            .join("Fonts");
        (base.join("segoeui.ttf"), base.join("seguisb.ttf"))
    } else if cfg!(target_os = "macos") {
        (
            std::path::PathBuf::from("/System/Library/Fonts/Supplemental/Arial.ttf"),
            std::path::PathBuf::from("/System/Library/Fonts/Supplemental/Arial Bold.ttf"),
        )
    } else {
        (
            std::path::PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
            std::path::PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"),
        )
    };
    let mut fonts = egui::FontDefinitions::default();
    let mut heading = fonts.families[&FontFamily::Proportional].clone();
    if let Ok(data) = std::fs::read(candidates.0) {
        fonts
            .font_data
            .insert("host-ui".into(), egui::FontData::from_owned(data).into());
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "host-ui".into());
        heading.insert(0, "host-ui".into());
    }
    if let Ok(data) = std::fs::read(candidates.1) {
        fonts.font_data.insert(
            "host-heading".into(),
            egui::FontData::from_owned(data).into(),
        );
        heading.insert(0, "host-heading".into());
    }
    fonts
        .families
        .insert(FontFamily::Name("dust-heading".into()), heading);
    ctx.set_fonts(fonts);
}
pub fn heading(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("dust-heading".into()))
}

/// Windows faces for scripts Segoe UI lacks.
fn fallback(c: char) -> Option<&'static str> {
    Some(match c as u32 {
        0x0900..=0x0DFF => "Nirmala.ttc",
        0x0E00..=0x0EFF => "LeelawUI.ttf",
        0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => "malgun.ttf",
        0x2190..=0x2BFF => "seguisym.ttf",
        0x3000..=0x30FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFF00..=0xFFEF
        | 0x20000..=0x2FFFF => "msyh.ttc",
        0x1F000..=0x1FAFF => "seguiemj.ttf",
        _ => return None,
    })
}
/// Load host fallback fonts for characters in `names` that no installed face can draw.
/// Read on first need only: each file is 2 to 19 MB.
pub fn cover<'a>(ctx: &egui::Context, names: impl IntoIterator<Item = &'a str>) {
    if !cfg!(windows) {
        return;
    }
    let probe = FontId::proportional(14.0);
    let mut need = std::collections::BTreeSet::new();
    ctx.fonts(|f| {
        for name in names {
            for c in name.chars().filter(|c| !c.is_ascii()) {
                if let Some(file) = fallback(c).filter(|_| !f.has_glyph(&probe, c)) {
                    need.insert(file);
                }
            }
        }
    });
    let key = egui::Id::new("dust_fallback_fonts");
    let mut loaded: std::collections::BTreeSet<&'static str> =
        ctx.data(|d| d.get_temp(key)).unwrap_or_default();
    let fonts = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"))
        .join("Fonts");
    for file in need {
        if !loaded.insert(file) {
            continue;
        }
        if let Ok(data) = std::fs::read(fonts.join(file)) {
            let families = [
                FontFamily::Proportional,
                FontFamily::Monospace,
                FontFamily::Name("dust-heading".into()),
            ]
            .map(|family| egui::epaint::text::InsertFontFamily {
                family,
                priority: egui::epaint::text::FontPriority::Lowest,
            });
            ctx.add_font(egui::epaint::text::FontInsert::new(
                file,
                egui::FontData::from_owned(data),
                families.to_vec(),
            ));
            ctx.request_repaint();
        }
    }
    ctx.data_mut(|d| d.insert_temp(key, loaded));
}
