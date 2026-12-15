use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Pos2, Stroke, TextStyle, Ui,
};

use crate::catalog::AppId;

pub const TOP_BAR_HEIGHT: f32 = 56.0;
pub const STATUS_BAR_HEIGHT: f32 = 38.0;
pub const WRAP_MAX_WIDTH: f32 = 1240.0;
pub const WRAP_PADDING: f32 = 32.0;

pub const STREAM: Color32 = Color32::from_rgb(0x4F, 0x7C, 0xFF);
pub const GROVE: Color32 = Color32::from_rgb(0x1E, 0x9E, 0x6A);
pub const EMBER: Color32 = Color32::from_rgb(0xFA, 0x50, 0x0F);
pub const AMBER: Color32 = Color32::from_rgb(0xFF, 0xAF, 0x00);
pub const ORANGE: Color32 = Color32::from_rgb(0xFF, 0x82, 0x05);
pub const SUCCESS: Color32 = Color32::from_rgb(0x1E, 0x9E, 0x6A);
pub const DANGER: Color32 = Color32::from_rgb(0xD6, 0x45, 0x45);
pub const WHITE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);

pub const RADIUS_SM: u8 = 4;
pub const RADIUS_MD: u8 = 8;
pub const RADIUS_LG: u8 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

impl ThemeMode {
    pub fn toggled(self) -> Self {
        match self {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        }
    }
}

/// Meridian tokens. Dark is the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub mode: ThemeMode,
    pub bg: Color32,
    pub surface: Color32,
    pub surface2: Color32,
    pub surface3: Color32,
    pub line: Color32,
    pub line_strong: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub brand: Color32,
    pub on_brand: Color32,
    pub brand_hover: Color32,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            bg: Color32::from_rgb(0x0B, 0x0B, 0x0C),
            surface: Color32::from_rgb(0x14, 0x14, 0x15),
            surface2: Color32::from_rgb(0x1C, 0x1C, 0x1E),
            surface3: Color32::from_rgb(0x23, 0x23, 0x26),
            line: Color32::from_rgb(0x26, 0x26, 0x2A),
            line_strong: Color32::from_rgb(0x3A, 0x3A, 0x40),
            text: Color32::from_rgb(0xF4, 0xF4, 0xF5),
            muted: Color32::from_rgb(0xA1, 0xA1, 0xA9),
            faint: Color32::from_rgb(0x76, 0x76, 0x7E),
            brand: Color32::from_rgb(0xF4, 0xF4, 0xF5),
            on_brand: Color32::from_rgb(0x0B, 0x0B, 0x0C),
            brand_hover: WHITE,
        }
    }

    pub fn light() -> Self {
        Self {
            mode: ThemeMode::Light,
            bg: Color32::from_rgb(0xFA, 0xFA, 0xFA),
            surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            surface2: Color32::from_rgb(0xF4, 0xF4, 0xF5),
            surface3: Color32::from_rgb(0xEE, 0xEE, 0xF0),
            line: Color32::from_rgb(0xE4, 0xE4, 0xE7),
            line_strong: Color32::from_rgb(0xCF, 0xCF, 0xD4),
            text: Color32::from_rgb(0x1C, 0x1C, 0x1E),
            muted: Color32::from_rgb(0x52, 0x52, 0x5B),
            faint: Color32::from_rgb(0x71, 0x71, 0x7A),
            brand: Color32::from_rgb(0x1C, 0x1C, 0x1E),
            on_brand: WHITE,
            brand_hover: Color32::from_rgb(0x00, 0x00, 0x00),
        }
    }

    pub fn from_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }

    pub fn accent(&self, app: AppId) -> Color32 {
        let (r, g, b) = app.accent_rgb();
        Color32::from_rgb(r, g, b)
    }

    /// Solid scrim used by the remove confirmation, like the site modal.
    pub fn scrim(&self) -> Color32 {
        Color32::from_rgba_unmultiplied(0x0B, 0x0B, 0x0C, 0xD1)
    }
}

