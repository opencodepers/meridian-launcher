use std::hash::Hash;

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, Ui,
};

use crate::motion::{self, Curve};
use crate::theme::{self, Theme};

// ---------------------------------------------------------------------------
// View mode
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Grid,
    Table,
}

// ---------------------------------------------------------------------------
// Mechanical detent (2px solid lip, lift 1px on hover, press 2px down)
// ---------------------------------------------------------------------------

/// Height of the solid lip under every button.
pub const DETENT_LIP: f32 = 2.0;

/// Focus ring: 2px solid text colour with a 3px offset from the body.
pub(crate) fn focus_ring(ui: &Ui, body: Rect, radius: u8, color: Color32) {
    ui.painter().rect_stroke(
        body.expand(5.0),
        CornerRadius::same(radius.saturating_add(5)),
        Stroke::new(2.0, color),
        egui::StrokeKind::Inside,
    );
}

/// Paint only the lip band below the body, so a transparent button face does
/// not show the lip through it.
fn paint_lip(painter: &egui::Painter, body: Rect, lip: f32, radius: CornerRadius, color: Color32) {
    if lip <= 0.0 {
        return;
    }
    let shadow = body.translate(vec2(0.0, lip));
    let band = Rect::from_min_max(
        pos2(body.min.x, body.max.y),
        pos2(body.max.x, body.max.y + lip),
    );
    let clipped = painter.with_clip_rect(band.intersect(painter.clip_rect()));
    clipped.rect_filled(shadow, radius, color);
}

struct Detent {
    body: Rect,
    lip: f32,
    hovered: bool,
    pressed: bool,
}

/// Shared detent state. Hover lift is animated with the 90ms snap curve;
/// a press goes 2px down at once and hides the lip.
fn detent(ui: &Ui, id: egui::Id, rect: Rect, enabled: bool, response: &Response) -> Detent {
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let target = if hovered && !pressed { 1.0 } else { 0.0 };
    let lift = motion::animate(
        ui.ctx(),
        id.with("detent"),
        target,
        motion::DUR_MICRO,
        Curve::Snap,
    );
    let (dy, lip) = if pressed {
        (2.0, 0.0)
    } else {
        (-lift, DETENT_LIP + lift.max(0.0))
    };
    Detent {
        body: rect.translate(vec2(0.0, dy)),
        lip,
        hovered,
        pressed,
    }
}

// ---------------------------------------------------------------------------
// Buttons (Meridian .btn)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// Solid brand fill.
    Primary,
    /// Transparent with a line-strong border (outline button).
    Secondary,
    /// Quiet muted text with a surface-3 hover fill.
    Ghost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSize {
    /// 40px high, 14px text, padding 9px 16px.
    Regular,
    /// 34px high, 13px text, padding 6px 12px.
    Small,
    /// 44px high, 15px text, padding 12px 22px.
    Large,
}

impl ButtonSize {
    pub fn height(self) -> f32 {
        match self {
            ButtonSize::Regular => 40.0,
            ButtonSize::Small => 34.0,
            ButtonSize::Large => 44.0,
        }
    }

    fn font_size(self) -> f32 {
        match self {
            ButtonSize::Regular => 14.0,
            ButtonSize::Small => 13.0,
            ButtonSize::Large => 15.0,
        }
    }

    fn h_padding(self) -> f32 {
        match self {
            ButtonSize::Regular => 16.0,
            ButtonSize::Small => 12.0,
            ButtonSize::Large => 22.0,
        }
    }
}

pub fn button_width(ui: &Ui, label: &str, size: ButtonSize) -> f32 {
    let text = theme::text_width_ui(
        ui,
        label,
        theme::font_medium(size.font_size()),
        Color32::WHITE,
    );
    (text + 2.0 * size.h_padding() + 2.0).ceil().max(34.0)
}

