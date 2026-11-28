//! Functional & Interactive End-to-End Parity Verification Suite for `r4code`.
//!
//! Covers all three parity pillars:
//! 1. Headless Rune UI Interactive Parity (`build_app_spec` + `App::headless_runtime`):
//!    - Rendering & layout verification across all 11 `SCENE_NAMES` (including `model-picker`)
//!    - Global keyboard shortcut routing, layered `Escape` dismissal, auto-hiding `thread_details_open`
//!      when right panel opens, In-thread Find live match counting/navigation, Command Palette
//!      fallback & `ThemePicker` live preview, and `PendingUserInput` quick-select & custom reply
//!    - All 6 `ThemePreset` x Dark/Light combinations + Sidebar / Diff / Tool Visibility / Chat Width modes
//!    - Interactive `UiAction` -> `UiCommand` -> `AppUiBridge` -> `AppController` end-to-end flows
//!    - Wave 6B live parity verification: `SaveSettings(Box<SettingsVm>)` non-reverting persistence,
//!      `SaveAppState(Box<AppStateSnapshotVm>)` layout/draft/stash restore across reopen, editable
//!      `TextEdit` buffers (`inline_rename_edit`, `dialog_*_edit`), snooze presets, attachments,
//!      FTS/workspace search, file-tree expansion, diff scopes, git discard/commit/branch/worktree,
//!      plan saving, project scripts, model favorites, project pinning, title regen, and real
//!      split-pane ConPTY terminal lifecycle
//! 2. Full Real-Backend E2E Round-Trip (Temp Dir + Real SQLite + Real Git Repo + Real ConPTY + Workspace FS):
//!    - `AppController::open` -> `add_project` + `t3.json` script discovery -> threads, triage, FTS5 search
//!    - Git status, working-tree diff, stage & commit, `CheckpointStore` capture & rollback
//!    - `WorkspaceFs` directory listing, fuzzy file search, regex content grep, file read & traversal guard
//!    - Real interactive ConPTY/PTY terminal spawn, echo marker, `TerminalScreenSnapshot` check, clean close
//!    - Full persistence across `AppController::shutdown` & reopen (`SettingsStore`, `KeybindingsStore`, `AppStateStore`, SQLite, projects)
//! 3. `r4code-mcp` Stdio Binary E2E Smoke Test:
//!    - Spawns `r4code-mcp` with `-state :memory:`, sends JSON-RPC `initialize` + `tools/list`, validates response & clean EOF exit.

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command as ProcessCommand, Stdio};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use chrono::{Duration as ChronoDuration, Utc};
use rune::{App, Env, Key, KeyEvent, Mods};
use serde_json::{Value, json};
use tempfile::TempDir;

use r4code::app::bridge::settings_to_vm;
use r4code::app::{AppController, AppUiBridge};
use r4code::config::{
    AppearanceMode as CfgAppearance, ChatWidth as CfgChatWidth, DiffColorScheme as CfgDiffColor,
    DiffLayout as CfgDiffLayout, EffortDisplay as CfgEffortDisplay, FollowUpBehavior as CfgFollowUp,
    KeybindingRule, SendShortcut as CfgSendShortcut, SidebarViewMode, ThemeId,
    TimestampFormat as CfgTimestampFormat, ToolCallVisibility as CfgToolVisibility,
};
use r4code::git::{CheckpointStore, DiffSource};
use r4code::orchestration::event::EVENT_CHECKPOINT_ROLLBACK_REQUESTED;
use r4code::orchestration::provider::{
    IngestInput, PROVIDER_EVENT_RUNTIME_REQUEST_UPDATED, PROVIDER_EVENT_SESSION_UPDATED,
    PROVIDER_EVENT_TURN_ITEM_UPDATED, ProviderEvent,
};
use r4code::orchestration::search::ThreadSearchQuery;
use r4code::orchestration::store::{EventFilter, Store};
use r4code::orchestration::types::{
    ModelSelection, ProviderCapabilities, ProviderSession, REQUEST_PENDING, REQUEST_USER_INPUT,
    RUN_QUEUED, ResponseCapability, RuntimeRequest, SESSION_READY, TurnItem, UserInputOption,
    UserInputQuestion,
};
use r4code::projects::{CreateProjectInput, ThreadEnvMode};
use r4code::terminal::OpenTerminalInput;
use r4code::ui::build_app_spec;
use r4code::ui::composer::editor::submit_composer_prompt;
use r4code::ui::shell::match_global_shortcut;
use r4code::ui::state::{
    CommandPaletteMode, ComposerAttachmentKind, ComposerAttachmentVm, ComposerPopupKind, DialogVm,
    DiffLayoutMode, DiffScope, EffortDisplay, FollowUpBehavior, PendingUserInputVm,
    ReasoningEffort, RightPanelTabKind, SCENE_NAMES, SendShortcut, SidebarMode, SplitAxis,
    TimestampFormat, ToolCallVisibility, UiAction, UiCommand, UiState, UsagePeriod,
    UserInputOptionVm, UserInputQuestionVm, VecCommandSink, WorkspaceEnvMode, apply_scene,
    state_for_scene,
};
use r4code::ui::theme::{
    AppearanceMode, ChatWidth, DiffColorScheme, ThemeMode, ThemePreset, layout,
};
use r4code::workspace::{EntryKind, SearchContentsInput, WorkspaceError};

fn mod_key(ch: char, shift: bool, alt: bool) -> KeyEvent {
    KeyEvent {
        key: Key::Command(ch),
        mods: Mods {
            cmd: true,
            ctrl: false,
            alt,
            shift,
            logo: false,
        },
    }
}

fn escape_key() -> KeyEvent {
    KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    }
}

fn send_key_and_frame(rt: &mut rune::Runtime<UiState>, ev: KeyEvent) {
    rt.key(ev);
    rt.frame(0.016);
}

fn run_git_cmd(cwd: &Path, args: &[&str]) {
    let out = ProcessCommand::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap_or_else(|e| panic!("failed to run git {:?}: {e}", args));
    assert!(
        out.status.success(),
        "git {:?} failed in {}:\nstdout: {}\nstderr: {}",
        args,
        cwd.display(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
}

fn init_temp_git_repo(dir: &Path) {
    run_git_cmd(dir, &["init", "-b", "main"]);
    run_git_cmd(dir, &["config", "user.name", "R4Code E2E"]);
    run_git_cmd(dir, &["config", "user.email", "e2e@r4code.local"]);

    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("README.md"),
        "# E2E Sample Repo\n\nInitial readme content.\n",
    )
    .unwrap();
    fs::write(
        dir.join("src").join("main.rs"),
        "fn main() {\n    println!(\"hello_v1\");\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("t3.json"),
        r#"{
  "scripts": [
    {
      "id": "unit-test",
      "name": "Run Tests",
      "command": "echo running_tests",
      "icon": "test"
    },
    {
      "name": "Lint Code",
      "command": "echo running_lint",
      "icon": "lint"
    }
  ]
}
"#,
    )
    .unwrap();

    run_git_cmd(dir, &["add", "."]);
    run_git_cmd(dir, &["commit", "-m", "Initial commit"]);
}

// =============================================================================
// PILLAR 1: Headless Rune UI Interactive Parity
// =============================================================================

#[test]
fn e2e_ui_all_13_scenes_render_and_settle_with_valid_layout() {
    assert_eq!(SCENE_NAMES.len(), 13, "expected all 13 visual-parity scenes");
    for required in ["model-picker", "settings-providers", "usage-tokens"] {
        assert!(
            SCENE_NAMES.contains(&required),
            "SCENE_NAMES must include '{required}'"
        );
    }

    for &scene_name in SCENE_NAMES {
        let mut rt = App::new(build_app_spec()).headless_runtime(
            (layout::WINDOW_DEFAULT_W, layout::WINDOW_DEFAULT_H),
            Env::new(true, 2.0),
        );
        assert!(
            apply_scene(&mut rt.state, scene_name),
            "apply_scene failed for {scene_name}"
        );
        rt.frame(0.0);
        rt.frame(0.016);

        let ([_rx, _ry, rw, rh], _ro) = rt
            .presented("shell-root-row")
            .unwrap_or_else(|| panic!("scene '{scene_name}' did not present shell-root-row"));
        assert!(
            rw >= 1400.0 && rh >= 850.0,
            "scene '{scene_name}' had degenerate root rect: w={rw}, h={rh}"
        );

        if scene_name == "empty-welcome" {
            assert!(
                rt.presented("shell-empty-drag-strip").is_some(),
                "scene 'empty-welcome' must present shell-empty-drag-strip"
            );
            assert!(
                rt.presented("shell-titlebar").is_none(),
                "scene 'empty-welcome' must hide shell-titlebar for 1:1 full-bleed welcome parity"
            );
        } else {
            let ([_x, _y, w, h], _opacity) = rt
                .presented("shell-titlebar")
                .unwrap_or_else(|| panic!("scene '{scene_name}' did not present shell-titlebar"));
            assert!(
                w > 100.0 && h > 0.0,
                "scene '{scene_name}' had degenerate titlebar rect: w={w}, h={h}"
            );
        }
        assert_eq!(
            rt.state.active_scene, scene_name,
            "active_scene mismatch for {scene_name}"
        );
    }
}

