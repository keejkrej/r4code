//! Full Rune desktop GUI integration and runnable entrypoint for `r4code`.

pub mod composer;
pub mod overlays;
pub mod right_panel;
pub mod shell;
pub mod sidebar;
pub mod state;
pub mod terminal;
pub mod theme;
pub mod timeline;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use rune::{App, AppSpec, Cx, El, Titlebar};

use crate::app::{AppController, AppUiBridge};
use crate::config::default_state_dir;
use crate::ui::shell::ShellSlots;
use crate::ui::state::{ToastKind, UiState};
use crate::ui::theme::layout;

/// Parsed CLI launch options separating `r4code`-specific flags from Rune's built-in tooling flags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchOptions {
    pub state_dir: Option<PathBuf>,
    pub demo: bool,
    pub headless_or_scene: bool,
    pub rune_args: Vec<String>,
}

/// Parse process arguments (excluding `argv[0]`), extracting `--state-dir <path>` and `--demo`
/// while forwarding all Rune tooling flags (`--snap`, `--tree`, `--theme`, `--size`, `--scale`,
/// `--settle`, `--scene`, `--list-scenes`, `--script`, etc.) untouched.
pub fn parse_launch_options(raw_args: impl IntoIterator<Item = String>) -> LaunchOptions {
    let mut state_dir = None;
    let mut demo = false;
    let mut headless_or_scene = false;
    let mut rune_args = Vec::new();

    let mut iter = raw_args.into_iter();
    while let Some(arg) = iter.next() {
        if arg == "--demo" {
            demo = true;
            continue;
        }
        if arg == "--state-dir" {
            if let Some(path) = iter.next() {
                state_dir = Some(PathBuf::from(path));
            }
            continue;
        }
        if let Some(path) = arg.strip_prefix("--state-dir=") {
            if !path.is_empty() {
                state_dir = Some(PathBuf::from(path));
            }
            continue;
        }
        if matches!(
            arg.as_str(),
            "--snap"
                | "--tree"
                | "--scene"
                | "--list-scenes"
                | "--script"
                | "--strip"
                | "--video"
                | "--html"
                | "--desktop"
                | "--out"
        ) || arg.starts_with("--snap=")
            || arg.starts_with("--tree=")
            || arg.starts_with("--scene=")
        {
            headless_or_scene = true;
        }
        rune_args.push(arg);
    }

    LaunchOptions {
        state_dir,
        demo,
        headless_or_scene,
        rune_args,
    }
}

/// Root Rune view composing all 7 desktop UI modules through `shell::shell_view`.
pub fn root_view(state: &UiState, cx: &mut Cx<UiState>) -> El {
    let theme = state.resolved_theme(cx.system_dark());
    let slots = ShellSlots {
        sidebar: sidebar::sidebar_view(state, &theme, cx),
        timeline: timeline::timeline_view(state, &theme, cx),
        composer: composer::composer_view(state, &theme, cx),
        thread_details: right_panel::thread_details_view(state, &theme, cx),
        right_panel: right_panel::right_panel_view(state, &theme, cx),
        terminal_drawer: terminal::terminal_drawer_view(state, &theme, cx),
        overlays: overlays::overlays_view(state, &theme, cx),
    };
    shell::shell_view(state, &theme, slots, cx)
}

/// Build the complete `rune::AppSpec<UiState>` with all 11 visual-parity scenes and global
/// shortcut routing (usable both by `run_desktop` and headless E2E tests).
pub fn build_app_spec() -> AppSpec<UiState> {
    AppSpec::<UiState> {
        scenes: state::rune_scenes(),
        min_size: Some((layout::WINDOW_MIN_W, layout::WINDOW_MIN_H)),
        on_key: Some(shell::handle_global_key),
        ..AppSpec::new(
            "R4 Code",
            (layout::WINDOW_DEFAULT_W, layout::WINDOW_DEFAULT_H),
            UiState::default,
            root_view,
        )
    }
}

