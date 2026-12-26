//! Settings screen: Updates, Tray, Startup, Appearance and Storage.
//!
//! Drawn with the same Meridian rules as the rest of the launcher: flat
//! surfaces, 1px hairlines, mono uppercase section labels, mechanical buttons
//! and toggles, no native widgets. Every change is sent as a [`UiAction`] and
//! saved by the app after the frame.

use eframe::egui::{
    self, pos2, vec2, Align2, CornerRadius, Id, Layout, Rect, Sense, Stroke, Ui, UiBuilder,
};

use crate::app::{LauncherApp, NoticeTone, UiAction};
use crate::settings::{interval_label, Density, ThemeChoice, INTERVAL_OPTIONS_MINUTES};
use crate::startup;
use crate::theme::{self, Theme, DANGER, SUCCESS, WRAP_MAX_WIDTH, WRAP_PADDING};
use crate::util;

use super::queue_tooltip;
use super::widgets::{
    button_at, button_width, segmented_at, segmented_width, toggle_at, ButtonKind, ButtonSize,
    SEGMENT_HEIGHT, TOGGLE_H, TOGGLE_W,
};

const CARD_PAD_X: f32 = 18.0;
const CARD_PAD_TOP: f32 = 15.0;
const CARD_PAD_BOTTOM: f32 = 14.0;
/// Height of the section label strip at the top of each card.
const CARD_HEADER: f32 = 25.0;
const CARD_GAP: f32 = 12.0;
const COLUMN_GAP: f32 = 20.0;
/// Width at which the cards split into two columns.
const TWO_COLUMN_MIN: f32 = 960.0;
const ROW_TOGGLE: f32 = 50.0;
const ROW_PLAIN: f32 = 46.0;
const ROW_QUIT: f32 = 46.0;
const CHIP_GAP: f32 = 6.0;
const COMMAND_BOX_H: f32 = 62.0;

const UPDATES_H: f32 =
    CARD_PAD_TOP + CARD_HEADER + ROW_PLAIN + 1.0 + ROW_TOGGLE + 1.0 + ROW_PLAIN + CARD_PAD_BOTTOM;
const TRAY_H: f32 = CARD_PAD_TOP
    + CARD_HEADER
    + ROW_TOGGLE
    + 1.0
    + ROW_TOGGLE
    + 1.0
    + ROW_TOGGLE
    + 1.0
    + ROW_QUIT
    + CARD_PAD_BOTTOM;
const APPEARANCE_H: f32 =
    CARD_PAD_TOP + CARD_HEADER + ROW_PLAIN + 1.0 + ROW_PLAIN + CARD_PAD_BOTTOM;
/// Small button face (34) plus the 2px lip.
const SMALL_BUTTON_H: f32 = 34.0 + 2.0;
const PATH_ROW_H: f32 = 38.0;
const STORAGE_H: f32 =
    CARD_PAD_TOP + CARD_HEADER + PATH_ROW_H + PATH_ROW_H + 8.0 + SMALL_BUTTON_H + CARD_PAD_BOTTOM;
const ABOUT_H: f32 = CARD_PAD_TOP + CARD_HEADER + 52.0 + CARD_PAD_BOTTOM;

fn startup_height(command_shown: bool) -> f32 {
    CARD_PAD_TOP
        + CARD_HEADER
        + ROW_TOGGLE
        + if command_shown {
            8.0 + COMMAND_BOX_H
        } else {
            0.0
        }
        + CARD_PAD_BOTTOM
}

