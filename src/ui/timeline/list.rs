//! Main scrollable timeline lane centered at `chat_width` (`736px`/`1152px`/`100%`)
//! with `ScrollSpec::stick_bottom()` matching real T3 Code (`t3code-active-chat-dark/light.png`
//! and `t3code-approval-and-plan.png`).

use std::cell::RefCell;

use rune::{Cursor, El, ScrollSpec, col, el, icon, row, text};
use rune_kit::ScrollBar;

use crate::ui::state::{
    AgentTaskStatus, AgentTaskVm, LifecycleDividerVm, RightPanelTabKind, SubagentNodeVm,
    ThreadStatus, TimelineEntryVm, UiAction, UiState, WorkStatus, WorktreeSetupVm,
};
use crate::ui::theme::{ResolvedTheme, icons, layout, radii, status_pill_style};

use super::approval_card::approval_card_view;
use super::assistant_row::assistant_message_row;
use super::plan_card::plan_card_view;
use super::queued_runs::queued_runs_view;
use super::user_row::user_message_row;
use super::work_log::work_log_group_view;

thread_local! {
    static TASKS_EXPANDED: RefCell<bool> = const { RefCell::new(false) };
}

/// Render the centered, stick-bottom scrollable conversation list (or empty state).
pub fn timeline_list_view(state: &UiState, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;

    let Some(thread) = state.active_thread() else {
        return empty_no_active_thread(theme);
    };

    let entries = state.active_timeline();
    let queued = state.active_queued();
    // Thread Details is a floating overlay card in real T3 Code, so only the docked Right Panel narrows the lane.
    let pad_x = if state.right_panel_open {
        layout::CHAT_PAD_X_NARROW
    } else {
        layout::CHAT_PAD_X
    };

    let mut lane = col()
        .key("timeline-lane")
        .w_full()
        .min_w(0.0)
        .gap(14.0)
        .pt(16.0)
        .pb(28.0)
        .px(pad_x);

    if let Some(max_w) = state.settings.chat_width.max_width_px() {
        lane = lane.max_w(max_w + pad_x * 2.0);
    }

    let active_match_idx = state
        .in_thread_find_matches
        .get(state.in_thread_find_index)
        .copied();
    let is_waiting_run = matches!(
        thread.status,
        ThreadStatus::Working | ThreadStatus::PendingApproval
    );
    let has_work_log = entries
        .iter()
        .any(|e| matches!(e, TimelineEntryVm::WorkLogGroup(_)));

    if entries.is_empty() && queued.is_empty() {
        lane = lane.child(
            col()
                .w_full()
                .py(64.0)
                .center()
                .gap(8.0)
                .child(text(&thread.title).font(ty.h3).color(p.text))
                .child(
                    text("Ask anything. @ files, $ skills, / commands")
                        .font(ty.sm)
                        .color(p.text_muted),
                ),
        );
    } else {
        let mut rendered_working_header = false;
        let mut rendered_tasks_row = false;

        for (idx, entry) in entries.iter().enumerate() {
            let is_match = state.in_thread_find_open
                && state.in_thread_find_matches.contains(&idx);
            let is_active_match = state.in_thread_find_open && active_match_idx == Some(idx);

            // In approval/working threads without a work-log group, show muted `Working for 0s` above the plan/assistant turn.
            if !rendered_working_header
                && is_waiting_run
                && !has_work_log
                && matches!(
                    entry,
                    TimelineEntryVm::ProposedPlan(_) | TimelineEntryVm::PendingApproval(_)
                )
            {
                rendered_working_header = true;
                let elapsed = thread.elapsed_working.as_deref().unwrap_or("0s");
                lane = lane.child(
                    text(format!("Working for {elapsed}"))
                        .font(ty.sm)
                        .color(p.text_muted),
                );
            }

            // Render single-line inline `Tasks 1/3 · <step> >` accordion directly before PendingApproval.
            if !rendered_tasks_row
                && !state.thread_details.tasks.is_empty()
                && matches!(entry, TimelineEntryVm::PendingApproval(_))
            {
                rendered_tasks_row = true;
                lane = lane.child(inline_tasks_accordion_view(&state.thread_details.tasks, theme));
            }

            let row_el = match entry {
                TimelineEntryVm::UserMessage(m) => {
                    Some(user_message_row(&thread.id, m, is_match, is_active_match, theme))
                }
                TimelineEntryVm::AssistantMessage(m) => {
                    Some(assistant_message_row(m, is_match, is_active_match, theme))
                }
                TimelineEntryVm::WorkLogGroup(g) => {
                    work_log_group_view(&thread.id, g, state.settings.tool_visibility, theme)
                }
                TimelineEntryVm::PendingApproval(a) => {
                    Some(approval_card_view(&thread.id, a, theme))
                }
                TimelineEntryVm::ProposedPlan(plan) => {
                    Some(plan_card_view(&thread.id, plan, theme))
                }
                TimelineEntryVm::SubagentCard(sub) => Some(subagent_card_view(sub, theme)),
                TimelineEntryVm::LifecycleDivider(div) => Some(lifecycle_divider_view(div, theme)),
                TimelineEntryVm::WorktreeSetup(wt) => Some(worktree_setup_card_view(wt, theme)),
            };

            if let Some(el_node) = row_el {
                lane = lane.child(
                    col()
                        .key(format!("tl-entry-{idx}"))
                        .w_full()
                        .min_w(0.0)
                        .child(el_node),
                );
            }
        }

        if !rendered_tasks_row && !state.thread_details.tasks.is_empty() {
            lane = lane.child(inline_tasks_accordion_view(&state.thread_details.tasks, theme));
        }

        if let Some(q) = queued_runs_view(queued, theme) {
            lane = lane.child(q);
        }
    }

    let right_clearance = if state.thread_details_open && !state.right_panel_open {
        layout::THREAD_DETAILS_W + 12.0
    } else {
        0.0
    };

    let centered_wrap = col()
        .w_full()
        .min_w(0.0)
        .pr(right_clearance)
        .items_center()
        .child(lane);

    col()
        .key("timeline-scroll")
        .w_full()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .scroll(ScrollSpec::stick_bottom())
        .child(centered_wrap)
        .scroll_bar(&theme.kit)
}

