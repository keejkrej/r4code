//! Sidebar thread rows matching real T3 Code 1:1:
//! - Activity / Inbox mode: 3-line card (`[Monogram] Project + now/Approval`, bold title,
//!   `[server] Local + colored provider brand logo`).
//! - Folders ("Boring") mode: compact single-line row (`Title + now/Approval`).
//! - Live mutable inline thread rename bound directly to `UiState.inline_rename_edit`.

use rune::{Color, Cursor, El, Key, KeyEvent, PointerPress, Tx, col, el, icon, row, spacer, text, text_input};
use rune_kit::{Keybind, KeybindVariant};

use crate::ui::state::{ThreadStatus, ThreadVm, UiAction, UiState};
use crate::ui::theme::{
    ResolvedTheme, icons, project_monogram_colors, provider_brand_color, radii, status_pill_style,
};

use super::context_menu::open_thread_menu;
use super::thread_list::highlight_spans;

/// Render a 3-line Activity card inside the default T3 Code sidebar.
pub fn thread_row_view(
    thread: &ThreadVm,
    state: &UiState,
    theme: &ResolvedTheme,
    jump_index: Option<usize>,
    _show_project_tag: bool,
) -> El {
    let pal = &theme.palette;
    let is_active = state.active_thread_id.as_deref() == Some(thread.id.as_str());
    let query = state.sidebar_search.text.trim();

    let bg = if is_active {
        pal.sidebar_row_active
    } else {
        Color::TRANSPARENT
    };

    let proj = thread
        .project_id
        .as_deref()
        .and_then(|pid| state.projects.iter().find(|p| p.id == pid));

    // --- Row 1: [Monogram] Project name ... right-aligned timestamp / Approval badge ---
    let mut row1 = row()
        .key(format!("thr-l1-{}", thread.id))
        .w_full()
        .gap(6.0)
        .center_y();

    if let Some(p) = proj {
        let (mono_bg, mono_fg) = project_monogram_colors(p.color_hue, theme.mode);
        row1 = row1
            .child(
                row()
                    .size(16.0, 16.0)
                    .center()
                    .radius(radii::SM)
                    .fill(mono_bg)
                    .child(text(p.monogram.clone()).font(theme.ty.t4xs).color(mono_fg)),
            )
            .child(
                text(p.name.clone())
                    .font(theme.ty.xs)
                    .color(pal.sidebar_muted_fg)
                    .truncate()
                    .grow(1.0)
                    .shrink(),
            );
    } else {
        row1 = row1.child(
            text("Scratch")
                .font(theme.ty.xs)
                .color(pal.sidebar_muted_fg)
                .grow(1.0),
        );
    }

    // Hover quick-actions (`[clock] ✓ Settle`, matching `t3code-thread-context-menu.png`)
    let tid_snooze = thread.id.clone();
    let tid_settle = thread.id.clone();
    let next_settled = !thread.settled;
    let hover_actions = row()
        .key(format!("thr-hover-actions-{}", thread.id))
        .gap(4.0)
        .center_y()
        .group_opacity(0.0, 1.0)
        .child(
            row()
                .key(format!("thr-quick-snooze-{}", thread.id))
                .role("button")
                .label("Snooze thread")
                .size(20.0, 20.0)
                .center()
                .radius(radii::SM)
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::OpenDialog(
                        crate::ui::state::DialogVm::CustomSnooze {
                            thread_id: tid_snooze.clone(),
                            preset_label: "1 hour".to_string(),
                        },
                    ));
                })
                .child(icon(&icons::CLOCK, 11.5).color(pal.sidebar_muted_fg)),
        )
        .child(
            row()
                .key(format!("thr-quick-settle-{}", thread.id))
                .role("button")
                .label(if thread.settled {
                    "Un-settle thread"
                } else {
                    "Settle thread"
                })
                .h(20.0)
                .px(5.0)
                .gap(3.0)
                .center_y()
                .radius(radii::SM)
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::SettleThread {
                        thread_id: tid_settle.clone(),
                        settled: next_settled,
                    });
                })
                .child(icon(&icons::CHECK, 11.0).color(pal.sidebar_muted_fg))
                .child(
                    text(if thread.settled { "Restore" } else { "Settle" })
                        .font(theme.ty.t3xs)
                        .color(pal.sidebar_muted_fg),
                ),
        );

    row1 = row1
        .child(hover_actions)
        .child(status_or_time_slot(thread, state, theme, jump_index));

    // --- Row 2: Thread title (or live inline rename TextEdit) ---
    let title_el = thread_title_or_rename(thread, state, theme, is_active, query);

    // --- Row 3: [server] Local (left) ... colored provider brand icon (right) ---
    let env_label = thread
        .environment_label
        .as_deref()
        .unwrap_or("Local");
    let provider_ic = icons::provider_icon(&thread.provider_id);
    let provider_col = provider_brand_color(&thread.provider_id, theme.mode);

    let row3 = row()
        .key(format!("thr-l3-{}", thread.id))
        .w_full()
        .gap(5.0)
        .center_y()
        .child(icon(&icons::SERVER, 12.0).color(pal.sidebar_muted_fg.alpha(0.75)))
        .child(
            text(env_label)
                .font(theme.ty.t2xs)
                .color(pal.sidebar_muted_fg.alpha(0.82))
                .truncate(),
        )
        .child(spacer())
        .child(icon(provider_ic, 14.0).color(provider_col));

    let mut content = col()
        .w_full()
        .gap(4.0)
        .child(row1)
        .child(title_el)
        .child(row3);

    // Optional Row 4: highlighted search snippet when sidebar search is active.
    if !query.is_empty() {
        if let Some(snippet) = &thread.search_snippet {
            let spans = highlight_spans(snippet, query, pal.search_match, pal.search_match_fg);
            let mut snip = text(snippet.clone())
                .font(theme.ty.t2xs)
                .color(pal.sidebar_muted_fg)
                .truncate()
                .w_full();
            if !spans.is_empty() {
                snip = snip.spans(spans).span_radius(3.0);
            }
            content = content.child(snip);
        }
    }

    let tid_select = thread.id.clone();
    let tid_ctx = thread.id.clone();

    row()
        .key(format!("sidebar-thread-{}", thread.id))
        .role("button")
        .label(thread.title.clone())
        .w_full()
        .px(10.0)
        .py(8.0)
        .radius(10.0)
        .fill(bg)
        .hover_fill(if is_active {
            pal.sidebar_row_active
        } else {
            pal.sidebar_row_hover
        })
        .hover_group()
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut UiState| {
            s.dispatch(UiAction::SelectThread(tid_select.clone()));
        })
        .on_secondary_press(move |_: &mut UiState, press: PointerPress, _: &mut Tx| {
            open_thread_menu(tid_ctx.clone(), press.x, press.y);
        })
        .child(content)
}