/// The Settings screen replaces the library between the top bar and the
/// status bar. It scrolls with the same custom 9px rail when the window is
/// small.
pub fn draw_settings(
    ui: &mut Ui,
    viewport: Rect,
    app: &LauncherApp,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) {
    let pending_id = Id::unique("settings-scroll-request");
    let pending: Option<f32> = ui
        .ctx()
        .data_mut(|data| data.remove_temp::<f32>(pending_id));

    let mut area_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(viewport)
            .layout(Layout::top_down(egui::Align::Min)),
    );
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt("settings-scroll")
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    if let Some(offset) = pending {
        scroll = scroll.vertical_scroll_offset(offset.max(0.0));
    }

    let output = scroll.show(&mut area_ui, |ui| {
        let start = ui.cursor().min;
        let page_width = ui.available_width();
        let wrap_width = page_width.min(WRAP_MAX_WIDTH);
        let wrap_left = (start.x + (page_width - wrap_width) / 2.0).round();
        let left = wrap_left + WRAP_PADDING;
        let width = wrap_width - 2.0 * WRAP_PADDING;

        let mut y = start.y + 20.0;

        // Header: label, big heading and one-line lede, plus the shortcut.
        theme::label(
            ui,
            "Settings · opp Launcher",
            pos2(left, y + 7.0),
            theme.faint,
            Align2::LEFT_CENTER,
        );
        theme::paint_figure(
            ui,
            "CTRL + ,",
            pos2(left + width, y + 7.0),
            theme.faint,
            Align2::RIGHT_CENTER,
        );
        y += 24.0;
        ui.painter().text(
            pos2(left, y + 19.0),
            Align2::LEFT_CENTER,
            "Settings.",
            theme::font_semibold(36.0),
            theme.text,
        );
        y += 42.0;
        theme::paint_line(
            ui,
            "Updates, tray, startup, appearance and storage. Changes save at once to settings.json.",
            pos2(left, y + 9.0),
            theme::font_regular(14.5),
            theme.muted,
            Align2::LEFT_CENTER,
            Some(width),
        );
        y += 24.0;

        if let Some(notice) = &app.settings_notice {
            y += 4.0;
            let bar = match notice.tone {
                NoticeTone::Info => theme.brand,
                NoticeTone::Success => SUCCESS,
                NoticeTone::Error => DANGER,
            };
            draw_settings_notice(ui, left, y, width, &notice.text, bar, theme);
            y += 36.0 + 12.0;
        }

        y += 6.0;

        let bottom = if width >= TWO_COLUMN_MIN {
            let left_w = ((width - COLUMN_GAP) * 0.585).floor();
            let right_w = width - COLUMN_GAP - left_w;
            let right_x = left + left_w + COLUMN_GAP;
            let left_bottom = draw_left_column(ui, left, y, left_w, app, theme, actions);
            let right_bottom = draw_right_column(ui, right_x, y, right_w, app, theme, actions);
            left_bottom.max(right_bottom)
        } else {
            let left_bottom = draw_left_column(ui, left, y, width, app, theme, actions);
            draw_right_column(
                ui,
                left,
                left_bottom + CARD_GAP,
                width,
                app,
                theme,
                actions,
            )
        };

        let total_height = (bottom - start.y) + 8.0;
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
        super::draw_scrollbar(
            ui,
            viewport,
            content_height,
            view_height,
            offset,
            pending_id,
            theme,
        );
    }

    // Escape leaves Settings when no dialog sits on top of it.
    if app.clear_downloads_prompt.is_none()
        && !app.about_open
        && app.pending_remove.is_none()
        && ui.input(|input| input.key_pressed(egui::Key::Escape))
    {
        actions.push(UiAction::CloseSettings);
    }
}

fn draw_left_column(
    ui: &mut Ui,
    left: f32,
    top: f32,
    width: f32,
    app: &LauncherApp,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) -> f32 {
    let mut y = top;
    draw_updates_card(
        ui,
        Rect::from_min_size(pos2(left, y), vec2(width, UPDATES_H)),
        app,
        theme,
        actions,
    );
    y += UPDATES_H + CARD_GAP;
    draw_tray_card(
        ui,
        Rect::from_min_size(pos2(left, y), vec2(width, TRAY_H)),
        app,
        theme,
        actions,
    );
    y += TRAY_H + CARD_GAP;
    draw_about_card(
        ui,
        Rect::from_min_size(pos2(left, y), vec2(width, ABOUT_H)),
        theme,
        actions,
    );
    y + ABOUT_H
}

