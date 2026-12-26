pub mod grid;
pub mod settings;
pub mod table;
pub mod widgets;

use std::time::Duration;

use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, Id, Layout, Rect, Sense, Stroke, Ui,
    UiBuilder,
};

use crate::app::{AppView, LauncherApp, UiAction};
use crate::catalog::AppId;
use crate::install::JobStage;
use crate::state::InstallState;
use crate::theme::{
    self, Theme, AMBER, DANGER, EMBER, GROVE, ORANGE, STATUS_BAR_HEIGHT, STREAM, SUCCESS,
    TOP_BAR_HEIGHT, WRAP_MAX_WIDTH, WRAP_PADDING,
};
use crate::tray::TrayAction;
use crate::util;
use crate::version::Version;
use widgets::{
    button_at, button_width, icon_button_at, progress_bar, segment_at, segment_width, tbtn_at,
    tbtn_width, ButtonKind, ButtonSize, ViewMode, DETENT_LIP, SEGMENT_HEIGHT, TBTN_HEIGHT,
};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

// ---------------------------------------------------------------------------
// Custom tooltips (drawn by the launcher, never an OS tooltip)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct TooltipRequest {
    anchor: Rect,
    text: String,
}

#[derive(Clone, Debug, Default)]
struct TooltipQueue(Vec<TooltipRequest>);

#[derive(Clone)]
struct TooltipState {
    key: Id,
    start: f64,
}

const TOOLTIP_DELAY: f64 = 0.35;

fn tooltip_queue_id() -> Id {
    Id::unique("meridian-tooltip-queue")
}

fn tooltip_state_id() -> Id {
    Id::unique("meridian-tooltip-state")
}

/// Ask for a Meridian tooltip when the pointer is over `anchor`.
pub(crate) fn queue_tooltip(ui: &Ui, anchor: Rect, text: impl Into<String>) {
    ui.ctx().data_mut(|data| {
        data.get_temp_mut_or_default::<TooltipQueue>(tooltip_queue_id())
            .0
            .push(TooltipRequest {
                anchor,
                text: text.into(),
            });
    });
}

/// Flat tooltip panel: solid surface-2, 1px line-strong hairline, 4px radius,
/// no shadow. Appears after a short hover delay near the pointer and stays
/// inside the window.
fn draw_tooltips(ui: &Ui, full: Rect, theme: &Theme) {
    let ctx = ui.ctx().clone();
    let queue = ctx
        .data_mut(|data| data.remove_temp::<TooltipQueue>(tooltip_queue_id()))
        .unwrap_or_default();
    let Some(request) = queue.0.into_iter().next() else {
        ctx.data_mut(|data| data.remove::<TooltipState>(tooltip_state_id()));
        return;
    };

    let now = ui.input(|input| input.time);
    let key = Id::unique((
        "meridian-tip",
        request.anchor.min.x.to_bits(),
        request.anchor.min.y.to_bits(),
        request.anchor.max.x.to_bits(),
        request.anchor.max.y.to_bits(),
        request.text.as_str(),
    ));
    let start = match ctx.data(|data| data.get_temp::<TooltipState>(tooltip_state_id())) {
        Some(state) if state.key == key => state.start,
        _ => {
            ctx.data_mut(|data| {
                data.insert_temp(tooltip_state_id(), TooltipState { key, start: now });
            });
            now
        }
    };
    let waited = now - start;
    if waited < TOOLTIP_DELAY {
        let remaining = (TOOLTIP_DELAY - waited).max(0.01);
        ctx.request_repaint_after(Duration::from_secs_f64(remaining));
        return;
    }

    let painter = ui.painter().clone();
    let galley = painter.layout(
        request.text.clone(),
        theme::font_regular(12.5),
        theme.text,
        320.0,
    );
    let pad = vec2(10.0, 7.0);
    let size = galley.size() + pad * 2.0;
    let pointer = ui
        .input(|input| input.pointer.hover_pos())
        .unwrap_or(request.anchor.center());
    let mut pos = pointer + vec2(14.0, 18.0);
    if pos.x + size.x > full.max.x - 8.0 {
        pos.x = full.max.x - 8.0 - size.x;
    }
    if pos.y + size.y > full.max.y - 8.0 {
        pos.y = pointer.y - 12.0 - size.y;
    }
    pos.x = pos.x.max(full.min.x + 8.0);
    pos.y = pos.y.max(full.min.y + 8.0);

    egui::Area::new(Id::unique("meridian-tooltip-layer"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos)
        .show(&ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(theme::RADIUS_SM), theme.surface2);
            painter.rect_stroke(
                rect,
                CornerRadius::same(theme::RADIUS_SM),
                Stroke::new(1.0, theme.line_strong),
                egui::StrokeKind::Inside,
            );
            painter.galley(rect.min + pad, galley, theme.text);
        });
}

#[derive(Clone, Debug)]
pub(crate) struct ActionSpec {
    pub label: String,
    pub action: UiAction,
    pub kind: ButtonKind,
    pub enabled: bool,
    pub tooltip: Option<String>,
}

/// The buttons for one app in its current state. Shared by cards and table
/// rows so both always offer the same actions.
pub(crate) fn action_specs(view: &AppView) -> Vec<ActionSpec> {
    let app = view.app;
    if let Some(job) = &view.job {
        let (label, enabled) = if job.cancelling {
            ("Cancelling…".to_string(), false)
        } else if job.progress.stage == JobStage::Installing {
            ("Installing…".to_string(), false)
        } else {
            ("Cancel".to_string(), true)
        };
        return vec![ActionSpec {
            label,
            action: UiAction::CancelJob(app),
            kind: ButtonKind::Secondary,
            enabled,
            tooltip: None,
        }];
    }

    let ready = view.has_release && view.release_problem.is_none();
    let install_tooltip = if ready {
        None
    } else {
        Some(
            view.release_problem
                .clone()
                .unwrap_or_else(|| "No release data yet. Choose Refresh.".to_string()),
        )
    };

    match &view.state {
        InstallState::NotInstalled => vec![ActionSpec {
            label: "Install".to_string(),
            action: UiAction::InstallOrUpdate(app),
            kind: ButtonKind::Primary,
            enabled: ready,
            tooltip: install_tooltip,
        }],
        InstallState::UpdateAvailable { .. } => vec![
            ActionSpec {
                label: "Update".to_string(),
                action: UiAction::InstallOrUpdate(app),
                kind: ButtonKind::Primary,
                enabled: true,
                tooltip: None,
            },
            ActionSpec {
                label: "Open".to_string(),
                action: UiAction::Open(app),
                kind: ButtonKind::Secondary,
                enabled: true,
                tooltip: None,
            },
            ActionSpec {
                label: "Remove".to_string(),
                action: UiAction::AskRemove(app),
                kind: ButtonKind::Ghost,
                enabled: true,
                tooltip: None,
            },
        ],
        InstallState::UpToDate { .. } | InstallState::Installed { .. } => vec![
            ActionSpec {
                label: "Open".to_string(),
                action: UiAction::Open(app),
                kind: ButtonKind::Primary,
                enabled: true,
                tooltip: None,
            },
            ActionSpec {
                label: "Remove".to_string(),
                action: UiAction::AskRemove(app),
                kind: ButtonKind::Ghost,
                enabled: true,
                tooltip: None,
            },
        ],
    }
}

pub(crate) fn action_buttons_width(ui: &Ui, view: &AppView) -> f32 {
    let specs = action_specs(view);
    if specs.is_empty() {
        return 0.0;
    }
    let widths: f32 = specs
        .iter()
        .map(|spec| button_width(ui, &spec.label, ButtonSize::Small))
        .sum();
    widths + 8.0 * (specs.len() as f32 - 1.0)
}

