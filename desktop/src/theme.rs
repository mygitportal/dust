use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Vec2};
#[derive(Clone, Copy)]
pub struct Palette {
    pub canvas: Color32,
    pub surface: Color32,
    pub field: Color32,
    pub line: Color32,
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
                text: rgb(32, 40, 38),
                muted: rgb(85, 98, 96),
                accent: rgb(151, 99, 31),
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
    v.window_stroke = Stroke::new(1.0_f32, p.line);
    v.window_corner_radius = CornerRadius::same(6);
    v.menu_corner_radius = CornerRadius::same(5);
    v.window_shadow = egui::epaint::Shadow::NONE;
    v.popup_shadow = egui::epaint::Shadow::NONE;
    v.selection.bg_fill = p.selected;
    v.selection.stroke = Stroke::new(1.0_f32, p.accent);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.bg_fill = p.surface;
        w.weak_bg_fill = p.surface;
        w.bg_stroke = Stroke::new(1.0_f32, p.line);
        w.corner_radius = CornerRadius::same(5);
        w.fg_stroke = Stroke::new(1.0_f32, p.text);
        w.expansion = 0.0;
    }
    v.widgets.hovered.bg_fill = p.hover;
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.active.bg_fill = p.selected;
    v.widgets.active.weak_bg_fill = p.selected;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    v.widgets.inactive.bg_fill = p.field;
    v.widgets.inactive.weak_bg_fill = p.surface;
    let t = if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_visuals_of(t, v);
    ctx.style_mut_of(t, |s| {
        s.spacing.item_spacing = Vec2::new(8.0, 8.0);
        s.spacing.button_padding = Vec2::new(10.0, 7.0);
        s.spacing.interact_size = Vec2::new(42.0, 32.0);
        s.spacing.combo_width = 132.0;
        s.animation_time = 0.0;
        s.text_styles
            .insert(TextStyle::Body, FontId::new(15.0, FontFamily::Proportional));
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
            FontId::new(22.0, FontFamily::Proportional),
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
