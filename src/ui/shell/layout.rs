//! Root resizable desktop layout (`ShellSlots` + `shell_view`) matching real `t3code` 1:1:
//! - Full-height left collapsible/resizable sidebar (`256px` default, `208px..vw-640px`).
//! - Center workspace column (`[52px Header (hidden on empty-welcome)] + [Chat Lane] + [Optional Bottom Terminal Drawer]`).
//! - Floating `Thread Details` card pinned top-right (`top: 64px, right: 12px, w: 280px`) over the canvas when `thread_details_open && !right_panel_open`.
//! - Full-height (`y: 0..vh`) resizable Right Panel (`540px` default, or full workspace width when maximized) mounted beside the entire `[Header + Chat + Terminal]` column so its `52px` tab strip aligns flush with the top header while Terminal spans ONLY under the chat column.

use rune::{Anim, Color, Cursor, Curve, Cx, Drag, Easing, El, Phase, Spring, Tx, col, el, row};

use crate::ui::state::{UiAction, UiState};
use crate::ui::theme::{ResolvedTheme, layout};

use super::empty_states;
use super::shortcuts;
use super::titlebar;
use super::toasts;

/// Slot seam decoupling `src/ui/shell/` from all sibling UI panel builders.
pub struct ShellSlots {
    pub sidebar: El,
    pub timeline: El,
    pub composer: El,
    pub thread_details: El,
    pub right_panel: El,
    pub terminal_drawer: El,
    pub overlays: El,
}

