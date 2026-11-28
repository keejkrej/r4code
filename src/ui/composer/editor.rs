//! Multiline auto-growing prompt editor with live `@`/`/`/`$` trigger detection,
//! `SendShortcut` enforcement (`Enter` vs `Mod+Enter`), `Up`/`Down` prompt history,
//! and `PendingUserInput` `1..9` & custom-reply handling.

use rune::{El, Key, KeyEvent, col};
use rune_kit::TextArea;

use crate::ui::state::{
    ComposerPopupItemVm, ComposerPopupKind, SendShortcut, ThreadStatus, TimelineEntryVm, UiAction,
    UiState,
};
use crate::ui::theme::{ResolvedTheme, layout};

use super::command_menu::apply_popup_item;

/// Render the borderless auto-growing multiline `TextArea` inside the framed composer card.
pub fn composer_editor_view(state: &UiState, theme: &ResolvedTheme) -> El {
    let status = state
        .active_thread()
        .map(|t| t.status)
        .unwrap_or(ThreadStatus::Idle);

    let placeholder = if status == ThreadStatus::PendingApproval {
        "Send a message to decline and redirect the agent"
    } else if status == ThreadStatus::Working {
        "Reply to follow up…"
    } else {
        "Ask anything. @ files, $ skills, / commands"
    };

    let area = TextArea::new(&state.composer.prompt)
        .label("Prompt")
        .placeholder(placeholder)
        .plain()
        .width(None)
        .rows(2)
        .auto_grow(1, 9)
        .max_height(layout::COMPOSER_MAX_H)
        .scroll_bar(true)
        .on_edit(|s: &mut UiState| &mut s.composer.prompt)
        .on_change(|s: &mut UiState, _| sync_composer_triggers(s))
        .on_key(|s: &mut UiState, ev: &KeyEvent, _| handle_editor_key(s, ev))
        .on_submit(|s: &mut UiState, _| submit_composer_prompt(s, false))
        .build(&theme.kit);

    col()
        .key("composer-editor-wrap")
        .w_full()
        .px(12.0)
        .pt(10.0)
        .pb(4.0)
        .child(area)
}