/// Ultra-compact single-line inline Tasks accordion (`[list-todo] Tasks 1/3 · <step> >`)
/// matching `t3code-approval-and-plan.png`.
fn inline_tasks_accordion_view(tasks: &[AgentTaskVm], theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;
    let total = tasks.len();
    let done = tasks
        .iter()
        .filter(|t| t.status == AgentTaskStatus::Completed)
        .count();
    let current = tasks
        .iter()
        .find(|t| t.status == AgentTaskStatus::InProgress)
        .or_else(|| tasks.iter().find(|t| t.status == AgentTaskStatus::Pending))
        .or_else(|| tasks.last());
    let summary = match current {
        Some(t) => format!("Tasks {done}/{total} · {}", t.title),
        None => format!("Tasks {done}/{total}"),
    };
    let expanded = TASKS_EXPANDED.with(|b| *b.borrow());
    let chevron = if expanded {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };

    let header = row()
        .key("timeline-tasks-accordion")
        .w_full()
        .h(26.0)
        .gap(8.0)
        .items_center()
        .justify_between()
        .radius(radii::SM)
        .hover(p.sidebar_row_hover)
        .cursor(Cursor::Pointer)
        .label("Toggle tasks list")
        .on_press(|_s: &mut UiState| {
            TASKS_EXPANDED.with(|b| {
                let mut g = b.borrow_mut();
                *g = !*g;
            });
        })
        .child(
            row()
                .gap(8.0)
                .items_center()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(icon(&icons::LIST_TODO, 13.5).color(p.icon_muted))
                .child(text(summary).font(ty.xs_medium).color(p.text).truncate()),
        )
        .child(icon(chevron, 13.0).color(p.icon_muted));

    let mut root = col().w_full().min_w(0.0).gap(4.0).child(header);
    if expanded {
        let mut list = col().w_full().pl(22.0).gap(4.0);
        for task in tasks {
            let (ic, ic_color, txt_color) = match task.status {
                AgentTaskStatus::Completed => (&icons::CIRCLE_CHECK, p.success_fg, p.text_muted),
                AgentTaskStatus::InProgress => (&icons::LOADER_2, p.accent, p.text),
                AgentTaskStatus::Pending => (&icons::CIRCLE, p.icon_muted, p.text_muted),
            };
            list = list.child(
                row()
                    .key(format!("tl-task-{}", task.id))
                    .gap(6.0)
                    .items_center()
                    .child(icon(ic, 12.0).color(ic_color))
                    .child(text(&task.title).font(ty.xs).color(txt_color)),
            );
        }
        root = root.child(list);
    }
    root
}

