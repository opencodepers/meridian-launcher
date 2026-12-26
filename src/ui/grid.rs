use eframe::egui::{self, pos2, vec2, Align2, CornerRadius, Rect, Sense, Stroke, Ui};

use crate::app::{AppView, LauncherApp, StatusDisplay, UiAction};
use crate::catalog::AppId;
use crate::settings::Density;
use crate::theme::{self, Theme, AMBER, EMBER, GROVE, ORANGE, STREAM};
use crate::version::Version;

use super::widgets::{progress_bar, ButtonSize};
use super::{action_buttons_width, draw_actions_left, queue_tooltip};

const GRID_GAP: f32 = 24.0;
const NARROW_GAP: f32 = 20.0;
const CARD_HEIGHT: f32 = 389.0;

const ACCENT_BAR_HEIGHT: f32 = 4.0;
const PLATE_HEIGHT: f32 = 104.0;
const CARD_PAD_X: f32 = 24.0;
const PLATE_PAD_X: f32 = 20.0;

const BODY_TOP: f32 = 18.0;
const LABEL_ROW: f32 = 14.0;
const LABEL_GAP: f32 = 10.0;
const TITLE_ROW: f32 = 34.0;
const TITLE_GAP: f32 = 6.0;
const DESC_ROW: f32 = 20.0;
const DESC_GAP: f32 = 16.0;
const PANEL_HEIGHT: f32 = 94.0;
const PANEL_GAP: f32 = 14.0;

/// Card sizes for the saved Density setting. Comfortable is the original
/// layout; Compact trims the plate, gaps and status panel so all three cards
/// fit easily on smaller screens.
struct GridMetrics {
    gap_wide: f32,
    gap_narrow: f32,
    card_height: f32,
    plate_height: f32,
    body_top: f32,
    label_gap: f32,
    title_gap: f32,
    desc_gap: f32,
    panel_height: f32,
    panel_gap: f32,
    compact: bool,
}

impl GridMetrics {
    fn new(density: Density) -> Self {
        match density {
            Density::Comfortable => Self {
                gap_wide: GRID_GAP,
                gap_narrow: NARROW_GAP,
                card_height: CARD_HEIGHT,
                plate_height: PLATE_HEIGHT,
                body_top: BODY_TOP,
                label_gap: LABEL_GAP,
                title_gap: TITLE_GAP,
                desc_gap: DESC_GAP,
                panel_height: PANEL_HEIGHT,
                panel_gap: PANEL_GAP,
                compact: false,
            },
            Density::Compact => Self {
                gap_wide: 16.0,
                gap_narrow: 14.0,
                card_height: 328.0,
                plate_height: 88.0,
                body_top: 12.0,
                label_gap: 6.0,
                title_gap: 4.0,
                desc_gap: 10.0,
                panel_height: 80.0,
                panel_gap: 10.0,
                compact: true,
            },
        }
    }
}

pub fn draw_grid(
    ui: &mut Ui,
    left: f32,
    top: f32,
    width: f32,
    app: &LauncherApp,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) -> f32 {
    let metrics = GridMetrics::new(app.density());
    let columns = if width >= 1000.0 {
        3usize
    } else if width >= 680.0 {
        2usize
    } else {
        1usize
    };
    let gap = if columns == 3 {
        metrics.gap_wide
    } else {
        metrics.gap_narrow
    };

    let total_gap = gap * (columns as f32 - 1.0);
    let card_width = ((width - total_gap) / columns as f32).floor();
    let used_width = card_width * columns as f32 + total_gap;
    let start_x = left + ((width - used_width) / 2.0).round();

    let mut last_top = top;
    for (row, apps) in crate::catalog::ALL_APPS.chunks(columns).enumerate() {
        let y = top + row as f32 * (metrics.card_height + gap);
        last_top = y;
        for (column, app_id) in apps.iter().enumerate() {
            let x = start_x + column as f32 * (card_width + gap);
            let rect = Rect::from_min_size(
                pos2(x.round(), y.round()),
                vec2(card_width, metrics.card_height),
            );
            let view = app.app_view(*app_id);
            draw_card(ui, rect, &view, theme, actions, &metrics);
        }
    }

    (last_top + metrics.card_height) - top
}