/// Draw a row of small Meridian buttons starting at `x`, vertically at `y`.
pub(crate) fn draw_actions_left(
    ui: &mut Ui,
    x: f32,
    y: f32,
    view: &AppView,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
    id_prefix: &'static str,
) {
    let mut button_x = x;
    for (index, spec) in action_specs(view).iter().enumerate() {
        let width = button_width(ui, &spec.label, ButtonSize::Small);
        let rect = Rect::from_min_size(pos2(button_x, y), vec2(width, ButtonSize::Small.height()));
        let response = button_at(
            ui,
            rect,
            (id_prefix, view.app, index),
            &spec.label,
            spec.kind,
            ButtonSize::Small,
            spec.enabled,
            theme,
        );
        if let Some(tip) = &spec.tooltip {
            if response.hovered() {
                queue_tooltip(ui, rect, tip.clone());
            }
        }
        if response.clicked() {
            actions.push(spec.action.clone());
        }
        button_x += width + 8.0;
    }
}

// ---------------------------------------------------------------------------
// Frame: top bar, scrollable library, status bar, modal
// ---------------------------------------------------------------------------

pub fn draw_launcher(ui: &mut Ui, app: &LauncherApp, theme: &Theme, actions: &mut Vec<UiAction>) {
    let full = ui.max_rect();
    theme::fill(ui, full, theme.bg);
    ui.ctx()
        .data_mut(|data| data.insert_temp(tooltip_queue_id(), TooltipQueue::default()));

    let top_rect = Rect::from_min_size(full.min, vec2(full.width(), TOP_BAR_HEIGHT));
    let status_rect =
        Rect::from_min_max(pos2(full.min.x, full.max.y - STATUS_BAR_HEIGHT), full.max);
    let content_rect = Rect::from_min_max(
        pos2(full.min.x, top_rect.max.y),
        pos2(full.max.x, status_rect.min.y),
    );

    draw_top_bar(ui, top_rect, app, theme, actions);

    if let Some(fatal) = &app.fatal_error {
        draw_fatal(ui, content_rect, fatal, theme);
    } else if app.settings_open {
        settings::draw_settings(ui, content_rect, app, theme, actions);
    } else {
        draw_library(ui, content_rect, app, theme, actions);
    }

    draw_status_bar(ui, status_rect, app, theme);

    if let Some(app_id) = app.pending_remove {
        draw_remove_modal(ui, full, app_id, app, theme, actions);
    } else if app.about_open {
        draw_about_modal(ui, full, app, theme, actions);
    } else if app.clear_downloads_prompt.is_some() {
        draw_clear_downloads_modal(ui, full, app, theme, actions);
    }

    if app.tray_preview_menu {
        draw_tray_preview(ui, full, theme);
    }

    draw_tooltips(ui, full, theme);
}

// ---------------------------------------------------------------------------
// Top bar
// ---------------------------------------------------------------------------

fn wrap_edges(rect: Rect) -> (f32, f32) {
    let wrap_width = rect.width().min(WRAP_MAX_WIDTH);
    let wrap_left = rect.min.x + (rect.width() - wrap_width) / 2.0;
    (
        (wrap_left + WRAP_PADDING).round(),
        (wrap_left + wrap_width - WRAP_PADDING).round(),
    )
}

fn draw_top_bar(
    ui: &mut Ui,
    rect: Rect,
    app: &LauncherApp,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) {
    theme::fill(ui, rect, theme.bg);
    theme::hairline_h(ui, rect.min.x, rect.max.y - 1.0, rect.width(), theme.line);

    let (content_left, content_right) = wrap_edges(rect);
    let center_y = rect.center().y.round();
    let painter = ui.painter().clone();

    // The portfolio mark, drawn with egui shapes: circle with a crisp slit.
    theme::logo_mark(
        ui,
        pos2(content_left + 10.0, center_y),
        20.0,
        theme.text,
        theme.bg,
    );
    let word_font = theme::font_semibold(15.5);
    let word = "opp";
    let word_x = content_left + 20.0 + 9.0;
    painter.text(
        pos2(word_x, center_y),
        Align2::LEFT_CENTER,
        word,
        word_font.clone(),
        theme.text,
    );
    let word_width = theme::text_width_ui(ui, word, word_font, theme.text);
    let divider_x = (word_x + word_width + 14.0).round();
    theme::hairline_v(ui, divider_x, center_y - 8.0, 16.0, theme.line_strong);
    theme::label(
        ui,
        "Launcher",
        pos2(divider_x + 13.0, center_y),
        theme.faint,
        Align2::LEFT_CENTER,
    );

    // Right-hand tools, placed from the right edge inward. Each button face
    // is centred with its 2px lip, so leave DETENT_LIP extra in the height.
    let button_y = (center_y - (TBTN_HEIGHT + DETENT_LIP) / 2.0).round();

    // Settings gear, far right. Ctrl+comma opens the same screen.
    let gear_size = 32.0;
    let gear_rect = Rect::from_min_size(
        pos2(content_right - gear_size, button_y),
        vec2(gear_size, gear_size),
    );
    let gear_response = icon_button_at(ui, gear_rect, "top-settings", "gear", true, theme);
    if app.settings_open {
        // Active state: a crisp 2px underline on the gear face.
        theme::fill(
            ui,
            Rect::from_min_size(
                pos2(gear_rect.min.x + 8.0, gear_rect.center().y + 9.0),
                vec2(gear_size - 16.0, 2.0),
            ),
            theme.text,
        );
    }
    if gear_response.hovered() {
        let tip = if app.settings_open {
            "Close Settings (Esc)"
        } else {
            "Settings (Ctrl+,)"
        };
        queue_tooltip(ui, gear_rect, tip);
    }
    if gear_response.clicked() {
        actions.push(UiAction::ToggleSettings);
    }

    let theme_label = "Light / Dark";
    let theme_width = tbtn_width(ui, theme_label);
    let theme_rect = Rect::from_min_size(
        pos2(gear_rect.left() - 8.0 - theme_width, button_y),
        vec2(theme_width, TBTN_HEIGHT),
    );
    let theme_response = tbtn_at(ui, theme_rect, "top-theme", theme_label, true, theme);
    if theme_response.hovered() {
        let tip = match theme.mode {
            theme::ThemeMode::Dark => "Switch to the light theme",
            theme::ThemeMode::Light => "Switch to the dark theme",
        };
        queue_tooltip(ui, theme_rect, tip);
    }
    if theme_response.clicked() {
        actions.push(UiAction::ToggleTheme);
    }

    let about_label = "About";
    let about_width = tbtn_width(ui, about_label);
    let about_rect = Rect::from_min_size(
        pos2(theme_rect.left() - 8.0 - about_width, button_y),
        vec2(about_width, TBTN_HEIGHT),
    );
    let about_response = tbtn_at(ui, about_rect, "top-about", about_label, true, theme);
    if about_response.clicked() {
        actions.push(UiAction::OpenAbout);
    }

    let seg_labels = ["Grid", "Table"];
    let seg_width = segment_width(ui, seg_labels);
    let seg_rect = Rect::from_min_size(
        pos2(
            about_rect.left() - 8.0 - seg_width,
            (rect.center().y - SEGMENT_HEIGHT / 2.0).round(),
        ),
        vec2(seg_width, SEGMENT_HEIGHT),
    );
    let selected = match app.view {
        ViewMode::Grid => 0,
        ViewMode::Table => 1,
    };
    if let Some(index) = segment_at(ui, seg_rect, "top-view", seg_labels, selected, theme) {
        actions.push(UiAction::SetView(if index == 0 {
            ViewMode::Grid
        } else {
            ViewMode::Table
        }));
    }

    let refresh_label = if app.refresh_in_flight {
        "Checking"
    } else {
        "Refresh"
    };
    let refresh_width = tbtn_width(ui, refresh_label);
    let refresh_rect = Rect::from_min_size(
        pos2(seg_rect.left() - 8.0 - refresh_width, button_y),
        vec2(refresh_width, TBTN_HEIGHT),
    );
    let refresh_response = tbtn_at(
        ui,
        refresh_rect,
        "top-refresh",
        refresh_label,
        !app.refresh_in_flight,
        theme,
    );
    if refresh_response.hovered() {
        queue_tooltip(ui, refresh_rect, "Check GitHub Releases now");
    }
    if refresh_response.clicked() {
        actions.push(UiAction::Refresh);
    }

    // Update all: sequential update of every app that has an update. While
    // a run is active the same button becomes Cancel all.
    let update_all_active = app.update_all_active();
    let update_all_label = if update_all_active {
        "Cancel all"
    } else {
        "Update all"
    };
    let update_all_width = tbtn_width(ui, update_all_label);
    let update_all_rect = Rect::from_min_size(
        pos2(refresh_rect.left() - 8.0 - update_all_width, button_y),
        vec2(update_all_width, TBTN_HEIGHT),
    );
    let update_all_enabled = if update_all_active {
        !app.update_all_cancelling()
    } else {
        app.summary().updates > 0 && !app.any_job_running()
    };
    let update_all_response = tbtn_at(
        ui,
        update_all_rect,
        "top-update-all",
        update_all_label,
        update_all_enabled,
        theme,
    );
    if update_all_response.hovered() {
        let tip = if update_all_active {
            "Stop after the current download"
        } else if app.summary().updates == 0 {
            "No app has an update"
        } else {
            "Update every app that has an update, one after another"
        };
        queue_tooltip(ui, update_all_rect, tip);
    }
    if update_all_response.clicked() {
        actions.push(if update_all_active {
            UiAction::CancelAll
        } else {
            UiAction::UpdateAll
        });
    }
}