fn draw_right_column(
    ui: &mut Ui,
    left: f32,
    top: f32,
    width: f32,
    app: &LauncherApp,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) -> f32 {
    let mut y = top;
    let command_shown = startup_command_shown(app);
    draw_startup_card(
        ui,
        Rect::from_min_size(pos2(left, y), vec2(width, startup_height(command_shown))),
        app,
        theme,
        actions,
    );
    y += startup_height(command_shown) + CARD_GAP;
    draw_appearance_card(
        ui,
        Rect::from_min_size(pos2(left, y), vec2(width, APPEARANCE_H)),
        app,
        theme,
        actions,
    );
    y += APPEARANCE_H + CARD_GAP;
    draw_storage_card(
        ui,
        Rect::from_min_size(pos2(left, y), vec2(width, STORAGE_H)),
        app,
        theme,
        actions,
    );
    y + STORAGE_H
}

fn startup_command_shown(app: &LauncherApp) -> bool {
    app.settings.startup.enabled && app.settings.startup.command.is_some()
}

fn draw_settings_notice(
    ui: &mut Ui,
    x: f32,
    y: f32,
    width: f32,
    text: &str,
    bar_color: eframe::egui::Color32,
    theme: &Theme,
) {
    let rect = Rect::from_min_size(pos2(x, y), vec2(width, 36.0));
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
        theme::font_regular(13.0),
        theme.text,
        Align2::LEFT_CENTER,
        Some(width - 30.0),
    );
}

/// Flat card with surface fill, 1px line-strong border and a mono uppercase
/// section label in its top strip.
fn begin_card(ui: &mut Ui, rect: Rect, label: &str, theme: &Theme) {
    let radius = CornerRadius::same(theme::RADIUS_MD);
    ui.painter().rect_filled(rect, radius, theme.surface);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, theme.line_strong),
        egui::StrokeKind::Inside,
    );
    theme::label(
        ui,
        label,
        pos2(rect.min.x + CARD_PAD_X, rect.min.y + CARD_PAD_TOP + 7.0),
        theme.faint,
        Align2::LEFT_CENTER,
    );
}

fn content_top(rect: Rect) -> f32 {
    rect.min.y + CARD_PAD_TOP + CARD_HEADER
}

fn content_edges(rect: Rect) -> (f32, f32) {
    (rect.min.x + CARD_PAD_X, rect.max.x - CARD_PAD_X)
}

fn row_divider(ui: &Ui, rect: Rect, y: f32, theme: &Theme) {
    theme::hairline_h(
        ui,
        rect.min.x + 1.0,
        y.round(),
        rect.width() - 2.0,
        theme.line,
    );
}

/// One toggle row: title, one-line explanation and a toggle on the right.
/// Returns true when the toggle was clicked.
#[allow(clippy::too_many_arguments)]
fn toggle_row(
    ui: &mut Ui,
    left: f32,
    right: f32,
    top: f32,
    height: f32,
    id: &'static str,
    title: &str,
    sub: &str,
    checked: bool,
    enabled: bool,
    theme: &Theme,
) -> bool {
    let title_color = if enabled {
        theme.text
    } else {
        theme.text.gamma_multiply(0.45)
    };
    let sub_color = if enabled { theme.muted } else { theme.faint };
    let max_w = (right - TOGGLE_W - 16.0 - left).max(40.0);
    theme::paint_line(
        ui,
        title,
        pos2(left, top + 16.0),
        theme::font_medium(14.0),
        title_color,
        Align2::LEFT_CENTER,
        Some(max_w),
    );
    theme::paint_line(
        ui,
        sub,
        pos2(left, top + 34.0),
        theme::font_regular(12.0),
        sub_color,
        Align2::LEFT_CENTER,
        Some(max_w),
    );
    if theme::text_width_ui(ui, sub, theme::font_regular(12.0), sub_color) > max_w {
        let row_rect = Rect::from_min_max(pos2(left, top), pos2(right, top + height));
        let hover = ui.interact(row_rect, ui.scope_id().with((id, "row")), Sense::hover());
        if hover.hovered() {
            queue_tooltip(ui, row_rect, sub.to_string());
        }
    }
    let rect = Rect::from_min_size(
        pos2(right - TOGGLE_W, top + (height - TOGGLE_H) / 2.0),
        vec2(TOGGLE_W, TOGGLE_H),
    );
    let response = toggle_at(ui, rect, id, title, checked, enabled, theme);
    response.clicked()
}