// ---------------------------------------------------------------------------
// Fonts: bundled Inter and JetBrains Mono, so every PC looks the same.
// ---------------------------------------------------------------------------

const INTER_MEDIUM_FAMILY: &str = "Inter Medium";
const INTER_SEMIBOLD_FAMILY: &str = "Inter SemiBold";
const MONO_MEDIUM_FAMILY: &str = "JetBrains Mono Medium";

fn named_family(name: &str) -> FontFamily {
    FontFamily::Name(Arc::from(name))
}

pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "inter_regular".to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "inter_medium".to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-Medium.ttf"
        ))),
    );
    fonts.font_data.insert(
        "inter_semibold".to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-SemiBold.ttf"
        ))),
    );
    fonts.font_data.insert(
        "jetbrains_mono_regular".to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/JetBrainsMono-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "jetbrains_mono_medium".to_string(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/JetBrainsMono-Medium.ttf"
        ))),
    );

    let default_proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let default_monospace = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    let with_fallback = |primary: &[&str], fallback: &[String]| -> Vec<String> {
        let mut names: Vec<String> = primary.iter().map(|name| (*name).to_string()).collect();
        for name in fallback {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        names
    };

    // Proportional = Inter Regular. Medium and SemiBold are separate named
    // families because egui does not pick variable weights.
    fonts.families.insert(
        FontFamily::Proportional,
        with_fallback(&["inter_regular"], &default_proportional),
    );
    fonts.families.insert(
        FontFamily::Monospace,
        with_fallback(&["jetbrains_mono_regular"], &default_monospace),
    );
    fonts.families.insert(
        named_family(INTER_MEDIUM_FAMILY),
        with_fallback(&["inter_medium", "inter_regular"], &default_proportional),
    );
    fonts.families.insert(
        named_family(INTER_SEMIBOLD_FAMILY),
        with_fallback(&["inter_semibold", "inter_regular"], &default_proportional),
    );
    fonts.families.insert(
        named_family(MONO_MEDIUM_FAMILY),
        with_fallback(
            &["jetbrains_mono_medium", "jetbrains_mono_regular"],
            &default_monospace,
        ),
    );

    ctx.set_fonts(fonts);
}

/// Install fonts once per egui context.
pub fn ensure_fonts(ctx: &Context) {
    let id = egui::Id::unique("opencode-launcher-fonts-installed");
    if ctx.data(|data| data.get_temp::<bool>(id)).unwrap_or(false) {
        return;
    }
    install_fonts(ctx);
    ctx.data_mut(|data| data.insert_temp(id, true));
}