#[test]
fn e2e_ui_global_keyboard_shortcuts_and_layered_escape() {
    let mut rt = App::new(build_app_spec()).headless_runtime(
        (layout::WINDOW_DEFAULT_W, layout::WINDOW_DEFAULT_H),
        Env::new(true, 2.0),
    );
    assert!(apply_scene(&mut rt.state, "active-chat-dark"));
    let sink = Arc::new(VecCommandSink::new());
    rt.state.command_sink = Some(sink.clone());
    rt.frame(0.0);

    // Ensure clean baseline for panels & overlays.
    assert!(rt.state.sidebar_pane.is_open());
    assert!(!rt.state.terminal_open);
    assert!(!rt.state.right_panel_open);
    assert!(
        rt.state.thread_details_open,
        "active-chat-dark starts with thread details card open"
    );
    assert!(!rt.state.command_palette.open);
    assert!(!rt.state.settings_open);
    assert!(!rt.state.usage_open);
    assert!(!rt.state.in_thread_find_open);

    // Mod+B toggles sidebar.
    send_key_and_frame(&mut rt, mod_key('b', false, false));
    assert!(!rt.state.sidebar_pane.is_open(), "Mod+B should close sidebar");
    send_key_and_frame(&mut rt, mod_key('b', false, false));
    assert!(rt.state.sidebar_pane.is_open(), "Mod+B should reopen sidebar");

    // Mod+K toggles Command Palette (Commands mode) and supports arrow nav with empty items fallback.
    send_key_and_frame(&mut rt, mod_key('k', false, false));
    assert!(rt.state.command_palette.open);
    assert_eq!(rt.state.command_palette.mode, CommandPaletteMode::Commands);
    rt.state.command_palette.items.clear();
    rt.state.command_palette.selected_index = 0;
    rt.state.dispatch(UiAction::StepCommandPaletteSelection(1));
    assert_eq!(
        rt.state.command_palette.selected_index, 1,
        "StepCommandPaletteSelection must step even when palette.items is empty (default fallback)"
    );
    rt.state.dispatch(UiAction::StepCommandPaletteSelection(-1));
    assert_eq!(rt.state.command_palette.selected_index, 0);
    send_key_and_frame(&mut rt, mod_key('k', false, false));
    assert!(
        !rt.state.command_palette.open,
        "second Mod+K should close palette"
    );

    // Mod+Alt+A opens ThemePicker with live hover/keyboard preview that clears on close.
    let orig_theme = rt.state.settings.theme_preset;
    send_key_and_frame(&mut rt, mod_key('a', false, true));
    assert!(rt.state.command_palette.open);
    assert_eq!(
        rt.state.command_palette.mode,
        CommandPaletteMode::ThemePicker
    );
    rt.state.dispatch(UiAction::StepCommandPaletteSelection(1));
    assert!(
        rt.state.palette_preview_theme.is_some(),
        "stepping in ThemePicker must set palette_preview_theme"
    );
    assert_eq!(
        rt.state.resolved_theme(true).preset,
        rt.state.palette_preview_theme.unwrap(),
        "resolved_theme must reflect live palette_preview_theme"
    );
    send_key_and_frame(&mut rt, escape_key());
    assert!(!rt.state.command_palette.open);
    assert!(
        rt.state.palette_preview_theme.is_none(),
        "closing palette must clear palette_preview_theme"
    );
    assert_eq!(rt.state.resolved_theme(true).preset, orig_theme);

    // Mod+P toggles Command Palette (Files mode).
    send_key_and_frame(&mut rt, mod_key('p', false, false));
    assert!(rt.state.command_palette.open);
    assert_eq!(rt.state.command_palette.mode, CommandPaletteMode::Files);
    send_key_and_frame(&mut rt, mod_key('p', false, false));
    assert!(
        !rt.state.command_palette.open,
        "second Mod+P should close palette"
    );

    // Mod+Shift+F toggles Command Palette (ProjectSearch mode).
    send_key_and_frame(&mut rt, mod_key('f', true, false));
    assert!(rt.state.command_palette.open);
    assert_eq!(
        rt.state.command_palette.mode,
        CommandPaletteMode::ProjectSearch
    );
    send_key_and_frame(&mut rt, mod_key('f', true, false));
    assert!(
        !rt.state.command_palette.open,
        "second Mod+Shift+F should close palette"
    );

    // Mod+J toggles terminal drawer and emits UiCommand::TerminalEnsureOpen (no ghost blank tab!).
    sink.take();
    rt.state.terminal_tabs.clear();
    send_key_and_frame(&mut rt, mod_key('j', false, false));
    assert!(rt.state.terminal_open, "Mod+J should open terminal drawer");
    assert!(
        rt.state.terminal_tabs.is_empty(),
        "Mod+J must NOT synthesize a fake blank terminal tab without backend PTY"
    );
    let term_cmds = sink.take();
    assert!(
        term_cmds
            .iter()
            .any(|c| matches!(c, UiCommand::TerminalEnsureOpen { .. })),
        "Mod+J must emit UiCommand::TerminalEnsureOpen, got {:?}",
        term_cmds
    );
    send_key_and_frame(&mut rt, mod_key('j', false, false));
    assert!(
        !rt.state.terminal_open,
        "Mod+J should close terminal drawer"
    );

    // Mod+D toggles Changes tab in right panel AND auto-hides thread_details_open.
    rt.state.thread_details_open = true;
    send_key_and_frame(&mut rt, mod_key('d', false, false));
    assert!(rt.state.right_panel_open, "Mod+D should open right panel");
    assert!(
        !rt.state.thread_details_open,
        "opening right panel must auto-hide thread_details_open"
    );
    let active_tab_kind = rt.state.active_right_tab_id.as_deref().and_then(|id| {
        rt.state
            .right_panel_tabs
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.kind)
    });
    assert_eq!(
        active_tab_kind,
        Some(RightPanelTabKind::Changes),
        "Mod+D should activate Changes tab"
    );
    send_key_and_frame(&mut rt, mod_key('d', false, false));
    assert!(
        !rt.state.right_panel_open,
        "second Mod+D on active Changes tab should toggle right panel closed"
    );
    send_key_and_frame(&mut rt, mod_key('d', false, false));
    assert!(
        rt.state.right_panel_open,
        "third Mod+D should reopen Changes right panel"
    );

    // Mod+Alt+B toggles right panel closed and back open (also auto-hiding thread_details_open).
    send_key_and_frame(&mut rt, mod_key('b', false, true));
    assert!(
        !rt.state.right_panel_open,
        "Mod+Alt+B should close right panel"
    );
    rt.state.thread_details_open = true;
    send_key_and_frame(&mut rt, mod_key('b', false, true));
    assert!(
        rt.state.right_panel_open,
        "Mod+Alt+B should reopen right panel"
    );
    assert!(
        !rt.state.thread_details_open,
        "ToggleRightPanel opening must auto-hide thread_details_open"
    );

    // Mod+Alt+E toggles right panel maximized.
    assert!(!rt.state.right_panel_maximized);
    send_key_and_frame(&mut rt, mod_key('e', false, true));
    assert!(rt.state.right_panel_open);
    assert!(
        rt.state.right_panel_maximized,
        "Mod+Alt+E should maximize right panel"
    );
    send_key_and_frame(&mut rt, mod_key('e', false, true));
    assert!(
        !rt.state.right_panel_maximized,
        "second Mod+Alt+E should unmaximize right panel"
    );

    // Mod+Shift+B toggles thread details sidebar.
    let details_before = rt.state.thread_details_open;
    send_key_and_frame(&mut rt, mod_key('b', true, false));
    assert_eq!(rt.state.thread_details_open, !details_before);
    send_key_and_frame(&mut rt, mod_key('b', true, false));
    assert_eq!(rt.state.thread_details_open, details_before);

    // Mod+U toggles usage overlay.
    send_key_and_frame(&mut rt, mod_key('u', false, false));
    assert!(rt.state.usage_open, "Mod+U should open usage view");
    send_key_and_frame(&mut rt, mod_key('u', false, false));
    assert!(!rt.state.usage_open, "Mod+U should close usage view");

    // Mod+, toggles settings overlay.
    send_key_and_frame(&mut rt, mod_key(',', false, false));
    assert!(rt.state.settings_open, "Mod+, should open settings");
    send_key_and_frame(&mut rt, mod_key(',', false, false));
    assert!(!rt.state.settings_open, "Mod+, should close settings");

    // Mod+F toggles in-thread find when a thread is active and computes live matches + navigation.
    assert!(rt.state.active_thread_id.is_some());
    send_key_and_frame(&mut rt, mod_key('f', false, false));
    assert!(
        rt.state.in_thread_find_open,
        "Mod+F should open in-thread find"
    );
    rt.state.in_thread_find.replace_text("a");
    rt.state.dispatch(UiAction::UpdateInThreadFindQuery);
    assert!(
        rt.state.in_thread_find_total >= 1 && !rt.state.in_thread_find_matches.is_empty(),
        "UpdateInThreadFindQuery must compute live timeline matches"
    );
    let total_matches = rt.state.in_thread_find_total;
    if total_matches > 1 {
        rt.state.dispatch(UiAction::StepInThreadFind(1));
        assert_eq!(rt.state.in_thread_find_index, 1);
        rt.state.dispatch(UiAction::StepInThreadFind(-1));
        assert_eq!(rt.state.in_thread_find_index, 0);
    }
    send_key_and_frame(&mut rt, mod_key('f', false, false));
    assert!(
        !rt.state.in_thread_find_open,
        "Mod+F should close in-thread find"
    );
    assert_eq!(rt.state.in_thread_find_total, 0);

    // PendingUserInput quick-selection (option select via '2' key in focused composer + custom reply submit).
    sink.take();
    rt.state.composer.pending_user_input = Some(PendingUserInputVm {
        request_id: "req-inline-q".to_string(),
        active_index: 0,
        questions: vec![UserInputQuestionVm {
            id: "q-deploy".to_string(),
            prompt_markdown: "Where should we deploy?".to_string(),
            multi_select: false,
            options: vec![
                UserInputOptionVm {
                    id: "opt-staging".to_string(),
                    label: "Staging".to_string(),
                    description: Some("Pre-prod".to_string()),
                    selected: false,
                },
                UserInputOptionVm {
                    id: "opt-prod".to_string(),
                    label: "Production".to_string(),
                    description: Some("Live".to_string()),
                    selected: false,
                },
            ],
            custom_answer: String::new(),
        }],
    });
    rt.state.composer.prompt.clear();
    rt.frame(0.016);
    // Click composer editor wrapper to focus the multiline TextArea, then press '2' -> selects option #2 ("opt-prod").
    let (cx, cy) = rt
        .find("composer-editor-wrap")
        .expect("composer-editor-wrap must be laid out");
    rt.pointer_down(cx, cy);
    rt.pointer_up(cx, cy);
    rt.frame(0.016);
    send_key_and_frame(
        &mut rt,
        KeyEvent {
            key: Key::Text("2".to_string()),
            mods: Mods::default(),
        },
    );
    assert!(
        rt.state
            .composer
            .pending_user_input
            .as_ref()
            .unwrap()
            .questions[0]
            .options[1]
            .selected,
        "pressing '2' while composer prompt is empty must select PendingUserInput option #2"
    );
    // Type a custom reply and submit via `submit_composer_prompt` -> emits SubmitUserInput with custom answer.
    rt.state
        .composer
        .prompt
        .replace_text("Canary 5% first please");
    submit_composer_prompt(&mut rt.state, false);
    assert!(rt.state.composer.pending_user_input.is_none());
    let input_cmds = sink.take();
    assert!(
        input_cmds.iter().any(|c| matches!(
            c,
            UiCommand::SubmitUserInput { request_id, answers, .. }
            if request_id == "req-inline-q"
                && answers.iter().any(|(qid, sel, custom)| {
                    qid == "q-deploy"
                        && sel.iter().any(|o| o == "opt-prod")
                        && custom == "Canary 5% first please"
                })
        )),
        "submit_composer_prompt must emit SubmitUserInput with selected option + custom reply, got {:?}",
        input_cmds
    );

    // Layered Escape priority verification:
    // 1) Pure shortcut contract: dialogs -> command palette -> settings -> usage -> model picker -> branch picker -> composer popup -> in-thread find.
    let mut spec_state = r4code::ui::state::state_for_scene("active-chat-dark").unwrap();
    spec_state.in_thread_find_open = true;
    spec_state.composer.popup_kind = Some(ComposerPopupKind::SlashCommand);
    spec_state.composer.branch_picker_open = true;
    spec_state.composer.model_picker_open = true;
    spec_state.usage_open = true;
    spec_state.settings_open = true;
    spec_state.command_palette.open = true;
    spec_state.active_dialog = Some(DialogVm::Confirm {
        id: "confirm-delete".to_string(),
        title: "Delete thread?".to_string(),
        body: "This action cannot be undone.".to_string(),
        confirm_label: "Delete".to_string(),
        destructive: true,
    });
    let expected_escape_order = [
        UiAction::CloseDialog,
        UiAction::CloseCommandPalette,
        UiAction::CloseSettings,
        UiAction::CloseUsage,
        UiAction::ToggleModelPicker,
        UiAction::ToggleBranchPicker,
        UiAction::CloseComposerPopup,
        UiAction::CloseInThreadFind,
    ];
    for expected in expected_escape_order {
        let got = match_global_shortcut(&escape_key(), &spec_state);
        assert_eq!(
            format!("{got:?}"),
            format!("{:?}", Some(expected.clone())),
            "unexpected Escape shortcut action"
        );
        spec_state.dispatch(expected);
    }
    assert!(
        match_global_shortcut(&escape_key(), &spec_state).is_none(),
        "Escape should return None once all overlays/popups/find are closed"
    );

    // 2) Full headless Rune runtime Escape dispatch across stacked overlays, popups, find,
    // verifying exact z-order parity: dialogs -> command palette -> settings -> usage -> popups -> find,
    // while preserving open workspace panels (sidebar, right panel, terminal drawer).
    rt.state.sidebar_pane.set_open(true);
    rt.state.right_panel_open = true;
    rt.state.terminal_open = true;
    rt.state.in_thread_find_open = true;
    rt.state.composer.popup_kind = Some(ComposerPopupKind::SlashCommand);
    rt.state.composer.branch_picker_open = true;
    rt.state.composer.model_picker_open = true;
    rt.state.usage_open = true;
    rt.state.settings_open = true;
    rt.state.command_palette.open = true;
    rt.state.active_dialog = Some(DialogVm::Confirm {
        id: "confirm-delete".to_string(),
        title: "Delete thread?".to_string(),
        body: "This action cannot be undone.".to_string(),
        confirm_label: "Delete".to_string(),
        destructive: true,
    });
    rt.frame(0.016);

    // 1. Dialog closes first
    send_key_and_frame(&mut rt, escape_key());
    assert!(rt.state.active_dialog.is_none());
    assert!(rt.state.command_palette.open);

    // 2. Command palette closes second
    send_key_and_frame(&mut rt, escape_key());
    assert!(!rt.state.command_palette.open);
    assert!(rt.state.settings_open && rt.state.usage_open);

    // 3. Settings closes third (above Usage in z-order)
    send_key_and_frame(&mut rt, escape_key());
    assert!(
        !rt.state.settings_open,
        "Escape #3 must close Settings before Usage"
    );
    assert!(
        rt.state.usage_open,
        "Usage must remain open until Escape #4"
    );

    // 4. Usage closes fourth
    send_key_and_frame(&mut rt, escape_key());
    assert!(!rt.state.usage_open);
    assert!(rt.state.composer.model_picker_open);

    // 5. Model picker closes fifth
    send_key_and_frame(&mut rt, escape_key());
    assert!(!rt.state.composer.model_picker_open);
    assert!(rt.state.composer.branch_picker_open);

    // 6. Branch picker closes sixth
    send_key_and_frame(&mut rt, escape_key());
    assert!(!rt.state.composer.branch_picker_open);
    assert!(rt.state.composer.popup_kind.is_some());

    // 7. Composer popup closes seventh
    send_key_and_frame(&mut rt, escape_key());
    assert!(rt.state.composer.popup_kind.is_none());
    assert!(rt.state.in_thread_find_open);

    // 8. In-thread find closes eighth
    send_key_and_frame(&mut rt, escape_key());
    assert!(!rt.state.in_thread_find_open);

    // 9. Extra Escape does NOT close workspace panels
    send_key_and_frame(&mut rt, escape_key());
    assert!(
        rt.state.sidebar_pane.is_open(),
        "Escape must not close sidebar"
    );
    assert!(
        rt.state.right_panel_open,
        "Escape must not close right panel"
    );
    assert!(
        rt.state.terminal_open,
        "Escape must not close terminal drawer"
    );
}