/// Row with a title on the left and a custom control on the right.
fn plain_row_title(ui: &Ui, left: f32, top: f32, height: f32, title: &str, theme: &Theme) {
    ui.painter().text(
        pos2(left, top + height / 2.0),
        Align2::LEFT_CENTER,
        title,
        theme::font_medium(14.0),
        theme.text,
    );
}

// ---------------------------------------------------------------------------
// Updates
// ---------------------------------------------------------------------------

fn draw_updates_card(
    ui: &mut Ui,
    rect: Rect,
    app: &LauncherApp,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) {
    begin_card(ui, rect, "Updates", theme);
    let (left, right) = content_edges(rect);
    let mut y = content_top(rect);

    // Version, last check time + result, and Check now.
    let version = LauncherApp::current_launcher_version();
    let check_label = if app.launcher_check_in_flight {
        "Checking…"
    } else {
        "Check now"
    };
    let check_w = button_width(ui, check_label, ButtonSize::Small);
    let text_right = right - check_w - 14.0;
    let text_max = (text_right - left).max(40.0);

    ui.painter().text(
        pos2(left, y + 15.0),
        Align2::LEFT_CENTER,
        format!("opp Launcher {}", version.tag()),
        theme::font_medium(14.0),
        theme.text,
    );
    let (last_text, last_color) = match &app.settings.updates.last_check {
        Some(last) => {
            let color = if last.ok { theme.muted } else { DANGER };
            let text = format!(
                "Last check: {} · {}",
                util::relative_time(last.at, app.now()),
                last.result
            );
            (text, color)
        }
        None => ("Last check: not yet".to_string(), theme.muted),
    };
    theme::paint_line(
        ui,
        &last_text,
        pos2(left, y + 33.0),
        theme::font_regular(12.0),
        last_color,
        Align2::LEFT_CENTER,
        Some(text_max),
    );
    let full_last_width =
        theme::text_width_ui(ui, &last_text, theme::font_regular(12.0), last_color);
    if full_last_width > text_max {
        let hit = Rect::from_min_max(pos2(left, y + 22.0), pos2(text_right, y + 44.0));
        let response = ui.interact(hit, ui.scope_id().with("last-check-line"), Sense::hover());
        if response.hovered() {
            queue_tooltip(ui, hit, last_text.clone());
        }
    }
    let button_y = y + (ROW_PLAIN - (ButtonSize::Small.height() + 2.0)) / 2.0;
    let check_rect = Rect::from_min_size(
        pos2(right - check_w, button_y),
        vec2(check_w, ButtonSize::Small.height()),
    );
    let check_response = button_at(
        ui,
        check_rect,
        "settings-check-now",
        check_label,
        ButtonKind::Secondary,
        ButtonSize::Small,
        !app.launcher_check_in_flight,
        theme,
    );
    if check_response.hovered() {
        let tip = if app.launcher_check_in_flight {
            "Asking GitHub for the latest opp Launcher release"
        } else {
            "Ask GitHub now for a newer launcher release"
        };
        queue_tooltip(ui, check_rect, tip);
    }
    if check_response.clicked() {
        actions.push(UiAction::CheckLauncherNow);
    }
    y += ROW_PLAIN;
    row_divider(ui, rect, y, theme);

    // Auto-check on start.
    if toggle_row(
        ui,
        left,
        right,
        y,
        ROW_TOGGLE,
        "settings-auto-check",
        "Check for updates on start",
        "Ask GitHub for a newer launcher release when opp Launcher opens.",
        app.settings.updates.auto_check,
        true,
        theme,
    ) {
        actions.push(UiAction::SetAutoCheck(!app.settings.updates.auto_check));
    }
    y += ROW_TOGGLE;
    row_divider(ui, rect, y, theme);

    // Check interval chips.
    plain_row_title(ui, left, y, ROW_PLAIN, "Check interval", theme);
    let labels: Vec<String> = INTERVAL_OPTIONS_MINUTES
        .iter()
        .map(|minutes| interval_label(*minutes))
        .collect();
    let widths: Vec<f32> = labels
        .iter()
        .map(|label| button_width(ui, label, ButtonSize::Small))
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + CHIP_GAP * (labels.len() as f32 - 1.0);
    let mut x = right - total;
    let chip_y = y + (ROW_PLAIN - (ButtonSize::Small.height() + 2.0)) / 2.0;
    for (index, minutes) in INTERVAL_OPTIONS_MINUTES.iter().enumerate() {
        let selected = *minutes == app.settings.updates.interval_minutes;
        let chip_rect = Rect::from_min_size(
            pos2(x, chip_y),
            vec2(widths[index], ButtonSize::Small.height()),
        );
        let response = button_at(
            ui,
            chip_rect,
            ("settings-interval", *minutes),
            &labels[index],
            if selected {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            },
            ButtonSize::Small,
            true,
            theme,
        );
        if response.hovered() {
            queue_tooltip(
                ui,
                chip_rect,
                format!("Check for launcher and app updates every {}", labels[index]),
            );
        }
        if response.clicked() && !selected {
            actions.push(UiAction::SetCheckInterval(*minutes));
        }
        x += widths[index] + CHIP_GAP;
    }
}