/// Inspect the current prompt text and dynamically open/update `@`, `/`, or `$` popup menus.
pub fn sync_composer_triggers(state: &mut UiState) {
    let text = state.composer.prompt.text.clone();
    let trimmed_start = text.trim_start();

    // 1. Leading `/` slash commands (only when the prompt starts with `/`).
    if let Some(rest) = trimmed_start.strip_prefix('/') {
        if !rest.contains(' ') && !rest.contains('\n') {
            let q = rest.to_ascii_lowercase();
            let builtins = [
                ("cmd-plan", "/plan", "Toggle Plan interaction mode", "clipboard-list"),
                ("cmd-compact", "/compact", "Compact thread context before sending", "minimize-2"),
                ("cmd-model", "/model", "Open model & reasoning picker", "sparkles"),
                ("cmd-side", "/side", "Open side chat panel", "messages-square"),
                ("cmd-diff", "/diff", "Toggle right-side Diff panel", "git-branch"),
                ("cmd-terminal", "/terminal", "Toggle bottom terminal drawer", "terminal"),
                ("cmd-new", "/new", "Create a new thread", "square-pen"),
                ("cmd-usage", "/usage", "Open token & cost usage modal", "chart-no-axes-column"),
                ("cmd-settings", "/settings", "Open application settings", "settings"),
                ("cmd-clear", "/clear", "Clear composer draft", "trash"),
            ];
            let items: Vec<ComposerPopupItemVm> = builtins
                .into_iter()
                .filter(|(_, label, desc, _)| {
                    q.is_empty()
                        || label.to_ascii_lowercase().contains(&q)
                        || desc.to_ascii_lowercase().contains(&q)
                })
                .map(|(id, label, detail, icon_name)| ComposerPopupItemVm {
                    id: id.into(),
                    label: label.into(),
                    detail: detail.into(),
                    icon_name: icon_name.into(),
                })
                .collect();
            state.composer.popup_kind = if items.is_empty() {
                None
            } else {
                Some(ComposerPopupKind::SlashCommand)
            };
            state.composer.popup_items = items;
            state.composer.popup_selected = 0;
            return;
        }
    }

    // 2. Trailing `@query` mention or `$query` skill token.
    let token = text
        .rsplit(|c: char| c.is_whitespace())
        .next()
        .unwrap_or("");
    if let Some(q_raw) = token.strip_prefix('@') {
        let q = q_raw.to_ascii_lowercase();
        let mut items: Vec<ComposerPopupItemVm> = state
            .file_tree
            .iter()
            .filter(|n| !n.is_dir)
            .filter(|n| q.is_empty() || n.path.to_ascii_lowercase().contains(&q))
            .take(8)
            .map(|n| ComposerPopupItemVm {
                id: format!("mention-file-{}", n.path),
                label: format!("@{}", n.path),
                detail: "File".into(),
                icon_name: "file-text".into(),
            })
            .collect();

        for t in state
            .threads
            .iter()
            .filter(|t| !t.archived)
            .filter(|t| q.is_empty() || t.title.to_ascii_lowercase().contains(&q))
            .take(3)
        {
            items.push(ComposerPopupItemVm {
                id: format!("mention-thread-{}", t.id),
                label: format!("@{}", t.title),
                detail: "Thread".into(),
                icon_name: "messages-square".into(),
            });
        }

        // Keep `popup_kind = Some(ComposerPopupKind::Mention)` even while `items` is empty
        // so async `SearchWorkspaceFiles` results populate into the open popup without racing!
        state.composer.popup_kind = Some(ComposerPopupKind::Mention);
        state.composer.popup_items = items;
        state.composer.popup_selected = 0;
        state.dispatch(UiAction::SearchWorkspaceFiles(q_raw.to_string()));
        return;
    }

    if let Some(q_raw) = token.strip_prefix('$') {
        let q = q_raw.to_ascii_lowercase();
        if state.workspace_skills.is_empty() {
            state.dispatch(UiAction::LoadWorkspaceSkills);
        }

        let items: Vec<ComposerPopupItemVm> = if !state.workspace_skills.is_empty() {
            state
                .workspace_skills
                .iter()
                .filter_map(|raw| {
                    let trimmed = raw.trim();
                    if trimmed.is_empty() {
                        return None;
                    }
                    let label = if trimmed.starts_with('$') {
                        trimmed.to_string()
                    } else {
                        format!("${trimmed}")
                    };
                    if !q.is_empty() && !label.to_ascii_lowercase().contains(&q) {
                        return None;
                    }
                    Some(ComposerPopupItemVm {
                        id: format!("skill-ws-{}", label.trim_start_matches('$')),
                        label,
                        detail: "Workspace skill".into(),
                        icon_name: "sparkles".into(),
                    })
                })
                .collect()
        } else {
            let fallback_skills = [
                ("skill-review", "$code-review", "Review branch changes for parity & bugs"),
                ("skill-tdd", "$tdd", "Red-green-refactor test-driven development"),
                ("skill-debug", "$diagnosing-bugs", "Systematic bug diagnosis loop"),
                ("skill-ui", "$ui-replication", "Evidence-driven visual parity audit"),
            ];
            fallback_skills
                .into_iter()
                .filter(|(_, label, desc)| {
                    q.is_empty()
                        || label.to_ascii_lowercase().contains(&q)
                        || desc.to_ascii_lowercase().contains(&q)
                })
                .map(|(id, label, detail)| ComposerPopupItemVm {
                    id: id.into(),
                    label: label.into(),
                    detail: detail.into(),
                    icon_name: "sparkles".into(),
                })
                .collect()
        };

        state.composer.popup_kind = Some(ComposerPopupKind::Skill);
        state.composer.popup_items = items;
        state.composer.popup_selected = 0;
        return;
    }

    if state.composer.popup_kind.is_some() {
        state.dispatch(UiAction::CloseComposerPopup);
    }
}

