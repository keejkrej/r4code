//! Minimal frameless 52px top header matching real `t3code` (`t3code-active-chat-dark.png`,
//! `t3code-active-chat-light.png`, `t3code-diff-and-details.png`, `t3code-files-preview.png`):
//! - Left: collapsed sidebar toggle (only when sidebar is closed) + `[Project Monogram] project / thread title`
//!   (no branch chip, no PR chip, no title chevron, no harsh bottom hairline).
//! - Right: 3 crisp square icon toggles (`Thread Details`, `Terminal`, `Right Panel`) when Right Panel is closed,
//!   or ONLY `Thread Details` when Right Panel is open (since Right Panel owns its own top bar controls).

use rune::{Color, Cursor, Cx, El, Icon, Key, KeyEvent, col, icon, row, spacer, text, text_input};

use crate::ui::state::{
    CommandPaletteMode, ProjectVm, ThreadStatus, UiAction, UiState,
};
use crate::ui::theme::{
    ResolvedTheme, icons, layout, project_monogram_colors, radii,
};

/// Renders the minimal 52px frameless desktop titlebar above the chat workspace column.
pub fn titlebar_view(state: &UiState, theme: &ResolvedTheme, cx: &Cx<UiState>) -> El {
    let p = &theme.palette;
    let insets = cx.chrome_insets();
    let sidebar_open = state.sidebar_pane.is_open();

    // When the sidebar is closed, reserve macOS traffic-light leading inset on the main header.
    let leading_inset = if sidebar_open { 0.0 } else { insets.leading };
    // When Right Panel is open, the Right Panel sits under the window's trailing caption buttons;
    // when Right Panel is closed, keep our 3 right-hand header controls clear of Windows captions.
    let trailing_inset = if state.right_panel_open {
        0.0
    } else {
        insets.trailing
    };

    let mut bar = row()
        .key("shell-titlebar")
        .role("toolbar")
        .w_full()
        .h(layout::TITLEBAR_HEIGHT)
        .pl(leading_inset + 14.0)
        .pr(trailing_inset + 12.0)
        .gap(8.0)
        .center_y()
        .fill(p.toolbar)
        .window_drag();

    if !sidebar_open {
        bar = bar.child(collapsed_sidebar_toggle(theme));
    }

    bar = bar.child(breadcrumb_cluster(state, theme));

    // Flexible window-drag stretch between breadcrumb and right panel controls.
    bar = bar.child(
        spacer()
            .key("shell-titlebar-drag-spacer")
            .grow(1.0)
            .min_w(16.0)
            .h_full()
            .window_drag(),
    );

    bar = bar.child(panel_layout_controls(state, theme));

    bar
}

fn collapsed_sidebar_toggle(theme: &ResolvedTheme) -> El {
    row()
        .key("titlebar-collapsed-nav")
        .gap(4.0)
        .center_y()
        .no_window_drag()
        .child(titlebar_icon_btn(
            "titlebar-toggle-sidebar",
            &icons::PANEL_LEFT,
            "Toggle sidebar (Ctrl+B)",
            false,
            true,
            theme,
            |s| s.dispatch(UiAction::ToggleSidebar),
        ))
}