#[test]
fn e2e_ui_all_themes_and_display_modes_render_cleanly() {
    let mut rt = App::new(build_app_spec()).headless_runtime(
        (layout::WINDOW_DEFAULT_W, layout::WINDOW_DEFAULT_H),
        Env::new(true, 2.0),
    );
    // Use diff-and-details so sidebar, timeline, composer, thread details, and diff panel all render.
    assert!(apply_scene(&mut rt.state, "diff-and-details"));
    rt.frame(0.0);

    // 1. All 6 themes x Dark / Light (12 combinations)
    assert_eq!(ThemePreset::ALL.len(), 6);
    for preset in ThemePreset::ALL {
        for (appearance, expected_mode) in [
            (AppearanceMode::Dark, ThemeMode::Dark),
            (AppearanceMode::Light, ThemeMode::Light),
        ] {
            rt.state.dispatch(UiAction::SetThemePreset(preset));
            rt.state.dispatch(UiAction::SetAppearanceMode(appearance));
            rt.frame(0.016);

            let resolved = rt.state.resolved_theme(true);
            assert_eq!(resolved.preset, preset);
            assert_eq!(resolved.mode, expected_mode);
            assert!(
                rt.presented("shell-titlebar").is_some(),
                "titlebar missing for theme {:?} {:?}",
                preset,
                appearance
            );
        }
    }

    // 2. Sidebar mode: Inbox vs ProjectFolders
    for mode in [SidebarMode::Inbox, SidebarMode::ProjectFolders] {
        rt.state.dispatch(UiAction::SetSidebarMode(mode));
        rt.frame(0.016);
        assert_eq!(rt.state.settings.sidebar_mode, mode);
        assert!(rt.presented("shell-titlebar").is_some());
    }

    // 3. Diff layout: Stacked vs Split
    for diff_layout in [DiffLayoutMode::Stacked, DiffLayoutMode::Split] {
        rt.state.dispatch(UiAction::SetDiffLayout(diff_layout));
        rt.frame(0.016);
        assert_eq!(rt.state.diff_layout, diff_layout);
        assert!(rt.presented("shell-titlebar").is_some());
    }

    // 4. Tool Call Visibility: ShowAll, HideSuccessful, HideAll, Zen
    for vis in [
        ToolCallVisibility::ShowAll,
        ToolCallVisibility::HideSuccessful,
        ToolCallVisibility::HideAll,
        ToolCallVisibility::Zen,
    ] {
        rt.state.dispatch(UiAction::SetToolCallVisibility(vis));
        rt.frame(0.016);
        assert_eq!(rt.state.settings.tool_visibility, vis);
        assert!(rt.presented("shell-titlebar").is_some());
    }

    // 5. Chat Width: Comfortable, Wide, Full
    for width in [ChatWidth::Comfortable, ChatWidth::Wide, ChatWidth::Full] {
        rt.state.dispatch(UiAction::SetChatWidth(width));
        rt.frame(0.016);
        assert_eq!(rt.state.settings.chat_width, width);
        assert!(rt.presented("shell-titlebar").is_some());
    }
}

