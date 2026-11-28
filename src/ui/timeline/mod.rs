//! Conversation timeline view (`docs/parity-spec.md` §3.3).

pub mod approval_card;
pub mod assistant_row;
pub mod find_bar;
pub mod list;
pub mod markdown;
pub mod plan_card;
pub mod queued_runs;
pub mod user_row;
pub mod work_log;

use rune::{Cx, El, col};

use crate::ui::state::UiState;
use crate::ui::theme::ResolvedTheme;

use find_bar::{find_bar_view, minimap_rail_view};
use list::timeline_list_view;

/// Public Wave 3 entrypoint rendering the conversation timeline, subtle left-edge
/// turn indicator, and floating in-thread find bar.
pub fn timeline_view(state: &UiState, theme: &ResolvedTheme, _cx: &mut Cx<UiState>) -> El {
    let entries = state.active_timeline();
    let mut root = col()
        .key("timeline-root")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(timeline_list_view(state, theme));

    if !state.right_panel_open {
        if let Some(minimap) = minimap_rail_view(entries, theme) {
            root = root.child(minimap);
        }
    }
    if let Some(find_bar) = find_bar_view(state, theme) {
        root = root.child(find_bar);
    }

    root
}

#[cfg(test)]
mod tests {
    use super::work_log::visible_work_items;
    use crate::ui::state::{ToolCallVisibility, ToolKind, WorkLogGroupVm, WorkLogItemVm, WorkStatus};

    #[test]
    fn work_log_visibility_filters_items_correctly() {
        let group = WorkLogGroupVm {
            id: "g1".into(),
            thinking_label: Some("Worked for 2s".into()),
            reasoning_text: None,
            reasoning_expanded: false,
            collapsed: false,
            items: vec![
                WorkLogItemVm {
                    id: "i1".into(),
                    kind: ToolKind::Read,
                    summary: "Read a.rs".into(),
                    status: WorkStatus::Succeeded,
                    duration_label: "5ms".into(),
                    command_or_path: None,
                    output: None,
                    has_diff: false,
                    expanded: false,
                },
                WorkLogItemVm {
                    id: "i2".into(),
                    kind: ToolKind::Shell,
                    summary: "cargo test".into(),
                    status: WorkStatus::Failed,
                    duration_label: "1.2s".into(),
                    command_or_path: None,
                    output: None,
                    has_diff: false,
                    expanded: false,
                },
            ],
        };

        assert_eq!(visible_work_items(&group, ToolCallVisibility::ShowAll).len(), 2);
        let hidden_ok = visible_work_items(&group, ToolCallVisibility::HideSuccessful);
        assert_eq!(hidden_ok.len(), 1);
        assert_eq!(hidden_ok[0].id, "i2");
        assert!(visible_work_items(&group, ToolCallVisibility::HideAll).is_empty());
        assert!(visible_work_items(&group, ToolCallVisibility::Zen).is_empty());
    }
}
