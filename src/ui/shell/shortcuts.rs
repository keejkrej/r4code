//! Global keyboard shortcut mapping and layout dimension clamping helpers
//! matching `docs/parity-spec.md` §2.1 and §3.8.

use rune::{Key, KeyEvent, Tx};

use crate::ui::state::{
    CommandPaletteMode, PermissionMode, ReasoningEffort, RightPanelTabKind, UiAction, UiState,
    WorkspaceEnvMode,
};
use crate::ui::theme::layout;

/// Clamps sidebar width to `208px .. (viewport_w - 640px)` (never collapsing below `SIDEBAR_MIN_W`).
pub fn clamp_sidebar_width(width: f32, viewport_w: f32) -> f32 {
    if !width.is_finite() {
        return layout::SIDEBAR_DEFAULT_W;
    }
    let max_w = (viewport_w - layout::MAIN_MIN_W).max(layout::SIDEBAR_MIN_W);
    width.round().clamp(layout::SIDEBAR_MIN_W, max_w)
}

/// Clamps right panel width to `360px .. min(70% vw, row_w - 360px)`.
pub fn clamp_right_panel_width(width: f32, viewport_w: f32, workspace_w: f32) -> f32 {
    if !width.is_finite() {
        return layout::RIGHT_PANEL_DEFAULT_W;
    }
    let max_by_vw = viewport_w * layout::RIGHT_PANEL_MAX_VW_FRAC;
    let max_by_row = workspace_w - layout::MAIN_WITH_RIGHT_PANEL_MIN_W;
    let max_w = max_by_vw.min(max_by_row).max(layout::RIGHT_PANEL_MIN_W);
    width.round().clamp(layout::RIGHT_PANEL_MIN_W, max_w)
}

/// Clamps bottom terminal drawer height to `180px .. min(75% vh, col_h - 160px)`.
pub fn clamp_terminal_height(height: f32, viewport_h: f32, col_h: f32) -> f32 {
    if !height.is_finite() {
        return layout::TERMINAL_DEFAULT_H;
    }
    let max_by_vh = viewport_h * layout::TERMINAL_MAX_VH_FRAC;
    let max_by_col = col_h - 160.0;
    let max_h = max_by_vh.min(max_by_col).max(layout::TERMINAL_MIN_H);
    height.round().clamp(layout::TERMINAL_MIN_H, max_h)
}

/// Returns `true` when any modal overlay is currently open over the workspace.
pub fn has_blocking_modal(state: &UiState) -> bool {
    state.active_dialog.is_some()
        || state.command_palette.open
        || state.settings_open
        || state.usage_open
}