fn draw_card(
    ui: &mut Ui,
    rect: Rect,
    view: &AppView,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
    metrics: &GridMetrics,
) {
    let app = view.app;
    let painter = ui.painter().clone();
    let hovered = ui.rect_contains_pointer(rect);
    let radius = CornerRadius::same(theme::RADIUS_MD);

    // Flat surface, 1px hairline border; hover lifts the border to text colour.
    painter.rect_filled(rect, radius, theme.surface);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(
            1.0,
            if hovered {
                theme.text
            } else {
                theme.line_strong
            },
        ),
        egui::StrokeKind::Inside,
    );

    // Accent colour bar across the top, clipped to the top corners.
    let accent = theme.accent(app);
    let accent_rect = Rect::from_min_size(
        pos2(rect.min.x + 1.0, rect.min.y + 1.0),
        vec2(rect.width() - 2.0, ACCENT_BAR_HEIGHT),
    );
    painter.rect_filled(
        accent_rect,
        CornerRadius {
            nw: 7,
            ne: 7,
            sw: 0,
            se: 0,
        },
        accent,
    );

    // Plate: quiet drafting grid with the project's flat colour blocks.
    let plate = Rect::from_min_size(
        pos2(rect.min.x + 1.0, accent_rect.max.y),
        vec2(rect.width() - 2.0, metrics.plate_height),
    );
    painter.rect_filled(plate, 0.0, theme.bg);
    draw_plate_grid(ui, plate, theme);
    draw_plate_blocks(ui, plate, app);
    theme::label(
        ui,
        app.plate_note(),
        pos2(plate.min.x + PLATE_PAD_X, plate.min.y + 18.0),
        theme.faint,
        Align2::LEFT_CENTER,
    );
    theme::label(
        ui,
        "Rust · x64",
        pos2(plate.max.x - PLATE_PAD_X, plate.min.y + 18.0),
        theme.faint,
        Align2::RIGHT_CENTER,
    );
    theme::hairline_h(
        ui,
        plate.min.x,
        plate.max.y - 1.0,
        plate.width(),
        theme.line,
    );

    let status = view.status(theme);
    let inner_left = rect.min.x + CARD_PAD_X;
    let inner_right = rect.max.x - CARD_PAD_X;
    let inner_width = inner_right - inner_left;

    let mut y = plate.max.y + metrics.body_top;

    // Meta row: index + category on the left.
    let label_center = y + LABEL_ROW / 2.0;
    theme::label(
        ui,
        &format!("{} · {}", app.number(), app.category()),
        pos2(inner_left, label_center),
        theme.faint,
        Align2::LEFT_CENTER,
    );
    y += LABEL_ROW + metrics.label_gap;

    // Name with the site's 10px square colour marker, and the status tag
    // right-aligned on the same line so it never collides with the meta row
    // on narrower cards.
    let title_center = y + TITLE_ROW / 2.0;
    theme::square(ui, pos2(inner_left, title_center - 5.0), 10.0, accent);
    painter.text(
        pos2(inner_left + 20.0, title_center),
        Align2::LEFT_CENTER,
        app.name(),
        theme::font_semibold(28.0),
        theme.text,
    );
    draw_card_tag(ui, inner_right, title_center, &status);
    y += TITLE_ROW + metrics.title_gap;

    // One-line description.
    theme::paint_line(
        ui,
        app.description(),
        pos2(inner_left, y + DESC_ROW / 2.0),
        theme::font_regular(14.5),
        theme.muted,
        Align2::LEFT_CENTER,
        Some(inner_width),
    );
    y += DESC_ROW + metrics.desc_gap;

    // Installed / Latest / Status panel, copied from the site's project
    // status block: quiet background, hairline border, mono keys and figures.
    let panel = Rect::from_min_size(pos2(inner_left, y), vec2(inner_width, metrics.panel_height));
    draw_status_panel(ui, &painter, panel, view, &status, theme, metrics.compact);
    y += metrics.panel_height + metrics.panel_gap;

    // Actions.
    let actions_width = action_buttons_width(ui, view);
    if actions_width <= inner_width + 1.0 {
        draw_actions_left(ui, inner_left, y, view, theme, actions, "card-action");
    } else {
        // Extremely narrow fallback: buttons cannot be ellipsized, so keep
        // the primary action and Open and drop the quiet Remove.
        draw_compact_actions(ui, inner_left, y, view, theme, actions);
    }
}