/// Renders the full frameless Rune desktop shell matching `t3code` pixel-for-pixel.
pub fn shell_view(
    state: &UiState,
    theme: &ResolvedTheme,
    slots: ShellSlots,
    cx: &mut Cx<UiState>,
) -> El {
    let p = &theme.palette;

    // Configure Rune root chrome & accessibility defaults (`docs/parity-spec.md` §2.4).
    cx.titlebar_height(layout::TITLEBAR_HEIGHT);
    cx.caption_color(p.text_muted);
    cx.foreground(p.text);
    cx.focus_ring(2.0, -2.0, p.focus);
    cx.web_focus();

    let mut shell_row = row()
        .key("shell-root-row")
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(p.canvas);

    // 1. Left collapsible / resizable sidebar (`256px` default, full height `y: 0..vh`).
    if state.sidebar_pane.is_open() {
        let sidebar_w = state.sidebar_pane.width();
        shell_row = shell_row
            .child(
                col()
                    .key("shell-sidebar-slot")
                    .w(sidebar_w)
                    .h_full()
                    .min_h(0.0)
                    .fill(p.sidebar)
                    .child(slots.sidebar),
            )
            .child(sidebar_resize_rail(theme));
    }

    // 2. Main area right of the sidebar:
    //    - Maximized Right Panel fills the entire workspace area full-height (`Mod+Alt+E`).
    //    - Otherwise: `[Header + Chat + Bottom Terminal]` beside optional full-height `[Right Panel]`.
    if state.right_panel_open && state.right_panel_maximized {
        shell_row = shell_row.child(
            col()
                .key("shell-right-panel-maximized")
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .min_h(0.0)
                .h_full()
                .fill(p.canvas)
                .child(slots.right_panel),
        );
    } else {
        let is_empty_welcome =
            state.projects.is_empty() && state.active_thread_id.is_none();

        let mut workspace_col = col()
            .key("shell-workspace-col")
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .min_h(0.0)
            .h_full()
            .fill(p.canvas);

        if is_empty_welcome {
            // Full-bleed empty-welcome canvas (no header bar, no hairline); keep a subtle
            // invisible top drag strip so the frameless window remains draggable.
            workspace_col = workspace_col
                .child(
                    el().key("shell-empty-drag-strip")
                        .pin(Some(0.0), Some(0.0), Some(0.0), None)
                        .h(layout::TITLEBAR_HEIGHT)
                        .window_drag(),
                )
                .child(empty_states::no_projects_hero(state, theme));
        } else {
            workspace_col = workspace_col
                .child(titlebar::titlebar_view(state, theme, cx))
                .child(build_chat_column(
                    state,
                    theme,
                    slots.timeline,
                    slots.composer,
                ));

            // Bottom Terminal Drawer spans ONLY under the chat column (matches `t3code-files-preview.png`).
            if state.terminal_open {
                let term_h = state.terminal_height.max(layout::TERMINAL_MIN_H);
                workspace_col = workspace_col
                    .child(terminal_resize_bar(theme))
                    .child(
                        col()
                            .key("shell-terminal-drawer-slot")
                            .w_full()
                            .h(term_h)
                            .min_h(0.0)
                            .fill(p.terminal_bg)
                            .clip_soft(0.0)
                            .child(slots.terminal_drawer),
                    );
            }

            // Floating Thread Details Card pinned top-right over the canvas (`top: 64px, right: 12px, w: 280px`)
            // whenever `thread_details_open && !right_panel_open` (matches `t3code-active-chat-dark.png`).
            if state.thread_details_open
                && !state.right_panel_open
                && state.active_thread_id.is_some()
            {
                workspace_col = workspace_col.child(
                    col()
                        .key("shell-thread-details-floating")
                        .pin(None, Some(64.0), Some(12.0), None)
                        .w(layout::THREAD_DETAILS_W)
                        .child(slots.thread_details),
                );
            }
        }

        shell_row = shell_row.child(workspace_col);

        // Full-height Right Panel (`y: 0..vh`) mounted beside `[Header + Chat + Terminal]`
        // so its `52px` tab bar aligns flush with the top header (matches `t3code-diff-and-details.png`).
        if state.right_panel_open {
            let rp_w = state.right_panel_width.max(layout::RIGHT_PANEL_MIN_W);
            shell_row = shell_row
                .child(right_panel_resize_rail(theme))
                .child(
                    col()
                        .key("shell-right-panel-slot")
                        .w(rp_w)
                        .h_full()
                        .min_h(0.0)
                        .fill(p.canvas)
                        .child(slots.right_panel),
                );
        }
    }

    // Attach global keyboard shortcut preview handler and basic-only motion defaults across the workspace:
    // instant layout/presence/state transitions with crisp 80ms ease-out hover highlights.
    let base = shell_row
        .on_key_preview(shortcuts::handle_global_key)
        .hover_motion_within(Anim::INSTANT, Curve::tween(0.08, Easing::EASE_OUT));

    // Mount floating toasts (single canonical toast host) and modal/popover overlays on top.
    let mut overlay_layers: Vec<El> = Vec::with_capacity(2);
    if let Some(toast_el) = toasts::toasts_overlay(state, theme) {
        overlay_layers.push(toast_el);
    }
    overlay_layers.push(slots.overlays);

    rune_kit::root(base, overlay_layers)
        .motion(Spring::NONE)
        .instant_changes()
}

fn build_chat_column(
    state: &UiState,
    theme: &ResolvedTheme,
    timeline: El,
    composer: El,
) -> El {
    let p = &theme.palette;
    let col_base = col()
        .key("shell-chat-col")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .min_h(0.0)
        .w_full();

    if state.active_thread_id.is_none() {
        return col_base.child(empty_states::no_active_thread_state(state, theme));
    }

    col_base
        .child(
            col()
                .key("shell-timeline-slot")
                .grow(1.0)
                .min_w(0.0)
                .min_h(0.0)
                .w_full()
                .clip_soft(0.0)
                .child(timeline),
        )
        .child(
            col()
                .key("shell-composer-slot")
                .w_full()
                .fill(p.canvas)
                .child(composer),
        )
}