#[test]
fn e2e_ui_actions_through_bridge_and_controller() {
    let controller = AppController::in_memory();
    let bridge = AppUiBridge::new(Arc::clone(&controller));
    let sink = Arc::new(VecCommandSink::new());

    let mut state = UiState::default().with_command_sink(sink.clone());
    bridge.hydrate_initial_state(&mut state);

    // Helper: drain emitted UiCommands and execute each synchronously on AppUiBridge.
    let flush_commands = |sink: &VecCommandSink, bridge: &AppUiBridge, state: &mut UiState| {
        let cmds = sink.take();
        assert!(
            !cmds.is_empty(),
            "expected at least one UiCommand to be emitted"
        );
        for cmd in cmds {
            bridge.execute_command_sync(cmd);
        }
        bridge.hydrate_initial_state(state);
    };

    // 1. Create a thread via UiAction::CreateNewThread -> UiCommand::CreateThread { optimistic_id } -> Orchestrator
    state.dispatch(UiAction::CreateNewThread {
        project_id: Some("proj-e2e".to_string()),
        env_mode: WorkspaceEnvMode::Local,
    });
    let created_cmds = sink.take();
    let optimistic_id = match created_cmds.last() {
        Some(UiCommand::CreateThread {
            optimistic_id: Some(oid),
            ..
        }) => oid.clone(),
        other => panic!("expected CreateThread with optimistic_id, got {:?}", other),
    };
    assert!(
        state.threads.iter().any(|t| t.id == optimistic_id),
        "optimistic thread stub should exist prior to bridge execution"
    );
    for cmd in created_cmds {
        bridge.execute_command_sync(cmd);
    }
    // Re-hydrate from backend and verify ZERO ghost optimistic `thread-N` stubs remain.
    state.active_thread_id = None;
    bridge.hydrate_initial_state(&mut state);
    assert_eq!(state.threads.len(), 1);
    assert!(
        !state.threads.iter().any(|t| t.id == optimistic_id),
        "optimistic stub '{optimistic_id}' must not remain as a ghost row"
    );
    let thread_id = state
        .active_thread_id
        .clone()
        .expect("active thread after hydrate");
    assert!(
        controller.orchestrator.snapshot(&thread_id).is_ok(),
        "created thread should exist in Orchestrator"
    );

    // 2. Send a message via UiAction::SendPrompt -> UiCommand::SendMessage
    state
        .composer
        .prompt
        .replace_text("Implement authentication middleware");
    state.dispatch(UiAction::SendPrompt { steer: false });
    flush_commands(&sink, &bridge, &mut state);

    let snap = controller.orchestrator.snapshot(&thread_id).unwrap();
    assert!(
        snap.projection
            .messages
            .iter()
            .any(|m| m.text.contains("Implement authentication middleware")),
        "user message must be persisted in backend projection"
    );
    let active_run = snap
        .projection
        .active_run()
        .expect("sending a message on idle thread starts an active run");
    let active_run_id = active_run.id.clone();
    let active_node_id = active_run
        .root_node_id
        .clone()
        .unwrap_or_else(|| "node-root".to_string());

    // 3. Queue a follow-up message while run is active, edit/cancel edit, steer it, then cancel active run.
    state
        .composer
        .prompt
        .replace_text("Also add rate limiting tests");
    state.dispatch(UiAction::SendPrompt { steer: false });
    flush_commands(&sink, &bridge, &mut state);

    let snap_queued = controller.orchestrator.snapshot(&thread_id).unwrap();
    assert!(
        snap_queued
            .projection
            .runs
            .iter()
            .any(|r| r.status == RUN_QUEUED),
        "follow-up message while run active should create a queued run in backend"
    );
    let queued_vm_id = state
        .active_queued()
        .first()
        .expect("hydrated UI state should display queued run")
        .id
        .clone();

    // Edit queued run & save -> emits UiCommand::EditQueuedRun -> updates backend queued run text
    state.dispatch(UiAction::EditQueuedRun(queued_vm_id.clone()));
    assert_eq!(
        state.composer.editing_queued_id.as_deref(),
        Some(queued_vm_id.as_str())
    );
    assert_eq!(state.composer.prompt.text, "Also add rate limiting tests");
    state
        .composer
        .prompt
        .replace_text("Updated queued prompt for rate limiting");
    state.dispatch(UiAction::SendPrompt { steer: false });
    let edit_cmds = sink.take();
    assert!(
        edit_cmds.iter().any(|c| matches!(
            c,
            UiCommand::EditQueuedRun { run_id, text, .. }
            if run_id == &queued_vm_id && text == "Updated queued prompt for rate limiting"
        )),
        "saving edited queued run must emit UiCommand::EditQueuedRun, got {:?}",
        edit_cmds
    );
    for cmd in edit_cmds {
        bridge.execute_command_sync(cmd);
    }
    bridge.hydrate_initial_state(&mut state);
    assert!(
        controller
            .orchestrator
            .snapshot(&thread_id)
            .unwrap()
            .projection
            .messages
            .iter()
            .any(|m| m.text == "Updated queued prompt for rate limiting"),
        "EditQueuedRun must persist updated queued message text in Orchestrator"
    );

    // Queue a second follow-up and cancel it via UiAction::RemoveQueuedRun -> UiCommand::CancelQueuedRun
    state
        .composer
        .prompt
        .replace_text("Temporary queued prompt to cancel");
    state.dispatch(UiAction::SendPrompt { steer: false });
    flush_commands(&sink, &bridge, &mut state);
    let cancel_target_id = state
        .active_queued()
        .iter()
        .find(|q| q.text == "Temporary queued prompt to cancel")
        .expect("second queued run visible in UI")
        .id
        .clone();
    state.dispatch(UiAction::RemoveQueuedRun(cancel_target_id.clone()));
    let cancel_cmds = sink.take();
    assert!(
        cancel_cmds.iter().any(|c| matches!(
            c,
            UiCommand::CancelQueuedRun { run_id, .. } if run_id == &cancel_target_id
        )),
        "RemoveQueuedRun must emit UiCommand::CancelQueuedRun, got {:?}",
        cancel_cmds
    );
    for cmd in cancel_cmds {
        bridge.execute_command_sync(cmd);
    }
    bridge.hydrate_initial_state(&mut state);
    assert!(
        !state.active_queued().iter().any(|q| q.id == cancel_target_id),
        "cancelled queued run must disappear after backend re-hydration"
    );

    // Steer remaining queued run -> emits SendMessage { steer: true }
    state.dispatch(UiAction::SteerQueuedRun(queued_vm_id));
    flush_commands(&sink, &bridge, &mut state);

    // Verify SetDiffLayout emits SaveSettings(Box<SettingsVm>), MarkThreadUnread marks unread, and SelectThread marks visited
    state.dispatch(UiAction::SetDiffLayout(DiffLayoutMode::Split));
    let diff_cmds = sink.take();
    assert!(
        diff_cmds
            .iter()
            .any(|c| matches!(c, UiCommand::SaveSettings(_))),
        "SetDiffLayout must emit UiCommand::SaveSettings(Box<SettingsVm>), got {:?}",
        diff_cmds
    );
    for cmd in diff_cmds {
        bridge.execute_command_sync(cmd);
    }

    state.dispatch(UiAction::MarkThreadUnread(thread_id.clone()));
    let unread_cmds = sink.take();
    assert!(
        unread_cmds.iter().any(|c| matches!(
            c,
            UiCommand::MarkThreadUnread { thread_id: tid } if tid == &thread_id
        )),
        "MarkThreadUnread must emit UiCommand::MarkThreadUnread, got {:?}",
        unread_cmds
    );
    for cmd in unread_cmds {
        bridge.execute_command_sync(cmd);
    }
    assert!(
        controller
            .orchestrator
            .snapshot(&thread_id)
            .unwrap()
            .projection
            .thread
            .unread,
        "MarkThreadUnread must persist unread=true in Orchestrator"
    );

    state.dispatch(UiAction::SelectThread(thread_id.clone()));
    let select_cmds = sink.take();
    assert!(
        select_cmds.iter().any(|c| matches!(
            c,
            UiCommand::SelectThread { thread_id: tid } if tid == &thread_id
        )),
        "SelectThread must emit UiCommand::SelectThread, got {:?}",
        select_cmds
    );
    for cmd in select_cmds {
        bridge.execute_command_sync(cmd);
    }
    let visited_thread = &controller
        .orchestrator
        .snapshot(&thread_id)
        .unwrap()
        .projection
        .thread;
    assert!(
        !visited_thread.unread && visited_thread.last_visited_at.is_some(),
        "SelectThread must call mark_thread_visited and clear unread in Orchestrator"
    );

    // 4. Approve AND deny runtime requests through UiAction::RespondApproval -> UiCommand::RespondApproval
    // First attach a live ready ProviderSession so Orchestrator permits live request responses.
    let session_id = "session-e2e-live".to_string();
    controller
        .orchestrator
        .ingest(IngestInput {
            thread_id: thread_id.clone(),
            provider_session_id: session_id.clone(),
            provider_instance_id: "claude".to_string(),
            raw_event_id: Some("raw-session-ready".to_string()),
            event: ProviderEvent {
                event_type: PROVIDER_EVENT_SESSION_UPDATED.to_string(),
                driver: "claude".to_string(),
                provider_session: Some(ProviderSession {
                    id: session_id.clone(),
                    provider_instance_id: "claude".to_string(),
                    driver: "claude".to_string(),
                    status: SESSION_READY.to_string(),
                    cwd: "/workspace".to_string(),
                    model: None,
                    capabilities: ProviderCapabilities::default(),
                    created_at: Utc::now(),
                    updated_at: Utc::now(),
                    last_error: None,
                }),
                ..Default::default()
            },
            ..Default::default()
        })
        .expect("attach ready provider session");

    let ingest_runtime_request = |req_id: &str, kind: &str, questions: Vec<UserInputQuestion>| {
        controller
            .orchestrator
            .ingest(IngestInput {
                thread_id: thread_id.clone(),
                provider_session_id: session_id.clone(),
                provider_instance_id: "claude".to_string(),
                run_id: Some(active_run_id.clone()),
                raw_event_id: Some(format!("raw-req-{req_id}")),
                event: ProviderEvent {
                    event_type: PROVIDER_EVENT_RUNTIME_REQUEST_UPDATED.to_string(),
                    driver: "claude".to_string(),
                    runtime_request: Some(RuntimeRequest {
                        id: req_id.to_string(),
                        node_id: active_node_id.clone(),
                        kind: kind.to_string(),
                        status: REQUEST_PENDING.to_string(),
                        response_capability: ResponseCapability {
                            capability_type: "live".to_string(),
                            provider_session_id: Some(session_id.clone()),
                            ..Default::default()
                        },
                        created_at: Utc::now(),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                ..Default::default()
            })
            .expect("ingest runtime request");

        if !questions.is_empty() {
            let mut data = BTreeMap::new();
            data.insert(
                "questions".to_string(),
                serde_json::to_value(&questions).unwrap(),
            );
            controller
                .orchestrator
                .ingest(IngestInput {
                    thread_id: thread_id.clone(),
                    provider_instance_id: "claude".to_string(),
                    run_id: Some(active_run_id.clone()),
                    raw_event_id: Some(format!("raw-item-{req_id}")),
                    event: ProviderEvent {
                        event_type: PROVIDER_EVENT_TURN_ITEM_UPDATED.to_string(),
                        driver: "claude".to_string(),
                        turn_item: Some(TurnItem {
                            id: format!("item-{req_id}"),
                            thread_id: thread_id.clone(),
                            run_id: Some(active_run_id.clone()),
                            node_id: Some(active_node_id.clone()),
                            request_id: req_id.to_string(),
                            item_type: "user_input_request".to_string(),
                            status: "pending".to_string(),
                            title: "User input required".to_string(),
                            data,
                            updated_at: Utc::now(),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .expect("ingest user input turn item");
        }
    };

    // 4a. Approve request
    ingest_runtime_request("req-approve-1", "command_execution_approval", Vec::new());
    bridge.hydrate_initial_state(&mut state);
    state.dispatch(UiAction::RespondApproval {
        thread_id: thread_id.clone(),
        request_id: "req-approve-1".to_string(),
        decision_id: "accept".to_string(),
    });
    flush_commands(&sink, &bridge, &mut state);
    let snap = controller.orchestrator.snapshot(&thread_id).unwrap();
    let req1 = snap
        .projection
        .runtime_requests
        .iter()
        .find(|r| r.id == "req-approve-1")
        .expect("req-approve-1 present");
    assert_ne!(req1.status, REQUEST_PENDING);
    assert_eq!(req1.decision.as_deref(), Some("accept"));

    // 4b. Deny request
    ingest_runtime_request("req-deny-2", "file_change_approval", Vec::new());
    bridge.hydrate_initial_state(&mut state);
    state.dispatch(UiAction::RespondApproval {
        thread_id: thread_id.clone(),
        request_id: "req-deny-2".to_string(),
        decision_id: "decline".to_string(),
    });
    flush_commands(&sink, &bridge, &mut state);
    let snap = controller.orchestrator.snapshot(&thread_id).unwrap();
    let req2 = snap
        .projection
        .runtime_requests
        .iter()
        .find(|r| r.id == "req-deny-2")
        .expect("req-deny-2 present");
    assert_ne!(req2.status, REQUEST_PENDING);
    assert_eq!(req2.decision.as_deref(), Some("decline"));

    // 5. Answer pending user-input questions via UiAction::SelectUserInputOption + SubmitUserInput
    ingest_runtime_request(
        "req-input-3",
        REQUEST_USER_INPUT,
        vec![UserInputQuestion {
            id: "q-auth".to_string(),
            header: "Auth Strategy".to_string(),
            question: "Which auth mechanism should we use?".to_string(),
            options: vec![
                UserInputOption {
                    label: "JWT".to_string(),
                    description: "Stateless signed tokens".to_string(),
                    value: String::new(),
                    preview: String::new(),
                },
                UserInputOption {
                    label: "Session Cookie".to_string(),
                    description: "Server-backed HTTP-only cookies".to_string(),
                    value: String::new(),
                    preview: String::new(),
                },
            ],
        }],
    );
    bridge.hydrate_initial_state(&mut state);
    let pending_input = state
        .composer
        .pending_user_input
        .as_ref()
        .expect("hydrated UI should expose pending_user_input");
    assert_eq!(pending_input.request_id, "req-input-3");
    assert_eq!(pending_input.questions.len(), 1);
    let first_option_id = pending_input.questions[0].options[0].id.clone();

    state.dispatch(UiAction::SelectUserInputOption {
        question_idx: 0,
        option_id: first_option_id,
    });
    state.dispatch(UiAction::SubmitUserInput);
    flush_commands(&sink, &bridge, &mut state);
    assert!(
        state.composer.pending_user_input.is_none(),
        "submitting user input should clear pending panel"
    );
    let snap = controller.orchestrator.snapshot(&thread_id).unwrap();
    let req3 = snap
        .projection
        .runtime_requests
        .iter()
        .find(|r| r.id == "req-input-3")
        .expect("req-input-3 present");
    assert_ne!(req3.status, REQUEST_PENDING);
    assert!(
        req3.answers.contains_key("q-auth"),
        "user input answer should be recorded in backend projection"
    );

    // 6. Interrupt/cancel the stuck "starting" active run via UiAction::InterruptActiveRun -> UiCommand::InterruptRun.
    // AppController::interrupt_active_run falls through to force-stop for stuck "starting" runs,
    // leaving no active run so checkpoint rollback can immediately proceed.
    state.dispatch(UiAction::InterruptActiveRun);
    flush_commands(&sink, &bridge, &mut state);
    let snap = controller.orchestrator.snapshot(&thread_id).unwrap();
    assert!(
        snap.projection.active_run().is_none(),
        "InterruptActiveRun must terminate stuck 'starting' run via force-stop (runs={:?})",
        snap.projection
            .runs
            .iter()
            .map(|r| (&r.id, &r.status))
            .collect::<Vec<_>>()
    );

    // 7. Roll back a checkpoint via UiAction::RevertCheckpoint -> UiCommand::RevertCheckpoint
    state.dispatch(UiAction::RevertCheckpoint {
        thread_id: thread_id.clone(),
        checkpoint_id: "cp-turn-1".to_string(),
    });
    flush_commands(&sink, &bridge, &mut state);
    let stored_events = controller
        .store
        .read(&EventFilter {
            thread_id: Some(thread_id.clone()),
            ..Default::default()
        })
        .expect("read stored events");
    assert!(
        stored_events
            .iter()
            .any(|e| e.event.event_type == EVENT_CHECKPOINT_ROLLBACK_REQUESTED),
        "checkpoint rollback event should be persisted in event log"
    );

    // 8. Thread triage & lifecycle: Pin, Settle + Undo, Snooze, Rename, Archive/Unarchive, Delete
    state.dispatch(UiAction::PinThread {
        thread_id: thread_id.clone(),
        pinned: true,
    });
    flush_commands(&sink, &bridge, &mut state);
    assert!(
        controller
            .orchestrator
            .snapshot(&thread_id)
            .unwrap()
            .projection
            .thread
            .pinned_at
            .is_some()
    );

    state.dispatch(UiAction::SettleThread {
        thread_id: thread_id.clone(),
        settled: true,
    });
    assert!(
        state.undo_notice.is_some(),
        "settling should show undo notice"
    );
    flush_commands(&sink, &bridge, &mut state);
    assert!(
        controller
            .orchestrator
            .snapshot(&thread_id)
            .unwrap()
            .projection
            .thread
            .settled_at
            .is_some()
    );

    state.dispatch(UiAction::UndoLastThreadAction);
    flush_commands(&sink, &bridge, &mut state);
    assert!(
        controller
            .orchestrator
            .snapshot(&thread_id)
            .unwrap()
            .projection
            .thread
            .settled_at
            .is_none(),
        "undoing settle should clear settled_at in backend"
    );

    let snooze_ts = (Utc::now() + ChronoDuration::hours(2)).to_rfc3339();
    state.dispatch(UiAction::SnoozeThread {
        thread_id: thread_id.clone(),
        until: Some(snooze_ts),
    });
    flush_commands(&sink, &bridge, &mut state);
    assert!(
        controller
            .orchestrator
            .snapshot(&thread_id)
            .unwrap()
            .projection
            .thread
            .snoozed_until
            .is_some()
    );

    state.dispatch(UiAction::RenameThread {
        thread_id: thread_id.clone(),
        title: "Renamed E2E Thread".to_string(),
    });
    flush_commands(&sink, &bridge, &mut state);
    assert_eq!(
        controller
            .orchestrator
            .snapshot(&thread_id)
            .unwrap()
            .projection
            .thread
            .title,
        "Renamed E2E Thread"
    );

    state.dispatch(UiAction::ArchiveThread(thread_id.clone()));
    flush_commands(&sink, &bridge, &mut state);
    assert!(
        controller
            .orchestrator
            .snapshot(&thread_id)
            .unwrap()
            .projection
            .thread
            .archived_at
            .is_some()
    );

    state.dispatch(UiAction::UnarchiveThread(thread_id.clone()));
    flush_commands(&sink, &bridge, &mut state);
    assert!(
        controller
            .orchestrator
            .snapshot(&thread_id)
            .unwrap()
            .projection
            .thread
            .archived_at
            .is_none()
    );

    state.dispatch(UiAction::DeleteThread(thread_id.clone()));
    flush_commands(&sink, &bridge, &mut state);
    assert!(
        controller
            .orchestrator
            .snapshot(&thread_id)
            .unwrap()
            .projection
            .thread
            .deleted_at
            .is_some()
    );
    assert!(
        !state.threads.iter().any(|t| t.id == thread_id),
        "deleted thread should be hidden from UI state after hydrate"
    );

    bridge.shutdown();
    controller.shutdown();
}

// =============================================================================
// PILLAR 2: Full Real-Backend E2E Round-Trip
// =============================================================================

#[test]
fn e2e_full_real_backend_roundtrip_and_persistence() {
    let state_dir = TempDir::new().expect("temp state dir");
    let repo_dir = TempDir::new().expect("temp git repo dir");
    init_temp_git_repo(repo_dir.path());

    // 1. Open persistent AppController & add temp git repo as project.
    let controller = AppController::open(state_dir.path().to_path_buf()).expect("open controller");
    let project = controller
        .add_project(CreateProjectInput {
            title: Some("E2E Repo".to_string()),
            workspace_root: repo_dir.path().to_string_lossy().into_owned(),
            ..Default::default()
        })
        .expect("add project");

    // 2. Verify `t3.json` script discovery.
    let scripts = controller.projects.effective_scripts(&project.id);
    assert_eq!(scripts.len(), 2, "expected 2 scripts from t3.json");
    assert!(
        scripts
            .iter()
            .any(|s| s.id == "unit-test" && s.name == "Run Tests")
    );
    assert!(
        scripts
            .iter()
            .any(|s| s.id == "lint-code" && s.name == "Lint Code")
    );

    // 3. Create thread, send messages, triage, and verify SQLite FTS5 search.
    let thread_id = controller
        .create_thread(
            &project.id,
            "OAuth Token Refresh Audit",
            ModelSelection {
                instance_id: "claude".to_string(),
                model: "claude-sonnet-4-6".to_string(),
                options: BTreeMap::new(),
            },
            ThreadEnvMode::Local,
            None,
            None,
        )
        .expect("create thread");

    controller
        .send_message(
            &thread_id,
            "Investigate xylophone_token_rotation regression in auth middleware",
            Vec::new(),
            None,
            false,
        )
        .expect("send message");
    controller.pin_thread(&thread_id, true).expect("pin");
    controller
        .set_thread_tags(&thread_id, vec!["security".to_string(), "p1".to_string()])
        .expect("tags");
    controller
        .snooze_thread(
            &thread_id,
            Some(Utc::now() + ChronoDuration::hours(4)),
            false,
        )
        .expect("snooze");
    assert!(
        controller
            .orchestrator
            .snapshot(&thread_id)
            .unwrap()
            .projection
            .thread
            .snoozed_until
            .is_some(),
        "snooze_thread should set snoozed_until"
    );
    controller.settle_thread(&thread_id, true).expect("settle");
    assert!(
        controller
            .orchestrator
            .snapshot(&thread_id)
            .unwrap()
            .projection
            .thread
            .snoozed_until
            .is_none(),
        "settling a thread clears snoozed_until per triage semantics"
    );

    // Create a second snoozed thread to verify snoozed_until SQLite persistence across reopen.
    let snoozed_thread_id = controller
        .create_thread(
            &project.id,
            "Deferred Refactor",
            ModelSelection {
                instance_id: "claude".to_string(),
                model: "claude-sonnet-4-6".to_string(),
                options: BTreeMap::new(),
            },
            ThreadEnvMode::Local,
            None,
            None,
        )
        .expect("create snoozed thread");
    controller
        .snooze_thread(
            &snoozed_thread_id,
            Some(Utc::now() + ChronoDuration::hours(6)),
            false,
        )
        .expect("snooze second thread");

    let fts_hits = controller
        .search_threads(&ThreadSearchQuery {
            query: "xylophone_token_rotation".to_string(),
            project_id: Some(project.id.clone()),
            include_archived: false,
            limit: 10,
        })
        .expect("FTS5 search_threads");
    assert!(
        fts_hits.iter().any(|h| h.thread_id == thread_id),
        "FTS5 search_threads should find message content, got {:?}",
        fts_hits
    );

    let in_thread_hits = controller
        .search_in_thread(&thread_id, "xylophone_token_rotation")
        .expect("FTS5 search_in_thread");
    assert!(
        !in_thread_hits.is_empty(),
        "FTS5 search_in_thread should return match"
    );

    // 4. Modify file in temp repo -> verify GitService status & working-tree diff -> stage & commit.
    fs::write(
        repo_dir.path().join("src").join("main.rs"),
        "fn main() {\n    println!(\"hello_v2_modified\");\n}\n",
    )
    .unwrap();
    fs::write(
        repo_dir.path().join("src").join("feature.rs"),
        "pub fn alpha_beacon_42() -> u32 {\n    42\n}\n",
    )
    .unwrap();

    let status = controller
        .git_status(repo_dir.path(), false)
        .expect("git status");
    assert!(status.is_repo);
    assert_eq!(status.branch.as_deref(), Some("main"));
    assert!(
        !status.files.is_empty(),
        "expected dirty files in git status"
    );

    let diff = controller
        .git_diff_preview(repo_dir.path(), DiffSource::WorkingTree, false)
        .expect("git diff preview");
    assert!(
        diff.preview
            .files
            .iter()
            .any(|f| f.path.replace('\\', "/").ends_with("src/main.rs")),
        "working-tree diff should include modified src/main.rs, got {:?}",
        diff.preview
            .files
            .iter()
            .map(|f| &f.path)
            .collect::<Vec<_>>()
    );

    controller
        .git_stage_toggle(repo_dir.path(), "src/main.rs", true)
        .expect("stage main.rs");
    controller
        .git_stage_toggle(repo_dir.path(), "src/feature.rs", true)
        .expect("stage feature.rs");
    let commit_res = controller
        .git_commit_stacked(
            repo_dir.path(),
            "feat: update main and add feature".to_string(),
            false,
            false,
        )
        .expect("commit stacked");
    assert!(
        commit_res.commit_sha.is_some(),
        "commit should return a commit SHA"
    );

    let clean_status = controller
        .git_status(repo_dir.path(), false)
        .expect("git status after commit");
    assert!(
        clean_status.files.is_empty(),
        "working tree should be clean after commit, got {:?}",
        clean_status.files
    );

    // 5. Capture & rollback a CheckpointStore snapshot.
    let cp_ref = CheckpointStore::ref_name(&thread_id, 1);
    let cp_sha = CheckpointStore::capture(repo_dir.path(), &cp_ref).expect("checkpoint capture");
    assert!(!cp_sha.is_empty());

    // Mutate tracked file & add untracked junk file.
    fs::write(
        repo_dir.path().join("src").join("main.rs"),
        "fn main() { panic!(\"corrupted\"); }\n",
    )
    .unwrap();
    fs::write(repo_dir.path().join("untracked_junk.tmp"), "junk").unwrap();

    CheckpointStore::restore(repo_dir.path(), &cp_ref).expect("checkpoint restore");
    let restored_main = fs::read_to_string(repo_dir.path().join("src").join("main.rs")).unwrap();
    assert!(
        restored_main.contains("hello_v2_modified"),
        "checkpoint restore must revert tracked file changes"
    );
    assert!(
        !repo_dir.path().join("untracked_junk.tmp").exists(),
        "checkpoint restore must clean untracked files created after checkpoint"
    );

    // 6. Verify WorkspaceFs tree, fuzzy search, regex grep, file read, and path-traversal guard.
    let entries = controller
        .workspace_entries(repo_dir.path(), None)
        .expect("workspace_entries");
    assert!(
        entries
            .iter()
            .any(|e| e.name == "src" && e.kind == EntryKind::Directory),
        "workspace tree should contain src/"
    );
    assert!(
        entries
            .iter()
            .any(|e| e.name == "t3.json" && e.kind == EntryKind::File)
    );

    let (fuzzy_hits, _truncated) = controller
        .workspace_search_files(repo_dir.path(), "feat", 20)
        .expect("workspace_search_files");
    assert!(
        fuzzy_hits
            .iter()
            .any(|e| e.path.replace('\\', "/") == "src/feature.rs"),
        "fuzzy search should find src/feature.rs, got {:?}",
        fuzzy_hits
    );

    let grep_res = controller
        .workspace_search_contents(&SearchContentsInput {
            cwd: repo_dir.path().to_path_buf(),
            query: r"alpha_beacon_\d+".to_string(),
            limit: 50,
            case_sensitive: true,
            whole_word: false,
            use_regex: true,
        })
        .expect("workspace_search_contents regex");
    assert!(
        grep_res.matches.iter().any(|m| {
            m.path.replace('\\', "/") == "src/feature.rs"
                && m.line_content.contains("alpha_beacon_42")
        }),
        "regex grep should match alpha_beacon_42 in src/feature.rs, got {:?}",
        grep_res.matches
    );

    let read_res = controller
        .workspace_read_file(repo_dir.path(), "src/feature.rs")
        .expect("workspace_read_file");
    assert!(
        read_res
            .text
            .as_deref()
            .is_some_and(|c| c.contains("alpha_beacon_42"))
    );

    let traversal_err = controller.workspace_read_file(repo_dir.path(), "../outside.txt");
    assert!(
        matches!(traversal_err, Err(WorkspaceError::PathTraversal { .. })),
        "path traversal must be rejected, got {:?}",
        traversal_err
    );

    // 7. Open real ConPTY/PTY terminal, echo marker, verify TerminalScreenSnapshot contains marker, close cleanly.
    let shell_cmd = if cfg!(windows) {
        Some("cmd.exe".to_string())
    } else {
        Some("/bin/sh".to_string())
    };
    let term_summary = controller
        .terminal_open(OpenTerminalInput {
            thread_id: thread_id.clone(),
            terminal_id: "e2e-term-1".to_string(),
            cwd: repo_dir.path().to_path_buf(),
            cols: 100,
            rows: 24,
            shell: shell_cmd,
            env: Vec::new(),
            initial_command: None,
        })
        .expect("open real PTY terminal");

    let marker = "R4CODE_E2E_PTY_MARKER_98765";
    let cmd_bytes = if cfg!(windows) {
        format!("echo {marker}\r\n")
    } else {
        format!("echo {marker}\n")
    };
    controller
        .terminal_write(&thread_id, &term_summary.terminal_id, cmd_bytes.as_bytes())
        .expect("write echo command to PTY");

    let deadline = Instant::now() + Duration::from_secs(8);
    let mut found_marker = false;
    let mut last_screen_text = String::new();
    while Instant::now() < deadline {
        if let Ok(snap) = controller.terminal_screen(&thread_id, &term_summary.terminal_id, 0) {
            last_screen_text = snap
                .lines
                .iter()
                .map(|line| line.iter().map(|c| c.ch).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n");
            if last_screen_text.contains(marker) {
                found_marker = true;
                break;
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(
        found_marker,
        "PTY screen snapshot did not contain marker '{marker}' within 8s.\nLast screen:\n{last_screen_text}"
    );
    controller
        .terminal_close(&thread_id, &term_summary.terminal_id)
        .expect("close terminal cleanly");
    assert!(
        controller.terminals.list(Some(&thread_id)).is_empty(),
        "terminal should be removed after close"
    );

    // 8. Persist SettingsStore, KeybindingsStore, AppStateStore & reopen AppController to verify reload.
    controller
        .settings
        .update(|s| {
            s.theme = ThemeId::Ember;
            s.appearance = CfgAppearance::Light;
            s.chat_width = CfgChatWidth::Wide;
            s.tool_call_visibility = CfgToolVisibility::Zen;
            s.sidebar_view_mode = SidebarViewMode::Folders;
        })
        .expect("update settings");

    controller
        .keybindings
        .upsert(KeybindingRule {
            key: "mod+alt+k".to_string(),
            command: "commandPalette.toggle".to_string(),
            when: Some("!terminalFocus".to_string()),
        })
        .expect("upsert keybinding");

    controller
        .app_state
        .update(|st| {
            st.active_project_id = Some(project.id.clone());
            st.active_thread_id = Some(thread_id.clone());
            st.sidebar_width = 312.0;
            st.right_panel_open = true;
            st.terminal_drawer_height = 290.0;
        })
        .expect("update app state");

    controller.shutdown();
    drop(controller);

    // Reopen fresh AppController from the same state_dir and verify everything persisted.
    let reopened =
        AppController::open(state_dir.path().to_path_buf()).expect("reopen AppController");

    let persisted_settings = reopened.settings.get();
    assert_eq!(persisted_settings.theme, ThemeId::Ember);
    assert_eq!(persisted_settings.appearance, CfgAppearance::Light);
    assert_eq!(persisted_settings.chat_width, CfgChatWidth::Wide);
    assert_eq!(
        persisted_settings.tool_call_visibility,
        CfgToolVisibility::Zen
    );
    assert_eq!(
        persisted_settings.sidebar_view_mode,
        SidebarViewMode::Folders
    );

    let custom_kb = reopened.keybindings.custom_rules();
    assert!(
        custom_kb
            .iter()
            .any(|r| r.key == "mod+alt+k" && r.command == "commandPalette.toggle"),
        "custom keybinding should persist across reopen"
    );

    let persisted_app = reopened.app_state.get();
    assert_eq!(
        persisted_app.active_project_id.as_deref(),
        Some(project.id.as_str())
    );
    assert_eq!(
        persisted_app.active_thread_id.as_deref(),
        Some(thread_id.as_str())
    );
    assert_eq!(persisted_app.sidebar_width, 312.0);
    assert!(persisted_app.right_panel_open);
    assert_eq!(persisted_app.terminal_drawer_height, 290.0);

    assert!(
        reopened.projects.get(&project.id).is_some(),
        "project should persist across reopen"
    );
    let reopened_snap = reopened
        .orchestrator
        .snapshot(&thread_id)
        .expect("thread should persist in SQLite across reopen");
    assert_eq!(
        reopened_snap.projection.thread.title,
        "OAuth Token Refresh Audit"
    );
    assert!(reopened_snap.projection.thread.pinned_at.is_some());
    assert!(reopened_snap.projection.thread.settled_at.is_some());
    assert!(reopened_snap.projection.thread.snoozed_until.is_none());
    assert_eq!(
        reopened_snap.projection.thread.tags,
        vec!["security".to_string(), "p1".to_string()]
    );
    let reopened_snoozed = reopened
        .orchestrator
        .snapshot(&snoozed_thread_id)
        .expect("snoozed thread should persist across reopen");
    assert!(reopened_snoozed.projection.thread.snoozed_until.is_some());

    let reopened_hits = reopened
        .search_threads(&ThreadSearchQuery {
            query: "xylophone_token_rotation".to_string(),
            project_id: Some(project.id.clone()),
            include_archived: false,
            limit: 10,
        })
        .expect("FTS5 search after reopen");
    assert!(
        reopened_hits.iter().any(|h| h.thread_id == thread_id),
        "FTS5 index should survive SQLite reopen"
    );

    reopened.shutdown();
}

// =============================================================================
// WAVE 6B LIVE INTERACTIVE PARITY SUITE
// =============================================================================

#[test]
fn e2e_wave6_settings_app_state_and_editable_buffers_roundtrip() {
    let state_dir = TempDir::new().expect("temp state dir");
    let repo_dir = TempDir::new().expect("temp git repo dir");
    init_temp_git_repo(repo_dir.path());

    let (thread1_id, thread2_id) = {
        let controller =
            AppController::open(state_dir.path().to_path_buf()).expect("open persistent controller");
        let bridge = AppUiBridge::new(Arc::clone(&controller));
        let sink = Arc::new(VecCommandSink::new());
        let mut state = UiState::default().with_command_sink(sink.clone());
        bridge.hydrate_initial_state(&mut state);

        let drain_exec = |sink: &VecCommandSink, bridge: &AppUiBridge| {
            let cmds = sink.take();
            for cmd in cmds {
                bridge.execute_command_sync(cmd);
            }
        };

        // 1. SaveSettings(Box<SettingsVm>) persists to SettingsStore and NEVER reverts on SettingsUpdated!
        state.dispatch(UiAction::SetThemePreset(ThemePreset::Ocean));
        state.dispatch(UiAction::SetAppearanceMode(AppearanceMode::Light));
        state.dispatch(UiAction::SetContrastPct(115));
        state.dispatch(UiAction::SetGlassOpacityPct(78));
        state.dispatch(UiAction::SetChatWidth(ChatWidth::Wide));
        state.dispatch(UiAction::SetDiffLayout(DiffLayoutMode::Split));
        state.dispatch(UiAction::SetDiffColorScheme(DiffColorScheme::BlueOrange));
        state.dispatch(UiAction::SetToolCallVisibility(ToolCallVisibility::HideAll));
        state.dispatch(UiAction::SetSendShortcut(SendShortcut::ModEnter));
        state.dispatch(UiAction::SetFollowUpBehavior(FollowUpBehavior::Steer));
        state.dispatch(UiAction::SetEffortDisplay(EffortDisplay::Bars));
        state.dispatch(UiAction::SetTimestampFormat(TimestampFormat::H24));
        state.dispatch(UiAction::SetSidebarMode(SidebarMode::ProjectFolders));
        state.dispatch(UiAction::SetDefaultEditor("cursor".to_string()));
        state.dispatch(UiAction::SetAutoSettleDays(21));

        let settings_cmds = sink.take();
        assert!(
            settings_cmds
                .iter()
                .any(|c| matches!(c, UiCommand::SaveSettings(vm) if vm.theme_preset == ThemePreset::Ocean && vm.auto_settle_days == 21)),
            "settings mutations must emit SaveSettings(Box<SettingsVm>)"
        );
        for cmd in settings_cmds {
            bridge.execute_command_sync(cmd);
        }

        let persisted = controller.settings.get();
        assert_eq!(persisted.theme, ThemeId::Ocean);
        assert_eq!(persisted.appearance, CfgAppearance::Light);
        assert_eq!(persisted.contrast, 115);
        assert_eq!(persisted.glass_opacity, 78);
        assert_eq!(persisted.chat_width, CfgChatWidth::Wide);
        assert_eq!(persisted.diff_layout, CfgDiffLayout::Split);
        assert_eq!(persisted.diff_color_scheme, CfgDiffColor::BlueOrange);
        assert_eq!(persisted.tool_call_visibility, CfgToolVisibility::HideAll);
        assert_eq!(persisted.send_shortcut, CfgSendShortcut::ModEnter);
        assert_eq!(persisted.follow_up_behavior, CfgFollowUp::Steer);
        assert_eq!(persisted.effort_display, CfgEffortDisplay::Bars);
        assert_eq!(persisted.timestamp_format, CfgTimestampFormat::TwentyFourHour);
        assert_eq!(persisted.sidebar_view_mode, SidebarViewMode::Folders);
        assert_eq!(persisted.favorite_editor, "cursor");
        assert_eq!(persisted.auto_settle_after_days, 21);

        // Simulate AppEvent::SettingsUpdated re-hydrating UiState -> must NEVER revert!
        let kb = controller.keybindings.resolved();
        state.settings = settings_to_vm(&controller.settings.get(), &kb);
        assert_eq!(state.settings.theme_preset, ThemePreset::Ocean);
        assert_eq!(state.settings.appearance, AppearanceMode::Light);
        assert_eq!(state.settings.diff_layout, DiffLayoutMode::Split);
        assert_eq!(state.settings.default_editor, "cursor");
        assert_eq!(state.settings.auto_settle_days, 21);

        // 2. Editable Dialog TextEdit buffers: AddProject -> edit dialog_add_project_path_edit -> submit!
        state.dispatch(UiAction::OpenDialog(DialogVm::AddProject {
            path_input: String::new(),
            error: None,
        }));
        assert!(matches!(
            state.active_dialog,
            Some(DialogVm::AddProject { .. })
        ));
        state
            .dialog_add_project_path_edit
            .replace_text(repo_dir.path().to_string_lossy().as_ref());
        state.dialog_add_project_title_edit.replace_text("Wave6 Proj");
        let chosen_path = state.dialog_add_project_path_edit.text.trim().to_string();
        state.dispatch(UiAction::AddProject(chosen_path));
        assert!(state.active_dialog.is_none());
        drain_exec(&sink, &bridge);
        bridge.hydrate_initial_state(&mut state);
        assert_eq!(controller.projects.list().len(), 1);
        let project_id = controller.projects.list()[0].id.clone();

        // Create two threads for draft switching, inline rename, and AppState persistence.
        let t1 = controller
            .create_thread(
                &project_id,
                "Initial Thread One",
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
        let t2 = controller
            .create_thread(
                &project_id,
                "Initial Thread Two",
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
        bridge.hydrate_initial_state(&mut state);

        // 3. Editable inline_rename_edit buffer: StartInlineRename -> edit -> CommitInlineRename.
        state.dispatch(UiAction::StartInlineRename(t1.clone()));
        assert_eq!(state.inline_rename_thread_id.as_deref(), Some(t1.as_str()));
        assert_eq!(state.inline_rename_edit.text, "Initial Thread One");
        state
            .inline_rename_edit
            .replace_text("Renamed Via Live Inline Edit");
        state.dispatch(UiAction::CommitInlineRename);
        assert!(state.inline_rename_thread_id.is_none());
        drain_exec(&sink, &bridge);
        assert_eq!(
            controller
                .orchestrator
                .snapshot(&t1)
                .unwrap()
                .projection
                .thread
                .title,
            "Renamed Via Live Inline Edit"
        );

        // 4. Editable dialog_save_plan_path_edit & dialog_commit_msg_edit buffers.
        state.dispatch(UiAction::OpenDialog(DialogVm::SavePlan {
            plan_id: "plan-1".to_string(),
            relative_path: "docs/default.md".to_string(),
        }));
        assert_eq!(state.dialog_save_plan_path_edit.text, "docs/default.md");
        state
            .dialog_save_plan_path_edit
            .replace_text("docs/wave6-plan.md");
        let save_path = state.dialog_save_plan_path_edit.text.clone();
        state.dispatch(UiAction::SavePlanToFile {
            path: save_path,
            markdown: "# Wave 6 Plan\n\n- Verified live\n".to_string(),
        });
        assert!(state.active_dialog.is_none());
        drain_exec(&sink, &bridge);
        let saved_md = fs::read_to_string(repo_dir.path().join("docs/wave6-plan.md"))
            .expect("SavePlanToFile must write docs/wave6-plan.md to disk");
        assert!(saved_md.contains("# Wave 6 Plan"));

        // Stage docs/wave6-plan.md and commit via dialog_commit_msg_edit!
        controller
            .git_stage_toggle(repo_dir.path(), "docs/wave6-plan.md", true)
            .unwrap();
        state.dispatch(UiAction::OpenDialog(DialogVm::Commit {
            message: "chore: draft".to_string(),
            push_after: false,
            create_pr_after: false,
        }));
        assert_eq!(state.dialog_commit_msg_edit.text, "chore: draft");
        state
            .dialog_commit_msg_edit
            .replace_text("docs: add wave6 plan");
        state.dialog_commit_push = false;
        state.dialog_commit_create_pr = false;
        let commit_msg = state.dialog_commit_msg_edit.text.clone();
        state.dispatch(UiAction::GitCommit {
            message: commit_msg,
            push: state.dialog_commit_push,
            create_pr: state.dialog_commit_create_pr,
        });
        assert!(state.active_dialog.is_none());
        let commit_cmds = sink.take();
        assert!(
            commit_cmds.iter().any(|c| matches!(
                c,
                UiCommand::GitCommitStacked { message, push: false, create_pr: false }
                if message == "docs: add wave6 plan"
            )),
            "GitCommit must emit UiCommand::GitCommitStacked, got {:?}",
            commit_cmds
        );
        for cmd in commit_cmds {
            bridge.execute_command_sync(cmd);
        }
        assert!(
            controller
                .git_status(repo_dir.path(), false)
                .unwrap()
                .files
                .is_empty(),
            "GitCommitStacked must commit staged plan file leaving clean tree"
        );

        // 5. SaveAppState(Box<AppStateSnapshotVm>): layout widths, open states, drafts, stashed prompts.
        state.dispatch(UiAction::SelectThread(t1.clone()));
        state
            .composer
            .prompt
            .replace_text("Unsent draft on thread one");
        state.dispatch(UiAction::SelectThread(t2.clone()));
        assert_eq!(
            state.drafts_by_thread.get(&t1).map(String::as_str),
            Some("Unsent draft on thread one"),
            "switching away must save thread draft"
        );
        state
            .composer
            .prompt
            .replace_text("Stashed refactor checklist");
        state.dispatch(UiAction::StashPrompt);
        assert_eq!(state.composer.stash_count, 1);
        assert!(state.composer.prompt.text.is_empty());

        // Also exercise prompt history stepping (Up/Down via StepPromptHistory).
        state.composer_prompt_history = vec!["older prompt".to_string(), "latest prompt".to_string()];
        state.dispatch(UiAction::StepPromptHistory(-1));
        assert_eq!(state.composer.prompt.text, "latest prompt");
        state.dispatch(UiAction::StepPromptHistory(-1));
        assert_eq!(state.composer.prompt.text, "older prompt");
        state.dispatch(UiAction::StepPromptHistory(1));
        assert_eq!(state.composer.prompt.text, "latest prompt");
        state.dispatch(UiAction::StepPromptHistory(1));
        assert!(state.composer.prompt.text.is_empty());

        state.dispatch(UiAction::SetSidebarWidth(296.0));
        state.dispatch(UiAction::ToggleRightPanel);
        state.dispatch(UiAction::SetRightPanelWidth(480.0));
        state.dispatch(UiAction::SetTerminalHeight(275.0));

        let app_state_cmds = sink.take();
        assert!(
            app_state_cmds
                .iter()
                .any(|c| matches!(c, UiCommand::SaveAppState(_))),
            "layout/draft/stash actions must emit UiCommand::SaveAppState"
        );
        for cmd in app_state_cmds {
            bridge.execute_command_sync(cmd);
        }

        bridge.shutdown();
        controller.shutdown();
        (t1, t2)
    };

    // Reopen fresh AppController & hydrate fresh UiState from disk -> verify everything restored!
    let reopened =
        AppController::open(state_dir.path().to_path_buf()).expect("reopen persistent controller");
    let reopened_bridge = AppUiBridge::new(Arc::clone(&reopened));
    let mut restored_ui = UiState::default();
    reopened_bridge.hydrate_initial_state(&mut restored_ui);

    // Settings persisted & hydrated
    assert_eq!(restored_ui.settings.theme_preset, ThemePreset::Ocean);
    assert_eq!(restored_ui.settings.appearance, AppearanceMode::Light);
    assert_eq!(restored_ui.settings.chat_width, ChatWidth::Wide);
    assert_eq!(restored_ui.settings.diff_layout, DiffLayoutMode::Split);
    assert_eq!(restored_ui.settings.default_editor, "cursor");
    assert_eq!(restored_ui.settings.auto_settle_days, 21);

    // AppState widths, open states, drafts, and stashed prompts persisted & hydrated
    assert_eq!(restored_ui.sidebar_pane.width(), 296.0);
    assert!(restored_ui.right_panel_open);
    assert_eq!(restored_ui.right_panel_width, 480.0);
    assert_eq!(restored_ui.terminal_height, 275.0);
    assert_eq!(
        restored_ui.active_thread_id.as_deref(),
        Some(thread2_id.as_str())
    );
    assert_eq!(
        restored_ui
            .drafts_by_thread
            .get(&thread1_id)
            .map(String::as_str),
        Some("Unsent draft on thread one")
    );
    assert_eq!(
        restored_ui.composer_stashed_prompts,
        vec!["Stashed refactor checklist".to_string()]
    );
    assert_eq!(restored_ui.composer.stash_count, 1);

    // PopStashedPrompt restores stashed text back into composer prompt
    restored_ui.dispatch(UiAction::PopStashedPrompt);
    assert_eq!(restored_ui.composer.prompt.text, "Stashed refactor checklist");
    assert_eq!(restored_ui.composer.stash_count, 0);

    reopened_bridge.shutdown();
    reopened.shutdown();
}

#[test]
fn e2e_wave6_live_commands_snooze_attachments_search_git_scripts_and_terminal() {
    let state_dir = TempDir::new().expect("temp state dir");
    let repo_dir = TempDir::new().expect("temp git repo dir");
    init_temp_git_repo(repo_dir.path());
    fs::create_dir_all(repo_dir.path().join("src/sub")).unwrap();
    fs::write(
        repo_dir.path().join("src/sub/beacon.rs"),
        "pub const WAVE6_GREP_TOKEN: &str = \"parity_verified_77\";\n",
    )
    .unwrap();
    run_git_cmd(repo_dir.path(), &["add", "."]);
    run_git_cmd(repo_dir.path(), &["commit", "-m", "Add sub/beacon.rs"]);

    let controller =
        AppController::open(state_dir.path().to_path_buf()).expect("open persistent controller");
    let bridge = AppUiBridge::new(Arc::clone(&controller));
    let sink = Arc::new(VecCommandSink::new());
    let mut state = UiState::default().with_command_sink(sink.clone());

    let flush_all = |sink: &VecCommandSink, bridge: &AppUiBridge| -> Vec<UiCommand> {
        let cmds = sink.take();
        for cmd in &cmds {
            bridge.execute_command_sync(cmd.clone());
        }
        cmds
    };

    // Add real git repo project via UI action -> bridge.
    state.dispatch(UiAction::AddProject(
        repo_dir.path().to_string_lossy().into_owned(),
    ));
    flush_all(&sink, &bridge);
    bridge.hydrate_initial_state(&mut state);
    let project_id = controller.projects.list()[0].id.clone();

    // Create thread via UI action -> bridge -> hydrate.
    state.dispatch(UiAction::CreateNewThread {
        project_id: Some(project_id.clone()),
        env_mode: WorkspaceEnvMode::Local,
    });
    flush_all(&sink, &bridge);
    state.active_thread_id = None;
    bridge.hydrate_initial_state(&mut state);
    let thread_id = state.active_thread_id.clone().expect("active thread");

    // 1. Snooze presets ("1 hour", "Tomorrow 9 AM", "indefinite") MUST snooze, NEVER unsnooze!
    for preset in ["1 hour", "Tomorrow 9 AM"] {
        state.dispatch(UiAction::SnoozeThread {
            thread_id: thread_id.clone(),
            until: Some(preset.to_string()),
        });
        flush_all(&sink, &bridge);
        let thread = &controller
            .orchestrator
            .snapshot(&thread_id)
            .unwrap()
            .projection
            .thread;
        assert!(
            thread.snoozed_until.is_some(),
            "snooze preset '{preset}' must set snoozed_until (not unsnooze!)"
        );
        assert!(!thread.snoozed_indefinitely);
    }
    state.dispatch(UiAction::SnoozeThread {
        thread_id: thread_id.clone(),
        until: Some("indefinite".to_string()),
    });
    flush_all(&sink, &bridge);
    let thread_indef = &controller
        .orchestrator
        .snapshot(&thread_id)
        .unwrap()
        .projection
        .thread;
    assert!(
        thread_indef.snoozed_indefinitely,
        "snooze preset 'indefinite' must set snoozed_indefinitely=true"
    );
    // Explicitly unsnooze with None.
    state.dispatch(UiAction::SnoozeThread {
        thread_id: thread_id.clone(),
        until: None,
    });
    flush_all(&sink, &bridge);
    let thread_unsnoozed = &controller
        .orchestrator
        .snapshot(&thread_id)
        .unwrap()
        .projection
        .thread;
    assert!(
        thread_unsnoozed.snoozed_until.is_none() && !thread_unsnoozed.snoozed_indefinitely,
        "SnoozeThread(None) must clear snooze"
    );

    // 2. SendMessage preserves & persists real attachments (File + TerminalSelection).
    state.dispatch(UiAction::AddAttachment(ComposerAttachmentVm {
        id: "att-file-1".to_string(),
        kind: ComposerAttachmentKind::File,
        label: "beacon.rs".to_string(),
        path_or_detail: "src/sub/beacon.rs".to_string(),
    }));
    state.dispatch(UiAction::AddAttachment(ComposerAttachmentVm {
        id: "att-term-1".to_string(),
        kind: ComposerAttachmentKind::TerminalSelection,
        label: "Terminal excerpt".to_string(),
        path_or_detail: "error[E0425]: cannot find value".to_string(),
    }));
    state
        .composer
        .prompt
        .replace_text("Audit beacon_token_77 with attached context");
    state.dispatch(UiAction::SendPrompt { steer: false });
    let send_cmds = flush_all(&sink, &bridge);
    assert!(
        send_cmds.iter().any(|c| matches!(
            c,
            UiCommand::SendMessage { attachments, .. } if attachments.len() == 2
        )),
        "SendPrompt must forward all attachments in UiCommand::SendMessage"
    );
    let snap = controller.orchestrator.snapshot(&thread_id).unwrap();
    let user_msg = snap
        .projection
        .messages
        .iter()
        .find(|m| m.text.contains("Audit beacon_token_77"))
        .expect("user message persisted");
    assert_eq!(
        user_msg.attachments.len(),
        2,
        "Orchestrator message projection must persist both attachments, got {:?}",
        user_msg.attachments
    );

    // 3. RegenerateThreadTitle derives title from the first user message.
    state.dispatch(UiAction::RegenerateThreadTitle(thread_id.clone()));
    flush_all(&sink, &bridge);
    let regen_title = controller
        .orchestrator
        .snapshot(&thread_id)
        .unwrap()
        .projection
        .thread
        .title;
    assert!(
        regen_title.contains("Audit beacon_token_77"),
        "RegenerateThreadTitle must update thread title from first message, got '{regen_title}'"
    );

    // 4. ToggleModelFavorite & ToggleProjectPinned persist in SettingsStore / ProjectStore.
    state.dispatch(UiAction::ToggleModelFavorite {
        provider_id: "claude".to_string(),
        model_id: "claude-opus-4-6".to_string(),
    });
    state.dispatch(UiAction::ToggleProjectPinned(project_id.clone()));
    flush_all(&sink, &bridge);
    assert!(
        controller
            .settings
            .get()
            .model_favorites
            .iter()
            .any(|m| m.provider == "claude" && m.model == "claude-opus-4-6"),
        "ToggleModelFavorite must persist favorite in SettingsStore, got {:?}",
        controller.settings.get().model_favorites
    );
    assert!(
        controller
            .projects
            .get(&project_id)
            .unwrap()
            .pinned_at
            .is_some(),
        "ToggleProjectPinned must persist pinned_at in ProjectStore"
    );

    // 5. FTS5 search, workspace file search, workspace content search, file tree dir expansion,
    //    RefreshDiffScope, and OpenFileInEditor emission.
    state.dispatch(UiAction::SearchThreadsFts("beacon_token_77".to_string()));
    state.dispatch(UiAction::SearchWorkspaceFiles("beacon.rs".to_string()));
    state.dispatch(UiAction::SearchWorkspaceContents(
        "WAVE6_GREP_TOKEN".to_string(),
    ));
    assert!(
        state.file_tree.iter().any(|n| n.path == "src"),
        "hydrated file_tree must contain top-level 'src' directory"
    );
    state.dispatch(UiAction::ToggleFileDirExpanded("src".to_string()));
    state.dispatch(UiAction::SetDiffScope(DiffScope::WorkingTree));
    state.dispatch(UiAction::SetDiffScope(DiffScope::BranchRange));
    let search_cmds = flush_all(&sink, &bridge);
    assert!(search_cmds
        .iter()
        .any(|c| matches!(c, UiCommand::SearchThreadsFts { query } if query == "beacon_token_77")));
    assert!(search_cmds
        .iter()
        .any(|c| matches!(c, UiCommand::SearchWorkspaceFiles { query } if query == "beacon.rs")));
    assert!(search_cmds
        .iter()
        .any(|c| matches!(c, UiCommand::SearchWorkspaceContents { query } if query == "WAVE6_GREP_TOKEN")));
    assert!(search_cmds
        .iter()
        .any(|c| matches!(c, UiCommand::ExpandFileTreeDir { rel_path } if rel_path == "src")));
    assert!(search_cmds
        .iter()
        .any(|c| matches!(c, UiCommand::RefreshDiffScope { scope: DiffScope::WorkingTree, .. })));
    assert!(search_cmds
        .iter()
        .any(|c| matches!(c, UiCommand::RefreshDiffScope { scope: DiffScope::BranchRange, .. })));

    // Verify OpenFileInEditor emits UiCommand::OpenFileInEditor (do NOT execute to avoid launching a desktop editor window).
    state.dispatch(UiAction::OpenFileInEditor {
        path: "src/sub/beacon.rs".to_string(),
        line: Some(1),
    });
    let editor_cmds = sink.take();
    assert!(
        editor_cmds.iter().any(|c| matches!(
            c,
            UiCommand::OpenFileInEditor { path, line: Some(1) } if path == "src/sub/beacon.rs"
        )),
        "OpenFileInEditor must emit UiCommand::OpenFileInEditor, got {:?}",
        editor_cmds
    );

    // 6. GitDiscardFile actually reverts a modified tracked file on disk!
    fs::write(
        repo_dir.path().join("README.md"),
        "# Corrupted dirty content\n",
    )
    .unwrap();
    state.dispatch(UiAction::GitDiscardFile("README.md".to_string()));
    flush_all(&sink, &bridge);
    let restored_readme = fs::read_to_string(repo_dir.path().join("README.md")).unwrap();
    assert!(
        restored_readme.contains("Initial readme content."),
        "GitDiscardFile must revert README.md on disk, got:\n{restored_readme}"
    );

    // 7. CreateBranch (local branch) via UI action -> bridge -> GitService!
    state.dispatch(UiAction::CreateBranch {
        name: "feat/wave6-parity".to_string(),
        worktree: false,
    });
    flush_all(&sink, &bridge);
    let post_branch_status = controller.git_status(repo_dir.path(), false).unwrap();
    assert_eq!(
        post_branch_status.branch.as_deref(),
        Some("feat/wave6-parity"),
        "CreateBranch(worktree: false) must create & checkout new branch"
    );

    // 8. RunProjectScript + StopProjectScript execute cleanly against t3.json script.
    state.dispatch(UiAction::RunProjectScript("unit-test".to_string()));
    state.dispatch(UiAction::StopProjectScript("unit-test".to_string()));
    let script_cmds = flush_all(&sink, &bridge);
    assert!(script_cmds
        .iter()
        .any(|c| matches!(c, UiCommand::RunProjectScript { script_id } if script_id == "unit-test")));
    assert!(script_cmds
        .iter()
        .any(|c| matches!(c, UiCommand::StopProjectScript { script_id } if script_id == "unit-test")));

    // 9. Real PTY Terminal lifecycle via UiAction -> UiCommand -> AppUiBridge:
    //    TerminalEnsureOpen (no duplicate), NewTerminalTab, TerminalSplitPane (2 panes in 1 tab),
    //    TerminalResize, TerminalClose (closes ALL split panes!).
    state.terminal_open = false;
    state.terminal_tabs.clear();
    state.dispatch(UiAction::ToggleTerminalDrawer);
    flush_all(&sink, &bridge);
    let terms_after_open = controller.terminals.list(Some(&thread_id));
    assert_eq!(
        terms_after_open.len(),
        1,
        "TerminalEnsureOpen must spawn exactly 1 real PTY"
    );
    let tab1_id = terms_after_open[0].terminal_id.clone();

    // Calling TerminalEnsureOpen again must NOT spawn a ghost duplicate tab!
    bridge.execute_command_sync(UiCommand::TerminalEnsureOpen {
        thread_id: Some(thread_id.clone()),
    });
    assert_eq!(
        controller.terminals.list(Some(&thread_id)).len(),
        1,
        "repeated TerminalEnsureOpen must not spawn a duplicate PTY"
    );

    // NewTerminalTab spawns a 2nd independent tab.
    state.dispatch(UiAction::NewTerminalTab);
    flush_all(&sink, &bridge);
    let terms_after_new = controller.terminals.list(Some(&thread_id));
    assert_eq!(terms_after_new.len(), 2, "NewTerminalTab must spawn 2nd PTY");
    let tab2_id = terms_after_new
        .iter()
        .find(|t| t.terminal_id != tab1_id)
        .unwrap()
        .terminal_id
        .clone();

    // SplitTerminal on active tab1 emits TerminalSplitPane and adds a 2nd PTY inside tab1.
    state.active_terminal_tab_id = Some(tab1_id.clone());
    state.dispatch(UiAction::SplitTerminal { vertical: false });
    let split_cmds = flush_all(&sink, &bridge);
    assert!(
        split_cmds.iter().any(|c| matches!(
            c,
            UiCommand::TerminalSplitPane { tab_id, axis: SplitAxis::Horizontal } if tab_id == &tab1_id
        )),
        "SplitTerminal must emit UiCommand::TerminalSplitPane, got {:?}",
        split_cmds
    );
    assert_eq!(
        controller.terminals.list(Some(&thread_id)).len(),
        3,
        "TerminalSplitPane must spawn a real split-pane PTY (3 total: 2 in tab1 + 1 in tab2)"
    );

    // TerminalResize resizes PTY cleanly.
    state.dispatch(UiAction::TerminalResize {
        session_id: tab1_id.clone(),
        cols: 112,
        rows: 30,
    });
    flush_all(&sink, &bridge);
    let resized_snap = controller.terminal_screen(&thread_id, &tab1_id, 0).unwrap();
    assert_eq!(resized_snap.cols, 112);
    assert_eq!(resized_snap.rows, 30);

    // Closing tab1 closes BOTH split panes inside tab1, leaving only tab2!
    state.dispatch(UiAction::CloseTerminalTab(tab1_id.clone()));
    flush_all(&sink, &bridge);
    let remaining = controller.terminals.list(Some(&thread_id));
    assert_eq!(
        remaining.len(),
        1,
        "closing split tab must close all panes in that tab"
    );
    assert_eq!(remaining[0].terminal_id, tab2_id);

    // Close tab2 cleanly.
    state.dispatch(UiAction::CloseTerminalTab(tab2_id));
    flush_all(&sink, &bridge);
    assert!(controller.terminals.list(Some(&thread_id)).is_empty());

    bridge.shutdown();
    controller.shutdown();
}

// =============================================================================
// WAVE 7 LIVE-MODE PARITY SUITE (PROVIDERS, USAGE, SETTINGS, TERMINAL, SKILLS)
// =============================================================================

#[test]
fn e2e_wave7_live_providers_models_settings_usage_terminal_sidechat_and_skills() {
    let repo_dir = TempDir::new().expect("temp git repo dir");
    init_temp_git_repo(repo_dir.path());
    let skills_dir = repo_dir
        .path()
        .join(".agents")
        .join("skills")
        .join("wave7-e2e-skill");
    fs::create_dir_all(&skills_dir).unwrap();
    fs::write(skills_dir.join("SKILL.md"), "# Wave 7 E2E Skill\n").unwrap();

    let controller = AppController::in_memory();
    let bridge = AppUiBridge::new(Arc::clone(&controller));
    let sink = Arc::new(VecCommandSink::new());
    let mut state = UiState::default().with_command_sink(sink.clone());

    let flush_all = |sink: &VecCommandSink, bridge: &AppUiBridge| -> Vec<UiCommand> {
        let cmds = sink.take();
        for cmd in &cmds {
            bridge.execute_command_sync(cmd.clone());
        }
        cmds
    };

    // Add real git repo project via UI action -> bridge -> hydrate.
    state.dispatch(UiAction::AddProject(
        repo_dir.path().to_string_lossy().into_owned(),
    ));
    flush_all(&sink, &bridge);
    bridge.hydrate_initial_state(&mut state);
    let project_id = controller.projects.list()[0].id.clone();

    // 1. Zero fake hardcoded models for uninstalled / disabled providers in isolated registry!
    for prov in &state.providers {
        if !prov.installed || !prov.enabled {
            assert!(
                prov.models.is_empty(),
                "uninstalled/disabled provider '{}' must NEVER expose fake hardcoded models, got {:?}",
                prov.id,
                prov.models.iter().map(|m| &m.id).collect::<Vec<_>>()
            );
        }
    }

    // 2. ToggleProviderEnabled, ToggleModelEnabled, AddCustomModel, UpdateProviderConfig
    state.dispatch(UiAction::ToggleProviderEnabled {
        provider_id: "grok".to_string(),
        enabled: false,
    });
    state.dispatch(UiAction::ToggleModelEnabled {
        provider_id: "codex".to_string(),
        model_id: "gpt-6.1-sol".to_string(),
        enabled: false,
    });
    state.dispatch(UiAction::AddCustomModel {
        provider_id: "codex".to_string(),
        slug: "wave7-custom-model".to_string(),
        display_name: "Wave7 Custom Model".to_string(),
    });
    state.dispatch(UiAction::UpdateProviderConfig {
        provider_id: "codex".to_string(),
        binary_path: "/opt/codex-custom".to_string(),
        home_dir: "/tmp/codex-home".to_string(),
        shadow_home: "/tmp/codex-shadow".to_string(),
        launch_args: "--sandbox workspace-write".to_string(),
    });
    let prov_cmds = flush_all(&sink, &bridge);
    assert!(prov_cmds.iter().any(|c| matches!(
        c,
        UiCommand::ToggleProviderEnabled { provider_id, enabled: false } if provider_id == "grok"
    )));
    assert!(prov_cmds.iter().any(|c| matches!(
        c,
        UiCommand::ToggleModelEnabled { provider_id, model_id, enabled: false }
        if provider_id == "codex" && model_id == "gpt-6.1-sol"
    )));
    assert!(prov_cmds.iter().any(|c| matches!(
        c,
        UiCommand::AddCustomModel { provider_id, slug, .. }
        if provider_id == "codex" && slug == "wave7-custom-model"
    )));
    assert!(prov_cmds.iter().any(|c| matches!(
        c,
        UiCommand::UpdateProviderConfig { provider_id, binary_path, .. }
        if provider_id == "codex" && binary_path == "/opt/codex-custom"
    )));

    let settings_after_prov = controller.settings.get();
    assert!(settings_after_prov
        .disabled_providers
        .iter()
        .any(|id| id == "grok"));
    assert!(!controller.providers.get("grok").unwrap().enabled);
    assert!(controller.providers.get("grok").unwrap().models.is_empty());
    let codex_cfg = settings_after_prov
        .provider_configs
        .get("codex")
        .expect("codex provider config persisted");
    assert!(codex_cfg.hidden_models.iter().any(|m| m == "gpt-6.1-sol"));
    assert_eq!(codex_cfg.binary_path.as_deref(), Some("/opt/codex-custom"));
    assert_eq!(codex_cfg.extra_args, vec!["--sandbox", "workspace-write"]);
    assert!(settings_after_prov.extra.contains_key("customModels"));

    // 3. Dynamic per-model `reasoning_efforts` + `SetComposerEffortId`
    let mut mp_state = state_for_scene("model-picker").expect("model-picker scene");
    let any_dynamic_efforts = mp_state.providers.iter().any(|p| {
        p.models
            .iter()
            .any(|m| !m.reasoning_efforts.is_empty() || !m.capabilities.reasoning_efforts.is_empty())
    });
    assert!(
        any_dynamic_efforts,
        "model-picker scene must populate dynamic per-model reasoning_efforts"
    );
    mp_state.dispatch(UiAction::SetComposerEffortId("xhigh".to_string()));
    assert_eq!(mp_state.composer_effort_id, "xhigh");
    assert_eq!(mp_state.composer.effort, ReasoningEffort::XHigh);
    mp_state.dispatch(UiAction::SetComposerEffortId("medium".to_string()));
    assert_eq!(mp_state.composer_effort_id, "medium");
    assert_eq!(mp_state.composer.effort, ReasoningEffort::Medium);

    // 4. RefreshUsage (via period/filter/explicit RefreshUsage actions -> bridge)
    state.dispatch(UiAction::SetUsagePeriod(UsagePeriod::Week));
    state.dispatch(UiAction::SetUsageEnvFilter(Some("local".to_string())));
    state.dispatch(UiAction::SetUsageProviderFilter(Some("codex".to_string())));
    state.dispatch(UiAction::RefreshUsage {
        period: UsagePeriod::Month,
        env_filter: None,
        provider_filter: None,
    });
    let usage_cmds = flush_all(&sink, &bridge);
    assert!(usage_cmds.iter().any(|c| matches!(
        c,
        UiCommand::RefreshUsage { period: UsagePeriod::Week, .. }
    )));
    assert!(usage_cmds.iter().any(|c| matches!(
        c,
        UiCommand::RefreshUsage { period: UsagePeriod::Month, env_filter: None, provider_filter: None }
    )));

    // 5. RefreshFileTree + LoadWorkspaceSkills
    fs::write(repo_dir.path().join("wave7_new_file.txt"), "fresh file\n").unwrap();
    state.dispatch(UiAction::RefreshFileTree);
    state.dispatch(UiAction::LoadWorkspaceSkills);
    let ws_cmds = flush_all(&sink, &bridge);
    assert!(ws_cmds.iter().any(|c| matches!(c, UiCommand::RefreshFileTree)));
    assert!(ws_cmds
        .iter()
        .any(|c| matches!(c, UiCommand::LoadWorkspaceSkills)));
    bridge.hydrate_initial_state(&mut state);
    assert!(
        state.file_tree.iter().any(|n| n.path == "wave7_new_file.txt"),
        "RefreshFileTree + hydrate must include newly created workspace file"
    );
    assert!(
        state
            .workspace_skills
            .iter()
            .any(|s| s == "wave7-e2e-skill"),
        "LoadWorkspaceSkills + hydrate must discover .agents/skills/wave7-e2e-skill, got {:?}",
        state.workspace_skills
    );

    // 6. UpsertKeybinding + ResetKeybindings
    state.dispatch(UiAction::UpsertKeybinding {
        command: "commandPalette.toggle".to_string(),
        key: "mod+shift+k".to_string(),
        when: Some("!terminalFocus".to_string()),
    });
    let kb_cmds = flush_all(&sink, &bridge);
    assert!(kb_cmds.iter().any(|c| matches!(
        c,
        UiCommand::UpsertKeybinding { command, key, .. }
        if command == "commandPalette.toggle" && key == "mod+shift+k"
    )));
    assert!(controller
        .keybindings
        .custom_rules()
        .iter()
        .any(|r| r.command == "commandPalette.toggle" && r.key == "mod+shift+k"));

    state.dispatch(UiAction::ResetKeybindings);
    let reset_kb_cmds = flush_all(&sink, &bridge);
    assert!(reset_kb_cmds
        .iter()
        .any(|c| matches!(c, UiCommand::ResetKeybindings)));
    assert!(
        controller.keybindings.custom_rules().is_empty(),
        "ResetKeybindings must clear custom keybinding overrides"
    );

    // 7. RestoreDefaultSettings (persisted diff toggles & theme reset cleanly)
    state.dispatch(UiAction::SetThemePreset(ThemePreset::Iris));
    state.dispatch(UiAction::ToggleDiffHideTests);
    state.dispatch(UiAction::ToggleDiffWrap);
    flush_all(&sink, &bridge);
    assert_eq!(controller.settings.get().theme, ThemeId::Iris);
    assert!(controller.settings.get().diff_hide_test_files);
    assert!(controller.settings.get().diff_wrap_lines);

    state.dispatch(UiAction::RestoreDefaultSettings);
    let restore_cmds = flush_all(&sink, &bridge);
    assert!(restore_cmds
        .iter()
        .any(|c| matches!(c, UiCommand::RestoreDefaultSettings)));
    assert_eq!(controller.settings.get().theme, ThemeId::Stock);
    assert!(!controller.settings.get().diff_hide_test_files);
    assert!(!controller.settings.get().diff_wrap_lines);

    // 8. SendSideChatMessage persists message on target thread in Orchestrator
    state.dispatch(UiAction::CreateNewThread {
        project_id: Some(project_id.clone()),
        env_mode: WorkspaceEnvMode::Local,
    });
    flush_all(&sink, &bridge);
    state.active_thread_id = None;
    bridge.hydrate_initial_state(&mut state);
    let thread_id = state.active_thread_id.clone().expect("active thread");

    state.dispatch(UiAction::SendSideChatMessage {
        thread_id: thread_id.clone(),
        text: "Side chat follow-up verification".to_string(),
    });
    let side_cmds = flush_all(&sink, &bridge);
    assert!(side_cmds.iter().any(|c| matches!(
        c,
        UiCommand::SendSideChatMessage { thread_id: tid, text }
        if tid == &thread_id && text == "Side chat follow-up verification"
    )));
    let side_snap = controller.orchestrator.snapshot(&thread_id).unwrap();
    assert!(
        side_snap
            .projection
            .messages
            .iter()
            .any(|m| m.text.contains("Side chat follow-up verification")),
        "SendSideChatMessage must persist message in target thread projection"
    );

    // 9. TerminalPaste & TerminalScrollback against real ConPTY
    state.terminal_open = false;
    state.terminal_tabs.clear();
    state.dispatch(UiAction::ToggleTerminalDrawer);
    flush_all(&sink, &bridge);
    let term_id = controller
        .terminals
        .list(Some(&thread_id))
        .first()
        .expect("real PTY opened")
        .terminal_id
        .clone();

    let paste_marker = "WAVE7_PASTE_VERIFIED_42";
    let paste_text = if cfg!(windows) {
        format!("echo {paste_marker}\r\n")
    } else {
        format!("echo {paste_marker}\n")
    };
    state.dispatch(UiAction::TerminalPaste {
        session_id: term_id.clone(),
        text: paste_text,
    });
    let paste_cmds = flush_all(&sink, &bridge);
    assert!(paste_cmds.iter().any(|c| matches!(
        c,
        UiCommand::TerminalPaste { session_id, .. } if session_id == &term_id
    )));

    let deadline = Instant::now() + Duration::from_secs(8);
    let mut found_paste = false;
    while Instant::now() < deadline {
        if let Ok(snap) = controller.terminal_screen(&thread_id, &term_id, 0) {
            let screen_text: String = snap
                .lines
                .iter()
                .map(|line| line.iter().map(|c| c.ch).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n");
            if screen_text.contains(paste_marker) {
                found_paste = true;
                break;
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(
        found_paste,
        "TerminalPaste must write to real PTY and render '{paste_marker}' on screen"
    );

    state.dispatch(UiAction::TerminalScrollback {
        session_id: term_id.clone(),
        delta: 5,
    });
    let sb_cmds = flush_all(&sink, &bridge);
    assert!(sb_cmds.iter().any(|c| matches!(
        c,
        UiCommand::TerminalScrollback { session_id, delta: 5 } if session_id == &term_id
    )));

    state.dispatch(UiAction::CloseTerminalTab(term_id));
    flush_all(&sink, &bridge);
    assert!(controller.terminals.list(Some(&thread_id)).is_empty());

    // 10. RemoveProject soft-deletes project cleanly
    state.dispatch(UiAction::RemoveProject {
        project_id: project_id.clone(),
    });
    let rm_cmds = flush_all(&sink, &bridge);
    assert!(rm_cmds.iter().any(|c| matches!(
        c,
        UiCommand::RemoveProject { project_id: pid } if pid == &project_id
    )));
    assert!(
        controller
            .projects
            .list()
            .iter()
            .all(|p| p.id != project_id || p.deleted_at.is_some()),
        "RemoveProject must soft-delete project in ProjectStore"
    );

    bridge.shutdown();
    controller.shutdown();
}

// =============================================================================
// PILLAR 3: `r4code-mcp` Stdio Binary E2E Smoke Test
// =============================================================================

#[test]
fn e2e_r4code_mcp_stdio_initialize_and_tools_list() {
    let workspace_dir = TempDir::new().expect("temp workspace dir");
    let bin_path = env!("CARGO_BIN_EXE_r4code-mcp");

    let mut child = ProcessCommand::new(bin_path)
        .arg("-state")
        .arg(":memory:")
        .arg("-workspace")
        .arg(workspace_dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("failed to spawn {bin_path}: {e}"));

    let mut stdin = child.stdin.take().expect("mcp stdin");
    let stdout = child.stdout.take().expect("mcp stdout");

    // Read stdout lines on a dedicated thread so recv_timeout guarantees bounded execution.
    let (line_tx, line_rx) = mpsc::channel::<String>();
    let reader_handle = thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if !line.trim().is_empty() && line_tx.send(line).is_err() {
                        break;
                    }
                }
            }
        }
    });

    let send_json = |stdin: &mut std::process::ChildStdin, payload: &Value| {
        let mut bytes = serde_json::to_vec(payload).unwrap();
        bytes.push(b'\n');
        stdin.write_all(&bytes).expect("write to mcp stdin");
        stdin.flush().expect("flush mcp stdin");
    };

    let recv_response = |rx: &mpsc::Receiver<String>, expected_id: i64| -> Value {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(
                !remaining.is_zero(),
                "timed out waiting for MCP JSON-RPC response id={expected_id}"
            );
            let line = rx
                .recv_timeout(remaining)
                .expect("MCP stdout closed before response");
            let parsed: Value = serde_json::from_str(&line)
                .unwrap_or_else(|e| panic!("invalid JSON from r4code-mcp: {e} (line: {line})"));
            if parsed.get("id").and_then(|v| v.as_i64()) == Some(expected_id) {
                assert!(
                    parsed.get("error").is_none_or(|v| v.is_null()),
                    "MCP RPC id={expected_id} returned error: {:?}",
                    parsed
                );
                return parsed.get("result").cloned().unwrap_or(Value::Null);
            }
        }
    };

    // 1. Send `initialize`
    send_json(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "r4code-e2e", "version": "0.1.0" }
            }
        }),
    );
    let init_res = recv_response(&line_rx, 1);
    assert!(
        init_res
            .get("protocolVersion")
            .and_then(|v| v.as_str())
            .is_some_and(|s| !s.is_empty()),
        "initialize response missing protocolVersion: {init_res}"
    );
    assert!(
        init_res.get("serverInfo").is_some(),
        "initialize response missing serverInfo: {init_res}"
    );
    assert!(
        init_res
            .get("capabilities")
            .and_then(|c| c.get("tools"))
            .is_some(),
        "initialize response missing tools capability: {init_res}"
    );

    // 2. Send `notifications/initialized` + `tools/list`
    send_json(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized",
            "params": {}
        }),
    );
    send_json(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list",
            "params": {}
        }),
    );
    let tools_res = recv_response(&line_rx, 2);
    let tools = tools_res
        .get("tools")
        .and_then(|v| v.as_array())
        .expect("tools/list response must contain tools array");
    let tool_names: Vec<&str> = tools
        .iter()
        .filter_map(|t| t.get("name").and_then(|n| n.as_str()))
        .collect();
    assert!(
        tool_names.len() >= 5,
        "expected rich orchestration MCP tool catalog, got {:?}",
        tool_names
    );
    for required in ["t3_thread_list", "t3_thread_read", "t3_thread_interrupt"] {
        assert!(
            tool_names.contains(&required),
            "tools/list missing expected tool '{required}'; got {:?}",
            tool_names
        );
    }

    // 3. Close stdin to signal clean EOF shutdown & wait with bounded timeout.
    drop(stdin);
    let wait_deadline = Instant::now() + Duration::from_secs(6);
    let exit_status = loop {
        match child.try_wait().expect("try_wait on r4code-mcp") {
            Some(status) => break status,
            None => {
                if Instant::now() >= wait_deadline {
                    let _ = child.kill();
                    panic!("r4code-mcp did not exit cleanly within 6s after stdin EOF");
                }
                thread::sleep(Duration::from_millis(25));
            }
        }
    };
    let _ = reader_handle.join();
    assert!(
        exit_status.success(),
        "r4code-mcp exited with non-zero status: {exit_status}"
    );
}