// ---------------------------------------------------------------------------
// Library page with a custom 9px scrollbar
// ---------------------------------------------------------------------------

const SCROLLBAR_WIDTH: f32 = 9.0;

fn draw_library(
    ui: &mut Ui,
    viewport: Rect,
    app: &LauncherApp,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) {
    let pending_id = Id::unique("library-scroll-request");
    let pending: Option<f32> = ui
        .ctx()
        .data_mut(|data| data.remove_temp::<f32>(pending_id));

    let mut area_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(viewport)
            .layout(Layout::top_down(Align::Min)),
    );

    let mut scroll = egui::ScrollArea::vertical()
        .id_salt("library-scroll")
        .auto_shrink([false, false])
        // The launcher draws its own 9px scrollbar in Meridian style.
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    if let Some(offset) = pending {
        scroll = scroll.vertical_scroll_offset(offset.max(0.0));
    }

    let output = scroll.show(&mut area_ui, |ui| {
        let start = ui.cursor().min;
        let page_width = ui.available_width();
        let viewport_height = viewport.height();
        let compact = viewport_height < 840.0;

        let wrap_width = page_width.min(WRAP_MAX_WIDTH);
        let wrap_left = (start.x + (page_width - wrap_width) / 2.0).round();
        let content_left = wrap_left + WRAP_PADDING;
        let content_width = wrap_width - 2.0 * WRAP_PADDING;

        let top_pad = if compact { 24.0 } else { 44.0 };
        let mut y = start.y + top_pad;

        y = draw_page_header(ui, content_left, content_width, y, compact, theme);

        let notice = app
            .refresh_notice
            .as_deref()
            .or(app.tray_notice.as_deref())
            .or(app.startup_notice.as_deref());
        if let Some(text) = notice {
            y += if compact { 14.0 } else { 18.0 };
            let bar = if app.refresh_notice.is_some() {
                AMBER
            } else if app.tray_notice.is_some() {
                theme.brand
            } else {
                DANGER
            };
            draw_notice(ui, content_left, y, content_width, text, bar, theme);
            y += 42.0;
        }

        y += if compact { 16.0 } else { 22.0 };

        // Section rule, like the portfolio's `.h`: label above a hairline.
        theme::label(
            ui,
            "Catalog",
            pos2(content_left, y + 7.0),
            theme.faint,
            Align2::LEFT_CENTER,
        );
        theme::label(
            ui,
            "Source · GitHub Releases",
            pos2(content_left + content_width, y + 7.0),
            theme.faint,
            Align2::RIGHT_CENTER,
        );
        let rule_y = y + 26.0;
        theme::hairline_h(ui, content_left, rule_y, content_width, theme.line_strong);
        y = rule_y + if compact { 16.0 } else { 20.0 };

        let content_height = match app.view {
            ViewMode::Grid => {
                grid::draw_grid(ui, content_left, y, content_width, app, theme, actions)
            }
            ViewMode::Table => {
                table::draw_table(ui, content_left, y, content_width, app, theme, actions)
            }
        };

        let total_height = (y - start.y) + content_height + if compact { 20.0 } else { 36.0 };
        ui.allocate_rect(
            Rect::from_min_size(start, vec2(page_width, total_height)),
            Sense::hover(),
        );
        total_height
    });

    let content_height = output.inner.max(output.content_size.y);
    let view_height = viewport.height();
    if content_height > view_height + 0.5 {
        let offset = output.state.clamped_offset().y;
        draw_scrollbar(
            ui,
            viewport,
            content_height,
            view_height,
            offset,
            pending_id,
            theme,
        );
    }
}

/// Custom 9px Meridian scrollbar: 1px gutter hairline, 1px track hairline and
/// a sharp 5px handle. Dragging the handle or clicking the track scrolls the
/// library; the mouse wheel keeps working through egui's ScrollArea.
fn draw_scrollbar(
    ui: &Ui,
    viewport: Rect,
    content_height: f32,
    view_height: f32,
    offset: f32,
    pending_id: Id,
    theme: &Theme,
) {
    let column = Rect::from_min_size(
        pos2(viewport.max.x - SCROLLBAR_WIDTH, viewport.min.y),
        vec2(SCROLLBAR_WIDTH, viewport.height()),
    );
    theme::hairline_v(
        ui,
        column.min.x.round(),
        viewport.min.y,
        viewport.height(),
        theme.line,
    );

    let track_top = viewport.min.y + 8.0;
    let track_bottom = viewport.max.y - 8.0;
    let track_height = (track_bottom - track_top).max(1.0);
    let thumb_height = (view_height * view_height / content_height)
        .clamp(28.0, track_height)
        .min(track_height);
    let max_offset = (content_height - view_height).max(0.0);
    let travel = (track_height - thumb_height).max(0.0);
    let current = offset.clamp(0.0, max_offset);
    let thumb_top = track_top
        + if max_offset > 0.0 {
            travel * (current / max_offset)
        } else {
            0.0
        };

    let track_x = (column.center().x - 0.5).floor();
    theme::hairline_v(ui, track_x, track_top, track_height, theme.line);

    let thumb = Rect::from_min_size(
        pos2((column.center().x - 2.5).floor(), thumb_top.round()),
        vec2(5.0, thumb_height.round().max(1.0)),
    );

    let hit = Rect::from_min_max(
        pos2(column.min.x - 4.0, viewport.min.y),
        pos2(column.max.x, viewport.max.y),
    );
    let response = ui.interact(
        hit,
        Id::unique("library-scrollbar"),
        Sense::click_and_drag(),
    );
    let pointer = ui.input(|input| input.pointer.interact_pos());
    let drag_id = Id::unique("library-scroll-grab");

    let offset_from_thumb_top = |top: f32| -> f32 {
        if travel <= 0.0 || max_offset <= 0.0 {
            0.0
        } else {
            (((top - track_top) / travel) * max_offset).clamp(0.0, max_offset)
        }
    };
    let on_thumb = |y: f32| y >= thumb.min.y - 3.0 && y <= thumb.max.y + 3.0;

    if response.drag_started() {
        if let Some(pos) = pointer {
            let grab = if on_thumb(pos.y) {
                (pos.y - thumb.min.y).clamp(0.0, thumb_height)
            } else {
                thumb_height * 0.5
            };
            ui.ctx().data_mut(|data| data.insert_temp(drag_id, grab));
            let top = (pos.y - grab).clamp(track_top, track_top + travel);
            ui.ctx()
                .data_mut(|data| data.insert_temp(pending_id, offset_from_thumb_top(top)));
        }
    } else if response.dragged() {
        let grab = ui
            .ctx()
            .data(|data| data.get_temp::<f32>(drag_id))
            .unwrap_or(thumb_height * 0.5);
        if let Some(pos) = pointer {
            let top = (pos.y - grab).clamp(track_top, track_top + travel);
            ui.ctx()
                .data_mut(|data| data.insert_temp(pending_id, offset_from_thumb_top(top)));
        }
    } else if response.clicked() {
        if let Some(pos) = pointer {
            if !on_thumb(pos.y) {
                let top = (pos.y - thumb_height * 0.5).clamp(track_top, track_top + travel);
                ui.ctx()
                    .data_mut(|data| data.insert_temp(pending_id, offset_from_thumb_top(top)));
            }
        }
    }

    let active = response.hovered() || response.dragged() || response.is_pointer_button_down_on();
    theme::fill(
        ui,
        thumb,
        if active {
            theme.faint
        } else {
            theme.line_strong
        },
    );

    if response.drag_started() || response.dragged() || response.clicked() {
        ui.ctx().request_repaint();
    }
}