/// Draw a Meridian button at an exact rect. `rect` is the face at rest; the
/// 2px lip is drawn below it, so leave 2px under buttons in tight layouts.
#[allow(clippy::too_many_arguments)]
pub fn button_at(
    ui: &mut Ui,
    rect: Rect,
    id_salt: impl Hash + std::fmt::Debug,
    label: &str,
    kind: ButtonKind,
    size: ButtonSize,
    enabled: bool,
    theme: &Theme,
) -> Response {
    let id = ui.scope_id().with(id_salt);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));

    let state = detent(ui, id, rect, enabled, &response);
    let body = state.body;
    let radius = CornerRadius::same(theme::RADIUS_SM);
    let fade = |color: Color32| -> Color32 {
        if enabled {
            color
        } else {
            color.gamma_multiply(0.38)
        }
    };

    let (lip_color, fill, border, text_color) = match kind {
        ButtonKind::Primary => (
            theme.line_strong,
            Some(if state.hovered {
                theme.brand_hover
            } else {
                theme.brand
            }),
            None,
            theme.on_brand,
        ),
        ButtonKind::Secondary => (
            if state.hovered {
                theme.line_strong
            } else {
                theme.line
            },
            if state.hovered {
                Some(theme.surface3)
            } else {
                None
            },
            Some(if state.hovered {
                theme.faint
            } else {
                theme.line_strong
            }),
            theme.text,
        ),
        ButtonKind::Ghost => (
            if state.hovered {
                theme.line_strong
            } else {
                theme.line
            },
            if state.hovered {
                Some(theme.surface3)
            } else {
                None
            },
            None,
            if state.hovered {
                theme.text
            } else {
                theme.muted
            },
        ),
    };

    // Solid 2px lip, flat face, 1px hairline border. Never a fuzzy shadow.
    paint_lip(ui.painter(), body, state.lip, radius, fade(lip_color));
    if let Some(fill) = fill {
        ui.painter().rect_filled(body, radius, fade(fill));
    }
    if let Some(border) = border {
        ui.painter().rect_stroke(
            body,
            radius,
            Stroke::new(1.0, fade(border)),
            egui::StrokeKind::Inside,
        );
    }
    if response.has_focus() && enabled {
        focus_ring(ui, body, theme::RADIUS_SM, theme.text);
    }
    ui.painter().text(
        body.center(),
        Align2::CENTER_CENTER,
        label,
        theme::font_medium(size.font_size()),
        fade(text_color),
    );

    response
}

// ---------------------------------------------------------------------------
// Top-bar tool buttons (Meridian .tbtn)
// ---------------------------------------------------------------------------

pub const TBTN_HEIGHT: f32 = 32.0;

/// Width of a `.tbtn`: mono 11.5px uppercase label with .1em tracking,
/// 10px padding each side and 1px borders.
pub fn tbtn_width(ui: &Ui, label: &str) -> f32 {
    let upper = label.to_uppercase();
    let text = theme::tracked_width(ui, &upper, theme::label_font(), theme::LABEL_TRACKING);
    (text + 20.0 + 2.0).ceil().max(32.0)
}

/// Small outlined tool button: 32px face, 2px bottom lip, 1px line-strong
/// border, 4px radius, JetBrains Mono Medium 11.5px uppercase with .1em
/// tracking. Transparent at rest; surface-3 fill and a 1px lift on hover.
pub fn tbtn_at(
    ui: &mut Ui,
    rect: Rect,
    id_salt: impl Hash + std::fmt::Debug,
    label: &str,
    enabled: bool,
    theme: &Theme,
) -> Response {
    let id = ui.scope_id().with(id_salt);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));

    let state = detent(ui, id, rect, enabled, &response);
    let body = state.body;
    let radius = CornerRadius::same(theme::RADIUS_SM);
    let fade = |color: Color32| -> Color32 {
        if enabled {
            color
        } else {
            color.gamma_multiply(0.35)
        }
    };

    let lip_color = if state.hovered {
        theme.line_strong
    } else {
        theme.line
    };
    paint_lip(ui.painter(), body, state.lip, radius, fade(lip_color));
    if state.hovered || state.pressed {
        ui.painter().rect_filled(body, radius, fade(theme.surface3));
    }
    ui.painter().rect_stroke(
        body,
        radius,
        Stroke::new(1.0, fade(theme.line_strong)),
        egui::StrokeKind::Inside,
    );
    if response.has_focus() && enabled {
        focus_ring(ui, body, theme::RADIUS_SM, theme.text);
    }
    let text_color = if state.hovered || state.pressed {
        theme.text
    } else {
        theme.muted
    };
    let upper = label.to_uppercase();
    theme::paint_tracked(
        ui,
        &upper,
        body.center(),
        theme::label_font(),
        fade(text_color),
        theme::LABEL_TRACKING,
        Align2::CENTER_CENTER,
    );
    response
}