/// Render a compact single-line row for Project Folders ("Boring") mode matching
/// `t3code-sidebar-folders.png` (`Title   now | ? Approval`).
pub fn folder_thread_row_view(
    thread: &ThreadVm,
    state: &UiState,
    theme: &ResolvedTheme,
    jump_index: Option<usize>,
) -> El {
    let pal = &theme.palette;
    let is_active = state.active_thread_id.as_deref() == Some(thread.id.as_str());
    let query = state.sidebar_search.text.trim();

    let bg = if is_active {
        pal.sidebar_row_active
    } else {
        Color::TRANSPARENT
    };

    let title_el = thread_title_or_rename(thread, state, theme, is_active, query);
    let right_el = status_or_time_slot(thread, state, theme, jump_index);

    let tid_select = thread.id.clone();
    let tid_ctx = thread.id.clone();

    let mut inner = col()
        .w_full()
        .gap(2.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(title_el)
                .child(right_el),
        );

    if !query.is_empty() {
        if let Some(snippet) = &thread.search_snippet {
            let spans = highlight_spans(snippet, query, pal.search_match, pal.search_match_fg);
            let mut snip = text(snippet.clone())
                .font(theme.ty.t2xs)
                .color(pal.sidebar_muted_fg)
                .truncate()
                .w_full();
            if !spans.is_empty() {
                snip = snip.spans(spans).span_radius(3.0);
            }
            inner = inner.child(snip);
        }
    }

    row()
        .key(format!("sidebar-thread-{}", thread.id))
        .role("button")
        .label(thread.title.clone())
        .w_full()
        .min_h(32.0)
        .pl(24.0)
        .pr(10.0)
        .py(6.0)
        .center_y()
        .radius(radii::LG)
        .fill(bg)
        .hover_fill(if is_active {
            pal.sidebar_row_active
        } else {
            pal.sidebar_row_hover
        })
        .hover_group()
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut UiState| {
            s.dispatch(UiAction::SelectThread(tid_select.clone()));
        })
        .on_secondary_press(move |_: &mut UiState, press: PointerPress, _: &mut Tx| {
            open_thread_menu(tid_ctx.clone(), press.x, press.y);
        })
        .child(inner)
}