/// Logo block strip copied from the portfolio hero: OpenEmber cluster, Grove
/// square and Stream square, bottom-aligned on a flat 1px baseline.
fn draw_block_strip(ui: &Ui, right: f32, baseline: f32) {
    let cluster_width = 76.0 + 14.0 + 22.0 + 14.0 + 32.0;
    let mut x = (right - cluster_width).round();

    // OpenEmber: amber/orange column, rotated ember square, amber square.
    theme::square(ui, pos2(x, baseline - 28.0), 14.0, AMBER);
    theme::square(ui, pos2(x, baseline - 14.0), 14.0, ORANGE);
    x += 28.0 + 6.0;
    theme::diamond(ui, pos2(x + 10.0, baseline - 10.0), 20.0, EMBER);
    x += 20.0 + 6.0;
    theme::square(ui, pos2(x, baseline - 16.0), 16.0, AMBER);
    x += 16.0 + 14.0;

    // Grove: single green square.
    theme::square(ui, pos2(x, baseline - 22.0), 22.0, GROVE);
    x += 22.0 + 14.0;

    // Stream: large blue square.
    theme::square(ui, pos2(x, baseline - 32.0), 32.0, STREAM);
}

/// Page heading. Returns the y coordinate just below the header block.
fn draw_page_header(ui: &Ui, left: f32, width: f32, top: f32, compact: bool, theme: &Theme) -> f32 {
    let painter = ui.painter().clone();

    theme::label(
        ui,
        "Library · Live releases",
        pos2(left, top + 7.0),
        theme.faint,
        Align2::LEFT_CENTER,
    );

    let h1_size = if compact { 46.0 } else { 56.0 };
    let kicker_gap = if compact { 12.0 } else { 16.0 };
    let heading_top = top + 14.0 + kicker_gap;
    let font = theme::font_semibold(h1_size);

    let part_one = "Three apps. ";
    let part_two = "One place.";
    let galley_one = painter.layout_no_wrap(part_one.to_string(), font.clone(), theme.text);
    let galley_two = painter.layout_no_wrap(part_two.to_string(), font.clone(), theme.faint);
    let heading_height = galley_one.size().y;
    let heading_width = galley_one.size().x + galley_two.size().x;

    // Keep the colour strip only when it fits beside the heading.
    let strip_width = 76.0 + 14.0 + 22.0 + 14.0 + 32.0;
    if heading_width + 28.0 + strip_width <= width {
        let baseline = (heading_top + heading_height - 6.0).round();
        draw_block_strip(ui, left + width, baseline);
    }

    painter.galley(pos2(left, heading_top), galley_one.clone(), theme.text);
    painter.galley(
        pos2(left + galley_one.size().x, heading_top),
        galley_two,
        theme.faint,
    );

    let lede_top = heading_top + heading_height + if compact { 4.0 } else { 6.0 };
    let lede =
        "Download, update and open Stream, Grove and OpenEmber. Releases come straight from GitHub.";
    let lede_font = theme::font_regular(15.0);
    let lede_center = lede_top + 10.0;
    theme::paint_line(
        ui,
        lede,
        pos2(left, lede_center),
        lede_font,
        theme.muted,
        Align2::LEFT_CENTER,
        Some(width),
    );

    lede_top + 21.0
}

fn draw_notice(
    ui: &mut Ui,
    x: f32,
    y: f32,
    width: f32,
    text: &str,
    bar_color: Color32,
    theme: &Theme,
) {
    let rect = Rect::from_min_size(pos2(x, y), vec2(width, 42.0));
    theme::fill(ui, rect, theme.surface);
    theme::stroke_rounded(ui, rect, 0, theme.line_strong, 1.0);
    theme::fill(
        ui,
        Rect::from_min_size(pos2(rect.min.x, rect.min.y), vec2(4.0, rect.height())),
        bar_color,
    );
    theme::paint_line(
        ui,
        &util::one_line(text),
        pos2(rect.min.x + 16.0, rect.center().y),
        theme::font_regular(13.5),
        theme.text,
        Align2::LEFT_CENTER,
        Some(width - 30.0),
    );
    let response = ui.interact(rect, ui.scope_id().with("notice"), Sense::hover());
    if response.hovered() {
        queue_tooltip(ui, rect, text);
    }
}

fn draw_fatal(ui: &mut Ui, rect: Rect, message: &str, theme: &Theme) {
    let wrap_width = rect.width().min(WRAP_MAX_WIDTH);
    let left = (rect.min.x + (rect.width() - wrap_width) / 2.0 + WRAP_PADDING).round();
    let width = wrap_width - 2.0 * WRAP_PADDING;
    let top = rect.min.y + 56.0;

    theme::label(
        ui,
        "Launcher error",
        pos2(left, top + 7.0),
        DANGER,
        Align2::LEFT_CENTER,
    );
    ui.painter().text(
        pos2(left, top + 34.0),
        Align2::LEFT_CENTER,
        "Data folder unavailable.",
        theme::font_semibold(40.0),
        theme.text,
    );
    ui.painter().text(
        pos2(left, top + 86.0),
        Align2::LEFT_CENTER,
        util::one_line(message),
        theme::font_regular(15.0),
        theme.muted,
    );
    ui.painter().text(
        pos2(left, top + 116.0),
        Align2::LEFT_CENTER,
        "Move the launcher to a folder you can write to, then start it again.",
        theme::font_regular(15.0),
        theme.muted,
    );
    theme::hairline_h(ui, left, top + 144.0, width, theme.line_strong);
}

// ---------------------------------------------------------------------------
// Bottom status bar
// ---------------------------------------------------------------------------

/// Monospace caption width for a status-bar value/label pair.
fn status_pair_width(ui: &Ui, left: &str, right: &str) -> f32 {
    let font = theme::label_font();
    theme::tracked_width(
        ui,
        &left.to_uppercase(),
        font.clone(),
        theme::LABEL_TRACKING,
    ) + 6.0
        + theme::tracked_width(ui, &right.to_uppercase(), font, theme::LABEL_TRACKING)
}

/// Draw a value + label pair and return its width. Both use JetBrains Mono
/// Medium 11.5px uppercase with .1em tracking.
fn status_pair(
    ui: &Ui,
    x: f32,
    center_y: f32,
    first: &str,
    second: &str,
    first_color: Color32,
    second_color: Color32,
) -> f32 {
    let first_upper = first.to_uppercase();
    let second_upper = second.to_uppercase();
    let font = theme::label_font();
    let first_width = theme::tracked_width(ui, &first_upper, font.clone(), theme::LABEL_TRACKING);
    let second_width = theme::tracked_width(ui, &second_upper, font.clone(), theme::LABEL_TRACKING);
    theme::paint_tracked(
        ui,
        &first_upper,
        pos2(x, center_y),
        font.clone(),
        first_color,
        theme::LABEL_TRACKING,
        Align2::LEFT_CENTER,
    );
    theme::paint_tracked(
        ui,
        &second_upper,
        pos2(x + first_width + 6.0, center_y),
        font,
        second_color,
        theme::LABEL_TRACKING,
        Align2::LEFT_CENTER,
    );
    first_width + 6.0 + second_width
}