/// Keep egui's own bits (tooltips, scrollbars, focus) in Meridian colours.
pub fn apply_context_style(ctx: &Context, theme: &Theme) {
    let (egui_theme, preference) = match theme.mode {
        ThemeMode::Dark => (egui::Theme::Dark, egui::ThemePreference::Dark),
        ThemeMode::Light => (egui::Theme::Light, egui::ThemePreference::Light),
    };
    let mut style = (*ctx.style_of(egui_theme)).clone();
    let mut visuals = match theme.mode {
        ThemeMode::Dark => egui::Visuals::dark(),
        ThemeMode::Light => egui::Visuals::light(),
    };
    visuals.override_text_color = Some(theme.text);
    visuals.panel_fill = theme.bg;
    visuals.window_fill = theme.surface;
    visuals.window_stroke = Stroke::new(1.0, theme.line_strong);
    visuals.window_corner_radius = CornerRadius::same(RADIUS_SM);
    visuals.window_shadow = egui::Shadow::NONE;
    visuals.popup_shadow = egui::Shadow::NONE;
    visuals.extreme_bg_color = theme.bg;
    visuals.faint_bg_color = theme.surface2;
    visuals.error_fg_color = DANGER;
    visuals.warn_fg_color = AMBER;
    visuals.hyperlink_color = theme.text;
    visuals.selection.bg_fill = EMBER;
    visuals.selection.stroke = Stroke::new(1.0, WHITE);

    visuals.widgets.noninteractive.bg_fill = theme.bg;
    visuals.widgets.noninteractive.weak_bg_fill = theme.bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, theme.line);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, theme.text);

    visuals.widgets.inactive.bg_fill = theme.line_strong;
    visuals.widgets.inactive.weak_bg_fill = theme.surface2;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, theme.line_strong);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, theme.muted);

    visuals.widgets.hovered.bg_fill = theme.faint;
    visuals.widgets.hovered.weak_bg_fill = theme.surface3;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, theme.faint);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, theme.text);

    visuals.widgets.active.bg_fill = EMBER;
    visuals.widgets.active.weak_bg_fill = theme.surface3;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, theme.line_strong);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, theme.text);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(0.0, 0.0);
    style.spacing.window_margin = egui::Margin::same(6);

    for (text_style, size) in [
        (TextStyle::Body, 14.0),
        (TextStyle::Button, 14.0),
        (TextStyle::Small, 11.5),
        (TextStyle::Heading, 28.0),
        (TextStyle::Monospace, 12.0),
    ] {
        style
            .text_styles
            .insert(text_style, FontId::new(size, FontFamily::Proportional));
    }

    ctx.set_style_of(egui_theme, style);
    ctx.set_theme(preference);
}

// ---------------------------------------------------------------------------
// Font ids
// ---------------------------------------------------------------------------

pub fn font_regular(px: f32) -> FontId {
    FontId::new(px, FontFamily::Proportional)
}

pub fn font_medium(px: f32) -> FontId {
    FontId::new(px, named_family(INTER_MEDIUM_FAMILY))
}

pub fn font_semibold(px: f32) -> FontId {
    FontId::new(px, named_family(INTER_SEMIBOLD_FAMILY))
}

pub fn font_mono(px: f32) -> FontId {
    FontId::new(px, FontFamily::Monospace)
}

pub fn font_mono_medium(px: f32) -> FontId {
    FontId::new(px, named_family(MONO_MEDIUM_FAMILY))
}

/// Small uppercase captions: JetBrains Mono 11.5px, weight 500, tracking .1em.
pub fn label_font() -> FontId {
    font_mono_medium(11.5)
}

pub const LABEL_TRACKING: f32 = 1.15;

// ---------------------------------------------------------------------------
// Crisp drawing helpers
// ---------------------------------------------------------------------------

pub fn fill(ui: &Ui, rect: egui::Rect, fill: Color32) {
    ui.painter().rect_filled(rect, 0.0, fill);
}

pub fn fill_rounded(ui: &Ui, rect: egui::Rect, radius: u8, fill: Color32) {
    ui.painter()
        .rect_filled(rect, CornerRadius::same(radius), fill);
}

pub fn stroke_rounded(ui: &Ui, rect: egui::Rect, radius: u8, color: Color32, width: f32) {
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(width, color),
        egui::StrokeKind::Inside,
    );
}

/// 1px horizontal hairline, solid pixel-aligned fill.
pub fn hairline_h(ui: &Ui, x: f32, y: f32, width: f32, color: Color32) {
    ui.painter().rect_filled(
        egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(width.max(0.0), 1.0)),
        0.0,
        color,
    );
}

/// 1px vertical hairline.
pub fn hairline_v(ui: &Ui, x: f32, y: f32, height: f32, color: Color32) {
    ui.painter().rect_filled(
        egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(1.0, height.max(0.0))),
        0.0,
        color,
    );
}

pub fn square(ui: &Ui, min: Pos2, size: f32, color: Color32) {
    ui.painter().rect_filled(
        egui::Rect::from_min_size(min, egui::vec2(size, size)),
        0.0,
        color,
    );
}