fn thread_title_or_rename(
    thread: &ThreadVm,
    state: &UiState,
    theme: &ResolvedTheme,
    is_active: bool,
    query: &str,
) -> El {
    let pal = &theme.palette;
    let is_renaming = state.inline_rename_thread_id.as_deref() == Some(thread.id.as_str());

    if is_renaming {
        text_input(&state.inline_rename_edit, theme.ty.sm)
            .key(format!("thread-rename-{}", thread.id))
            .label("Rename thread")
            .single_line()
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .color(pal.text)
            .fill(pal.surface)
            .radius(radii::SM)
            .px(4.0)
            .border(1.0, pal.focus)
            .on_edit(|s: &mut UiState| &mut s.inline_rename_edit)
            .on_submit(|s: &mut UiState, _: &mut Tx| s.dispatch(UiAction::CommitInlineRename))
            .on_input_key(|s: &mut UiState, ev: &KeyEvent, _: &mut Tx| {
                if ev.key == Key::Escape {
                    s.dispatch(UiAction::CancelInlineRename);
                    true
                } else {
                    false
                }
            })
    } else {
        let title_color = if is_active || thread.unread {
            pal.sidebar_foreground
        } else {
            pal.sidebar_foreground.alpha(0.90)
        };
        let title_font = if is_active || thread.unread {
            theme.ty.sm_medium
        } else {
            theme.ty.sm
        };
        let mut t = text(thread.title.clone())
            .font(title_font)
            .color(title_color)
            .truncate()
            .grow(1.0)
            .shrink();
        if !query.is_empty() {
            let spans = highlight_spans(&thread.title, query, pal.search_match, pal.search_match_fg);
            if !spans.is_empty() {
                t = t.spans(spans).span_radius(3.0);
            }
        }
        t
    }
}

fn status_or_time_slot(
    thread: &ThreadVm,
    state: &UiState,
    theme: &ResolvedTheme,
    jump_index: Option<usize>,
) -> El {
    let pal = &theme.palette;

    if state.mod_held {
        if let Some(idx) = jump_index {
            return Keybind::new(&[format!("{idx}")])
                .variant(KeybindVariant::Neutral)
                .build(&theme.kit);
        }
    }

    match thread.status {
        ThreadStatus::PendingApproval => row()
            .key(format!("thr-status-{}", thread.id))
            .gap(4.0)
            .center_y()
            .child(icon(&icons::SHIELD_QUESTION, 13.0).color(pal.approval_amber))
            .child(
                text("Approval")
                    .font(theme.ty.xs_medium)
                    .color(pal.approval_amber),
            ),
        ThreadStatus::AwaitingInput => {
            let pill = status_pill_style(thread.status, theme.mode);
            row()
                .key(format!("thr-status-{}", thread.id))
                .gap(4.0)
                .center_y()
                .child(el().size(6.0, 6.0).radius(radii::FULL).fill(pill.dot))
                .child(text("Input").font(theme.ty.t2xs_medium).color(pill.text))
        }
        ThreadStatus::Working => {
            let pill = status_pill_style(thread.status, theme.mode);
            let label = thread
                .elapsed_working
                .as_deref()
                .unwrap_or("Working");
            row()
                .key(format!("thr-status-{}", thread.id))
                .gap(4.0)
                .center_y()
                .child(el().size(6.0, 6.0).radius(radii::FULL).fill(pill.dot))
                .child(text(label).font(theme.ty.tnum_2xs).color(pill.text))
        }
        ThreadStatus::Failed => {
            let pill = status_pill_style(thread.status, theme.mode);
            row()
                .key(format!("thr-status-{}", thread.id))
                .gap(4.0)
                .center_y()
                .child(el().size(6.0, 6.0).radius(radii::FULL).fill(pill.dot))
                .child(text("Failed").font(theme.ty.t2xs_medium).color(pill.text))
        }
        _ => {
            if let Some(snooze) = &thread.snoozed_until {
                row()
                    .gap(3.0)
                    .center_y()
                    .child(icon(&icons::ALARM_CLOCK, 10.5).color(pal.sidebar_muted_fg))
                    .child(
                        text(snooze.clone())
                            .font(theme.ty.tnum_2xs)
                            .color(pal.sidebar_muted_fg),
                    )
            } else {
                text(thread.relative_time.clone())
                    .font(theme.ty.tnum_xs)
                    .color(pal.sidebar_muted_fg)
            }
        }
    }
}