/// On very narrow cards, keep the main action and Open, drop the quiet
/// Remove button. At supported window sizes the full row is drawn.
fn draw_compact_actions(
    ui: &mut Ui,
    x: f32,
    y: f32,
    view: &AppView,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) {
    let mut specs = super::action_specs(view);
    specs.retain(|spec| spec.label != "Remove");
    let mut button_x = x;
    for (index, spec) in specs.iter().enumerate() {
        let width = super::widgets::button_width(ui, &spec.label, ButtonSize::Small);
        let rect = Rect::from_min_size(pos2(button_x, y), vec2(width, ButtonSize::Small.height()));
        let response = super::widgets::button_at(
            ui,
            rect,
            ("card-action-compact", view.app, index),
            &spec.label,
            spec.kind,
            ButtonSize::Small,
            spec.enabled,
            theme,
        );
        if response.clicked() {
            actions.push(spec.action.clone());
        }
        button_x += width + 8.0;
    }
}

fn card_tag(status: &StatusDisplay) -> String {
    match status.tag.as_str() {
        "Update available" => "Update".to_string(),
        other => other.to_string(),
    }
}

fn draw_card_tag(ui: &Ui, right: f32, center_y: f32, status: &StatusDisplay) {
    let tag = card_tag(status).to_uppercase();
    let font = theme::label_font();
    let text_width = theme::tracked_width(ui, &tag, font, theme::LABEL_TRACKING);
    let square = 7.0;
    let gap = 7.0;
    let square_x = right - text_width - gap - square;
    theme::square(
        ui,
        pos2(square_x, center_y - square / 2.0),
        square,
        status.square,
    );
    theme::paint_status_text(
        ui,
        &tag,
        pos2(right, center_y),
        status.tag_color,
        Align2::RIGHT_CENTER,
    );
}

fn draw_plate_grid(ui: &Ui, plate: Rect, theme: &Theme) {
    let step_x = 32.0;
    let step_y = 26.0;
    let mut x = plate.min.x + step_x;
    while x < plate.max.x - 2.0 {
        theme::hairline_v(ui, x.round(), plate.min.y, plate.height() - 1.0, theme.line);
        x += step_x;
    }
    let mut y = plate.min.y + step_y;
    while y < plate.max.y - 2.0 {
        theme::hairline_h(ui, plate.min.x, y.round(), plate.width(), theme.line);
        y += step_y;
    }
}

fn draw_plate_blocks(ui: &Ui, plate: Rect, app: AppId) {
    let x = plate.min.x + PLATE_PAD_X;
    let baseline = plate.max.y - 18.0;

    match app {
        AppId::Stream => {
            // From the Stream project page: blue, large orange, amber.
            theme::square(ui, pos2(x, baseline - 24.0), 24.0, STREAM);
            let orange_x = x + 24.0 + 14.0;
            theme::square(ui, pos2(orange_x, baseline - 36.0), 36.0, ORANGE);
            let amber_x = orange_x + 36.0 + 14.0;
            theme::square(ui, pos2(amber_x, baseline - 20.0), 20.0, AMBER);
        }
        AppId::Grove => {
            // From the Grove project page: green square + green/amber column.
            theme::square(ui, pos2(x, baseline - 34.0), 34.0, GROVE);
            let column_x = x + 34.0 + 12.0;
            theme::square(ui, pos2(column_x, baseline - 34.0), 17.0, GROVE);
            theme::square(ui, pos2(column_x, baseline - 17.0), 17.0, AMBER);
        }
        AppId::OpenEmber => {
            // From the OpenEmber project page: amber/orange column, rotated
            // ember square, amber square.
            theme::square(ui, pos2(x, baseline - 36.0), 18.0, AMBER);
            theme::square(ui, pos2(x, baseline - 18.0), 18.0, ORANGE);
            let diamond_x = x + 18.0 + 8.0;
            theme::diamond(ui, pos2(diamond_x + 12.0, baseline - 12.0), 24.0, EMBER);
            let last_x = diamond_x + 24.0 + 8.0;
            theme::square(ui, pos2(last_x, baseline - 18.0), 18.0, AMBER);
        }
    }
}

