//! Sidebar Chrome Footer matching real T3 Code 1:1:
//! - Optional host pressure / undo notice
//! - Pinned `Settled   0 >` collapsible row directly above the utility bar (hidden in empty state)
//! - Clean icon-only bottom rail (Settings, Pull Requests, Issues, Usage — NO thread count text)

use rune::{Cursor, El, col, icon, row, spacer, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant};

use crate::ui::state::{RightPanelTabKind, SettingsCategory, UiAction, UiState};
use crate::ui::theme::{ResolvedTheme, icons, layout, radii};

use super::context_menu::{is_settled_drawer_open, toggle_settled_drawer};

/// Render the sidebar footer (`Settled` row + clean 4-icon utility bar).
pub fn sidebar_footer_view(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let k = &theme.kit;

    let mut footer = col()
        .key("sidebar-footer")
        .w_full()
        .px(layout::SIDEBAR_PAD)
        .pt(4.0)
        .pb(8.0)
        .gap(6.0);

    // 1. Host pressure warning pill (shown only when CPU/RAM/disk is elevated)
    if let Some(pressure) = &state.thread_details.host_pressure {
        footer = footer.child(
            row()
                .key("sidebar-host-pressure")
                .w_full()
                .px(8.0)
                .py(5.0)
                .gap(6.0)
                .center_y()
                .radius(radii::MD)
                .fill(pal.warning_surface)
                .border(1.0, pal.warning.alpha(0.35))
                .border_layout()
                .child(icon(&icons::CIRCLE_ALERT, 13.0).color(pal.warning_fg))
                .child(
                    text(pressure.clone())
                        .font(theme.ty.t2xs_medium)
                        .color(pal.warning_fg)
                        .truncate()
                        .grow(1.0)
                        .shrink(),
                ),
        );
    }

    // 2. Undo notice bar
    if let Some(undo) = &state.undo_notice {
        footer = footer.child(
            row()
                .key("sidebar-undo-notice")
                .role("button")
                .label(undo.label.clone())
                .w_full()
                .px(8.0)
                .py(6.0)
                .gap(6.0)
                .center_y()
                .radius(radii::MD)
                .fill(pal.surface)
                .hover_fill(pal.sidebar_row_hover)
                .border(1.0, pal.border)
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| s.dispatch(UiAction::UndoLastThreadAction))
                .child(icon(&icons::ROTATE_CCW, 12.0).color(pal.accent))
                .child(
                    text(undo.label.clone())
                        .font(theme.ty.t2xs_medium)
                        .color(pal.sidebar_foreground)
                        .truncate()
                        .grow(1.0)
                        .shrink(),
                ),
        );
    }

    // 3. Pinned `Settled   N >` row (hidden in empty state, matching t3code-empty-welcome vs active)
    if !state.projects.is_empty() || !state.threads.is_empty() {
        let settled_count = state
            .filtered_threads()
            .into_iter()
            .filter(|t| t.settled)
            .count();
        let expanded = is_settled_drawer_open();
        footer = footer.child(
            row()
                .key("sidebar-settled-row")
                .role("button")
                .label(format!("Settled ({settled_count})"))
                .w_full()
                .h(30.0)
                .px(10.0)
                .gap(6.0)
                .center_y()
                .radius(radii::MD)
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(|_: &mut UiState| toggle_settled_drawer())
                .child(
                    text("Settled")
                        .font(theme.ty.xs)
                        .color(pal.sidebar_muted_fg),
                )
                .child(spacer())
                .child(
                    text(format!("{settled_count}"))
                        .font(theme.ty.tnum_xs)
                        .color(pal.sidebar_muted_fg),
                )
                .child(
                    icon(
                        if expanded {
                            &icons::CHEVRON_DOWN
                        } else {
                            &icons::CHEVRON_RIGHT
                        },
                        12.0,
                    )
                    .color(pal.icon_muted),
                ),
        );
    }

    // 4. Clean icon-only utility row: Settings, Pull Requests, Issues, Usage (no thread count text)
    let settings_btn = IconButton::new(&icons::SETTINGS)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Large)
        .expanded(state.settings_open)
        .label("Settings")
        .shortcut("Ctrl+,")
        .on_press(|s: &mut UiState| {
            if s.settings_open {
                s.dispatch(UiAction::CloseSettings);
            } else {
                s.dispatch(UiAction::OpenSettings(SettingsCategory::Appearance));
            }
        })
        .build(k)
        .key("sidebar-footer-settings");

    let prs_btn = IconButton::new(&icons::GIT_PULL_REQUEST)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Large)
        .label("Pull Requests")
        .on_press(|s: &mut UiState| {
            s.dispatch(UiAction::LoadPullRequests);
            s.dispatch(UiAction::OpenRightPanelTab {
                kind: RightPanelTabKind::PullRequest,
                title: "Pull Requests".to_string(),
                target_ref: None,
            });
        })
        .build(k)
        .key("sidebar-footer-prs");

    let issues_btn = IconButton::new(&icons::CIRCLE_DOT)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Large)
        .label("Issues")
        .on_press(|s: &mut UiState| {
            s.dispatch(UiAction::LoadIssues);
            s.dispatch(UiAction::OpenRightPanelTab {
                kind: RightPanelTabKind::Issue,
                title: "Issues".to_string(),
                target_ref: None,
            });
        })
        .build(k)
        .key("sidebar-footer-issues");

    let usage_btn = IconButton::new(&icons::CHART_NO_AXES_COLUMN)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Large)
        .expanded(state.usage_open)
        .label("Usage & Limits")
        .shortcut("Ctrl+U")
        .on_press(|s: &mut UiState| {
            if s.usage_open {
                s.dispatch(UiAction::CloseUsage);
            } else {
                s.dispatch(UiAction::OpenUsage);
            }
        })
        .build(k)
        .key("sidebar-footer-usage");

    let util_row = row()
        .key("sidebar-footer-utils")
        .w_full()
        .px(2.0)
        .gap(4.0)
        .center_y()
        .child(settings_btn)
        .child(prs_btn)
        .child(issues_btn)
        .child(usage_btn);

    footer.child(util_row)
}
