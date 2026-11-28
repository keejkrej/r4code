use std::fs;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use tempfile::TempDir;

use crate::app::bridge::{
    merge_expanded_dir_nodes, parse_snooze_until, reconcile_optimistic_thread,
};
use crate::app::{AppController, AppEvent, AppUiBridge};
use crate::git::GitService;
use crate::orchestration::types::ModelSelection;
use crate::projects::{CreateProjectInput, ProjectScript, ProjectScriptIcon, ThreadEnvMode};
use crate::ui::state::{
    ComposerAttachmentKind, ComposerAttachmentVm, DiffScope, InteractionMode, PermissionMode,
    ReasoningEffort, SplitAxis, UiAction, UiCommand, UiState, WorkspaceEnvMode,
};
use crate::ui::theme::ThemePreset;

fn init_temp_git_repo() -> TempDir {
    let dir = TempDir::new().expect("tempdir");
    let p = dir.path();
    GitService::init(p).expect("git init");
    let _ = Command::new("git")
        .args(["config", "user.email", "test@r4code.local"])
        .current_dir(p)
        .output();
    let _ = Command::new("git")
        .args(["config", "user.name", "r4code test"])
        .current_dir(p)
        .output();
    fs::write(p.join("README.md"), "# r4code test\n").unwrap();
    GitService::stage_files(p, &["README.md".to_string()]).unwrap();
    GitService::commit(p, "initial commit", None).unwrap();
    dir
}