/// Pure mapper from a Rune `KeyEvent` + current `UiState` to a global `UiAction`.
///
/// Covers all workspace-level chords in `docs/parity-spec.md` §3.8:
/// `Mod+B`, `Mod+N`, `Mod+Shift+N`, `Mod+Alt+N`, `Mod+K`, `Mod+P`, `Mod+Shift+F`,
/// `Mod+J`, `Mod+D`, `Mod+Shift+B`, `Mod+Alt+B`, `Mod+Alt+E`, `Mod+U`, `Mod+,`,
/// `Mod+F`, `Mod+[`, `Mod+]`, `Mod+Shift+[`, `Mod+Shift+]`, `Mod+1..9`, `Mod+Z`,
/// `Mod+Shift+S`, `Mod+Shift+P`, `Mod+Shift+M`, `Mod+Shift+A`, `Mod+Shift+E`,
/// `Mod+Alt+A`, `Mod+Alt+Shift+A`, `Mod+O`, `Mod+W`, and layered `Escape`.
pub fn match_global_shortcut(ev: &KeyEvent, state: &UiState) -> Option<UiAction> {
    let m = ev.mods;

    // Layered Escape dismiss: dialogs -> command palette -> settings -> usage -> popups -> find.
    if ev.key == Key::Escape && !m.cmd && !m.alt && !m.shift {
        if state.active_dialog.is_some() {
            return Some(UiAction::CloseDialog);
        }
        if state.command_palette.open {
            return Some(UiAction::CloseCommandPalette);
        }
        if state.settings_open {
            return Some(UiAction::CloseSettings);
        }
        if state.usage_open {
            return Some(UiAction::CloseUsage);
        }
        if state.sidebar_project_menu_open {
            return Some(UiAction::CloseProjectFilterMenu);
        }
        if state.composer.model_picker_open {
            return Some(UiAction::ToggleModelPicker);
        }
        if state.composer.branch_picker_open {
            return Some(UiAction::ToggleBranchPicker);
        }
        if state.composer.popup_kind.is_some() {
            return Some(UiAction::CloseComposerPopup);
        }
        if state.in_thread_find_open {
            return Some(UiAction::CloseInThreadFind);
        }
        return None;
    }

    // All remaining global shell shortcuts use the primary command modifier (`Mod`).
    let Key::Command(ch) = ev.key else {
        return None;
    };
    let ch = ch.to_ascii_lowercase();

    // `Mod+Alt+Shift+...`
    if m.alt && m.shift {
        return match ch {
            'a' => Some(UiAction::CycleAppearanceMode),
            _ => None,
        };
    }

    // `Mod+Alt+...`
    if m.alt && !m.shift {
        return match ch {
            'b' => Some(UiAction::ToggleRightPanel),
            'e' => Some(UiAction::ToggleRightPanelMaximized),
            'n' => Some(UiAction::CreateNewThread {
                project_id: None,
                env_mode: WorkspaceEnvMode::Local,
            }),
            'a' => Some(UiAction::OpenCommandPalette(
                CommandPaletteMode::ThemePicker,
            )),
            _ => None,
        };
    }

    // `Mod+Shift+...`
    if m.shift && !m.alt {
        return match ch {
            'b' => Some(UiAction::ToggleThreadDetails),
            'f' => toggle_palette_action(state, CommandPaletteMode::ProjectSearch),
            'n' => Some(UiAction::CreateNewThread {
                project_id: state.active_project().map(|p| p.id.clone()),
                env_mode: WorkspaceEnvMode::Local,
            }),
            'o' => Some(UiAction::CreateNewThread {
                project_id: state.active_project().map(|p| p.id.clone()),
                env_mode: state.composer.env_mode,
            }),
            '[' => step_adjacent_thread(state, -1),
            ']' => step_adjacent_thread(state, 1),
            'm' => Some(UiAction::ToggleModelPicker),
            'a' => Some(UiAction::SetPermissionMode(next_permission_mode(
                state.composer.permission_mode,
            ))),
            'e' => Some(UiAction::SetReasoningEffort(next_reasoning_effort(
                state.composer.effort,
            ))),
            's' => state.active_thread().map(|t| UiAction::SettleThread {
                thread_id: t.id.clone(),
                settled: !t.settled,
            }),
            'p' => state.active_thread().map(|t| UiAction::PinThread {
                thread_id: t.id.clone(),
                pinned: !t.pinned,
            }),
            _ => None,
        };
    }

    // Plain `Mod+<key>` (no Shift, no Alt)
    if !m.shift && !m.alt {
        match ch {
            'b' => return Some(UiAction::ToggleSidebar),
            'j' => return Some(UiAction::ToggleTerminalDrawer),
            'k' => return toggle_palette_action(state, CommandPaletteMode::Commands),
            'p' => return toggle_palette_action(state, CommandPaletteMode::Files),
            'n' => {
                return Some(UiAction::CreateNewThread {
                    project_id: state.active_project().map(|p| p.id.clone()),
                    env_mode: state.composer.env_mode,
                });
            }
            'd' => {
                let active_is_changes = state.right_panel_open
                    && state.active_right_tab_id.as_deref().is_some_and(|active_id| {
                        state
                            .right_panel_tabs
                            .iter()
                            .any(|tab| tab.id == active_id && tab.kind == RightPanelTabKind::Changes)
                    });
                if active_is_changes {
                    return Some(UiAction::ToggleRightPanel);
                }
                return Some(UiAction::OpenRightPanelTab {
                    kind: RightPanelTabKind::Changes,
                    title: "Changes".to_string(),
                    target_ref: None,
                });
            }
            'u' => {
                return Some(if state.usage_open {
                    UiAction::CloseUsage
                } else {
                    UiAction::OpenUsage
                });
            }
            ',' => {
                return Some(if state.settings_open {
                    UiAction::CloseSettings
                } else {
                    UiAction::OpenSettings(state.settings.active_category)
                });
            }
            'f' => {
                if state.active_thread_id.is_some() && !has_blocking_modal(state) {
                    return Some(if state.in_thread_find_open {
                        UiAction::CloseInThreadFind
                    } else {
                        UiAction::OpenInThreadFind
                    });
                }
                return None;
            }
            '[' => return Some(UiAction::NavigateBack),
            ']' => return Some(UiAction::NavigateForward),
            'o' => return Some(UiAction::OpenInFavoriteEditor),
            'w' => {
                if state.right_panel_open
                    && let Some(tab_id) = state.active_right_tab_id.clone()
                {
                    return Some(UiAction::CloseRightPanelTab(tab_id));
                }
                return None;
            }
            'z' => {
                if state.undo_notice.is_some() && !has_blocking_modal(state) {
                    return Some(UiAction::UndoLastThreadAction);
                }
                return None;
            }
            '1'..='9' => {
                if !state.composer.model_picker_open && !has_blocking_modal(state) {
                    let idx = (ch as u8 - b'1') as usize;
                    let visible = state.filtered_threads();
                    if let Some(thread) = visible.get(idx) {
                        return Some(UiAction::SelectThread(thread.id.clone()));
                    }
                }
                return None;
            }
            _ => {}
        }
    }

    None
}

