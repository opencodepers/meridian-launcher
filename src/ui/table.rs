use eframe::egui::{self, pos2, vec2, Align2, CornerRadius, Rect, Sense, Stroke, Ui};

use crate::app::{AppView, LauncherApp, UiAction};
use crate::catalog::ALL_APPS;
use crate::settings::Density;
use crate::theme::{self, Theme, DANGER};
use crate::version::Version;

use super::widgets::{progress_bar, ButtonSize};
use super::{action_buttons_width, draw_actions_left, queue_tooltip};

const HEADER_HEIGHT: f32 = 42.0;
const ROW_HEIGHT: f32 = 76.0;

/// Compact table: App, Installed, Latest, Status, action.
pub fn draw_table(
    ui: &mut Ui,
    left: f32,
    top: f32,
    width: f32,
    app: &LauncherApp,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) -> f32 {
    let views: Vec<AppView> = ALL_APPS
        .iter()
        .map(|&app_id| app.app_view(app_id))
        .collect();

    // Density: Compact rows are shorter so all three apps fit in less space.
    let dense = app.density() == Density::Compact;
    let header_height = if dense { 38.0 } else { HEADER_HEIGHT };
    let row_height = if dense { 58.0 } else { ROW_HEIGHT };

    let compact = width < 920.0;
    let pad_x = if compact { 16.0 } else { 20.0 };
    let column_gap = if compact { 10.0 } else { 16.0 };
    let version_width = if compact { 76.0 } else { 80.0 };

    let action_width = views
        .iter()
        .map(|view| action_buttons_width(ui, view))
        .fold(0.0_f32, f32::max)
        .ceil();
    let inner_width = width - 2.0 * pad_x;
    let fixed_width = action_width + version_width * 2.0 + column_gap * 4.0;
    let remaining = (inner_width - fixed_width).max(240.0);
    let app_width = (remaining * 0.45).clamp(180.0, 300.0).floor();
    let status_width = remaining - app_width;

    let x_app = left + pad_x;
    let x_installed = x_app + app_width + column_gap;
    let x_latest = x_installed + version_width + column_gap;
    let x_status = x_latest + version_width + column_gap;
    let x_action = x_status + status_width + column_gap;

    let rows_height = row_height * views.len() as f32;
    let container = Rect::from_min_size(pos2(left, top), vec2(width, header_height + rows_height));
    let radius = CornerRadius::same(theme::RADIUS_MD);
    let painter = ui.painter().clone();

    // One flat panel with a hairline border; rows are divided by 1px lines.
    painter.rect_filled(container, radius, theme.surface);

    let header_center = top + header_height / 2.0;
    theme::label(
        ui,
        "App",
        pos2(x_app, header_center),
        theme.faint,
        Align2::LEFT_CENTER,
    );
    theme::label(
        ui,
        "Installed",
        pos2(x_installed, header_center),
        theme.faint,
        Align2::LEFT_CENTER,
    );
    theme::label(
        ui,
        "Latest",
        pos2(x_latest, header_center),
        theme.faint,
        Align2::LEFT_CENTER,
    );
    theme::label(
        ui,
        "Status",
        pos2(x_status, header_center),
        theme.faint,
        Align2::LEFT_CENTER,
    );
    theme::label(
        ui,
        "Action",
        pos2(x_action + action_width, header_center),
        theme.faint,
        Align2::RIGHT_CENTER,
    );
    theme::hairline_h(
        ui,
        left + 1.0,
        top + header_height - 1.0,
        width - 2.0,
        theme.line_strong,
    );

    // Vertical gutter hairlines on every column boundary.
    for gutter_x in [
        x_installed - column_gap * 0.5,
        x_latest - column_gap * 0.5,
        x_status - column_gap * 0.5,
        x_action - column_gap * 0.5,
    ] {
        theme::hairline_v(
            ui,
            gutter_x.round(),
            top + 1.0,
            header_height + rows_height - 2.0,
            theme.line,
        );
    }

    let name_y = if dense { 21.0 } else { 27.0 };
    let desc_y = if dense { 39.0 } else { 47.0 };
    let square_y = if dense { 16.0 } else { 22.0 };

    for (index, view) in views.iter().enumerate() {
        let row_top = top + header_height + index as f32 * row_height;
        if index + 1 < views.len() {
            theme::hairline_h(
                ui,
                left + 1.0,
                row_top + row_height - 1.0,
                width - 2.0,
                theme.line,
            );
        }

        let accent = theme.accent(view.app);
        let center_y = row_top + row_height / 2.0;

        // App: colour square, name, one-line description underneath.
        theme::square(ui, pos2(x_app, row_top + square_y), 10.0, accent);
        painter.text(
            pos2(x_app + 20.0, row_top + name_y),
            Align2::LEFT_CENTER,
            view.app.name(),
            theme::font_semibold(17.0),
            theme.text,
        );
        let description = view.app.description();
        let description_width = (app_width - 20.0).max(20.0);
        let shown_description = theme::ellipsize(
            ui,
            description,
            &theme::font_regular(12.5),
            description_width,
        );
        painter.text(
            pos2(x_app + 20.0, row_top + desc_y),
            Align2::LEFT_CENTER,
            &shown_description,
            theme::font_regular(12.5),
            theme.muted,
        );
        if shown_description != description {
            let hit = Rect::from_min_max(
                pos2(x_app + 20.0, row_top + desc_y - 9.0),
                pos2(x_app + 20.0 + description_width, row_top + desc_y + 9.0),
            );
            let response = ui.interact(
                hit,
                ui.scope_id().with(("row-description", view.app)),
                Sense::hover(),
            );
            if response.hovered() {
                queue_tooltip(ui, hit, description);
            }
        }

        // Installed / Latest.
        draw_version_cell(
            ui,
            &painter,
            x_installed,
            center_y,
            view.installed.as_ref(),
            theme,
        );
        draw_version_cell(
            ui,
            &painter,
            x_latest,
            center_y,
            view.latest.as_ref(),
            theme,
        );

        // Status: tag on line one, status line on line two, progress if any.
        let status = view.status(theme);
        let has_progress = status.progress.is_some();
        let tag_y = if has_progress {
            row_top + if dense { 20.0 } else { 26.0 }
        } else {
            row_top + name_y
        };
        theme::square(ui, pos2(x_status, tag_y - 3.5), 7.0, status.square);
        theme::paint_status_text(
            ui,
            &status.tag,
            pos2(x_status + 13.0, tag_y),
            status.tag_color,
            Align2::LEFT_CENTER,
        );

        let line_y = if has_progress {
            row_top + if dense { 38.0 } else { 46.0 }
        } else {
            row_top + if dense { 40.0 } else { 49.0 }
        };
        let line = crate::util::one_line(&status.line);
        let max_line_width = (status_width - 2.0).max(20.0);
        let shown = theme::ellipsize(ui, &line, &theme::font_regular(13.0), max_line_width);
        painter.text(
            pos2(x_status, line_y),
            Align2::LEFT_CENTER,
            &shown,
            theme::font_regular(13.0),
            status.line_color,
        );
        if shown != line || status.line_color == DANGER {
            let hit = Rect::from_min_max(
                pos2(x_status, line_y - 9.0),
                pos2(x_status + status_width, line_y + 9.0),
            );
            let response = ui.interact(
                hit,
                ui.scope_id().with(("row-status", view.app)),
                Sense::hover(),
            );
            if response.hovered() {
                queue_tooltip(ui, hit, line.clone());
            }
        }
        if let Some(fraction) = status.progress {
            let bar_width = (status_width * 0.62).clamp(60.0, 180.0);
            let bar_y = if dense { 47.0 } else { 58.0 };
            let bar = Rect::from_min_size(pos2(x_status, row_top + bar_y), vec2(bar_width, 3.0));
            progress_bar(ui, bar, fraction, accent, theme);
        }

        // Action buttons, right aligned in the last column.
        let buttons_width = action_buttons_width(ui, view);
        let start_x = x_action + action_width - buttons_width;
        let button_y = row_top + (row_height - ButtonSize::Small.height()) / 2.0;
        draw_actions_left(ui, start_x, button_y, view, theme, actions, "table-action");
    }

    painter.rect_stroke(
        container,
        radius,
        Stroke::new(1.0, theme.line_strong),
        egui::StrokeKind::Inside,
    );

    header_height + rows_height
}

fn draw_version_cell(
    ui: &Ui,
    painter: &egui::Painter,
    x: f32,
    center_y: f32,
    version: Option<&Version>,
    theme: &Theme,
) {
    match version {
        Some(version) => {
            theme::paint_figure(
                ui,
                &version.tag(),
                pos2(x, center_y),
                theme.text,
                Align2::LEFT_CENTER,
            );
        }
        None => {
            painter.text(
                pos2(x, center_y),
                Align2::LEFT_CENTER,
                "—",
                theme::font_medium(13.0),
                theme.faint,
            );
        }
    }
}