/// Launch the native `r4code` Rune desktop application.
///
/// - Supports all Rune headless & visual-verification flags (`--snap`, `--tree`, `--theme`,
///   `--size`, `--scale`, `--settle`, `--scene <name>`, `--list-scenes`, `--script`).
/// - Supports `--demo` (loads the rich `active-chat-dark` fixture without touching disk) and
///   `--state-dir <path>` (overrides `~/.r4code` for persistent local mode).
/// - In live interactive mode, initializes `AppController` + `AppUiBridge` off the UI thread
///   from `on_ready` so the first frame renders instantaneously, and cleanly shuts down the
///   bridge and controller when `app.run()` exits.
pub fn run_desktop() {
    let opts = parse_launch_options(std::env::args().skip(1));
    let demo = opts.demo;
    let should_connect_backend = !opts.headless_or_scene && !opts.demo;
    let state_dir = opts.state_dir.unwrap_or_else(default_state_dir);

    let mut app = App::new(build_app_spec())
        .titlebar(Titlebar::new(layout::TITLEBAR_HEIGHT))
        .args(opts.rune_args)
        .init(move || {
            let mut st = UiState::default();
            if demo {
                let _ = state::apply_scene(&mut st, "active-chat-dark");
            }
            st
        });

    let bridge_holder: Arc<Mutex<Option<Arc<AppUiBridge>>>> = Arc::new(Mutex::new(None));
    let exiting = Arc::new(AtomicBool::new(false));

    if should_connect_backend {
        let handle = app.handle();
        let started = Arc::new(AtomicBool::new(false));
        let holder_for_ready = Arc::clone(&bridge_holder);
        let exiting_for_ready = Arc::clone(&exiting);
        app = app.on_ready(move |_win| {
            if started.swap(true, Ordering::SeqCst) {
                return;
            }
            let handle = handle.clone();
            let dir = state_dir.clone();
            let holder = Arc::clone(&holder_for_ready);
            let exiting = Arc::clone(&exiting_for_ready);
            thread::spawn(move || match AppController::open(dir) {
                Ok(controller) => {
                    if exiting.load(Ordering::SeqCst) {
                        controller.shutdown();
                        return;
                    }
                    let bridge = AppUiBridge::new(controller);
                    bridge.attach_handle(handle);
                    let mut guard = holder.lock().unwrap_or_else(|e| e.into_inner());
                    if exiting.load(Ordering::SeqCst) {
                        let ctrl = Arc::clone(bridge.controller());
                        bridge.shutdown();
                        ctrl.shutdown();
                    } else {
                        *guard = Some(bridge);
                    }
                }
                Err(err) => {
                    eprintln!("r4code: failed to initialize local backend: {err}");
                    handle.update(move |s, _tx| {
                        s.notify(
                            ToastKind::Error,
                            format!("Local backend unavailable: {err}"),
                        );
                    });
                }
            });
        });
    }

    app.run();

    exiting.store(true, Ordering::SeqCst);
    if let Some(bridge) = bridge_holder
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
    {
        let controller = Arc::clone(bridge.controller());
        bridge.shutdown();
        controller.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use rune::{App, Env};

    use super::*;

    #[test]
    fn parse_launch_options_extracts_app_flags_and_preserves_rune_tooling_flags() {
        let opts = parse_launch_options(
            [
                "--state-dir",
                "C:\\tmp\\r4",
                "--snap",
                "out.png",
                "--scene",
                "active-chat-dark",
                "--theme",
                "dark",
                "--size",
                "1440x900",
                "--scale",
                "2",
                "--settle",
            ]
            .into_iter()
            .map(String::from),
        );
        assert_eq!(opts.state_dir, Some(PathBuf::from("C:\\tmp\\r4")));
        assert!(!opts.demo);
        assert!(opts.headless_or_scene);
        assert_eq!(
            opts.rune_args,
            vec![
                "--snap",
                "out.png",
                "--scene",
                "active-chat-dark",
                "--theme",
                "dark",
                "--size",
                "1440x900",
                "--scale",
                "2",
                "--settle",
            ]
        );

        let demo_opts = parse_launch_options(["--demo".to_string()]);
        assert!(demo_opts.demo);
        assert!(!demo_opts.headless_or_scene);
        assert!(demo_opts.rune_args.is_empty());
    }

    #[test]
    fn root_view_renders_all_13_scenes_headlessly_without_panic() {
        assert_eq!(state::SCENE_NAMES.len(), 13);
        assert_eq!(build_app_spec().scenes.len(), 13);
        for &scene_name in state::SCENE_NAMES {
            let mut rt = App::new(build_app_spec()).headless_runtime(
                (layout::WINDOW_DEFAULT_W, layout::WINDOW_DEFAULT_H),
                Env::new(true, 2.0),
            );
            assert!(
                state::apply_scene(&mut rt.state, scene_name),
                "scene {scene_name} should apply"
            );
            rt.frame(0.0);
            assert!(
                rt.presented("shell-root-row").is_some(),
                "scene {scene_name} missing shell-root-row"
            );
            if scene_name == "empty-welcome" {
                assert!(
                    rt.presented("shell-empty-drag-strip").is_some(),
                    "scene {scene_name} missing shell-empty-drag-strip"
                );
            } else {
                assert!(
                    rt.presented("shell-titlebar").is_some(),
                    "scene {scene_name} missing shell-titlebar"
                );
            }
        }
    }
}
