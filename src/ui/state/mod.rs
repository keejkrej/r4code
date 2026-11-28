//! Reactive UI state model, view-models, action reducer, backend command sink,
//! and all 13 deterministic visual-parity scenes.

pub mod actions;
pub mod app_state;
pub mod scenes;
pub mod view_models;

pub use actions::{CallbackCommandSink, UiAction, UiCommand, UiCommandSink, VecCommandSink};
pub use app_state::{NO_PROJECT_FILTER_ID, UiState};
pub use scenes::{FIXED_TIMESTAMP, SCENE_NAMES, apply_scene, rune_scenes, state_for_scene};
pub use view_models::{
    AgentTaskStatus, AgentTaskVm, AppStateSnapshotVm, ApprovalOptionVm, ApprovalRequestVm,
    AssistantMessageVm, CommandPaletteItemVm, CommandPaletteMode, CommandPaletteVm,
    ComposerAttachmentKind, ComposerAttachmentVm, ComposerPopupItemVm, ComposerPopupKind,
    ComposerState, ContextChipVm, DialogVm, DiffFileStatus, DiffFileVm, DiffHunkVm, DiffLayoutMode,
    DiffLineKind, DiffLineVm, DiffScope, EffortDisplay, EnvironmentVm, FileNodeVm, FilePreviewKind,
    FilePreviewVm, FollowUpBehavior, ImageAttachmentVm, InteractionMode, IssueItemVm,
    KeybindingRowVm, LifecycleDividerVm, ModelCapabilitiesVm, ModelVm, PendingUserInputVm,
    PermissionMode, PrBadgeVm, PrStateVm, ProjectScriptVm, ProjectVm, ProposedPlanVm,
    ProviderHealthStatus, ProviderVm, PullRequestItemVm, QueuedRunVm, ReasoningEffort,
    RightPanelTabKind, RightPanelTabVm, SendShortcut, SettingsCategory, SettingsVm, SidebarMode,
    SidebarSectionKind, SplitAxis, SubagentNodeVm, SystemBannerKind, SystemBannerVm,
    TerminalCellVm, TerminalColorVm, TerminalGridVm, TerminalPaneVm, TerminalTabVm,
    ThreadDetailsVm, ThreadStatus, ThreadVm, TimelineEntryVm, TimestampFormat, ToastKind, ToastVm,
    ToolCallVisibility, ToolKind, UndoNoticeVm, UsageDailyPointVm, UsageLimitVm, UsageMetric,
    UsageModelRowVm, UsagePeriod, UsageProviderShareVm, UsageVm, UserInputOptionVm,
    UserInputQuestionVm, UserMessageVm, WorkLogGroupVm, WorkLogItemVm, WorkStatus,
    WorkspaceEnvMode, WorkspaceSearchHitVm, WorktreeSetupVm,
};

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::ui::theme::{AppearanceMode, ThemeMode, ThemePreset};

    use super::*;

    #[test]
    fn all_13_scene_fixtures_construct_cleanly() {
        assert_eq!(SCENE_NAMES.len(), 13);
        for &name in SCENE_NAMES {
            let state = state_for_scene(name).unwrap_or_else(|| panic!("missing scene {name}"));
            assert_eq!(state.active_scene, name);
            match name {
                "empty-welcome" => {
                    assert!(state.projects.is_empty());
                    assert!(state.active_thread_id.is_none());
                }
                "active-chat-dark" => {
                    assert_eq!(state.resolved_theme(false).mode, ThemeMode::Dark);
                    assert_eq!(state.projects.len(), 3);
                    assert!(!state.active_timeline().is_empty());
                    assert!(state.thread_details_open);
                }
                "active-chat-light" => {
                    assert_eq!(state.resolved_theme(true).mode, ThemeMode::Light);
                    assert_eq!(state.projects.len(), 3);
                }
                "approval-and-plan" => {
                    let tl = state.active_timeline();
                    assert!(tl.iter().any(|e| matches!(e, TimelineEntryVm::PendingApproval(_))));
                    assert!(tl.iter().any(|e| matches!(e, TimelineEntryVm::ProposedPlan(_))));
                    assert_eq!(state.thread_details.tasks.len(), 3);
                }
                "diff-and-details" => {
                    assert!(!state.thread_details_open);
                    assert!(state.right_panel_open);
                    assert_eq!(state.diff_files.len(), 2);
                }
                "files-and-terminal" => {
                    assert!(!state.thread_details_open);
                    assert!(state.right_panel_open);
                    assert!(state.file_preview.is_some());
                    assert!(state.terminal_open);
                    assert_eq!(state.terminal_tabs.len(), 1);
                }
                "command-palette" => {
                    assert!(state.command_palette.open);
                    assert!(!state.command_palette.items.is_empty());
                }
                "model-picker" => {
                    assert!(state.composer.model_picker_open);
                    assert_eq!(state.composer.provider_id, "codex");
                    assert_eq!(state.composer_effort_id, "high");
                }
                "settings-appearance" => {
                    assert!(state.settings_open);
                    assert_eq!(state.settings.active_category, SettingsCategory::Appearance);
                }
                "usage-view" => {
                    assert!(state.usage_open);
                    assert_eq!(state.usage.period, UsagePeriod::Month);
                    assert_eq!(state.usage.metric, UsageMetric::Cost);
                    assert!(!state.usage.daily_points.is_empty());
                    assert!(!state.usage.limits.is_empty());
                    assert!(state.usage.cache_read_tokens > 0);
                }
                "sidebar-folders" => {
                    assert_eq!(state.settings.sidebar_mode, SidebarMode::ProjectFolders);
                    assert!(!state.composer.model_picker_open);
                }
                "settings-providers" => {
                    assert!(state.settings_open);
                    assert_eq!(state.settings.active_category, SettingsCategory::Providers);
                    assert_eq!(state.selected_settings_provider_id.as_deref(), Some("codex"));
                    assert!(!state.settings_provider_binary_edit.text.is_empty());
                }
                "usage-tokens" => {
                    assert!(state.usage_open);
                    assert_eq!(state.usage.metric, UsageMetric::Tokens);
                    assert!(state.usage.cache_write_tokens > 0);
                }
                other => panic!("unexpected scene {other}"),
            }
        }
        assert!(state_for_scene("nonexistent").is_none());
    }

    #[test]
    fn reducer_actions_mutate_state_and_emit_backend_commands() {
        let sink = Arc::new(VecCommandSink::new());
        let mut state = state_for_scene("active-chat-dark")
            .unwrap()
            .with_command_sink(sink.clone());

        // Send prompt emits SendMessage (with attachments/fast_mode/compact) and appends UserMessage.
        let before_len = state.active_timeline().len();
        state.composer.prompt.replace_text("Ship Wave 6!");
        state.composer.fast_mode = true;
        state.dispatch(UiAction::SendPrompt { steer: false });
        assert_eq!(state.active_timeline().len(), before_len + 1);
        assert!(state.composer.prompt.text.is_empty());
        assert_eq!(state.composer_prompt_history, vec!["Ship Wave 6!".to_string()]);

        // Stash & Pop round trip.
        state.composer.prompt.replace_text("Draft to stash");
        state.dispatch(UiAction::StashPrompt);
        assert_eq!(state.composer.stash_count, 1);
        assert!(state.composer.prompt.text.is_empty());
        state.dispatch(UiAction::PopStashedPrompt);
        assert_eq!(state.composer.prompt.text, "Draft to stash");
        assert_eq!(state.composer.stash_count, 0);

        // Settle + Undo round trip.
        let tid = state.active_thread_id.clone().unwrap();
        state.dispatch(UiAction::SettleThread {
            thread_id: tid.clone(),
            settled: true,
        });
        assert!(state.active_thread().unwrap().settled);
        assert!(state.undo_notice.is_some());
        state.dispatch(UiAction::UndoLastThreadAction);
        assert!(!state.active_thread().unwrap().settled);

        // Theme & appearance changes emit SaveSettings(Box<SettingsVm>).
        state.dispatch(UiAction::SetThemePreset(ThemePreset::Grove));
        state.dispatch(UiAction::SetAppearanceMode(AppearanceMode::Light));
        assert_eq!(state.settings.theme_preset, ThemePreset::Grove);
        assert_eq!(state.settings.appearance, AppearanceMode::Light);

        // Panel toggles auto-hide thread_details when right_panel opens and emit TerminalEnsureOpen.
        assert!(state.thread_details_open);
        state.dispatch(UiAction::ToggleSidebar);
        assert!(!state.sidebar_pane.is_open());
        state.dispatch(UiAction::ToggleRightPanel);
        assert!(state.right_panel_open);
        assert!(!state.thread_details_open);
        state.dispatch(UiAction::ToggleTerminalDrawer);
        assert!(state.terminal_open);
        assert!(state.terminal_tabs.is_empty()); // no fake blank tab!

        // In-thread find computes real matches.
        state.in_thread_find.replace_text("sidebar");
        state.dispatch(UiAction::OpenInThreadFind);
        assert!(state.in_thread_find_total >= 2);

        // Command palette navigation works even when items is empty.
        state.command_palette.items.clear();
        state.dispatch(UiAction::OpenCommandPalette(CommandPaletteMode::ThemePicker));
        state.dispatch(UiAction::StepCommandPaletteSelection(1));
        assert_eq!(state.command_palette.selected_index, 1);
        assert_eq!(state.palette_preview_theme, Some(ThemePreset::T3Chat));

        // Functional parity commands: unread, select, create with optimistic_id, diff layout/scope.
        state.dispatch(UiAction::MarkThreadUnread(tid.clone()));
        assert!(state.active_thread().unwrap().unread);
        state.dispatch(UiAction::SelectThread(tid.clone()));
        assert!(!state.active_thread().unwrap().unread);
        state.dispatch(UiAction::SetDiffLayout(DiffLayoutMode::Split));
        state.dispatch(UiAction::SetDiffScope(DiffScope::BranchRange));
        state.dispatch(UiAction::CreateNewThread {
            project_id: Some("project-r4code".into()),
            env_mode: WorkspaceEnvMode::Local,
        });

        // Wave 7A functional parity: diff toggles persist settings, usage triggers refresh,
        // dynamic effort IDs, provider/model management, and workspace skills/side chat.
        state.dispatch(UiAction::ToggleDiffHideTests);
        state.dispatch(UiAction::ToggleDiffWrap);
        assert!(state.diff_hide_tests);
        assert!(state.settings.diff_hide_test_files);
        assert!(state.diff_wrap);
        assert!(state.settings.diff_wrap_lines);

        state.dispatch(UiAction::SetUsagePeriod(UsagePeriod::Quarter));
        state.dispatch(UiAction::SetUsageMetric(UsageMetric::Tokens));
        state.dispatch(UiAction::SetComposerEffortId("xhigh".into()));
        assert_eq!(state.composer_effort_id, "xhigh");
        assert_eq!(state.composer.effort, ReasoningEffort::XHigh);

        state.dispatch(UiAction::ToggleProviderEnabled {
            provider_id: "codex".into(),
            enabled: false,
        });
        state.dispatch(UiAction::ToggleModelEnabled {
            provider_id: "codex".into(),
            model_id: "gpt-5.4".into(),
            enabled: false,
        });
        state.dispatch(UiAction::AddCustomModel {
            provider_id: "codex".into(),
            slug: "gpt-5.5-preview".into(),
            display_name: "GPT-5.5 Preview".into(),
        });
        state.dispatch(UiAction::RefreshFileTree);
        state.dispatch(UiAction::SendSideChatMessage {
            thread_id: tid.clone(),
            text: "Summarize diff".into(),
        });
        state.dispatch(UiAction::LoadWorkspaceSkills);
        state.dispatch(UiAction::RestoreDefaultSettings);

        let commands = sink.take();
        assert!(commands.iter().any(|c| matches!(
            c,
            UiCommand::SendMessage { text, fast_mode: true, .. } if text == "Ship Wave 6!"
        )));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::SettleThread { settled: true, .. })));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::SettleThread { settled: false, .. })));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::MarkThreadUnread { thread_id } if thread_id == &tid)));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::SelectThread { thread_id } if thread_id == &tid)));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::CreateThread { optimistic_id: Some(_), .. })));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::TerminalEnsureOpen { .. })));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::RefreshDiffScope { scope: DiffScope::BranchRange, .. })));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::SaveSettings(s) if s.theme_preset == ThemePreset::Grove)));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::SaveSettings(s) if s.diff_hide_test_files && s.diff_wrap_lines)));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::RefreshUsage { period: UsagePeriod::Quarter, .. })));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::ToggleProviderEnabled { provider_id, enabled: false } if provider_id == "codex")));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::ToggleModelEnabled { provider_id, model_id, enabled: false } if provider_id == "codex" && model_id == "gpt-5.4")));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::AddCustomModel { provider_id, slug, .. } if provider_id == "codex" && slug == "gpt-5.5-preview")));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::RefreshFileTree { .. })));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::SendSideChatMessage { text, .. } if text == "Summarize diff")));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::LoadWorkspaceSkills { .. })));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::RestoreDefaultSettings)));
        assert!(commands.iter().any(|c| matches!(c, UiCommand::SaveAppState(_))));
    }

    #[test]
    fn approval_and_user_input_submission_emits_commands() {
        let sink = Arc::new(VecCommandSink::new());
        let mut state = state_for_scene("approval-and-plan")
            .unwrap()
            .with_command_sink(sink.clone());
        let tid = state.active_thread_id.clone().unwrap();

        state.dispatch(UiAction::RespondApproval {
            thread_id: tid.clone(),
            request_id: "req-approve-cmd".into(),
            decision_id: "accept".into(),
        });
        assert!(
            !state
                .active_timeline()
                .iter()
                .any(|e| matches!(e, TimelineEntryVm::PendingApproval(_)))
        );

        state.composer.pending_user_input = Some(PendingUserInputVm {
            request_id: "req-q1".into(),
            active_index: 0,
            questions: vec![UserInputQuestionVm {
                id: "q1".into(),
                prompt_markdown: "Layout?".into(),
                multi_select: false,
                options: vec![UserInputOptionVm {
                    id: "split".into(),
                    label: "Split".into(),
                    description: None,
                    selected: false,
                }],
                custom_answer: String::new(),
            }],
        });
        state.dispatch(UiAction::SelectUserInputOption {
            question_idx: 0,
            option_id: "split".into(),
        });
        state.dispatch(UiAction::SubmitUserInput);
        assert!(state.composer.pending_user_input.is_none());

        let commands = sink.take();
        assert!(commands.iter().any(|c| matches!(
            c,
            UiCommand::RespondApproval { request_id, decision_id, .. }
            if request_id == "req-approve-cmd" && decision_id == "accept"
        )));
        assert!(commands.iter().any(|c| matches!(
            c,
            UiCommand::SubmitUserInput { request_id, answers, .. }
            if request_id == "req-q1" && answers[0].1 == vec!["split".to_string()]
        )));
    }
}