// ---------------------------------------------------------------------------
// Tray
// ---------------------------------------------------------------------------

fn draw_tray_card(
    ui: &mut Ui,
    rect: Rect,
    app: &LauncherApp,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) {
    begin_card(ui, rect, "Tray", theme);
    let (left, right) = content_edges(rect);
    let mut y = content_top(rect);

    let tray_ok = app.tray_supported();
    let tray_reason = if cfg!(windows) {
        "The tray icon could not start on this system."
    } else {
        "The tray icon is available on Windows only."
    };
    let icon_off_reason = "Turn on Show the tray icon first.";
    let show_icon = app.settings.tray.show_icon;
    let hide_close = app.settings.tray.hide_on_close;
    let start_min = app.settings.tray.start_minimized;

    // Hide to tray on close.
    let hide_enabled = tray_ok && show_icon;
    let hide_sub = if !tray_ok {
        tray_reason
    } else if !show_icon {
        icon_off_reason
    } else {
        "Closing the window keeps opp Launcher in the tray. Quit from the tray menu."
    };
    if toggle_row(
        ui,
        left,
        right,
        y,
        ROW_TOGGLE,
        "settings-hide-on-close",
        "Hide to the tray on close",
        hide_sub,
        hide_close,
        hide_enabled,
        theme,
    ) {
        actions.push(UiAction::SetHideOnClose(!hide_close));
    }
    y += ROW_TOGGLE;
    row_divider(ui, rect, y, theme);

    // Start minimised to the tray.
    let start_sub = if !tray_ok {
        tray_reason
    } else if !show_icon {
        icon_off_reason
    } else {
        "Open with the window hidden. Use the tray icon to show it."
    };
    if toggle_row(
        ui,
        left,
        right,
        y,
        ROW_TOGGLE,
        "settings-start-minimized",
        "Start minimised to the tray",
        start_sub,
        start_min,
        hide_enabled,
        theme,
    ) {
        actions.push(UiAction::SetStartMinimized(!start_min));
    }
    y += ROW_TOGGLE;
    row_divider(ui, rect, y, theme);

    // Show the tray icon.
    let icon_sub = if !tray_ok {
        tray_reason
    } else {
        "Keep opp Launcher's icon in the notification area while it runs."
    };
    if toggle_row(
        ui,
        left,
        right,
        y,
        ROW_TOGGLE,
        "settings-show-tray-icon",
        "Show the tray icon",
        icon_sub,
        show_icon,
        tray_ok,
        theme,
    ) {
        actions.push(UiAction::SetShowTrayIcon(!show_icon));
    }
    y += ROW_TOGGLE;
    row_divider(ui, rect, y, theme);

    // Quit row: always available so the window always has a way out.
    ui.painter().text(
        pos2(left, y + 16.0),
        Align2::LEFT_CENTER,
        "Quit opp Launcher",
        theme::font_medium(14.0),
        theme.text,
    );
    theme::paint_line(
        ui,
        "Exit for real and remove the tray icon.",
        pos2(left, y + 33.0),
        theme::font_regular(12.0),
        theme.muted,
        Align2::LEFT_CENTER,
        Some((right - left - 100.0).max(60.0)),
    );
    let quit_label = "Quit";
    let quit_w = button_width(ui, quit_label, ButtonSize::Small);
    let quit_rect = Rect::from_min_size(
        pos2(
            right - quit_w,
            y + (ROW_QUIT - (ButtonSize::Small.height() + 2.0)) / 2.0,
        ),
        vec2(quit_w, ButtonSize::Small.height()),
    );
    let quit_response = button_at(
        ui,
        quit_rect,
        "settings-quit",
        quit_label,
        ButtonKind::Secondary,
        ButtonSize::Small,
        true,
        theme,
    );
    if quit_response.hovered() {
        queue_tooltip(
            ui,
            quit_rect,
            "Close opp Launcher. This works with the tray icon off.",
        );
    }
    if quit_response.clicked() {
        actions.push(UiAction::QuitLauncher);
    }
}

