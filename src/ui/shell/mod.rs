//! Root window shell, custom frameless titlebar, resizable desktop layout,
//! empty/onboarding states, toast stack, and global keyboard shortcut routing.

pub mod empty_states;
pub mod layout;
pub mod shortcuts;
pub mod titlebar;
pub mod toasts;

pub use empty_states::{error_banner, no_active_thread_state, no_projects_hero, welcome_onboarding};
pub use layout::{ShellSlots, shell_view};
pub use shortcuts::{
    clamp_right_panel_width, clamp_sidebar_width, clamp_terminal_height, handle_global_key,
    has_blocking_modal, match_global_shortcut,
};
pub use titlebar::titlebar_view;
pub use toasts::toasts_overlay;

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use rune::{Cx, Env, Key, KeyEvent, Mods, Runtime, el};

    use crate::ui::state::{
        CommandPaletteMode, DialogVm, ToastKind, UiAction, UiCommand, UiState, VecCommandSink,
        state_for_scene,
    };
    use crate::ui::theme::layout as theme_layout;

    use super::*;

    fn cmd_key(ch: char) -> KeyEvent {
        KeyEvent {
            key: Key::Command(ch),
            mods: Mods {
                cmd: true,
                ..Mods::default()
            },
        }
    }

    fn cmd_shift(ch: char) -> KeyEvent {
        KeyEvent {
            key: Key::Command(ch),
            mods: Mods {
                cmd: true,
                shift: true,
                ..Mods::default()
            },
        }
    }

    fn cmd_alt(ch: char) -> KeyEvent {
        KeyEvent {
            key: Key::Command(ch),
            mods: Mods {
                cmd: true,
                alt: true,
                ..Mods::default()
            },
        }
    }

    fn esc_key() -> KeyEvent {
        KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        }
    }

    #[test]
    fn layout_clamping_helpers_enforce_spec_bounds() {
        // Sidebar: 208px .. vw - 640px
        assert_eq!(clamp_sidebar_width(100.0, 1440.0), theme_layout::SIDEBAR_MIN_W);
        assert_eq!(clamp_sidebar_width(1200.0, 1440.0), 800.0);
        assert_eq!(clamp_sidebar_width(256.4, 1440.0), 256.0);
        assert_eq!(clamp_sidebar_width(f32::NAN, 1440.0), theme_layout::SIDEBAR_DEFAULT_W);
        assert_eq!(clamp_sidebar_width(300.0, 700.0), theme_layout::SIDEBAR_MIN_W);

        // Right panel: 360px .. min(70% vw, workspace_w - 360px)
        assert_eq!(
            clamp_right_panel_width(200.0, 1440.0, 1184.0),
            theme_layout::RIGHT_PANEL_MIN_W
        );
        assert_eq!(
            clamp_right_panel_width(1200.0, 1440.0, 1184.0),
            1184.0 - theme_layout::MAIN_WITH_RIGHT_PANEL_MIN_W
        );
        assert_eq!(clamp_right_panel_width(540.0, 1440.0, 1184.0), 540.0);

        // Terminal drawer: 180px .. min(75% vh, col_h - 160px)
        assert_eq!(
            clamp_terminal_height(90.0, 900.0, 848.0),
            theme_layout::TERMINAL_MIN_H
        );
        assert_eq!(clamp_terminal_height(800.0, 900.0, 848.0), 675.0);
        assert_eq!(clamp_terminal_height(260.0, 900.0, 848.0), 260.0);
    }

    #[test]
    fn global_shortcuts_cover_all_spec_chords_and_layered_escape() {
        let mut state = state_for_scene("active-chat-dark").expect("scene");

        assert!(matches!(
            match_global_shortcut(&cmd_key('b'), &state),
            Some(UiAction::ToggleSidebar)
        ));
        assert!(matches!(
            match_global_shortcut(&cmd_key('n'), &state),
            Some(UiAction::CreateNewThread { .. })
        ));
        assert!(matches!(
            match_global_shortcut(&cmd_key('k'), &state),
            Some(UiAction::OpenCommandPalette(CommandPaletteMode::Commands))
        ));
        assert!(matches!(
            match_global_shortcut(&cmd_key('p'), &state),
            Some(UiAction::OpenCommandPalette(CommandPaletteMode::Files))
        ));
        assert!(matches!(
            match_global_shortcut(&cmd_shift('f'), &state),
            Some(UiAction::OpenCommandPalette(CommandPaletteMode::ProjectSearch))
        ));
        assert!(matches!(
            match_global_shortcut(&cmd_key('j'), &state),
            Some(UiAction::ToggleTerminalDrawer)
        ));
        assert!(matches!(
            match_global_shortcut(&cmd_key('d'), &state),
            Some(UiAction::OpenRightPanelTab { .. })
        ));
        assert!(matches!(
            match_global_shortcut(&cmd_shift('b'), &state),
            Some(UiAction::ToggleThreadDetails)
        ));
        assert!(matches!(
            match_global_shortcut(&cmd_alt('b'), &state),
            Some(UiAction::ToggleRightPanel)
        ));
        assert!(matches!(
            match_global_shortcut(&cmd_alt('e'), &state),
            Some(UiAction::ToggleRightPanelMaximized)
        ));
        assert!(matches!(
            match_global_shortcut(&cmd_key('u'), &state),
            Some(UiAction::OpenUsage)
        ));
        assert!(matches!(
            match_global_shortcut(&cmd_key(','), &state),
            Some(UiAction::OpenSettings(_))
        ));
        assert!(matches!(
            match_global_shortcut(&cmd_key('f'), &state),
            Some(UiAction::OpenInThreadFind)
        ));
        assert!(matches!(
            match_global_shortcut(&cmd_key('['), &state),
            Some(UiAction::NavigateBack)
        ));
        assert!(matches!(
            match_global_shortcut(&cmd_key(']'), &state),
            Some(UiAction::NavigateForward)
        ));
        assert!(matches!(
            match_global_shortcut(&cmd_key('1'), &state),
            Some(UiAction::SelectThread(_))
        ));

        // Mod+Z triggers Undo when undo_notice is active.
        let tid = state.active_thread_id.clone().unwrap();
        state.dispatch(UiAction::SettleThread {
            thread_id: tid,
            settled: true,
        });
        assert!(matches!(
            match_global_shortcut(&cmd_key('z'), &state),
            Some(UiAction::UndoLastThreadAction)
        ));

        // Layered Escape closes dialog -> palette -> settings -> usage -> find in priority order.
        state.in_thread_find_open = true;
        state.usage_open = true;
        state.settings_open = true;
        state.command_palette.open = true;
        state.active_dialog = Some(DialogVm::AddProject {
            path_input: String::new(),
            error: None,
        });

        assert!(matches!(
            match_global_shortcut(&esc_key(), &state),
            Some(UiAction::CloseDialog)
        ));
        state.active_dialog = None;
        assert!(matches!(
            match_global_shortcut(&esc_key(), &state),
            Some(UiAction::CloseCommandPalette)
        ));
        state.command_palette.open = false;
        assert!(matches!(
            match_global_shortcut(&esc_key(), &state),
            Some(UiAction::CloseSettings)
        ));
        state.settings_open = false;
        assert!(matches!(
            match_global_shortcut(&esc_key(), &state),
            Some(UiAction::CloseUsage)
        ));
        state.usage_open = false;
        assert!(matches!(
            match_global_shortcut(&esc_key(), &state),
            Some(UiAction::CloseInThreadFind)
        ));
    }

    #[test]
    fn shell_view_matches_t3code_geometry_across_scenes() {
        fn stub_view(s: &UiState, cx: &mut Cx<UiState>) -> rune::El {
            let theme = s.resolved_theme(cx.system_dark());
            let slots = ShellSlots {
                sidebar: el().key("stub-sidebar").w_full().h_full(),
                timeline: el().key("stub-timeline").w_full().h_full(),
                composer: el().key("stub-composer").w_full().h(96.0),
                thread_details: el().key("stub-details").w_full().h(231.0),
                right_panel: el().key("stub-right").w_full().h_full(),
                terminal_drawer: el().key("stub-term").w_full().h_full(),
                overlays: el().key("stub-overlays"),
            };
            shell_view(s, &theme, slots, cx)
        }

        // 1. empty-welcome: full-bleed hero, NO header bar, NO T3 icon tile, NO provider strip.
        {
            let mut state = state_for_scene("empty-welcome").expect("scene");
            state.dispatch(UiAction::PushToast {
                kind: ToastKind::Success,
                message: "Ready".to_string(),
                action_label: None,
            });
            let mut rt = Runtime::new(state, stub_view, (1440.0, 900.0), Env::new(true, 2.0));
            rt.frame(0.0);
            assert!(rt.presented("shell-no-projects-hero").is_some());
            assert!(rt.presented("shell-titlebar").is_none());
            assert!(rt.presented("hero-brand-badge").is_none());
            assert!(rt.presented("hero-provider-strip").is_none());
            assert!(rt.presented("shell-toast-stack").is_some());
        }

        // 2. active-chat-dark with floating Thread Details card pinned top-right (y=64, w=280).
        {
            let mut state = state_for_scene("active-chat-dark").expect("scene");
            state.thread_details_open = true;
            state.right_panel_open = false;
            let mut rt = Runtime::new(state, stub_view, (1440.0, 900.0), Env::new(true, 2.0));
            rt.frame(0.0);
            assert!(rt.presented("shell-titlebar").is_some());
            assert!(rt.presented("titlebar-branch-badge").is_none());
            assert!(rt.presented("titlebar-pr-badge").is_none());
            assert!(rt.presented("titlebar-btn-terminal").is_some());
            assert!(rt.presented("titlebar-btn-right-panel").is_some());
            let td = rt
                .presented("shell-thread-details-floating")
                .expect("floating thread details")
                .0;
            assert!((td[1] - 64.0).abs() < 1.0, "expected y=64, got {}", td[1]);
            assert!((td[2] - 280.0).abs() < 1.0, "expected w=280, got {}", td[2]);
        }

        // 3. diff-and-details: Right Panel spans full height y:0..900; Thread Details hidden;
        //    main header hides Terminal/Right Panel toggles (owned by Right Panel top bar).
        {
            let state = state_for_scene("diff-and-details").expect("scene");
            let mut rt = Runtime::new(state, stub_view, (1440.0, 900.0), Env::new(true, 2.0));
            rt.frame(0.0);
            let rp = rt
                .presented("shell-right-panel-slot")
                .expect("right panel")
                .0;
            assert!((rp[1] - 0.0).abs() < 1.0, "expected right panel top y=0, got {}", rp[1]);
            assert!((rp[3] - 900.0).abs() < 1.0, "expected full height 900, got {}", rp[3]);
            assert!(rt.presented("shell-thread-details-floating").is_none());
            assert!(rt.presented("titlebar-btn-terminal").is_none());
            assert!(rt.presented("titlebar-btn-right-panel").is_none());
        }

        // 4. files-and-terminal: Right Panel spans y:0..900, Terminal Drawer sits ONLY under chat col.
        {
            let state = state_for_scene("files-and-terminal").expect("scene");
            let mut rt = Runtime::new(state, stub_view, (1440.0, 900.0), Env::new(true, 2.0));
            rt.frame(0.0);
            let rp = rt
                .presented("shell-right-panel-slot")
                .expect("right panel")
                .0;
            let term = rt
                .presented("shell-terminal-drawer-slot")
                .expect("terminal drawer")
                .0;
            let chat = rt.presented("shell-workspace-col").expect("workspace col").0;
            assert!((rp[1] - 0.0).abs() < 1.0);
            assert!((rp[3] - 900.0).abs() < 1.0);
            assert!(
                (term[2] - chat[2]).abs() < 1.0,
                "terminal width {} should match chat column width {}",
                term[2],
                chat[2]
            );
            assert!(term[0] + term[2] <= rp[0] + 1.0);
        }
    }

    #[test]
    fn resize_actions_emit_save_app_state() {
        let sink = Arc::new(VecCommandSink::new());
        let mut state = state_for_scene("active-chat-dark")
            .expect("scene")
            .with_command_sink(sink.clone());

        state.dispatch(UiAction::SetSidebarWidth(300.0));
        state.dispatch(UiAction::SetRightPanelWidth(600.0));
        state.dispatch(UiAction::SetTerminalHeight(320.0));

        let cmds = sink.take();
        let save_count = cmds
            .iter()
            .filter(|c| matches!(c, UiCommand::SaveAppState(_)))
            .count();
        assert_eq!(save_count, 3);
    }
}