fn draw_status_bar(ui: &Ui, rect: Rect, app: &LauncherApp, theme: &Theme) {
    theme::fill(ui, rect, theme.bg);
    theme::hairline_h(ui, rect.min.x, rect.min.y, rect.width(), theme.line);

    let (content_left, content_right) = wrap_edges(rect);
    let center_y = rect.center().y.round();
    let summary = app.summary();

    // Separator: a short 1px vertical hairline, never a round dot.
    let separator_gap = 12.0;
    let separator_span = separator_gap * 2.0 + 1.0;
    let draw_separator = |x: f32| {
        theme::hairline_v(ui, x.round(), center_y - 5.0, 10.0, theme.line_strong);
    };

    let updates_label = if summary.updates == 1 {
        "Update available"
    } else {
        "Updates available"
    };
    let last_check_value = match app.last_checked {
        Some(time) => util::relative_time(time, app.now()),
        None => "Never".to_string(),
    };

    // Left group: app count, installed count, updates available, and after
    // an Update all run the number updated and skipped.
    let mut left_segments = vec![
        (format!("{:02}", summary.apps), "Apps".to_string()),
        (format!("{:02}", summary.installed), "Installed".to_string()),
        (format!("{:02}", summary.updates), updates_label.to_string()),
    ];
    if let Some(report) = app.update_all_report {
        left_segments.push((format!("{:02}", report.updated), "Updated".to_string()));
        left_segments.push((format!("{:02}", report.skipped), "Skipped".to_string()));
    }
    let mut x = content_left;
    for (index, (value, label)) in left_segments.iter().enumerate() {
        x += status_pair(ui, x, center_y, value, label, theme.text, theme.faint);
        if index + 1 < left_segments.len() {
            draw_separator(x + separator_gap);
            x += separator_span;
        }
    }
    let left_end = x;

    // Right group: last check time and the launcher's own version.
    let right_segments = [
        ("Last check".to_string(), last_check_value),
        ("Launcher".to_string(), format!("v{APP_VERSION}")),
    ];
    let right_width: f32 = right_segments
        .iter()
        .map(|(label, value)| status_pair_width(ui, label, value))
        .sum::<f32>()
        + separator_span * (right_segments.len() as f32 - 1.0);
    let mut rx = (content_right - right_width).max(left_end + 18.0);

    for (index, (label, value)) in right_segments.iter().enumerate() {
        rx += status_pair(ui, rx, center_y, label, value, theme.faint, theme.muted);
        if index + 1 < right_segments.len() {
            draw_separator(rx + separator_gap);
            rx += separator_span;
        }
    }
}

// ---------------------------------------------------------------------------
// Remove confirmation
// ---------------------------------------------------------------------------

fn wrap_lines(
    ui: &Ui,
    text: &str,
    font: egui::FontId,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    ui.painter().layout(text.to_string(), font, color, width)
}

fn draw_remove_modal(
    ui: &mut Ui,
    full: Rect,
    app_id: AppId,
    app: &LauncherApp,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) {
    let ctx = ui.ctx().clone();
    let view = app.app_view(app_id);
    let installed = view
        .installed
        .as_ref()
        .map(Version::tag)
        .unwrap_or_else(|| "the installed version".to_string());
    let folder = app
        .paths
        .as_ref()
        .map(|paths| paths.app_dir(app_id).display().to_string())
        .unwrap_or_else(|| format!(r"Apps\{}", app_id.key()));

    egui::Area::new(Id::unique("remove-confirm-area"))
        .order(egui::Order::Foreground)
        .fixed_pos(full.min)
        .show(&ctx, |ui| {
            let (scrim_rect, _) = ui.allocate_exact_size(full.size(), Sense::click());
            let painter = ui.painter().clone();
            painter.rect_filled(full, 0.0, theme.scrim());

            let dialog_width = 460.0_f32.min(full.width() - 40.0);
            let dialog_height = 286.0;
            let dialog = Rect::from_center_size(full.center(), vec2(dialog_width, dialog_height));

            // Crisp flat dialog: solid surface, 1px line-strong border, 8px radius.
            painter.rect_filled(dialog, CornerRadius::same(theme::RADIUS_MD), theme.surface);
            painter.rect_stroke(
                dialog,
                CornerRadius::same(theme::RADIUS_MD),
                Stroke::new(1.0, theme.line_strong),
                egui::StrokeKind::Inside,
            );

            // Thin danger bar at the left edge, like the site's alert `.ico`.
            theme::fill(
                ui,
                Rect::from_min_size(
                    pos2(dialog.min.x + 8.0, dialog.min.y + 26.0),
                    vec2(4.0, 36.0),
                ),
                DANGER,
            );

            let pad = 28.0;
            let left = dialog.min.x + pad;
            let content_width = dialog.width() - 2.0 * pad;

            theme::label(
                ui,
                "Remove app",
                pos2(left, dialog.min.y + 26.0),
                theme.faint,
                Align2::LEFT_CENTER,
            );
            painter.text(
                pos2(left, dialog.min.y + 56.0),
                Align2::LEFT_CENTER,
                format!("Remove {}?", app_id.name()),
                theme::font_semibold(25.0),
                theme.text,
            );

            let body = format!(
                "This deletes {} ({}) and its install folder. Nothing outside that folder is touched.",
                app_id.name(),
                installed
            );
            let body_galley = wrap_lines(
                ui,
                &body,
                theme::font_regular(14.5),
                theme.muted,
                content_width,
            );
            painter.galley(pos2(left, dialog.min.y + 82.0), body_galley, theme.muted);

            // Folder box: quiet bg, hairline, mono path clipped with ellipsis.
            let folder_rect = Rect::from_min_size(
                pos2(left, dialog.min.y + 140.0),
                vec2(content_width, 42.0),
            );
            theme::fill(ui, folder_rect, theme.bg);
            theme::stroke_rounded(ui, folder_rect, theme::RADIUS_SM, theme.line, 1.0);
            theme::label(
                ui,
                "Folder",
                pos2(folder_rect.min.x + 12.0, folder_rect.center().y),
                theme.faint,
                Align2::LEFT_CENTER,
            );
            let folder_text_x =
                folder_rect.min.x + 12.0 + theme::label_width(ui, "Folder") + 12.0;
            let folder_max = folder_rect.max.x - 12.0 - folder_text_x;
            let folder_shown = theme::ellipsize(
                ui,
                &folder,
                &theme::font_mono(11.5),
                folder_max.max(40.0),
            );
            painter.text(
                pos2(folder_rect.max.x - 12.0, folder_rect.center().y),
                Align2::RIGHT_CENTER,
                &folder_shown,
                theme::font_mono(11.5),
                theme.text,
            );
            if folder_shown != folder {
                let response = ui.interact(
                    folder_rect,
                    ui.scope_id().with("remove-folder"),
                    Sense::hover(),
                );
                if response.hovered() {
                    queue_tooltip(ui, folder_rect, folder.clone());
                }
            }

            // Icon button close, top-right, with a drawn cross and a 2px lip.
            let close_rect = Rect::from_min_size(
                pos2(dialog.max.x - 16.0 - 34.0, dialog.min.y + 16.0),
                vec2(34.0, 34.0),
            );
            let close_response = icon_button_at(ui, close_rect, "modal-close", "×", true, theme);
            if close_response.hovered() {
                queue_tooltip(ui, close_rect, "Close");
            }
            if close_response.clicked() {
                actions.push(UiAction::CloseModal);
            }

            // Footer: hairline divider, then ghost Cancel and primary Remove.
            let remove_label = format!("Remove {}", app_id.name());
            let remove_width = button_width(ui, &remove_label, ButtonSize::Regular);
            let cancel_width = button_width(ui, "Cancel", ButtonSize::Regular);
            let button_y = dialog.max.y - pad - ButtonSize::Regular.height();
            theme::hairline_h(
                ui,
                dialog.min.x + 1.0,
                button_y - 16.0,
                dialog.width() - 2.0,
                theme.line,
            );
            let remove_rect = Rect::from_min_size(
                pos2(dialog.max.x - pad - remove_width, button_y),
                vec2(remove_width, ButtonSize::Regular.height()),
            );
            let cancel_rect = Rect::from_min_size(
                pos2(remove_rect.left() - 8.0 - cancel_width, button_y),
                vec2(cancel_width, ButtonSize::Regular.height()),
            );

            let cancel_response = button_at(
                ui,
                cancel_rect,
                "modal-cancel",
                "Cancel",
                ButtonKind::Ghost,
                ButtonSize::Regular,
                true,
                theme,
            );
            if cancel_response.clicked() {
                actions.push(UiAction::CloseModal);
            }
            let remove_response = button_at(
                ui,
                remove_rect,
                "modal-remove",
                &remove_label,
                ButtonKind::Primary,
                ButtonSize::Regular,
                true,
                theme,
            );
            if remove_response.clicked() {
                actions.push(UiAction::ConfirmRemove);
            }

            // Clicking the scrim closes; clicks inside the dialog body do not.
            let pointer_clicked_outside = ui.input(|input| {
                input.pointer.primary_clicked()
                    && input
                        .pointer
                        .interact_pos()
                        .map(|pos| scrim_rect.contains(pos) && !dialog.contains(pos))
                        .unwrap_or(false)
            });
            if pointer_clicked_outside || ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                actions.push(UiAction::CloseModal);
            }
        });
}