pub fn diamond(ui: &Ui, center: Pos2, size: f32, color: Color32) {
    let half = size / 2.0;
    let points = vec![
        egui::pos2(center.x, center.y - half),
        egui::pos2(center.x + half, center.y),
        egui::pos2(center.x, center.y + half),
        egui::pos2(center.x - half, center.y),
    ];
    ui.painter()
        .add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}

/// The portfolio mark: a solid circle with a clean horizontal slit.
pub fn logo_mark(ui: &Ui, center: Pos2, diameter: f32, color: Color32, slit_color: Color32) {
    let radius = diameter * 26.0 / 56.0;
    let slit_height = (diameter * 4.0 / 56.0).max(1.0);
    ui.painter().circle_filled(center, radius, color);
    ui.painter().rect_filled(
        egui::Rect::from_center_size(center, egui::vec2(diameter + 2.0, slit_height)),
        0.0,
        slit_color,
    );
}

// ---------------------------------------------------------------------------
// Text helpers
// ---------------------------------------------------------------------------

pub fn text_width(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_string(), font, Color32::WHITE)
        .size()
        .x
}

pub fn text_width_ui(ui: &Ui, text: &str, font: FontId, color: Color32) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_string(), font, color)
        .size()
        .x
}

/// Draw text with letter tracking. Y is the vertical centre.
pub fn paint_tracked(
    ui: &Ui,
    text: &str,
    pos: Pos2,
    font: FontId,
    color: Color32,
    tracking: f32,
    align: Align2,
) {
    let painter = ui.painter();
    let glyphs: Vec<Arc<egui::Galley>> = text
        .chars()
        .map(|ch| painter.layout_no_wrap(ch.to_string(), font.clone(), color))
        .collect();
    let width: f32 = glyphs.iter().map(|g| g.size().x).sum::<f32>()
        + tracking * glyphs.len().saturating_sub(1) as f32;
    let mut x = match align.0[0] {
        egui::Align::Min => pos.x,
        egui::Align::Center => pos.x - width / 2.0,
        egui::Align::Max => pos.x - width,
    };
    for glyph in glyphs {
        let height = glyph.size().y;
        painter.galley(egui::pos2(x, pos.y - height / 2.0), glyph.clone(), color);
        x += glyph.size().x + tracking;
    }
}

pub fn tracked_width(ui: &Ui, text: &str, font: FontId, tracking: f32) -> f32 {
    let painter = ui.painter();
    let mut width = 0.0;
    let count = text.chars().count();
    for ch in text.chars() {
        width += painter
            .layout_no_wrap(ch.to_string(), font.clone(), Color32::WHITE)
            .size()
            .x;
    }
    width + tracking * count.saturating_sub(1) as f32
}

/// Small uppercase Meridian label (JetBrains Mono Medium 11.5, tracking .1em).
pub fn label(ui: &Ui, text: &str, pos: Pos2, color: Color32, align: Align2) {
    let upper = text.to_uppercase();
    paint_tracked(ui, &upper, pos, label_font(), color, LABEL_TRACKING, align);
}

pub fn label_width(ui: &Ui, text: &str) -> f32 {
    let upper = text.to_uppercase();
    tracked_width(ui, &upper, label_font(), LABEL_TRACKING)
}

/// Uppercase mono status tag text (JetBrains Mono Medium 11.5, tracking .1em).
pub fn paint_status_text(ui: &Ui, text: &str, pos: Pos2, color: Color32, align: Align2) {
    let upper = text.to_uppercase();
    paint_tracked(ui, &upper, pos, label_font(), color, LABEL_TRACKING, align);
}

/// Mono figure such as a version number: JetBrains Mono Medium 11.5 with
/// .1em tracking. Case is kept, so tags keep their leading `v`.
pub fn paint_figure(ui: &Ui, text: &str, pos: Pos2, color: Color32, align: Align2) {
    paint_tracked(ui, text, pos, label_font(), color, LABEL_TRACKING, align);
}