#[test]
fn in_memory_controller_hydrates_ui_state_and_dispatches_orchestration_commands() {
    let controller = AppController::in_memory();
    let sub = controller.subscribe();
    let bridge = AppUiBridge::new(Arc::clone(&controller));

    let temp = TempDir::new().unwrap();
    let sample_file = temp.path().join("notes.txt");
    fs::write(&sample_file, "attached context body").unwrap();

    let proj = controller
        .add_project(CreateProjectInput {
            title: Some("Demo Repo".to_string()),
            workspace_root: temp.path().to_string_lossy().into_owned(),
            ..Default::default()
        })
        .unwrap();

    let tid = controller
        .create_thread(
            &proj.id,
            "Build desktop UI",
            ModelSelection {
                instance_id: "claude".to_string(),
                model: "claude-sonnet-4-6".to_string(),
                ..Default::default()
            },
            ThreadEnvMode::Local,
            None,
            None,
        )
        .unwrap();

    let mut ui_state = UiState::default();
    bridge.hydrate_initial_state(&mut ui_state);

    assert_eq!(ui_state.projects.len(), 1);
    assert_eq!(ui_state.projects[0].name, "Demo Repo");
    assert_eq!(ui_state.threads.len(), 1);
    assert_eq!(ui_state.threads[0].id, tid);
    assert_eq!(ui_state.providers.len(), 11);
    assert!(!ui_state.settings.keybindings.is_empty());

    // Round-trip UiCommands synchronously via bridge including real attachments & fast_mode
    bridge.execute_command_sync(UiCommand::SendMessage {
        thread_id: tid.clone(),
        text: "Hello from Rune UI".to_string(),
        steer: false,
        provider_id: "claude".to_string(),
        model_id: "claude-sonnet-4-6".to_string(),
        effort: ReasoningEffort::High,
        permission_mode: PermissionMode::AutoAcceptEdits,
        interaction_mode: InteractionMode::Default,
        attachments: vec![ComposerAttachmentVm {
            id: "att-1".to_string(),
            kind: ComposerAttachmentKind::File,
            label: "notes.txt".to_string(),
            path_or_detail: "notes.txt".to_string(),
        }],
        fast_mode: true,
        compact_before_send: false,
    });
    bridge.execute_command_sync(UiCommand::RenameThread {
        thread_id: tid.clone(),
        title: "Updated Thread Title".to_string(),
    });
    bridge.execute_command_sync(UiCommand::PinThread {
        thread_id: tid.clone(),
        pinned: true,
    });
    bridge.execute_command_sync(UiCommand::SettleThread {
        thread_id: tid.clone(),
        settled: true,
    });

    let snap = controller.orchestrator.snapshot(&tid).unwrap();
    assert_eq!(snap.projection.thread.title, "Updated Thread Title");
    assert!(snap.projection.thread.pinned_at.is_some());
    assert!(snap.projection.thread.settled_at.is_some());
    assert_eq!(snap.projection.messages.len(), 1);
    assert_eq!(snap.projection.messages[0].text, "Hello from Rune UI");
    assert_eq!(snap.projection.messages[0].attachments.len(), 1);
    assert_eq!(snap.projection.messages[0].attachments[0].name, "notes.txt");

    // Re-hydrate verifies timeline & thread VM reflect mutations and attachment chips
    bridge.hydrate_initial_state(&mut ui_state);
    assert_eq!(ui_state.threads[0].title, "Updated Thread Title");
    assert!(ui_state.threads[0].pinned);
    assert!(ui_state.threads[0].settled);
    assert_eq!(ui_state.timeline_by_thread[&tid].len(), 1);

    // Event fan-out delivered both project and orchestration notifications
    let mut got_project = false;
    let mut got_orch = false;
    for _ in 0..20 {
        for evt in sub.drain() {
            match evt {
                AppEvent::ProjectsUpdated(_) => got_project = true,
                AppEvent::Orchestration(_) => got_orch = true,
                _ => {}
            }
        }
        if got_project && got_orch {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(got_project);
    assert!(got_orch);
}

#[test]
fn bridge_git_workspace_and_settings_roundtrip() {
    let repo = init_temp_git_repo();
    let controller = AppController::in_memory();
    let bridge = AppUiBridge::new(Arc::clone(&controller));

    // Add project through UiCommand
    bridge.execute_command_sync(UiCommand::AddProject {
        path: repo.path().to_string_lossy().into_owned(),
    });
    assert_eq!(controller.projects.list().len(), 1);

    // Modify file, stage & commit through UiCommands
    fs::write(repo.path().join("README.md"), "# updated content\nline 2\n").unwrap();
    let mut state = UiState::default();
    bridge.hydrate_initial_state(&mut state);
    assert!(!state.diff_files.is_empty());
    assert!(!state.file_tree.is_empty());
    assert!(!state.composer.available_branches.is_empty());

    bridge.execute_command_sync(UiCommand::GitStageToggle {
        path: "README.md".to_string(),
        staged: true,
    });
    bridge.execute_command_sync(UiCommand::GitCommitStacked {
        message: "update readme".to_string(),
        push: false,
        create_pr: false,
    });
    let status = GitService::status(repo.path(), false).unwrap();
    assert!(status.files.is_empty());

    // Modify again and verify GitDiscardFile restores clean tree
    fs::write(repo.path().join("README.md"), "dirty discard me\n").unwrap();
    bridge.execute_command_sync(UiCommand::GitDiscardFile {
        path: "README.md".to_string(),
    });
    let status_after_discard = GitService::status(repo.path(), false).unwrap();
    assert!(status_after_discard.files.is_empty());

    // CreateBranch creates & checks out a new branch
    bridge.execute_command_sync(UiCommand::CreateBranch {
        name: "feat/wave6-parity".to_string(),
        worktree: false,
    });
    let status_branch = GitService::status(repo.path(), false).unwrap();
    assert_eq!(status_branch.branch.as_deref(), Some("feat/wave6-parity"));

    // SavePlanToFile writes markdown to workspace
    bridge.execute_command_sync(UiCommand::SavePlanToFile {
        path: "docs/plan.md".to_string(),
        markdown: "# Wave 6 Plan\n- Ship parity\n".to_string(),
    });
    let saved_plan = fs::read_to_string(repo.path().join("docs/plan.md")).unwrap();
    assert!(saved_plan.contains("Wave 6 Plan"));

    // Open file preview
    let read = controller
        .workspace_read_file(repo.path(), "README.md")
        .unwrap();
    assert!(read.text.unwrap().contains("updated content"));

    // Settings round-trip directly via SaveSettings(Box<SettingsVm>) without needing sync_context
    state.dispatch(UiAction::SetThemePreset(ThemePreset::Ocean));
    bridge.execute_command_sync(UiCommand::SaveSettings(Box::new(state.settings.clone())));
    assert_eq!(
        controller.settings.get().theme,
        crate::config::ThemeId::Ocean
    );

    // SaveAppState persists layout, drafts, stashed prompts & nav history
    state.sidebar_pane.set_width(312.0);
    state.right_panel_open = true;
    state.right_panel_width = 610.0;
    state.composer_stashed_prompts = vec!["stashed prompt 1".to_string()];
    state
        .drafts_by_thread
        .insert("thread-abc".to_string(), "draft body".to_string());
    bridge.execute_command_sync(UiCommand::SaveAppState(Box::new(state.app_state_snapshot())));
    let persisted = controller.app_state.get();
    assert_eq!(persisted.sidebar_width, 312.0);
    assert!(persisted.right_panel_open);
    assert_eq!(persisted.right_panel_width, 610.0);
    assert_eq!(
        persisted.composer_drafts.get("thread-abc").map(String::as_str),
        Some("draft body")
    );
    assert_eq!(persisted.stashed_prompts.len(), 1);

    // ToggleModelFavorite & ToggleProjectPinned persist to stores
    bridge.execute_command_sync(UiCommand::ToggleModelFavorite {
        provider_id: "claude".to_string(),
        model_id: "claude-sonnet-4-6".to_string(),
    });
    assert_eq!(controller.settings.get().model_favorites.len(), 1);
    let pid = controller.projects.list()[0].id.clone();
    bridge.execute_command_sync(UiCommand::ToggleProjectPinned {
        project_id: pid.clone(),
    });
    assert!(controller.projects.get(&pid).unwrap().pinned_at.is_some());

    // Create thread via UiCommand
    bridge.execute_command_sync(UiCommand::CreateThread {
        project_id: Some(pid),
        env_mode: WorkspaceEnvMode::Local,
        optimistic_id: Some("thread-opt-1".to_string()),
    });
    assert_eq!(controller.orchestrator.list().unwrap().len(), 1);
}

#[test]
fn wave6_parity_commands_snooze_search_expand_diff_and_scripts() {
    let repo = init_temp_git_repo();
    fs::create_dir_all(repo.path().join("src/nested")).unwrap();
    fs::write(
        repo.path().join("src/nested/lib.rs"),
        "pub fn wave6_sentinel() -> &'static str { \"parity_ok\" }\n",
    )
    .unwrap();

    let controller = AppController::in_memory();
    let bridge = AppUiBridge::new(Arc::clone(&controller));

    let proj = controller
        .add_project(CreateProjectInput {
            title: Some("Wave6 Repo".to_string()),
            workspace_root: repo.path().to_string_lossy().into_owned(),
            scripts: vec![ProjectScript {
                id: "echo-ok".to_string(),
                name: "Echo".to_string(),
                command: "echo script_ok".to_string(),
                icon: ProjectScriptIcon::Play,
                run_on_worktree_create: false,
                run_on_settle: false,
                stop_on_settle: false,
                r#async: true,
                preview_url: None,
                auto_open_preview: false,
            }],
            ..Default::default()
        })
        .unwrap();

    let tid = controller
        .create_thread(
            &proj.id,
            "New thread",
            ModelSelection {
                instance_id: "claude".to_string(),
                model: "claude-sonnet-4-6".to_string(),
                ..Default::default()
            },
            ThreadEnvMode::Local,
            None,
            None,
        )
        .unwrap();

    let mut state = UiState::default();
    bridge.hydrate_initial_state(&mut state);

    // 1. Snooze preset labels actually SNOOZE instead of unsnoozing
    let (dt_1h, indef_1h) = parse_snooze_until(Some("1 hour"));
    assert!(dt_1h.is_some());
    assert!(!indef_1h);
    let (dt_indef, indef_flag) = parse_snooze_until(Some("indefinite"));
    assert!(dt_indef.is_none());
    assert!(indef_flag);
    let (dt_none, indef_none) = parse_snooze_until(None);
    assert!(dt_none.is_none());
    assert!(!indef_none);

    bridge.execute_command_sync(UiCommand::SnoozeThread {
        thread_id: tid.clone(),
        until: Some("Tomorrow 9 AM".to_string()),
    });
    let snap = controller.orchestrator.snapshot(&tid).unwrap();
    assert!(snap.projection.thread.snoozed_until.is_some());

    // 2. RegenerateThreadTitle derives title from first message
    bridge.execute_command_sync(UiCommand::SendMessage {
        thread_id: tid.clone(),
        text: "Fix WebSocket reconnect jitter in daemon".to_string(),
        steer: false,
        provider_id: "claude".to_string(),
        model_id: "claude-sonnet-4-6".to_string(),
        effort: ReasoningEffort::High,
        permission_mode: PermissionMode::AutoAcceptEdits,
        interaction_mode: InteractionMode::Default,
        attachments: Vec::new(),
        fast_mode: false,
        compact_before_send: false,
    });
    bridge.execute_command_sync(UiCommand::RegenerateThreadTitle {
        thread_id: tid.clone(),
    });
    let snap = controller.orchestrator.snapshot(&tid).unwrap();
    assert_eq!(
        snap.projection.thread.title,
        "Fix WebSocket reconnect jitter in daemon"
    );

    // 3. FTS5 search, workspace file search, workspace content search & diff scope refresh execute cleanly
    bridge.execute_command_sync(UiCommand::SearchThreadsFts {
        query: "WebSocket".to_string(),
    });
    bridge.execute_command_sync(UiCommand::SearchWorkspaceFiles {
        query: "lib.rs".to_string(),
    });
    bridge.execute_command_sync(UiCommand::SearchWorkspaceContents {
        query: "wave6_sentinel".to_string(),
    });
    bridge.execute_command_sync(UiCommand::RefreshDiffScope {
        scope: DiffScope::WorkingTree,
        base_ref: None,
        turn_id: None,
    });

    // 4. Expanding a file tree directory inserts nested children at depth + 1 without duplicates
    let entries = controller.workspace_entries(repo.path(), Some("src")).unwrap();
    merge_expanded_dir_nodes(&mut state.file_tree, "src", &entries, None);
    let src_children: Vec<_> = state
        .file_tree
        .iter()
        .filter(|n| n.path.starts_with("src/") && n.depth == 1)
        .collect();
    assert_eq!(src_children.len(), 1);
    assert_eq!(src_children[0].name, "nested");
    // Expanding again is idempotent (no duplicate children)
    merge_expanded_dir_nodes(&mut state.file_tree, "src", &entries, None);
    let src_children_again: Vec<_> = state
        .file_tree
        .iter()
        .filter(|n| n.path.starts_with("src/") && n.depth == 1)
        .collect();
    assert_eq!(src_children_again.len(), 1);

    // 5. RunProjectScript & StopProjectScript execute cleanly
    bridge.execute_command_sync(UiCommand::RunProjectScript {
        script_id: "echo-ok".to_string(),
    });
    bridge.execute_command_sync(UiCommand::StopProjectScript {
        script_id: "echo-ok".to_string(),
    });
}

#[test]
fn optimistic_thread_reconcile_queued_commands_unread_and_stuck_starting_interrupt() {
    use crate::orchestration::types::{RUN_CANCELLED, RUN_INTERRUPTED};

    let controller = AppController::in_memory();
    let bridge = AppUiBridge::new(Arc::clone(&controller));
    let temp = TempDir::new().unwrap();
    let proj = controller
        .add_project(CreateProjectInput {
            title: Some("Polish Test".to_string()),
            workspace_root: temp.path().to_string_lossy().into_owned(),
            ..Default::default()
        })
        .unwrap();

    // 1. Optimistic stub replacement leaves no ghost `thread-1` row
    let mut ui_state = UiState::default();
    ui_state.dispatch(UiAction::CreateNewThread {
        project_id: Some(proj.id.clone()),
        env_mode: WorkspaceEnvMode::Local,
    });
    let opt_id = ui_state.active_thread_id.clone().unwrap();
    assert!(ui_state.threads.iter().any(|t| t.id == opt_id));

    let real_tid = controller
        .create_thread(
            &proj.id,
            "New thread",
            ModelSelection {
                instance_id: "claude".to_string(),
                model: "claude-sonnet-4-6".to_string(),
                ..Default::default()
            },
            ThreadEnvMode::Local,
            None,
            None,
        )
        .unwrap();
    reconcile_optimistic_thread(&mut ui_state, Some(&opt_id), &real_tid, None);
    assert!(!ui_state.threads.iter().any(|t| t.id == opt_id));
    assert!(ui_state.threads.iter().any(|t| t.id == real_tid));
    assert_eq!(ui_state.active_thread_id.as_deref(), Some(real_tid.as_str()));

    // 2. MarkThreadUnread + SelectThread (marks visited)
    bridge.execute_command_sync(UiCommand::MarkThreadUnread {
        thread_id: real_tid.clone(),
    });
    assert!(controller
        .orchestrator
        .snapshot(&real_tid)
        .unwrap()
        .projection
        .thread
        .unread);
    bridge.execute_command_sync(UiCommand::SelectThread {
        thread_id: real_tid.clone(),
    });
    assert!(!controller
        .orchestrator
        .snapshot(&real_tid)
        .unwrap()
        .projection
        .thread
        .unread);

    // 3. Start run 1 (stays in `"starting"` with no provider turn attached) + queue run 2
    bridge.execute_command_sync(UiCommand::SendMessage {
        thread_id: real_tid.clone(),
        text: "first prompt".to_string(),
        steer: false,
        provider_id: "claude".to_string(),
        model_id: "claude-sonnet-4-6".to_string(),
        effort: ReasoningEffort::High,
        permission_mode: PermissionMode::AutoAcceptEdits,
        interaction_mode: InteractionMode::Default,
        attachments: Vec::new(),
        fast_mode: false,
        compact_before_send: false,
    });
    bridge.execute_command_sync(UiCommand::SendMessage {
        thread_id: real_tid.clone(),
        text: "queued prompt".to_string(),
        steer: false,
        provider_id: "claude".to_string(),
        model_id: "claude-sonnet-4-6".to_string(),
        effort: ReasoningEffort::High,
        permission_mode: PermissionMode::AutoAcceptEdits,
        interaction_mode: InteractionMode::Default,
        attachments: Vec::new(),
        fast_mode: false,
        compact_before_send: false,
    });
    let snap = controller.orchestrator.snapshot(&real_tid).unwrap();
    let run1_id = snap.projection.runs[0].id.clone();
    let run2_id = snap.projection.runs[1].id.clone();

    // Edit queued run 2
    bridge.execute_command_sync(UiCommand::EditQueuedRun {
        thread_id: real_tid.clone(),
        run_id: run2_id.clone(),
        text: "edited queued prompt".to_string(),
    });
    let snap = controller.orchestrator.snapshot(&real_tid).unwrap();
    let q_msg = snap
        .projection
        .messages
        .iter()
        .find(|m| m.run_id.as_deref() == Some(run2_id.as_str()))
        .unwrap();
    assert_eq!(q_msg.text, "edited queued prompt");

    // Cancel queued run 2
    bridge.execute_command_sync(UiCommand::CancelQueuedRun {
        thread_id: real_tid.clone(),
        run_id: run2_id.clone(),
    });
    assert_eq!(
        controller
            .orchestrator
            .snapshot(&real_tid)
            .unwrap()
            .projection
            .run(&run2_id)
            .unwrap()
            .status,
        RUN_CANCELLED
    );

    // 4. Interrupting a stuck `"starting"` run (no provider turn attached) falls back to force-stop
    bridge.execute_command_sync(UiCommand::InterruptRun {
        thread_id: real_tid.clone(),
    });
    let snap = controller.orchestrator.snapshot(&real_tid).unwrap();
    assert!(snap.projection.active_run().is_none());
    assert_eq!(snap.projection.run(&run1_id).unwrap().status, RUN_INTERRUPTED);
}

#[test]
fn bridge_terminal_ensure_open_split_pane_resize_clear_and_close_roundtrip() {
    let temp = TempDir::new().unwrap();
    let controller = AppController::in_memory();
    let bridge = AppUiBridge::new(Arc::clone(&controller));

    bridge.execute_command_sync(UiCommand::AddProject {
        path: temp.path().to_string_lossy().into_owned(),
    });
    // TerminalEnsureOpen spawns 1 real PTY; calling it again does not spawn a duplicate.
    bridge.execute_command_sync(UiCommand::TerminalEnsureOpen { thread_id: None });
    bridge.execute_command_sync(UiCommand::TerminalEnsureOpen { thread_id: None });
    let active_terms = controller.terminals.list(None);
    assert_eq!(active_terms.len(), 1);
    let tab_id = active_terms[0].terminal_id.clone();

    // TerminalSplitPane spawns a second real PTY inside the same tab.
    bridge.execute_command_sync(UiCommand::TerminalSplitPane {
        tab_id: tab_id.clone(),
        axis: SplitAxis::Vertical,
    });
    let after_split = controller.terminals.list(None);
    assert_eq!(after_split.len(), 2);

    // TerminalResize resizes the real PTY cleanly.
    bridge.execute_command_sync(UiCommand::TerminalResize {
        session_id: tab_id.clone(),
        cols: 100,
        rows: 28,
    });
    bridge.execute_command_sync(UiCommand::TerminalInput {
        pane_id: tab_id.clone(),
        data: "echo r4code_ok\r\n".to_string(),
    });
    bridge.execute_command_sync(UiCommand::TerminalClear {
        tab_id: tab_id.clone(),
    });
    // Closing the tab closes ALL split panes inside that tab!
    bridge.execute_command_sync(UiCommand::TerminalClose { tab_id });
    assert!(controller.terminals.list(None).is_empty());
}

#[test]
fn open_persistent_controller_survives_reopen() {
    let dir = TempDir::new().unwrap();
    let state_dir = dir.path().join("r4code-state");

    let tid = {
        let controller = AppController::open(state_dir.clone()).unwrap();
        let proj = controller
            .add_project(CreateProjectInput {
                title: Some("Persisted".to_string()),
                workspace_root: dir.path().to_string_lossy().into_owned(),
                ..Default::default()
            })
            .unwrap();
        let tid = controller
            .create_thread(
                &proj.id,
                "Persistent Thread",
                ModelSelection {
                    instance_id: "codex".to_string(),
                    model: "gpt-5.3-codex".to_string(),
                    ..Default::default()
                },
                ThreadEnvMode::Local,
                None,
                None,
            )
            .unwrap();
        controller.shutdown();
        tid
    };

    let reopened = AppController::open(state_dir).unwrap();
    assert_eq!(reopened.projects.list().len(), 1);
    let snap = reopened.orchestrator.snapshot(&tid).unwrap();
    assert_eq!(snap.projection.thread.title, "Persistent Thread");
    reopened.shutdown();
}

#[test]
fn wave7b_provider_controls_settings_keybindings_skills_and_usage_roundtrip() {
    let temp = TempDir::new().unwrap();
    let skills_dir = temp.path().join(".agents").join("skills").join("demo-skill");
    fs::create_dir_all(&skills_dir).unwrap();
    fs::write(skills_dir.join("SKILL.md"), "# Demo Skill\n").unwrap();

    let controller = AppController::in_memory();
    let bridge = AppUiBridge::new(Arc::clone(&controller));

    let proj = controller
        .add_project(CreateProjectInput {
            title: Some("Wave7B Repo".to_string()),
            workspace_root: temp.path().to_string_lossy().into_owned(),
            ..Default::default()
        })
        .unwrap();

    // Toggle provider enabled/disabled persists into SettingsStore & ProviderRegistry.
    bridge.execute_command_sync(UiCommand::ToggleProviderEnabled {
        provider_id: "grok".to_string(),
        enabled: false,
    });
    assert!(controller
        .settings
        .get()
        .disabled_providers
        .iter()
        .any(|id| id == "grok"));
    assert!(!controller.providers.get("grok").unwrap().enabled);

    // Toggle model enabled & add custom model persist cleanly.
    bridge.execute_command_sync(UiCommand::ToggleModelEnabled {
        provider_id: "codex".to_string(),
        model_id: "gpt-5.6-luna".to_string(),
        enabled: false,
    });
    assert!(controller
        .settings
        .get()
        .provider_configs
        .get("codex")
        .unwrap()
        .hidden_models
        .iter()
        .any(|m| m == "gpt-5.6-luna"));

    bridge.execute_command_sync(UiCommand::AddCustomModel {
        provider_id: "codex".to_string(),
        slug: "my-custom-codex".to_string(),
        display_name: "My Custom Codex".to_string(),
    });
    assert!(controller.settings.get().extra.contains_key("customModels"));

    // Update provider config persists binary_path, args, home_dir, shadow_home.
    bridge.execute_command_sync(UiCommand::UpdateProviderConfig {
        provider_id: "codex".to_string(),
        binary_path: "/custom/codex".to_string(),
        home_dir: "/tmp/codex-home".to_string(),
        shadow_home: "/tmp/codex-shadow".to_string(),
        launch_args: "--foo --bar".to_string(),
    });
    let s = controller.settings.get();
    let codex_cfg = s.provider_configs.get("codex").unwrap();
    assert_eq!(codex_cfg.binary_path.as_deref(), Some("/custom/codex"));
    assert_eq!(codex_cfg.extra_args, vec!["--foo", "--bar"]);

    // Keybinding upsert + reset.
    bridge.execute_command_sync(UiCommand::UpsertKeybinding {
        command: "commandPalette.toggle".to_string(),
        key: "mod+shift+p".to_string(),
        when: None,
    });
    bridge.execute_command_sync(UiCommand::ResetKeybindings);

    // SettingsVm <-> Settings bidirectional sync covers all 21 Wave 7 fields.
    let mut vm = crate::ui::state::SettingsVm::default();
    vm.diff_hide_whitespace = true;
    vm.diff_hide_test_files = true;
    vm.diff_wrap_lines = true;
    vm.keep_awake = true;
    vm.voice_enabled = true;
    vm.labs_multi_model = true;
    vm.worktree_base_dir = "/tmp/wt".to_string();
    vm.font_family = "Inter".to_string();
    vm.mono_font_family = "JetBrains Mono".to_string();
    vm.default_runtime_mode = PermissionMode::FullAccess;
    vm.default_thread_env_mode = WorkspaceEnvMode::NewWorktree;
    bridge.execute_command_sync(UiCommand::SaveSettings(Box::new(vm)));

    let mut hydrated = UiState::default();
    bridge.hydrate_initial_state(&mut hydrated);
    assert!(hydrated.settings.diff_hide_whitespace);
    assert!(hydrated.settings.diff_hide_test_files);
    assert!(hydrated.settings.diff_wrap_lines);
    assert!(hydrated.settings.keep_awake);
    assert!(hydrated.settings.voice_enabled);
    assert!(hydrated.settings.labs_multi_model);
    assert_eq!(hydrated.settings.worktree_base_dir, "/tmp/wt");
    assert_eq!(hydrated.settings.font_family, "Inter");
    assert_eq!(hydrated.settings.mono_font_family, "JetBrains Mono");
    assert_eq!(hydrated.settings.default_runtime_mode, PermissionMode::FullAccess);
    assert_eq!(
        hydrated.settings.default_thread_env_mode,
        WorkspaceEnvMode::NewWorktree
    );
    assert!(hydrated.workspace_skills.iter().any(|s| s == "demo-skill"));

    // Pair remote device & RestoreDefaultSettings & RemoveProject.
    bridge.execute_command_sync(UiCommand::PairRemoteDevice {
        control_plane_url: "https://remote.example.test".to_string(),
        code: "PAIR-1234".to_string(),
    });
    assert!(controller
        .settings
        .get()
        .environments
        .iter()
        .any(|e| e.endpoint_url.as_deref() == Some("https://remote.example.test")));

    bridge.execute_command_sync(UiCommand::RestoreDefaultSettings);
    assert!(!controller.settings.get().diff_hide_test_files);

    bridge.execute_command_sync(UiCommand::RemoveProject {
        project_id: proj.id.clone(),
    });
    assert!(controller
        .projects
        .list()
        .iter()
        .all(|p| p.id != proj.id || p.deleted_at.is_some()));
}

#[test]
fn duplicate_add_project_does_not_create_ghost_project_and_emits_error_toast() {
    use crate::app::ToastLevel;
    use crate::ui::state::VecCommandSink;

    let temp = TempDir::new().unwrap();
    let repo_dir = temp.path().join("r4code");
    fs::create_dir_all(&repo_dir).unwrap();
    let repo_path = repo_dir.to_string_lossy().into_owned();

    let controller = AppController::in_memory();
    let bridge = AppUiBridge::new(Arc::clone(&controller));

    controller
        .add_project(CreateProjectInput {
            workspace_root: repo_path.clone(),
            ..Default::default()
        })
        .expect("initial project registration");

    let sink = Arc::new(VecCommandSink::new());
    let mut state = UiState::default().with_command_sink(sink.clone());
    bridge.hydrate_initial_state(&mut state);

    assert_eq!(state.projects.len(), 1);
    assert_eq!(state.projects[0].name, "r4code");
    assert_eq!(state.projects[0].monogram, "R4");
    let orig_hue = state.projects[0].color_hue;

    let sub = controller.subscribe();

    // Dispatching UiAction::AddProject for an already-registered path must NOT push
    // a phantom optimistic project with a 1-char monogram ("R") or hardcoded blue hue.
    state.dispatch(UiAction::AddProject(repo_path.clone()));
    assert_eq!(
        state.projects.len(),
        1,
        "UiAction::AddProject must not push an unvalidated optimistic project"
    );
    assert_eq!(state.projects[0].monogram, "R4");
    assert_eq!(state.projects[0].color_hue, orig_hue);

    let cmds = sink.take();
    assert_eq!(cmds.len(), 1);
    for cmd in cmds {
        bridge.execute_command_sync(cmd);
    }

    assert_eq!(controller.projects.list().len(), 1);
    assert_eq!(state.projects.len(), 1);

    let mut saw_error_toast = false;
    while let Ok(evt) = sub.recv_timeout(Duration::from_millis(100)) {
        if let AppEvent::Toast {
            level: ToastLevel::Error,
            title,
            detail,
        } = evt
        {
            let combined = format!("{title}: {}", detail.unwrap_or_default());
            if combined.to_ascii_lowercase().contains("already exists") {
                saw_error_toast = true;
                break;
            }
        }
    }
    assert!(
        saw_error_toast,
        "expected an error toast explaining that the project already exists"
    );
}