/// Root `on_key_preview` handler wired onto the shell container.
pub fn handle_global_key(state: &mut UiState, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    if let Some(action) = match_global_shortcut(ev, state) {
        state.dispatch(action);
        true
    } else {
        false
    }
}

fn toggle_palette_action(state: &UiState, mode: CommandPaletteMode) -> Option<UiAction> {
    if state.command_palette.open && state.command_palette.mode == mode {
        Some(UiAction::CloseCommandPalette)
    } else {
        Some(UiAction::OpenCommandPalette(mode))
    }
}

fn step_adjacent_thread(state: &UiState, delta: isize) -> Option<UiAction> {
    let threads = state.filtered_threads();
    if threads.is_empty() {
        return None;
    }
    let cur_idx = state
        .active_thread_id
        .as_deref()
        .and_then(|id| threads.iter().position(|t| t.id == id))
        .unwrap_or(0);
    let len = threads.len() as isize;
    let next_idx = (cur_idx as isize + delta).rem_euclid(len) as usize;
    Some(UiAction::SelectThread(threads[next_idx].id.clone()))
}

fn next_permission_mode(cur: PermissionMode) -> PermissionMode {
    let all = PermissionMode::ALL;
    let idx = all.iter().position(|&m| m == cur).unwrap_or(0);
    all[(idx + 1) % all.len()]
}

fn next_reasoning_effort(cur: ReasoningEffort) -> ReasoningEffort {
    let all = ReasoningEffort::ALL;
    let idx = all.iter().position(|&e| e == cur).unwrap_or(0);
    all[(idx + 1) % all.len()]
}

#[cfg(test)]
mod shortcut_tests {
    use rune::{Key, KeyEvent, Mods};

    use super::*;
    use crate::ui::state::state_for_scene;

    #[test]
    fn mod_d_opens_and_closes_changes_tab_regardless_of_allocated_tab_id() {
        let mut state = state_for_scene("active-chat-dark").expect("scene");
        state.right_panel_open = false;
        state.right_panel_tabs.clear();
        state.active_right_tab_id = None;

        let ev = KeyEvent {
            key: Key::Command('d'),
            mods: Mods {
                cmd: true,
                ..Mods::default()
            },
        };

        // First Mod+D opens Changes tab (allocated dynamic `rtab-N` id).
        let open_action = match_global_shortcut(&ev, &state).expect("open action");
        assert!(matches!(
            open_action,
            UiAction::OpenRightPanelTab {
                kind: RightPanelTabKind::Changes,
                ..
            }
        ));
        state.dispatch(open_action);
        assert!(state.right_panel_open);
        assert_ne!(state.active_right_tab_id.as_deref(), Some("tab-changes"));

        // Second Mod+D toggles the Changes panel closed even with dynamic `rtab-N` id.
        let close_action = match_global_shortcut(&ev, &state).expect("close action");
        assert!(matches!(close_action, UiAction::ToggleRightPanel));
        state.dispatch(close_action);
        assert!(!state.right_panel_open);
    }
}