/// One-line text clipped with an ellipsis to fit `max_width`.
pub fn ellipsize(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> String {
    let painter = ui.painter();
    let full_width = painter
        .layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x;
    if full_width <= max_width || max_width <= 0.0 {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut low = 0usize;
    let mut high = chars.len();
    while low < high {
        let mid = (low + high).div_ceil(2);
        let mut candidate: String = chars[..mid].iter().collect();
        candidate.push('…');
        let width = painter
            .layout_no_wrap(candidate, font.clone(), Color32::WHITE)
            .size()
            .x;
        if width <= max_width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    let mut out: String = chars[..low].iter().collect();
    while out.ends_with(' ') {
        out.pop();
    }
    out.push('…');
    out
}

/// Single-line text, optionally clipped to a width.
pub fn paint_line(
    ui: &Ui,
    text: &str,
    pos: Pos2,
    font: FontId,
    color: Color32,
    align: Align2,
    max_width: Option<f32>,
) -> f32 {
    let shown = match max_width {
        Some(width) => ellipsize(ui, text, &font, width),
        None => text.to_string(),
    };
    let rect = ui.painter().text(pos, align, &shown, font, color);
    rect.width()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_match_meridian_tokens() {
        let dark = Theme::dark();
        assert_eq!(dark.bg, Color32::from_rgb(0x0B, 0x0B, 0x0C));
        assert_eq!(dark.surface, Color32::from_rgb(0x14, 0x14, 0x15));
        assert_eq!(dark.surface2, Color32::from_rgb(0x1C, 0x1C, 0x1E));
        assert_eq!(dark.surface3, Color32::from_rgb(0x23, 0x23, 0x26));
        assert_eq!(dark.line, Color32::from_rgb(0x26, 0x26, 0x2A));
        assert_eq!(dark.line_strong, Color32::from_rgb(0x3A, 0x3A, 0x40));
        assert_eq!(dark.text, Color32::from_rgb(0xF4, 0xF4, 0xF5));
        assert_eq!(dark.muted, Color32::from_rgb(0xA1, 0xA1, 0xA9));
        assert_eq!(dark.faint, Color32::from_rgb(0x76, 0x76, 0x7E));
        assert_eq!(dark.brand, Color32::from_rgb(0xF4, 0xF4, 0xF5));
        assert_eq!(dark.on_brand, Color32::from_rgb(0x0B, 0x0B, 0x0C));
        assert_eq!(dark.brand_hover, WHITE);

        let light = Theme::light();
        assert_eq!(light.bg, Color32::from_rgb(0xFA, 0xFA, 0xFA));
        assert_eq!(light.surface, Color32::from_rgb(0xFF, 0xFF, 0xFF));
        assert_eq!(light.surface2, Color32::from_rgb(0xF4, 0xF4, 0xF5));
        assert_eq!(light.surface3, Color32::from_rgb(0xEE, 0xEE, 0xF0));
        assert_eq!(light.line, Color32::from_rgb(0xE4, 0xE4, 0xE7));
        assert_eq!(light.line_strong, Color32::from_rgb(0xCF, 0xCF, 0xD4));
        assert_eq!(light.text, Color32::from_rgb(0x1C, 0x1C, 0x1E));
        assert_eq!(light.muted, Color32::from_rgb(0x52, 0x52, 0x5B));
        assert_eq!(light.faint, Color32::from_rgb(0x71, 0x71, 0x7A));
        assert_eq!(light.brand, Color32::from_rgb(0x1C, 0x1C, 0x1E));
        assert_eq!(light.on_brand, WHITE);
        assert_eq!(light.brand_hover, Color32::from_rgb(0x00, 0x00, 0x00));

        assert_eq!(dark.accent(AppId::Stream), STREAM);
        assert_eq!(dark.accent(AppId::Grove), GROVE);
        assert_eq!(dark.accent(AppId::OpenEmber), EMBER);
        assert_eq!(ThemeMode::Dark.toggled(), ThemeMode::Light);
        assert_eq!(ThemeMode::Light.toggled(), ThemeMode::Dark);
    }
}
