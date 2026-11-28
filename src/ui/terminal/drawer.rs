//! Minimal Bottom Terminal Drawer (`Mod+J`) matching `t3code-files-and-terminal.png` 1:1:
//! pure canvas fill (`#000000` dark / `#fcfcfc` light), crisp top hairline, single compact
//! right-aligned icon strip (`split-h`, `split-v`, `+`, `trash`, `add-to-chat`), subtle tab
//! pills only when >1 tab exists, and live PTY resize forwarding via `UiAction::TerminalResize`.

use rune::{Color, Cursor, Cx, Drag, El, Phase, col, el, icon, row, spacer, text};

use crate::ui::state::{
    ComposerAttachmentKind, ComposerAttachmentVm, TerminalTabVm, ToastKind, UiAction, UiState,
};
use crate::ui::theme::{
    ResolvedTheme, icons, layout, radii, running_terminal_indicator,
};

use super::viewport::{extract_pane_text, terminal_tab_body};

/// Render the integrated bottom PTY drawer when `state.terminal_open` is true.
pub fn terminal_drawer_view(state: &UiState, theme: &ResolvedTheme, _cx: &mut Cx<UiState>) -> El {
    if !state.terminal_open {
        return el().key("terminal-drawer-closed").w_full().h(0.0);
    }

    let pal = &theme.palette;

    // Subtle top drag-resize grip that also emits `UiAction::TerminalResize` on release.
    let resize_handle = el()
        .key("terminal-resize-handle")
        .w_full()
        .h(2.0)
        .cursor(Cursor::ResizeNs)
        .fill(Color::TRANSPARENT)
        .hover_fill(pal.accent.alpha(0.35))
        .on_drag(|s: &mut UiState, d: &mut Drag, _tx| match d.phase {
            Phase::Down => {
                d.data = s.terminal_height;
            }
            Phase::Move => {
                s.dispatch(UiAction::SetTerminalHeight(d.data - d.dy));
            }
            Phase::Up => {
                if d.cancelled() {
                    s.dispatch(UiAction::SetTerminalHeight(d.data));
                } else {
                    emit_pty_resize_for_active_tab(s);
                }
            }
        })
        .on_double_press(|s: &mut UiState| {
            s.dispatch(UiAction::SetTerminalHeight(layout::TERMINAL_DEFAULT_H));
            emit_pty_resize_for_active_tab(s);
        });

    let active_tab = state
        .active_terminal_tab_id
        .as_deref()
        .and_then(|id| state.terminal_tabs.iter().find(|t| t.id == id))
        .or_else(|| state.terminal_tabs.first());

    let chrome = terminal_minimal_strip(state, active_tab, theme);

    let body = if let Some(tab) = active_tab {
        terminal_tab_body(tab, theme)
    } else {
        col()
            .key("terminal-empty-body")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .center()
            .gap(8.0)
            .fill(pal.canvas)
            .child(
                text("Starting terminal session…")
                    .font(theme.ty.xs)
                    .color(pal.text_muted),
            )
    };

    col()
        .key("terminal-drawer")
        .w_full()
        .h_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(pal.canvas)
        .child(resize_handle)
        .child(chrome)
        .child(body)
}

fn emit_pty_resize_for_active_tab(state: &mut UiState) {
    let rows = ((state.terminal_height - 36.0) / 17.0).clamp(6.0, 80.0) as u16;
    let active_tab = state
        .active_terminal_tab_id
        .as_deref()
        .and_then(|id| state.terminal_tabs.iter().find(|t| t.id == id))
        .or_else(|| state.terminal_tabs.first());
    let Some(tab) = active_tab else {
        return;
    };
    let pane_count = tab.panes.len().max(1) as u16;
    let cols = if tab.split_vertical {
        110
    } else {
        (110 / pane_count).max(32)
    };
    let pane_rows = if tab.split_vertical {
        (rows / pane_count).max(4)
    } else {
        rows
    };
    let ids: Vec<String> = tab.panes.iter().map(|p| p.id.clone()).collect();
    for session_id in ids {
        state.dispatch(UiAction::TerminalResize {
            session_id,
            cols,
            rows: pane_rows,
        });
    }
}