fn breadcrumb_cluster(state: &UiState, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;

    let Some(thread) = state.active_thread() else {
        return row()
            .key("titlebar-breadcrumb-none")
            .gap(6.0)
            .center_y()
            .child(
                text("No active thread")
                    .font(ty.sm_medium)
                    .color(p.text_muted),
            );
    };

    let project = thread
        .project_id
        .as_deref()
        .and_then(|pid| state.projects.iter().find(|pr| pr.id == pid));

    let parent_thread = thread
        .parent_thread_id
        .as_deref()
        .and_then(|pid| state.threads.iter().find(|t| t.id == pid));

    let mut crumb = row()
        .key("titlebar-breadcrumb")
        .gap(6.0)
        .center_y()
        .min_w(0.0)
        .shrink()
        .no_window_drag();

    if let Some(proj) = project {
        let proj_id = proj.id.clone();
        crumb = crumb
            .child(
                row()
                    .key("titlebar-project-crumb")
                    .gap(6.0)
                    .center_y()
                    .h(26.0)
                    .px(4.0)
                    .radius(radii::MD)
                    .cursor(Cursor::Pointer)
                    .hover_fill(p.toolbar_control_hover)
                    .on_press(move |s: &mut UiState| {
                        s.dispatch(UiAction::SetProjectFilter(Some(proj_id.clone())));
                    })
                    .child(project_monogram(proj, theme))
                    .child(
                        text(proj.name.clone())
                            .font(ty.sm_medium)
                            .color(p.text_muted),
                    ),
            )
            .child(text("/").font(ty.sm).color(p.icon_muted.alpha(0.65)));
    }

    if let Some(parent) = parent_thread {
        let parent_id = parent.id.clone();
        crumb = crumb
            .child(
                row()
                    .key("titlebar-parent-crumb")
                    .h(26.0)
                    .px(4.0)
                    .center_y()
                    .radius(radii::MD)
                    .cursor(Cursor::Pointer)
                    .hover_fill(p.toolbar_control_hover)
                    .on_press(move |s: &mut UiState| {
                        s.dispatch(UiAction::SelectThread(parent_id.clone()));
                    })
                    .child(
                        text(parent.title.clone())
                            .font(ty.sm_medium)
                            .color(p.text_muted)
                            .truncate(),
                    ),
            )
            .child(text("/").font(ty.sm).color(p.icon_muted.alpha(0.65)));
    }

    // Active thread title: click opens thread actions; double-click enters inline rename.
    let is_renaming = state.inline_rename_thread_id.as_deref() == Some(thread.id.as_str());
    if is_renaming {
        crumb = crumb.child(
            text_input(&state.inline_rename_edit, ty.sm_semibold)
                .key("titlebar-inline-rename")
                .label("Rename thread")
                .single_line()
                .w(240.0)
                .h(26.0)
                .px(8.0)
                .radius(radii::MD)
                .fill(p.surface)
                .border(1.0, p.focus)
                .border_layout()
                .color(p.text)
                .caret(p.focus, p.focus.alpha(0.30))
                .on_edit(|s: &mut UiState| &mut s.inline_rename_edit)
                .on_submit(|s: &mut UiState, _| {
                    s.dispatch(UiAction::CommitInlineRename);
                })
                .on_input_key(|s: &mut UiState, ev: &KeyEvent, _| {
                    if ev.key == Key::Escape {
                        s.dispatch(UiAction::CancelInlineRename);
                        true
                    } else {
                        false
                    }
                }),
        );
    } else {
        let tid_for_rename = thread.id.clone();
        crumb = crumb.child(
            row()
                .key("titlebar-thread-trigger")
                .center_y()
                .h(28.0)
                .px(6.0)
                .radius(radii::MD)
                .min_w(0.0)
                .shrink()
                .cursor(Cursor::Pointer)
                .hover_fill(p.toolbar_control_hover)
                .on_press(|s: &mut UiState| {
                    s.dispatch(UiAction::OpenCommandPalette(CommandPaletteMode::Commands));
                })
                .on_double_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::StartInlineRename(tid_for_rename.clone()));
                })
                .child(
                    text(thread.title.clone())
                        .font(ty.sm_semibold)
                        .color(p.text)
                        .truncate(),
                ),
        );
    }

    // Minimal Guest badge only when the thread is an active guest request.
    if thread.status == ThreadStatus::GuestRequest {
        crumb = crumb.child(
            row()
                .key("titlebar-guest-badge")
                .h(20.0)
                .px(6.0)
                .center_y()
                .radius(radii::SM)
                .fill(p.guest_surface)
                .child(text("Guest").font(ty.t2xs_medium).color(p.guest_fg)),
        );
    }

    crumb
}

fn panel_layout_controls(state: &UiState, theme: &ResolvedTheme) -> El {
    let mut group = row()
        .key("titlebar-panel-controls")
        .gap(4.0)
        .center_y()
        .no_window_drag()
        .child(titlebar_icon_btn(
            "titlebar-btn-details",
            &icons::SQUARE_MENU,
            "Thread details (Ctrl+Shift+B)",
            state.thread_details_open && !state.right_panel_open,
            true,
            theme,
            |s| s.dispatch(UiAction::ToggleThreadDetails),
        ));

    // Matches `t3code-diff-and-details.png` & `t3code-files-preview.png` (`SHELL-03`):
    // when Right Panel is open, Terminal & Right Panel controls live in the Right Panel's own top bar.
    if !state.right_panel_open {
        group = group
            .child(titlebar_icon_btn(
                "titlebar-btn-terminal",
                &icons::PANEL_BOTTOM,
                "Terminal drawer (Ctrl+J)",
                state.terminal_open,
                true,
                theme,
                |s| s.dispatch(UiAction::ToggleTerminalDrawer),
            ))
            .child(titlebar_icon_btn(
                "titlebar-btn-right-panel",
                &icons::PANEL_RIGHT,
                "Right panel (Ctrl+Alt+B)",
                state.right_panel_open,
                true,
                theme,
                |s| s.dispatch(UiAction::ToggleRightPanel),
            ));
    }

    group
}

fn titlebar_icon_btn(
    key: &'static str,
    glyph: &'static Icon,
    tooltip: &'static str,
    active: bool,
    enabled: bool,
    theme: &ResolvedTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    let p = &theme.palette;
    let fill = if active {
        p.toolbar_control
    } else {
        Color::TRANSPARENT
    };
    let ink = if !enabled {
        p.icon_muted.alpha(0.35)
    } else if active {
        p.text
    } else {
        p.icon_muted
    };

    let mut btn = row()
        .key(key)
        .label(tooltip)
        .size(layout::TOPBAR_ICON_BTN, layout::TOPBAR_ICON_BTN)
        .center()
        .radius(radii::MD)
        .fill(fill);

    if active {
        btn = btn.border(1.0, p.border).border_layout();
    }

    if enabled {
        btn = btn
            .cursor(Cursor::Pointer)
            .hover_fill(p.toolbar_control_hover)
            .on_press(on_press);
    }

    btn.child(icon(glyph, 15.0).color(ink))
}

/// Renders a crisp 18x18 project monogram badge matching `t3code`'s `R4` / `AS` / `DS` badges.
pub(crate) fn project_monogram(project: &ProjectVm, theme: &ResolvedTheme) -> El {
    let (bg, fg) = project_monogram_colors(project.color_hue, theme.mode);

    col()
        .size(18.0, 18.0)
        .center()
        .radius(radii::SM)
        .fill(bg)
        .child(text(project.monogram.clone()).font(theme.ty.t3xs).color(fg))
}