// ---------------------------------------------------------------------------
// About dialog
// ---------------------------------------------------------------------------

fn draw_about_modal(
    ui: &mut Ui,
    full: Rect,
    app: &LauncherApp,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) {
    let ctx = ui.ctx().clone();
    egui::Area::new(Id::unique("about-area"))
        .order(egui::Order::Foreground)
        .fixed_pos(full.min)
        .show(&ctx, |ui| {
            let (scrim_rect, _) = ui.allocate_exact_size(full.size(), Sense::click());
            let painter = ui.painter().clone();
            painter.rect_filled(full, 0.0, theme.scrim());

            let job = app.launcher_job_view();
            let show_update = app.launcher_update.is_some()
                || job.is_some()
                || app.launcher_notice.is_some()
                || app.launcher_staged;
            let dialog_width = 500.0_f32.min(full.width() - 40.0);
            let dialog_height = if show_update { 480.0 } else { 356.0 };
            let dialog = Rect::from_center_size(full.center(), vec2(dialog_width, dialog_height));
            let radius = CornerRadius::same(theme::RADIUS_MD);
            painter.rect_filled(dialog, radius, theme.surface);
            painter.rect_stroke(
                dialog,
                radius,
                Stroke::new(1.0, theme.line_strong),
                egui::StrokeKind::Inside,
            );

            let pad = 28.0;
            let left = dialog.min.x + pad;
            let right = dialog.max.x - pad;
            let content_width = dialog.width() - 2.0 * pad;
            let top = dialog.min.y;

            theme::label(
                ui,
                "About · Meridian",
                pos2(left, top + 28.0),
                theme.faint,
                Align2::LEFT_CENTER,
            );
            painter.text(
                pos2(left, top + 58.0),
                Align2::LEFT_CENTER,
                "opp Launcher",
                theme::font_semibold(25.0),
                theme.text,
            );
            theme::paint_figure(
                ui,
                &format!("v{APP_VERSION}"),
                pos2(left, top + 88.0),
                theme.faint,
                Align2::LEFT_CENTER,
            );

            // Three sharp 10px accent squares: the three apps in this launcher.
            let sq = 10.0;
            let sq_gap = 8.0;
            let markers = [EMBER, GROVE, STREAM];
            for (index, color) in markers.iter().enumerate() {
                let x = right - sq - index as f32 * (sq + sq_gap);
                theme::square(ui, pos2(x, top + 88.0 - sq / 2.0), sq, *color);
            }

            let body = "Downloads, updates and opens Stream, Grove and OpenEmber. Releases come straight from GitHub.";
            let body_galley = wrap_lines(
                ui,
                body,
                theme::font_regular(14.5),
                theme.muted,
                content_width,
            );
            painter.galley(pos2(left, top + 110.0), body_galley, theme.muted);

            // Content divider.
            theme::hairline_h(
                ui,
                left,
                top + 164.0,
                content_width,
                theme.line_strong,
            );

            let rows = [
                ("Studio", "opencode"),
                ("Data folder", r"%LOCALAPPDATA%\opencode"),
                ("Releases", "github.com/opencodepers"),
                ("Design system", "Meridian"),
            ];
            for (index, (key, value)) in rows.iter().enumerate() {
                let row_y = top + 184.0 + index as f32 * 25.0;
                theme::label(
                    ui,
                    key,
                    pos2(left, row_y),
                    theme.faint,
                    Align2::LEFT_CENTER,
                );
                theme::paint_figure(ui, value, pos2(right, row_y), theme.text, Align2::RIGHT_CENTER);
            }

            // Launcher self-update block: shown when GitHub has a newer
            // release, while it downloads, and with the result line.
            if show_update {
                theme::hairline_h(ui, left, top + 278.0, content_width, theme.line_strong);
                theme::label(
                    ui,
                    "Launcher update",
                    pos2(left, top + 300.0),
                    theme.faint,
                    Align2::LEFT_CENTER,
                );
                let current = LauncherApp::current_launcher_version().tag();
                let version_text = match &app.launcher_update {
                    Some(update) => format!("{current} → {}", update.label()),
                    None => current,
                };
                theme::paint_figure(
                    ui,
                    &version_text,
                    pos2(right, top + 300.0),
                    theme.text,
                    Align2::RIGHT_CENTER,
                );

                if let Some(job) = &job {
                    let bar = Rect::from_min_size(
                        pos2(left, top + 370.0),
                        vec2(content_width, 4.0),
                    );
                    progress_bar(ui, bar, job.fraction(), theme.brand, theme);
                    painter.text(
                        pos2(left, top + 388.0),
                        Align2::LEFT_CENTER,
                        format!("Downloading launcher {}%", job.percent()),
                        theme::font_regular(13.0),
                        theme.text,
                    );
                } else {
                    let label = "Update launcher";
                    let update_width = button_width(ui, label, ButtonSize::Regular);
                    let update_rect = Rect::from_min_size(
                        pos2(left, top + 316.0),
                        vec2(update_width, ButtonSize::Regular.height()),
                    );
                    let enabled = app.launcher_update.is_some() && !app.launcher_staged;
                    let update_response = button_at(
                        ui,
                        update_rect,
                        "about-update-launcher",
                        label,
                        ButtonKind::Primary,
                        ButtonSize::Regular,
                        enabled,
                        theme,
                    );
                    if update_response.clicked() {
                        actions.push(UiAction::InstallLauncherUpdate);
                    }
                    if let Some(notice) = &app.launcher_notice {
                        let color = if app.launcher_staged {
                            SUCCESS
                        } else {
                            DANGER
                        };
                        theme::paint_line(
                            ui,
                            &util::one_line(notice),
                            pos2(left, top + 374.0),
                            theme::font_regular(13.5),
                            color,
                            Align2::LEFT_CENTER,
                            Some(content_width),
                        );
                    }
                }
            }

            // Icon button close, top-right, with a drawn cross and a 2px lip.
            let close_rect = Rect::from_min_size(
                pos2(dialog.max.x - 16.0 - 34.0, dialog.min.y + 16.0),
                vec2(34.0, 34.0),
            );
            let close_response = icon_button_at(ui, close_rect, "about-close", "×", true, theme);
            if close_response.hovered() {
                queue_tooltip(ui, close_rect, "Close");
            }
            if close_response.clicked() {
                actions.push(UiAction::CloseAbout);
            }

            // Footer divider and one primary Close button.
            let button_y = dialog.max.y - 20.0 - ButtonSize::Regular.height();
            theme::hairline_h(
                ui,
                dialog.min.x + 1.0,
                button_y - 14.0,
                dialog.width() - 2.0,
                theme.line,
            );
            let close_width = button_width(ui, "Close", ButtonSize::Regular);
            let done_rect = Rect::from_min_size(
                pos2(right - close_width, button_y),
                vec2(close_width, ButtonSize::Regular.height()),
            );
            let done_response = button_at(
                ui,
                done_rect,
                "about-done",
                "Close",
                ButtonKind::Primary,
                ButtonSize::Regular,
                true,
                theme,
            );
            if done_response.clicked() {
                actions.push(UiAction::CloseAbout);
            }

            let pointer_clicked_outside = ui.input(|input| {
                input.pointer.primary_clicked()
                    && input
                        .pointer
                        .interact_pos()
                        .map(|pos| scrim_rect.contains(pos) && !dialog.contains(pos))
                        .unwrap_or(false)
            });
            if pointer_clicked_outside || ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                actions.push(UiAction::CloseAbout);
            }
        });
}