fn empty_no_active_thread(theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;
    col()
        .key("no-active-thread")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .center()
        .gap(8.0)
        .padding(32.0)
        .child(text("What should we work on?").font(ty.h2).color(p.text))
        .child(
            text("Select a thread or start a new conversation.")
                .font(ty.sm)
                .color(p.text_muted),
        )
}

fn subagent_card_view(sub: &SubagentNodeVm, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;
    let pill = status_pill_style(sub.status, theme.mode);
    let sub_id = sub.thread_id.clone();
    let sub_title = sub.title.clone();

    row()
        .key(format!("subagent-{}", sub.thread_id))
        .w_full()
        .px(12.0)
        .py(9.0)
        .gap(10.0)
        .items_center()
        .justify_between()
        .radius(radii::LG)
        .fill(p.surface)
        .border(1.0, p.border)
        .border_layout()
        .hover(p.sidebar_row_hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut UiState| {
            s.dispatch(UiAction::OpenRightPanelTab {
                kind: RightPanelTabKind::SideChat,
                title: sub_title.clone(),
                target_ref: Some(sub_id.clone()),
            });
        })
        .child(
            row()
                .gap(8.0)
                .items_center()
                .grow(1.0)
                .shrink()
                .child(icon(&icons::BOT, 15.0).color(p.accent))
                .child(
                    col()
                        .gap(2.0)
                        .shrink()
                        .child(text(&sub.title).font(ty.xs_medium).color(p.text).truncate())
                        .child(
                            text(&sub.model_label)
                                .font(ty.t2xs)
                                .color(p.text_muted),
                        ),
                ),
        )
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(
                    row()
                        .gap(5.0)
                        .items_center()
                        .child(el().size(6.0, 6.0).radius(3.0).fill(pill.dot))
                        .child(text(pill.label).font(ty.t2xs_medium).color(pill.text)),
                )
                .child(
                    text(&sub.elapsed_label)
                        .font(ty.tnum_2xs)
                        .color(p.icon_muted),
                )
                .child(icon(&icons::CHEVRON_RIGHT, 13.0).color(p.icon_muted)),
        )
}

fn lifecycle_divider_view(div: &LifecycleDividerVm, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;
    let ic = icons::by_name(&div.icon_name).unwrap_or(&icons::GIT_FORK);

    row()
        .key(format!("divider-{}", div.id))
        .w_full()
        .py(4.0)
        .gap(10.0)
        .items_center()
        .child(el().grow(1.0).h(1.0).fill(p.border))
        .child(
            row()
                .gap(5.0)
                .items_center()
                .child(icon(ic, 12.0).color(p.icon_muted))
                .child(text(&div.label).font(ty.t2xs_medium).color(p.text_muted)),
        )
        .child(el().grow(1.0).h(1.0).fill(p.border))
}

fn worktree_setup_card_view(wt: &WorktreeSetupVm, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;
    let status_color = match wt.status {
        WorkStatus::Running => p.info_fg,
        WorkStatus::Succeeded => p.success_fg,
        WorkStatus::Failed | WorkStatus::Declined => p.error_fg,
    };

    col()
        .key(format!("wt-setup-{}", wt.id))
        .w_full()
        .padding(12.0)
        .gap(6.0)
        .radius(radii::LG)
        .fill(p.surface)
        .border(1.0, p.border)
        .border_layout()
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    row()
                        .gap(6.0)
                        .items_center()
                        .child(icon(&icons::FOLDER_GIT_2, 14.0).color(status_color))
                        .child(
                            text(format!("Worktree {} · {}", wt.branch, wt.script_name))
                                .font(ty.xs_medium)
                                .color(p.text),
                        ),
                )
                .child(
                    row()
                        .h(22.0)
                        .px(8.0)
                        .center()
                        .radius(radii::SM)
                        .fill(p.toolbar_control)
                        .hover(p.sidebar_row_hover)
                        .cursor(Cursor::Pointer)
                        .on_press(|s: &mut UiState| {
                            s.dispatch(UiAction::ToggleTerminalDrawer);
                        })
                        .child(text("Open terminal").font(ty.t2xs_medium).color(p.text)),
                ),
        )
        .child(
            text(&wt.output)
                .font(ty.code)
                .color(p.text_muted)
                .wrap(),
        )
}