// ---------------------------------------------------------------------------
// Segmented toggle (Meridian .seg)
// ---------------------------------------------------------------------------

pub const SEGMENT_HEIGHT: f32 = 36.0;

fn segment_button_width(ui: &Ui, label: &str) -> f32 {
    let text = theme::text_width_ui(ui, label, theme::font_medium(13.0), Color32::WHITE);
    (text + 26.0 + 2.0).ceil()
}

pub fn segment_width(ui: &Ui, labels: [&str; 2]) -> f32 {
    segmented_width(ui, &labels)
}

/// Width of a segmented control with any number of items.
pub fn segmented_width(ui: &Ui, labels: &[&str]) -> f32 {
    let inner: f32 = labels
        .iter()
        .map(|label| segment_button_width(ui, label))
        .sum();
    // 4px padding on each side, plus the 1px borders.
    inner + 8.0
}

/// Segmented control: surface-2 container with 1px line border, 4px padding.
/// The selected item gets the surface-3 fill and a line-strong hairline.
pub fn segment_at(
    ui: &mut Ui,
    rect: Rect,
    id_salt: impl Hash + std::fmt::Debug,
    labels: [&str; 2],
    selected: usize,
    theme: &Theme,
) -> Option<usize> {
    segmented_at(ui, rect, id_salt, &labels, selected, theme)
}

/// Segmented control with any number of items (Dark / Light / System, and so
/// on).
pub fn segmented_at(
    ui: &mut Ui,
    rect: Rect,
    id_salt: impl Hash + std::fmt::Debug,
    labels: &[&str],
    selected: usize,
    theme: &Theme,
) -> Option<usize> {
    theme::fill_rounded(ui, rect, theme::RADIUS_SM, theme.surface2);
    theme::stroke_rounded(ui, rect, theme::RADIUS_SM, theme.line, 1.0);

    let mut clicked = None;
    let mut x = rect.min.x + 4.0;
    let item_y = rect.min.y + 4.0;
    let item_h = rect.height() - 8.0;
    let base_id = ui.scope_id().with(id_salt);

    for (index, label) in labels.iter().enumerate() {
        let width = segment_button_width(ui, label);
        let item_rect = Rect::from_min_size(Pos2::new(x, item_y), vec2(width, item_h));
        let response = ui.interact(item_rect, base_id.with(index), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, index == selected, *label)
        });
        let is_selected = index == selected;
        if is_selected {
            theme::fill_rounded(ui, item_rect, 4, theme.surface3);
            theme::stroke_rounded(ui, item_rect, 4, theme.line_strong, 1.0);
        }
        if response.has_focus() {
            focus_ring(ui, item_rect, 3, theme.text);
        }
        let color = if is_selected || response.hovered() {
            theme.text
        } else {
            theme.muted
        };
        ui.painter().text(
            item_rect.center(),
            Align2::CENTER_CENTER,
            *label,
            theme::font_medium(13.0),
            color,
        );
        if response.clicked() {
            clicked = Some(index);
        }
        x += width;
    }

    clicked
}

// ---------------------------------------------------------------------------
// Square icon button (Meridian .icon-btn)
// ---------------------------------------------------------------------------