/// Single ultra-minimal chrome row matching `t3code-files-and-terminal.png`:
/// tabs shown ONLY when `state.terminal_tabs.len() > 1`, and compact right-aligned icon strip.
fn terminal_minimal_strip(
    state: &UiState,
    active_tab: Option<&TerminalTabVm>,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    let active_id = active_tab.map(|t| t.id.as_str());
    let show_tabs = state.terminal_tabs.len() > 1;

    let left_area = if show_tabs {
        let mut tabs_row = row()
            .key("terminal-tabs-strip")
            .h_full()
            .gap(4.0)
            .pl(8.0)
            .center_y();

        for tab in &state.terminal_tabs {
            let is_active = active_id == Some(tab.id.as_str());
            let select_id = tab.id.clone();
            let close_id = tab.id.clone();
            let mid_close_id = tab.id.clone();

            let mut tab_el = row()
                .key(format!("term-tab-{}", tab.id))
                .label(format!("Switch to {} terminal", tab.title))
                .h(22.0)
                .px(7.0)
                .gap(5.0)
                .center_y()
                .radius(radii::SM)
                .fill(if is_active {
                    pal.surface
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.toolbar_control_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::SelectTerminalTab(select_id.clone()));
                })
                .on_middle_press(move |s: &mut UiState, _tx| {
                    s.dispatch(UiAction::CloseTerminalTab(mid_close_id.clone()));
                })
                .child(
                    text(tab.title.clone())
                        .font(if is_active {
                            theme.ty.t2xs_medium
                        } else {
                            theme.ty.t2xs
                        })
                        .color(if is_active { pal.text } else { pal.text_muted })
                        .nowrap(),
                );

            if tab.running {
                tab_el = tab_el.child(
                    el().key(format!("term-tab-run-{}", tab.id))
                        .size(5.0, 5.0)
                        .radius(radii::FULL)
                        .fill(running_terminal_indicator(theme.mode)),
                );
            }

            tab_el = tab_el.child(
                row()
                    .key(format!("term-tab-close-{}", tab.id))
                    .label(format!("Close {} terminal", tab.title))
                    .size(15.0, 15.0)
                    .center()
                    .radius(radii::SM)
                    .hover_fill(pal.accent_surface)
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut UiState| {
                        s.dispatch(UiAction::CloseTerminalTab(close_id.clone()));
                    })
                    .child(icon(&icons::X, 10.0).color(pal.icon_muted)),
            );

            tabs_row = tabs_row.child(tab_el);
        }

        row()
            .key("terminal-tabs-scroll")
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .scroll_x()
            .child(tabs_row)
    } else {
        spacer()
    };

    let add_to_chat_payload = active_tab
        .and_then(|t| t.panes.first())
        .map(|p| {
            let (snippet, line_count) = extract_pane_text(p);
            let label = if line_count > 0 {
                format!("{} (L1–L{})", p.title, line_count)
            } else {
                p.title.clone()
            };
            (p.id.clone(), label, snippet)
        });

    let actions = row()
        .key("terminal-header-actions")
        .gap(2.0)
        .center_y()
        .pr(8.0)
        .child(header_icon_btn(
            "term-act-add-chat",
            &icons::MESSAGE_SQUARE_PLUS,
            "Add terminal output to chat",
            theme,
            move |s| {
                if let Some((pane_id, label, snippet)) = add_to_chat_payload.clone() {
                    s.dispatch(UiAction::AddAttachment(ComposerAttachmentVm {
                        id: format!("term-ctx-{pane_id}"),
                        kind: ComposerAttachmentKind::TerminalSelection,
                        label: label.clone(),
                        path_or_detail: snippet,
                    }));
                    s.dispatch(UiAction::PushToast {
                        kind: ToastKind::Info,
                        message: format!("Added {label} to chat"),
                        action_label: None,
                    });
                }
            },
        ))
        .child(header_icon_btn(
            "term-act-split-h",
            &icons::SQUARE_SPLIT_HORIZONTAL,
            "Split horizontal (Ctrl+D)",
            theme,
            |s| s.dispatch(UiAction::SplitTerminal { vertical: false }),
        ))
        .child(header_icon_btn(
            "term-act-split-v",
            &icons::SQUARE_SPLIT_VERTICAL,
            "Split vertical (Ctrl+Shift+D)",
            theme,
            |s| s.dispatch(UiAction::SplitTerminal { vertical: true }),
        ))
        .child(header_icon_btn(
            "term-act-new",
            &icons::PLUS,
            "New terminal (Ctrl+N)",
            theme,
            |s| s.dispatch(UiAction::NewTerminalTab),
        ))
        .child(header_icon_btn(
            "term-act-clear",
            &icons::TRASH_2,
            "Clear terminal",
            theme,
            |s| s.dispatch(UiAction::ClearActiveTerminal),
        ));

    row()
        .key("terminal-drawer-header")
        .w_full()
        .h(28.0)
        .center_y()
        .fill(pal.canvas)
        .child(left_area)
        .child(actions)
}

fn header_icon_btn(
    key: &'static str,
    ic: &'static rune::Icon,
    label: &'static str,
    theme: &ResolvedTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    let pal = &theme.palette;
    row()
        .key(key)
        .label(label)
        .size(24.0, 24.0)
        .center()
        .radius(radii::SM)
        .hover_fill(pal.toolbar_control_hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(icon(ic, 13.5).color(pal.icon_muted))
}