// ---------------------------------------------------------------------------
// Clear downloads confirmation (asks once before anything is deleted)
// ---------------------------------------------------------------------------

fn draw_clear_downloads_modal(
    ui: &mut Ui,
    full: Rect,
    app: &LauncherApp,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) {
    let Some(prompt) = app.clear_downloads_prompt.clone() else {
        return;
    };
    let ctx = ui.ctx().clone();
    egui::Area::new(Id::unique("clear-downloads-area"))
        .order(egui::Order::Foreground)
        .fixed_pos(full.min)
        .show(&ctx, |ui| {
            let (scrim_rect, _) = ui.allocate_exact_size(full.size(), Sense::click());
            let painter = ui.painter().clone();
            painter.rect_filled(full, 0.0, theme.scrim());

            let dialog_width = 500.0_f32.min(full.width() - 40.0);
            let dialog_height = 300.0;
            let dialog = Rect::from_center_size(full.center(), vec2(dialog_width, dialog_height));
            let radius = CornerRadius::same(theme::RADIUS_MD);
            painter.rect_filled(dialog, radius, theme.surface);
            painter.rect_stroke(
                dialog,
                radius,
                Stroke::new(1.0, theme.line_strong),
                egui::StrokeKind::Inside,
            );

            // Amber bar at the left edge, like the site alert block.
            theme::fill(
                ui,
                Rect::from_min_size(
                    pos2(dialog.min.x + 8.0, dialog.min.y + 26.0),
                    vec2(4.0, 36.0),
                ),
                AMBER,
            );

            let pad = 28.0;
            let left = dialog.min.x + pad;
            let content_width = dialog.width() - 2.0 * pad;

            theme::label(
                ui,
                "Storage · Downloads",
                pos2(left, dialog.min.y + 26.0),
                theme.faint,
                Align2::LEFT_CENTER,
            );
            painter.text(
                pos2(left, dialog.min.y + 56.0),
                Align2::LEFT_CENTER,
                "Clear downloads?",
                theme::font_semibold(25.0),
                theme.text,
            );

            let body = if prompt.files == 0 {
                "The downloads folder is empty. Nothing will be deleted.".to_string()
            } else if prompt.files == 1 {
                format!(
                    "This deletes 1 file ({}) from the downloads folder. Installed apps and settings are not touched.",
                    util::format_bytes(prompt.bytes)
                )
            } else {
                format!(
                    "This deletes {} files ({}) from the downloads folder. Installed apps and settings are not touched.",
                    prompt.files,
                    util::format_bytes(prompt.bytes)
                )
            };
            let body_galley = wrap_lines(
                ui,
                &body,
                theme::font_regular(14.5),
                theme.muted,
                content_width,
            );
            painter.galley(
                pos2(left, dialog.min.y + 82.0),
                body_galley,
                theme.muted,
            );

            // Folder box: quiet bg, hairline, mono path clipped with ellipsis.
            let folder_rect = Rect::from_min_size(
                pos2(left, dialog.min.y + 148.0),
                vec2(content_width, 42.0),
            );
            theme::fill(ui, folder_rect, theme.bg);
            theme::stroke_rounded(ui, folder_rect, theme::RADIUS_SM, theme.line, 1.0);
            theme::label(
                ui,
                "Folder",
                pos2(folder_rect.min.x + 12.0, folder_rect.center().y),
                theme.faint,
                Align2::LEFT_CENTER,
            );
            let folder_text_x =
                folder_rect.min.x + 12.0 + theme::label_width(ui, "Folder") + 12.0;
            let folder_max = folder_rect.max.x - 12.0 - folder_text_x;
            let folder_shown = theme::ellipsize(
                ui,
                &prompt.folder,
                &theme::font_mono(11.5),
                folder_max.max(40.0),
            );
            painter.text(
                pos2(folder_rect.max.x - 12.0, folder_rect.center().y),
                Align2::RIGHT_CENTER,
                &folder_shown,
                theme::font_mono(11.5),
                theme.text,
            );
            if folder_shown != prompt.folder {
                let response = ui.interact(
                    folder_rect,
                    ui.scope_id().with("clear-downloads-folder"),
                    Sense::hover(),
                );
                if response.hovered() {
                    queue_tooltip(ui, folder_rect, prompt.folder.clone());
                }
            }

            // Icon button close, top-right.
            let close_rect = Rect::from_min_size(
                pos2(dialog.max.x - 16.0 - 34.0, dialog.min.y + 16.0),
                vec2(34.0, 34.0),
            );
            let close_response = icon_button_at(
                ui,
                close_rect,
                "clear-downloads-close",
                "×",
                true,
                theme,
            );
            if close_response.hovered() {
                queue_tooltip(ui, close_rect, "Cancel");
            }
            if close_response.clicked() {
                actions.push(UiAction::CancelClearDownloads);
            }

            // Footer: hairline divider, then ghost Cancel and primary Clear downloads.
            let clear_label = "Clear downloads";
            let clear_w = button_width(ui, clear_label, ButtonSize::Regular);
            let cancel_w = button_width(ui, "Cancel", ButtonSize::Regular);
            let button_y = dialog.max.y - 20.0 - ButtonSize::Regular.height();
            theme::hairline_h(
                ui,
                dialog.min.x + 1.0,
                button_y - 14.0,
                dialog.width() - 2.0,
                theme.line,
            );
            let clear_rect = Rect::from_min_size(
                pos2(dialog.max.x - 20.0 - clear_w, button_y),
                vec2(clear_w, ButtonSize::Regular.height()),
            );
            let cancel_rect = Rect::from_min_size(
                pos2(clear_rect.left() - 8.0 - cancel_w, button_y),
                vec2(cancel_w, ButtonSize::Regular.height()),
            );
            let cancel_response = button_at(
                ui,
                cancel_rect,
                "clear-downloads-cancel",
                "Cancel",
                ButtonKind::Ghost,
                ButtonSize::Regular,
                true,
                theme,
            );
            if cancel_response.clicked() {
                actions.push(UiAction::CancelClearDownloads);
            }
            let clear_response = button_at(
                ui,
                clear_rect,
                "clear-downloads-confirm",
                clear_label,
                ButtonKind::Primary,
                ButtonSize::Regular,
                true,
                theme,
            );
            if clear_response.clicked() {
                actions.push(UiAction::ConfirmClearDownloads);
            }

            let pointer_clicked_outside = ui.input(|input| {
                input.pointer.primary_clicked()
                    && input
                        .pointer
                        .interact_pos()
                        .map(|pos| scrim_rect.contains(pos) && !dialog.contains(pos))
                        .unwrap_or(false)
            });
            if pointer_clicked_outside || ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                actions.push(UiAction::CancelClearDownloads);
            }
        });
}

// ---------------------------------------------------------------------------
// Tray preview (demo/screenshot only: the real tray menu is a native Windows
// popup and the notification area is drawn by Windows, not by the launcher)
// ---------------------------------------------------------------------------