// ---------------------------------------------------------------------------
// Startup
// ---------------------------------------------------------------------------

fn draw_startup_card(
    ui: &mut Ui,
    rect: Rect,
    app: &LauncherApp,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) {
    begin_card(ui, rect, "Startup", theme);
    let (left, right) = content_edges(rect);
    let mut y = content_top(rect);

    let platform = app.startup_platform();
    let unsupported = startup::unsupported_reason(platform);
    let enabled = app.settings.startup.enabled;
    let sub = match unsupported {
        Some(reason) => reason,
        None if enabled => "Runs the saved command when you sign in to Windows.",
        None => "Adds one entry to the Windows startup list. No scheduled task or service.",
    };
    if toggle_row(
        ui,
        left,
        right,
        y,
        ROW_TOGGLE,
        "settings-startup",
        "Start opp Launcher when Windows starts",
        sub,
        enabled,
        unsupported.is_none(),
        theme,
    ) {
        actions.push(UiAction::SetStartupEnabled(!enabled));
    }
    y += ROW_TOGGLE;

    if startup_command_shown(app) {
        let Some(command) = &app.settings.startup.command else {
            return;
        };
        y += 4.0;
        let box_rect = Rect::from_min_size(pos2(left, y), vec2(right - left, COMMAND_BOX_H));
        theme::fill_rounded(ui, box_rect, theme::RADIUS_SM, theme.bg);
        theme::stroke_rounded(ui, box_rect, theme::RADIUS_SM, theme.line, 1.0);
        theme::label(
            ui,
            "Command",
            pos2(box_rect.min.x + 10.0, box_rect.min.y + 15.0),
            theme.faint,
            Align2::LEFT_CENTER,
        );
        // Two wrapped lines of mono text show the full saved command; longer
        // commands are clipped and the tooltip has the whole line.
        let value_width = (box_rect.width() - 20.0).max(30.0);
        let galley = ui.painter().layout(
            command.clone(),
            theme::font_mono(11.5),
            theme.text,
            value_width,
        );
        let clip = Rect::from_min_max(
            pos2(box_rect.min.x + 10.0, box_rect.min.y + 24.0),
            pos2(box_rect.max.x - 10.0, box_rect.max.y - 4.0),
        );
        let clipped = galley.size().y > clip.height() + 0.5;
        ui.painter()
            .with_clip_rect(clip)
            .galley(pos2(clip.min.x, clip.min.y), galley, theme.text);
        if clipped {
            let response = ui.interact(
                box_rect,
                ui.scope_id().with("startup-command"),
                Sense::hover(),
            );
            if response.hovered() {
                queue_tooltip(ui, box_rect, command.clone());
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Appearance
// ---------------------------------------------------------------------------

fn draw_appearance_card(
    ui: &mut Ui,
    rect: Rect,
    app: &LauncherApp,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) {
    begin_card(ui, rect, "Appearance", theme);
    let (left, right) = content_edges(rect);
    let mut y = content_top(rect);

    plain_row_title(ui, left, y, ROW_PLAIN, "Theme", theme);
    let theme_labels = ["Dark", "Light", "System"];
    let theme_width = segmented_width(ui, &theme_labels);
    let theme_rect = Rect::from_min_size(
        pos2(right - theme_width, y + (ROW_PLAIN - SEGMENT_HEIGHT) / 2.0),
        vec2(theme_width, SEGMENT_HEIGHT),
    );
    let selected = match app.settings.appearance.theme {
        ThemeChoice::Dark => 0,
        ThemeChoice::Light => 1,
        ThemeChoice::System => 2,
    };
    if let Some(index) = segmented_at(
        ui,
        theme_rect,
        "settings-theme",
        &theme_labels,
        selected,
        theme,
    ) {
        let choice = match index {
            0 => ThemeChoice::Dark,
            1 => ThemeChoice::Light,
            _ => ThemeChoice::System,
        };
        if choice != app.settings.appearance.theme {
            actions.push(UiAction::SetThemeChoice(choice));
        }
    }
    let theme_hover = ui.interact(
        theme_rect,
        ui.scope_id().with("settings-theme-tip"),
        Sense::hover(),
    );
    if theme_hover.hovered() {
        queue_tooltip(
            ui,
            theme_rect,
            "Dark and Light are fixed. System follows the Windows app theme.",
        );
    }
    y += ROW_PLAIN;
    row_divider(ui, rect, y, theme);

    plain_row_title(ui, left, y, ROW_PLAIN, "Density", theme);
    let density_labels = ["Comfortable", "Compact"];
    let density_width = segmented_width(ui, &density_labels);
    let density_rect = Rect::from_min_size(
        pos2(
            right - density_width,
            y + (ROW_PLAIN - SEGMENT_HEIGHT) / 2.0,
        ),
        vec2(density_width, SEGMENT_HEIGHT),
    );
    let selected = match app.settings.appearance.density {
        Density::Comfortable => 0,
        Density::Compact => 1,
    };
    if let Some(index) = segmented_at(
        ui,
        density_rect,
        "settings-density",
        &density_labels,
        selected,
        theme,
    ) {
        let density = if index == 0 {
            Density::Comfortable
        } else {
            Density::Compact
        };
        if density != app.settings.appearance.density {
            actions.push(UiAction::SetDensity(density));
        }
    }
    let density_hover = ui.interact(
        density_rect,
        ui.scope_id().with("settings-density-tip"),
        Sense::hover(),
    );
    if density_hover.hovered() {
        queue_tooltip(
            ui,
            density_rect,
            "Comfortable gives cards and rows more room. Compact fits more on screen.",
        );
    }
}

// ---------------------------------------------------------------------------
// Storage
// ---------------------------------------------------------------------------

fn storage_display(app: &LauncherApp, path: &std::path::Path) -> String {
    let text = path.display().to_string();
    if app.demo {
        text.replace('/', "\\")
    } else {
        text
    }
}

/// Two-line path row: mono uppercase label on top, the full path in mono
/// below. A path longer than the card is ellipsized and gets a tooltip.
#[allow(clippy::too_many_arguments)]
fn path_row(
    ui: &mut Ui,
    left: f32,
    right: f32,
    top: f32,
    height: f32,
    key: &'static str,
    value: &str,
    theme: &Theme,
) {
    theme::label(
        ui,
        key,
        pos2(left, top + 8.0),
        theme.faint,
        Align2::LEFT_CENTER,
    );
    let max_w = (right - left).max(40.0);
    let shown = theme::ellipsize(ui, value, &theme::font_mono(11.5), max_w);
    ui.painter().text(
        pos2(left, top + 25.0),
        Align2::LEFT_CENTER,
        &shown,
        theme::font_mono(11.5),
        theme.text,
    );
    if shown != value {
        let hit = Rect::from_min_max(pos2(left, top), pos2(right, top + height));
        let response = ui.interact(
            hit,
            ui.scope_id().with(("storage-path", key)),
            Sense::hover(),
        );
        if response.hovered() {
            queue_tooltip(ui, hit, value.to_string());
        }
    }
}

fn draw_storage_card(
    ui: &mut Ui,
    rect: Rect,
    app: &LauncherApp,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) {
    begin_card(ui, rect, "Storage", theme);
    let (left, right) = content_edges(rect);
    let mut y = content_top(rect);

    let (settings_path, downloads_path) = match &app.paths {
        Some(paths) => (
            storage_display(app, &paths.settings_path),
            storage_display(app, &paths.downloads_dir),
        ),
        None => ("Unavailable".to_string(), "Unavailable".to_string()),
    };
    path_row(
        ui,
        left,
        right,
        y,
        PATH_ROW_H,
        "Settings file",
        &settings_path,
        theme,
    );
    y += PATH_ROW_H;
    path_row(
        ui,
        left,
        right,
        y,
        PATH_ROW_H,
        "Downloads",
        &downloads_path,
        theme,
    );
    y += PATH_ROW_H + 8.0;

    let open_label = "Open folder";
    let open_w = button_width(ui, open_label, ButtonSize::Small);
    let open_rect = Rect::from_min_size(pos2(left, y), vec2(open_w, ButtonSize::Small.height()));
    let open_response = button_at(
        ui,
        open_rect,
        "settings-open-folder",
        open_label,
        ButtonKind::Secondary,
        ButtonSize::Small,
        app.paths.is_some(),
        theme,
    );
    if open_response.hovered() {
        queue_tooltip(ui, open_rect, "Open the data folder in the file manager");
    }
    if open_response.clicked() {
        actions.push(UiAction::OpenDataFolder);
    }

    let clear_label = "Clear downloads";
    let clear_w = button_width(ui, clear_label, ButtonSize::Small);
    let clear_rect = Rect::from_min_size(
        pos2(open_rect.right() + 8.0, y),
        vec2(clear_w, ButtonSize::Small.height()),
    );
    let clear_response = button_at(
        ui,
        clear_rect,
        "settings-clear-downloads",
        clear_label,
        ButtonKind::Secondary,
        ButtonSize::Small,
        app.paths.is_some(),
        theme,
    );
    if clear_response.hovered() {
        queue_tooltip(
            ui,
            clear_rect,
            "Deletes the temporary files in the downloads folder. Asks first.",
        );
    }
    if clear_response.clicked() {
        actions.push(UiAction::AskClearDownloads);
    }
    let _ = y;
}

// ---------------------------------------------------------------------------
// About shortcut
// ---------------------------------------------------------------------------

fn draw_about_card(ui: &mut Ui, rect: Rect, theme: &Theme, actions: &mut Vec<UiAction>) {
    begin_card(ui, rect, "About", theme);
    let (left, right) = content_edges(rect);
    let y = content_top(rect);
    ui.painter().text(
        pos2(left, y + 17.0),
        Align2::LEFT_CENTER,
        "About opp Launcher",
        theme::font_medium(14.0),
        theme.text,
    );
    theme::paint_line(
        ui,
        "Version, studio, data folder and launcher update.",
        pos2(left, y + 35.0),
        theme::font_regular(12.0),
        theme.muted,
        Align2::LEFT_CENTER,
        Some((right - left - 120.0).max(80.0)),
    );
    let about_label = "Open About";
    let about_w = button_width(ui, about_label, ButtonSize::Small);
    let about_rect = Rect::from_min_size(
        pos2(
            right - about_w,
            y + (52.0 - (ButtonSize::Small.height() + 2.0)) / 2.0,
        ),
        vec2(about_w, ButtonSize::Small.height()),
    );
    let about_response = button_at(
        ui,
        about_rect,
        "settings-open-about",
        about_label,
        ButtonKind::Secondary,
        ButtonSize::Small,
        true,
        theme,
    );
    if about_response.clicked() {
        actions.push(UiAction::OpenAbout);
    }
}