/// Square outlined icon button with the mechanical 2px bottom lip.
/// Pass a square rect (34x34 is the compact size).
pub fn icon_button_at(
    ui: &mut Ui,
    rect: Rect,
    id_salt: impl Hash + std::fmt::Debug,
    glyph: &str,
    enabled: bool,
    theme: &Theme,
) -> Response {
    let id = ui.scope_id().with(id_salt);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, glyph));

    let state = detent(ui, id, rect, enabled, &response);
    let body = state.body;
    let radius = CornerRadius::same(theme::RADIUS_SM);
    let fade = |color: Color32| -> Color32 {
        if enabled {
            color
        } else {
            color.gamma_multiply(0.35)
        }
    };

    let lip_color = if state.hovered {
        theme.line_strong
    } else {
        theme.line
    };
    paint_lip(ui.painter(), body, state.lip, radius, fade(lip_color));
    if state.hovered || state.pressed {
        ui.painter().rect_filled(body, radius, fade(theme.surface3));
    }
    ui.painter().rect_stroke(
        body,
        radius,
        Stroke::new(
            1.0,
            fade(if state.hovered {
                theme.faint
            } else {
                theme.line_strong
            }),
        ),
        egui::StrokeKind::Inside,
    );
    if response.has_focus() && enabled {
        focus_ring(ui, body, theme::RADIUS_SM, theme.text);
    }

    if glyph == "×" {
        // Crisp drawn cross, not a font glyph.
        let c = body.center();
        let arm = 4.5;
        let stroke = Stroke::new(1.6, fade(theme.text));
        ui.painter().line_segment(
            [pos2(c.x - arm, c.y - arm), pos2(c.x + arm, c.y + arm)],
            stroke,
        );
        ui.painter().line_segment(
            [pos2(c.x - arm, c.y + arm), pos2(c.x + arm, c.y - arm)],
            stroke,
        );
    } else if glyph == "gear" {
        // Drawn gear: eight radial teeth, a ring and a solid hub.
        let c = body.center();
        let color = fade(theme.text);
        let stroke = Stroke::new(1.5, color);
        for tooth in 0..8 {
            let angle = tooth as f32 * std::f32::consts::TAU / 8.0;
            let dir = vec2(angle.cos(), angle.sin());
            ui.painter()
                .line_segment([c + dir * 5.6, c + dir * 8.0], stroke);
        }
        ui.painter().circle_stroke(c, 5.2, stroke);
        ui.painter().circle_filled(c, 1.7, color);
    } else {
        ui.painter().text(
            body.center(),
            Align2::CENTER_CENTER,
            glyph,
            theme::font_medium(16.0),
            fade(theme.text),
        );
    }
    response
}

// ---------------------------------------------------------------------------
// Toggle switch (square-ish track, 4px radius, mechanical knob)
// ---------------------------------------------------------------------------

pub const TOGGLE_W: f32 = 40.0;
pub const TOGGLE_H: f32 = 22.0;

/// Flat toggle: 40x22 track with a 4px radius, 1px border and a 14px square
/// knob that snaps left (off) or right (on). On = brand fill with on-brand
/// knob; off = surface-2 fill with a line-strong border and muted knob.
pub fn toggle_at(
    ui: &mut Ui,
    rect: Rect,
    id_salt: impl Hash + std::fmt::Debug,
    label: &str,
    checked: bool,
    enabled: bool,
    theme: &Theme,
) -> Response {
    let id = ui.scope_id().with(id_salt);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, checked, label));

    let fade = |color: Color32| -> Color32 {
        if enabled {
            color
        } else {
            color.gamma_multiply(0.4)
        }
    };
    let hovered = enabled && response.hovered();
    let radius = CornerRadius::same(theme::RADIUS_SM);
    let track = rect;
    let (fill, border) = if checked {
        (
            fade(if hovered {
                theme.brand_hover
            } else {
                theme.brand
            }),
            fade(if hovered {
                theme.brand_hover
            } else {
                theme.brand
            }),
        )
    } else {
        (
            fade(if hovered {
                theme.surface3
            } else {
                theme.surface2
            }),
            fade(if hovered {
                theme.faint
            } else {
                theme.line_strong
            }),
        )
    };
    ui.painter().rect_filled(track, radius, fill);
    ui.painter().rect_stroke(
        track,
        radius,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );

    let knob = motion::animate(
        ui.ctx(),
        id.with("knob"),
        if checked { 1.0 } else { 0.0 },
        motion::DUR_MICRO,
        Curve::Snap,
    );
    let knob_size = 14.0;
    let travel = track.width() - knob_size - 6.0;
    let knob_min = Pos2::new(
        track.min.x + 3.0 + travel * knob,
        track.center().y - knob_size / 2.0,
    );
    let knob_rect = Rect::from_min_size(knob_min, vec2(knob_size, knob_size));
    let knob_color = if checked { theme.on_brand } else { theme.faint };
    ui.painter()
        .rect_filled(knob_rect, CornerRadius::same(3), fade(knob_color));

    if response.has_focus() && enabled {
        focus_ring(ui, track, theme::RADIUS_SM, theme.text);
    }
    response
}

// ---------------------------------------------------------------------------
// Flat progress rail (square ends, 4px high)
// ---------------------------------------------------------------------------

pub fn progress_bar(ui: &Ui, rect: Rect, fraction: f32, accent: Color32, theme: &Theme) {
    theme::fill(ui, rect, theme.line);
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction > 0.0 {
        let filled = Rect::from_min_size(rect.min, vec2(rect.width() * fraction, rect.height()));
        theme::fill(ui, filled, accent);
    }
}