/// Interactive vertical drag rail on the right edge of the left sidebar.
/// Double-click resets width to `256px`; pointer release persists layout via `SaveAppState`.
fn sidebar_resize_rail(theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    el().key("shell-sidebar-resize-rail")
        .label("Resize sidebar")
        .w(5.0)
        .h_full()
        .cursor(Cursor::ResizeColumn)
        .fill(Color::TRANSPARENT)
        .hover_fill(p.accent.alpha(0.35))
        .border_sides([0.0, 0.0, 0.0, 1.0], p.sidebar_border)
        .on_double_press(|s: &mut UiState| {
            s.dispatch(UiAction::SetSidebarWidth(layout::SIDEBAR_DEFAULT_W));
        })
        .on_drag(|s: &mut UiState, d: &mut Drag, _tx: &mut Tx| match d.phase {
            Phase::Down => {
                d.data = s.sidebar_pane.width();
            }
            Phase::Move => {
                let target = shortcuts::clamp_sidebar_width(
                    d.data + d.dx,
                    layout::WINDOW_DEFAULT_W,
                );
                s.sidebar_pane.set_width(target);
            }
            Phase::Up => {
                if d.cancelled() {
                    s.sidebar_pane.set_width(d.data);
                } else {
                    let final_w = s.sidebar_pane.width();
                    s.dispatch(UiAction::SetSidebarWidth(final_w));
                }
            }
        })
}

/// Interactive vertical drag rail on the left edge of the full-height Right Panel.
/// Dragging left expands the panel; double-click resets to `540px`; release persists `SaveAppState`.
fn right_panel_resize_rail(theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    el().key("shell-right-panel-resize-rail")
        .label("Resize right panel")
        .w(5.0)
        .h_full()
        .cursor(Cursor::ResizeColumn)
        .fill(Color::TRANSPARENT)
        .hover_fill(p.accent.alpha(0.35))
        .border_sides([0.0, 0.0, 0.0, 1.0], p.border)
        .on_double_press(|s: &mut UiState| {
            s.dispatch(UiAction::SetRightPanelWidth(layout::RIGHT_PANEL_DEFAULT_W));
        })
        .on_drag(|s: &mut UiState, d: &mut Drag, _tx: &mut Tx| match d.phase {
            Phase::Down => {
                d.data = s.right_panel_width;
            }
            Phase::Move => {
                let workspace_w =
                    layout::WINDOW_DEFAULT_W - s.sidebar_pane.shown_width();
                let target = shortcuts::clamp_right_panel_width(
                    d.data - d.dx,
                    layout::WINDOW_DEFAULT_W,
                    workspace_w,
                );
                s.right_panel_width = target;
            }
            Phase::Up => {
                if d.cancelled() {
                    s.right_panel_width = d.data;
                } else {
                    let final_w = s.right_panel_width;
                    s.dispatch(UiAction::SetRightPanelWidth(final_w));
                }
            }
        })
}

/// Interactive horizontal drag bar on the top edge of the Bottom Terminal Drawer.
/// Dragging upward increases drawer height; double-click resets to `260px`; release persists `SaveAppState`.
fn terminal_resize_bar(theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    el().key("shell-terminal-resize-bar")
        .label("Resize terminal drawer")
        .w_full()
        .h(5.0)
        .cursor(Cursor::ResizeRow)
        .fill(Color::TRANSPARENT)
        .hover_fill(p.accent.alpha(0.35))
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .on_double_press(|s: &mut UiState| {
            s.dispatch(UiAction::SetTerminalHeight(layout::TERMINAL_DEFAULT_H));
        })
        .on_drag(|s: &mut UiState, d: &mut Drag, _tx: &mut Tx| match d.phase {
            Phase::Down => {
                d.data = s.terminal_height;
            }
            Phase::Move => {
                let col_h = layout::WINDOW_DEFAULT_H - layout::TITLEBAR_HEIGHT;
                let target = shortcuts::clamp_terminal_height(
                    d.data - d.dy,
                    layout::WINDOW_DEFAULT_H,
                    col_h,
                );
                s.terminal_height = target;
            }
            Phase::Up => {
                if d.cancelled() {
                    s.terminal_height = d.data;
                } else {
                    let final_h = s.terminal_height;
                    s.dispatch(UiAction::SetTerminalHeight(final_h));
                }
            }
        })
}
