//! Collapsible Work Log summary matching real T3 Code (`t3code-active-chat-dark/light.png`):
//! borderless muted `Worked for 1ms >` chevron row at rest, expanding cleanly on click.

use rune::{Cursor, El, col, icon, row, text};

use crate::ui::state::{
    RightPanelTabKind, ToolCallVisibility, UiAction, UiState, WorkLogGroupVm, WorkLogItemVm,
    WorkStatus,
};
use crate::ui::theme::{ResolvedTheme, icons, radii};

/// Filter work log items according to `ToolCallVisibility`.
pub fn visible_work_items(
    group: &WorkLogGroupVm,
    visibility: ToolCallVisibility,
) -> Vec<&WorkLogItemVm> {
    match visibility {
        ToolCallVisibility::ShowAll => group.items.iter().collect(),
        ToolCallVisibility::HideSuccessful => group
            .items
            .iter()
            .filter(|i| i.status != WorkStatus::Succeeded)
            .collect(),
        ToolCallVisibility::HideAll | ToolCallVisibility::Zen => Vec::new(),
    }
}

/// Render a Work Log summary (`Worked for 1ms >`) that expands inline to show reasoning
/// and individual tool call rows. Returns `None` if hidden by `Zen`.
pub fn work_log_group_view(
    thread_id: &str,
    group: &WorkLogGroupVm,
    visibility: ToolCallVisibility,
    theme: &ResolvedTheme,
) -> Option<El> {
    if visibility == ToolCallVisibility::Zen {
        return None;
    }

    let items = visible_work_items(group, visibility);
    if group.thinking_label.is_none() && items.is_empty() {
        return None;
    }

    let p = &theme.palette;
    let ty = &theme.ty;
    let label = group
        .thinking_label
        .as_deref()
        .unwrap_or("Worked")
        .to_string();
    let tid = thread_id.to_string();
    let gid = group.id.clone();
    let chevron = if group.collapsed {
        &icons::CHEVRON_RIGHT
    } else {
        &icons::CHEVRON_DOWN
    };

    // Borderless muted summary trigger matching `Worked for 1ms >` in t3code-active-chat-dark.png.
    let summary_trigger = row()
        .key(format!("wl-toggle-{}", group.id))
        .w_fit()
        .h(24.0)
        .gap(5.0)
        .items_center()
        .radius(radii::SM)
        .hover(p.sidebar_row_hover)
        .cursor(Cursor::Pointer)
        .label(format!("Toggle work log: {label}"))
        .on_press(move |s: &mut UiState| {
            s.dispatch(UiAction::ToggleWorkLogCollapsed {
                thread_id: tid.clone(),
                group_id: gid.clone(),
            });
        })
        .child(text(label).font(ty.sm).color(p.text_muted))
        .child(icon(chevron, 13.0).color(p.icon_muted));

    let mut root = col()
        .key(format!("worklog-{}", group.id))
        .w_full()
        .min_w(0.0)
        .gap(6.0)
        .child(summary_trigger);

    if !group.collapsed {
        let mut details = col()
            .w_full()
            .min_w(0.0)
            .gap(4.0)
            .pl(12.0)
            .py(4.0)
            .border_sides([0.0, 0.0, 0.0, 1.0], p.border);

        if let Some(reasoning) = &group.reasoning_text {
            details = details.child(
                text(reasoning)
                    .font(ty.xs)
                    .color(p.text_muted)
                    .wrap()
                    .selectable(true),
            );
        }

        for item in items {
            details = details.child(work_log_item_row(thread_id, &group.id, item, theme));
        }

        root = root.child(details);
    }

    Some(root)
}

fn work_log_item_row(
    thread_id: &str,
    group_id: &str,
    item: &WorkLogItemVm,
    theme: &ResolvedTheme,
) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;
    let tool_ic = icons::by_name(item.kind.icon_name()).unwrap_or(&icons::WRENCH);
    let (status_ic, status_color) = match item.status {
        WorkStatus::Running => (&icons::LOADER_2, p.info_fg),
        WorkStatus::Succeeded => (&icons::CHECK, p.success_fg),
        WorkStatus::Failed | WorkStatus::Declined => (&icons::CIRCLE_ALERT, p.error_fg),
    };

    let tid = thread_id.to_string();
    let gid = group_id.to_string();
    let iid = item.id.clone();

    let mut right = row().gap(6.0).items_center();
    if item.has_diff {
        let target = item.command_or_path.clone();
        right = right.child(
            row()
                .key(format!("wldiff-{}", item.id))
                .h(20.0)
                .px(6.0)
                .gap(4.0)
                .items_center()
                .radius(radii::SM)
                .fill(p.accent_surface)
                .border(1.0, p.border)
                .hover(p.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    if let Some(path) = target.as_deref() {
                        for f in &mut s.diff_files {
                            if f.path == path {
                                f.collapsed = false;
                            }
                        }
                    }
                    s.dispatch(UiAction::OpenRightPanelTab {
                        kind: RightPanelTabKind::Changes,
                        title: "Diff".to_string(),
                        target_ref: target.clone(),
                    });
                })
                .child(icon(&icons::GIT_BRANCH, 11.0).color(p.accent))
                .child(text("View diff").font(ty.t2xs_medium).color(p.text)),
        );
    }

    if !item.duration_label.is_empty() {
        right = right.child(
            text(&item.duration_label)
                .font(ty.tnum_2xs)
                .color(p.icon_muted),
        );
    }
    right = right.child(icon(status_ic, 13.0).color(status_color));

    let summary_row = row()
        .key(format!("wlitem-{}", item.id))
        .w_full()
        .min_h(24.0)
        .px(4.0)
        .py(2.0)
        .gap(8.0)
        .items_center()
        .justify_between()
        .radius(radii::SM)
        .hover(p.sidebar_row_hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut UiState| {
            s.dispatch(UiAction::ToggleWorkLogItemExpanded {
                thread_id: tid.clone(),
                group_id: gid.clone(),
                item_id: iid.clone(),
            });
        })
        .child(
            row()
                .gap(6.0)
                .items_center()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(icon(tool_ic, 12.5).color(p.icon_muted))
                .child(
                    text(&item.summary)
                        .font(ty.xs)
                        .color(p.text)
                        .truncate(),
                ),
        )
        .child(right);

    let mut container = col().w_full().min_w(0.0).gap(4.0).child(summary_row);

    if item.expanded {
        if let Some(output) = &item.output {
            container = container.child(
                col()
                    .key(format!("wlout-{}", item.id))
                    .w_full()
                    .min_w(0.0)
                    .px(10.0)
                    .py(8.0)
                    .radius(radii::MD)
                    .clip_rounded(radii::MD)
                    .fill(p.code_bg)
                    .border(1.0, p.border)
                    .border_layout()
                    .child(
                        text(output)
                            .font(ty.code)
                            .color(p.code_fg)
                            .wrap()
                            .wrap_anywhere()
                            .selectable(true),
                    ),
            );
        }
    }

    container
}