fn draw_status_panel(
    ui: &mut Ui,
    painter: &egui::Painter,
    rect: Rect,
    view: &AppView,
    status: &StatusDisplay,
    theme: &Theme,
    compact: bool,
) {
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS_SM), theme.bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(theme::RADIUS_SM),
        Stroke::new(1.0, theme.line),
        egui::StrokeKind::Inside,
    );

    let left = rect.min.x + 12.0;
    let right = rect.max.x - 12.0;
    let row_center = if compact {
        [rect.min.y + 17.0, rect.min.y + 39.0, rect.min.y + 61.0]
    } else {
        [rect.min.y + 18.0, rect.min.y + 41.0, rect.min.y + 64.0]
    };

    // Installed
    theme::label(
        ui,
        "Installed",
        pos2(left, row_center[0]),
        theme.faint,
        Align2::LEFT_CENTER,
    );
    draw_version_value(
        ui,
        painter,
        right,
        row_center[0],
        view.installed.as_ref(),
        theme,
    );

    // Latest
    theme::label(
        ui,
        "Latest",
        pos2(left, row_center[1]),
        theme.faint,
        Align2::LEFT_CENTER,
    );
    draw_version_value(
        ui,
        painter,
        right,
        row_center[1],
        view.latest.as_ref(),
        theme,
    );

    // Status line
    theme::label(
        ui,
        "Status",
        pos2(left, row_center[2]),
        theme.faint,
        Align2::LEFT_CENTER,
    );
    let key_width = theme::label_width(ui, "Status");
    let value_width = (right - left - key_width - 12.0).max(20.0);
    let status_line = crate::util::one_line(&status.line);
    let shown = theme::ellipsize(ui, &status_line, &theme::font_medium(13.0), value_width);
    painter.text(
        pos2(right, row_center[2]),
        Align2::RIGHT_CENTER,
        &shown,
        theme::font_medium(13.0),
        status.line_color,
    );

    if shown != status_line || status.line_color == crate::theme::DANGER {
        let hit = Rect::from_min_max(
            pos2(right - value_width, row_center[2] - 10.0),
            pos2(right, row_center[2] + 10.0),
        );
        let response = ui.interact(
            hit,
            ui.scope_id().with(("card-status", view.app)),
            Sense::hover(),
        );
        if response.hovered() {
            queue_tooltip(ui, hit, status_line.clone());
        }
    }

    if let Some(fraction) = status.progress {
        let bar_y = if compact {
            rect.min.y + 71.0
        } else {
            rect.min.y + 80.0
        };
        let bar = Rect::from_min_size(pos2(left, bar_y), vec2(rect.width() - 24.0, 4.0));
        progress_bar(ui, bar, fraction, theme.accent(view.app), theme);
    }
}

fn draw_version_value(
    ui: &Ui,
    painter: &egui::Painter,
    right: f32,
    center_y: f32,
    version: Option<&Version>,
    theme: &Theme,
) {
    match version {
        Some(version) => {
            theme::paint_figure(
                ui,
                &version.tag(),
                pos2(right, center_y),
                theme.text,
                Align2::RIGHT_CENTER,
            );
        }
        None => {
            painter.text(
                pos2(right, center_y),
                Align2::RIGHT_CENTER,
                "—",
                theme::font_medium(13.0),
                theme.faint,
            );
        }
    }
}