/// Handle composer-level keyboard shortcuts before `TextInput` consumes them.
fn handle_editor_key(state: &mut UiState, ev: &KeyEvent) -> bool {
    let m = ev.mods;

    // 1. Numeric 1..9 quick selection for PendingUserInput when the prompt is empty.
    if state.composer.pending_user_input.is_some()
        && state.composer.prompt.text.is_empty()
        && !m.cmd
        && !m.alt
    {
        if let Key::Text(s) = &ev.key {
            if s.len() == 1 {
                if let Some(digit) = s.chars().next().and_then(|ch| ch.to_digit(10)) {
                    if (1..=9).contains(&digit) {
                        let idx = (digit - 1) as usize;
                        let picked = state.composer.pending_user_input.as_ref().and_then(|panel| {
                            let q = panel.questions.get(panel.active_index)?;
                            let opt = q.options.get(idx)?;
                            Some((panel.active_index, opt.id.clone()))
                        });
                        if let Some((q_idx, option_id)) = picked {
                            state.dispatch(UiAction::SelectUserInputOption {
                                question_idx: q_idx,
                                option_id,
                            });
                            return true;
                        }
                    }
                }
            }
        }
    }

    // 2. Active `@` / `/` / `$` popup keyboard navigation.
    if state.composer.popup_kind.is_some() && !state.composer.popup_items.is_empty() {
        match ev.key {
            Key::Up => {
                let len = state.composer.popup_items.len();
                state.composer.popup_selected =
                    (state.composer.popup_selected + len - 1) % len;
                return true;
            }
            Key::Down => {
                let len = state.composer.popup_items.len();
                state.composer.popup_selected = (state.composer.popup_selected + 1) % len;
                return true;
            }
            Key::Tab | Key::Enter if !m.shift => {
                if let Some(item) = state
                    .composer
                    .popup_items
                    .get(state.composer.popup_selected)
                    .cloned()
                {
                    apply_popup_item(state, &item);
                    return true;
                }
            }
            Key::Escape => {
                state.dispatch(UiAction::CloseComposerPopup);
                return true;
            }
            _ => {}
        }
    }

    // 3. Up / Down prompt history when prompt is empty or currently stepping through history.
    if !m.cmd && !m.alt && !m.shift {
        let on_history = state.composer_prompt_history_idx.is_some();
        let is_empty = state.composer.prompt.text.is_empty();
        if ev.key == Key::Up && (is_empty || on_history) && !state.composer_prompt_history.is_empty()
        {
            state.dispatch(UiAction::StepPromptHistory(-1));
            return true;
        }
        if ev.key == Key::Down && on_history {
            state.dispatch(UiAction::StepPromptHistory(1));
            return true;
        }
    }

    // 4. Honor `settings.send_shortcut` (`Enter`, `ModEnter`, `ModEnterMultiline`).
    if ev.key == Key::Enter {
        let has_newline = state.composer.prompt.text.contains('\n');
        let should_submit = match state.settings.send_shortcut {
            SendShortcut::Enter => !m.shift,
            SendShortcut::ModEnter => m.cmd,
            SendShortcut::ModEnterMultiline => {
                if has_newline {
                    m.cmd
                } else {
                    !m.shift
                }
            }
        };
        if should_submit {
            submit_composer_prompt(state, m.alt);
            return true;
        }
    }

    false
}

/// Submit composer prompt, handling PendingUserInput custom answers and PendingApproval decline+redirect.
pub fn submit_composer_prompt(state: &mut UiState, steer: bool) {
    // Custom reply for PendingUserInput.
    if state.composer.pending_user_input.is_some() {
        let custom = state.composer.prompt.text.trim().to_string();
        if !custom.is_empty() {
            if let Some(panel) = &mut state.composer.pending_user_input {
                if let Some(q) = panel.questions.get_mut(panel.active_index) {
                    q.custom_answer = custom;
                }
            }
            state.composer.prompt.clear();
        }
        state.dispatch(UiAction::SubmitUserInput);
        return;
    }

    // Decline active pending approval and redirect with the user's message.
    let pending_req = state.active_thread_id.clone().and_then(|tid| {
        let req_id = state.active_timeline().iter().find_map(|e| match e {
            TimelineEntryVm::PendingApproval(a) => Some(a.id.clone()),
            _ => None,
        })?;
        Some((tid, req_id))
    });
    if let Some((thread_id, request_id)) = pending_req {
        if !state.composer.prompt.text.trim().is_empty() {
            state.dispatch(UiAction::RespondApproval {
                thread_id,
                request_id,
                decision_id: "decline".to_string(),
            });
        }
    }

    state.dispatch(UiAction::SendPrompt { steer });
}