/// Paint the launcher's own icon into `rect`, from the same RGBA pixels that
/// the Windows tray icon and the window icon use.
fn paint_app_icon(ui: &Ui, rect: Rect) {
    let ctx = ui.ctx().clone();
    let key = Id::unique("opp-launcher-icon-texture");
    let texture = match ctx.data(|data| data.get_temp::<egui::TextureHandle>(key)) {
        Some(texture) => texture,
        None => {
            let (rgba, width, height) = crate::icon::icon_rgba(crate::icon::WINDOW_ICON_SIZE);
            let image =
                egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &rgba);
            let texture =
                ctx.load_texture("opp-launcher-icon", image, egui::TextureOptions::LINEAR);
            ctx.data_mut(|data| data.insert_temp(key, texture.clone()));
            texture
        }
    };
    ui.painter().image(
        texture.id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

/// In-window preview of the tray behaviour on Windows: the tray menu
/// (Show, Check for updates, Settings, Quit) and one line for each
/// interaction.
fn draw_tray_preview(ui: &Ui, full: Rect, theme: &Theme) {
    let painter = ui.painter().clone();
    painter.rect_filled(
        full,
        0.0,
        Color32::from_rgba_unmultiplied(0x0B, 0x0B, 0x0C, 0xC4),
    );

    let card_w = 860.0_f32.min(full.width() - 64.0);
    let card_h = 500.0_f32.min(full.height() - 64.0);
    let card = Rect::from_center_size(full.center(), vec2(card_w, card_h));
    let radius = CornerRadius::same(theme::RADIUS_MD);
    painter.rect_filled(card, radius, theme.surface);
    painter.rect_stroke(
        card,
        radius,
        Stroke::new(1.0, theme.line_strong),
        egui::StrokeKind::Inside,
    );

    let pad = 36.0;
    let left = card.min.x + pad;
    let right = card.max.x - pad;
    let top = card.min.y + pad;

    // Left column: heading and the behaviour rules.
    let left_w = 430.0_f32.min(card_w - 2.0 * pad - 282.0);
    theme::label(
        ui,
        "Tray icon · Windows",
        pos2(left, top + 8.0),
        theme.faint,
        Align2::LEFT_CENTER,
    );
    painter.text(
        pos2(left, top + 44.0),
        Align2::LEFT_CENTER,
        "Runs in the tray.",
        theme::font_semibold(32.0),
        theme.text,
    );
    let intro = "While opp Launcher runs, its own icon sits in the notification area. The window can hide; the launcher keeps working.";
    let intro_galley = wrap_lines(ui, intro, theme::font_regular(14.5), theme.muted, left_w);
    painter.galley(pos2(left, top + 74.0), intro_galley, theme.muted);

    let rows: [(&str, &str); 6] = [
        ("Left click", "Show or hide the window."),
        (
            "Right click",
            "Open the tray menu: Show, Check for updates, Settings, Quit.",
        ),
        (
            "Close (X)",
            "Hide to the tray; the first hide says it is still running.",
        ),
        ("Settings", "Show the window and open the Settings screen."),
        ("Quit", "Exit for real, from the tray menu."),
        (
            "No tray",
            "Normal window close, plus one line in launcher.log.",
        ),
    ];
    let mut y = top + 142.0;
    for (index, (key, value)) in rows.iter().enumerate() {
        if index > 0 {
            theme::hairline_h(ui, left, y - 9.0, left_w, theme.line);
        }
        theme::label(
            ui,
            key,
            pos2(left, y + 8.0),
            theme.faint,
            Align2::LEFT_CENTER,
        );
        theme::paint_line(
            ui,
            value,
            pos2(left, y + 27.0),
            theme::font_regular(14.0),
            theme.text,
            Align2::LEFT_CENTER,
            Some(left_w),
        );
        y += 50.0;
    }

    // Right column: the tray menu itself, with a header that shows the app's
    // own icon, then the icon at its tray size.
    let menu_w = 250.0;
    let menu_x = right - menu_w;
    theme::label(
        ui,
        "Tray menu preview",
        pos2(menu_x, top + 8.0),
        theme.faint,
        Align2::LEFT_CENTER,
    );
    let caption =
        "Right click the tray icon. The real menu is a native Windows popup; these are its items.";
    let caption_galley = wrap_lines(ui, caption, theme::font_regular(12.5), theme.muted, menu_w);
    painter.galley(pos2(menu_x, top + 24.0), caption_galley, theme.muted);

    let header_h = 58.0;
    let row_h = 34.0;
    let menu_top = top + 86.0;
    let panel = Rect::from_min_size(
        pos2(menu_x, menu_top),
        vec2(
            menu_w,
            header_h + 1.0 + 6.0 + row_h * 3.0 + 14.0 + row_h + 6.0,
        ),
    );
    painter.rect_filled(panel, CornerRadius::same(theme::RADIUS_SM), theme.surface2);
    painter.rect_stroke(
        panel,
        CornerRadius::same(theme::RADIUS_SM),
        Stroke::new(1.0, theme.line_strong),
        egui::StrokeKind::Inside,
    );

    // Header: icon + name + state.
    paint_app_icon(
        ui,
        Rect::from_min_size(
            pos2(panel.min.x + 14.0, panel.min.y + 15.0),
            vec2(28.0, 28.0),
        ),
    );
    painter.text(
        pos2(panel.min.x + 52.0, panel.min.y + 24.0),
        Align2::LEFT_CENTER,
        "opp Launcher",
        theme::font_medium(14.0),
        theme.text,
    );
    theme::paint_tracked(
        ui,
        "RUNNING IN TRAY",
        pos2(panel.min.x + 52.0, panel.min.y + 41.0),
        theme::font_mono_medium(9.5),
        theme.faint,
        0.9,
        Align2::LEFT_CENTER,
    );
    theme::hairline_h(
        ui,
        panel.min.x + 1.0,
        panel.min.y + header_h,
        panel.width() - 2.0,
        theme.line_strong,
    );

    let item_font = theme::font_medium(13.5);
    let item_x = panel.min.x + 6.0;
    let item_w = panel.width() - 12.0;
    let mut item_y = panel.min.y + header_h + 1.0 + 6.0;

    // Show: the highlighted (hover) item.
    let show_rect = Rect::from_min_size(pos2(item_x, item_y), vec2(item_w, row_h));
    theme::fill_rounded(ui, show_rect, theme::RADIUS_SM, theme.surface3);
    theme::stroke_rounded(ui, show_rect, theme::RADIUS_SM, theme.line_strong, 1.0);
    painter.text(
        pos2(item_x + 12.0, show_rect.center().y),
        Align2::LEFT_CENTER,
        TrayAction::Show.label(),
        item_font.clone(),
        theme.text,
    );
    item_y += row_h;

    // Check for updates.
    let check_rect = Rect::from_min_size(pos2(item_x, item_y), vec2(item_w, row_h));
    painter.text(
        pos2(item_x + 12.0, check_rect.center().y),
        Align2::LEFT_CENTER,
        TrayAction::CheckForUpdates.label(),
        item_font.clone(),
        theme.text,
    );
    item_y += row_h;

    // Settings.
    let settings_rect = Rect::from_min_size(pos2(item_x, item_y), vec2(item_w, row_h));
    painter.text(
        pos2(item_x + 12.0, settings_rect.center().y),
        Align2::LEFT_CENTER,
        TrayAction::Settings.label(),
        item_font.clone(),
        theme.text,
    );
    item_y += row_h + 6.0;

    // Separator, then Quit.
    theme::hairline_h(
        ui,
        panel.min.x + 8.0,
        item_y,
        panel.width() - 16.0,
        theme.line,
    );
    item_y += 7.0;
    let quit_rect = Rect::from_min_size(pos2(item_x, item_y), vec2(item_w, row_h));
    painter.text(
        pos2(item_x + 12.0, quit_rect.center().y),
        Align2::LEFT_CENTER,
        TrayAction::Quit.label(),
        item_font,
        theme.text,
    );

    // The app's own icon at tray size, with a note that it is not stock art.
    let icon_top = panel.max.y + 26.0;
    theme::label(
        ui,
        "Tray icon",
        pos2(menu_x, icon_top),
        theme.faint,
        Align2::LEFT_CENTER,
    );
    paint_app_icon(
        ui,
        Rect::from_min_size(pos2(menu_x, icon_top + 14.0), vec2(32.0, 32.0)),
    );
    painter.text(
        pos2(menu_x + 46.0, icon_top + 23.0),
        Align2::LEFT_CENTER,
        "opp Launcher's own icon",
        theme::font_medium(13.5),
        theme.text,
    );
    let icon_note = "The Meridian mark on a dark tile. The tray and the window use these pixels.";
    let note_galley = wrap_lines(
        ui,
        icon_note,
        theme::font_regular(12.0),
        theme.muted,
        menu_w - 46.0,
    );
    painter.galley(
        pos2(menu_x + 46.0, icon_top + 33.0),
        note_galley,
        theme.muted,
    );
}
