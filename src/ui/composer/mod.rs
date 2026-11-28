//! Prompt composer view matching real T3 Code (`t3code-active-chat-dark/light.png`,
//! `t3code-approval-and-plan.png`, `t3code-model-picker.png`).

pub mod attachments;
pub mod branch_toolbar;
pub mod command_menu;
pub mod controls_bar;
pub mod editor;
pub mod model_picker;
pub mod pending_input;
pub mod permissions;

use std::path::PathBuf;

use rune::{Cursor, Cx, El, col, icon, row, text};

use crate::ui::state::{
    ComposerAttachmentKind, ComposerAttachmentVm, ThreadVm, UiAction, UiState,
};
use crate::ui::theme::{ResolvedTheme, composer_shadows, icons, layout, radii};

use attachments::attachments_strip_view;
use branch_toolbar::branch_toolbar_view;
use command_menu::command_menu_view;
use controls_bar::controls_bar_view;
use editor::composer_editor_view;
use model_picker::model_picker_popover_view;
use pending_input::{pending_user_input_view, system_banners_view};

/// Public Wave 3 entrypoint rendering the composer (or read-only subagent bar)
/// centered at `chat_width`.
pub fn composer_view(state: &UiState, theme: &ResolvedTheme, _cx: &mut Cx<UiState>) -> El {
    let p = &theme.palette;

    if let Some(thread) = state.active_thread() {
        if thread.is_subagent {
            return wrap_composer_lane(state, subagent_bar_view(thread, theme));
        }
    }

    let mut stack = col().key("composer-stack").w_full().gap(8.0);

    // Command menu (`@` / `/` / `$`) directly above composer when active.
    if let Some(cmenu) = command_menu_view(&state.composer, theme) {
        stack = stack.child(cmenu);
    }

    // Attached top banners (system notices + Pending User Input card).
    if let Some(banners) = system_banners_view(
        &state.composer.banners,
        state.composer.editing_queued_id.is_some(),
        theme,
    ) {
        stack = stack.child(banners);
    }
    if let Some(panel) = &state.composer.pending_user_input {
        if let Some(el) = pending_user_input_view(panel, theme) {
            stack = stack.child(el);
        }
    }

    // Sleek rounded `16px` composer container with drag-and-drop file attachment support.
    let card_border = if theme.is_dark() { p.border } else { p.input };
    let mut card = col()
        .key("composer-card")
        .w_full()
        .radius(radii::XXL)
        .fill(p.surface)
        .border(1.0, card_border)
        .border_layout()
        .on_drop_files(|s: &mut UiState, paths: &[PathBuf], _| {
            for path in paths {
                let is_dir = path.is_dir();
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase());
                let kind = if is_dir {
                    ComposerAttachmentKind::Folder
                } else if matches!(
                    ext.as_deref(),
                    Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp")
                ) {
                    ComposerAttachmentKind::Image
                } else {
                    ComposerAttachmentKind::File
                };
                let label = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(String::from)
                    .unwrap_or_else(|| path.to_string_lossy().into_owned());
                let id = format!("att-{}", s.composer.attachments.len() + 1);
                s.dispatch(UiAction::AddAttachment(ComposerAttachmentVm {
                    id,
                    kind,
                    label,
                    path_or_detail: path.to_string_lossy().into_owned(),
                }));
            }
        });

    for shadow in composer_shadows(theme.mode) {
        card = card.box_shadow(shadow);
    }

    if let Some(strip) = attachments_strip_view(&state.composer.attachments, theme) {
        card = card.child(strip);
    }
    card = card
        .child(composer_editor_view(state, theme))
        .child(controls_bar_view(state, theme));

    stack = stack.child(card);

    // Only render the branch/env strip on draft/empty threads or when explicitly picking a branch
    // (real T3 Code hides the branch bar beneath the composer on active threads).
    let show_branch_bar = state.composer.branch_picker_open
        || state.active_thread().is_none_or(|t| t.is_draft);
    if show_branch_bar {
        stack = stack.child(branch_toolbar_view(state, theme));
    }

    // Float the 556x345 Model Picker right-aligned directly above the composer's right-side trigger.
    if let Some(mp) = model_picker_popover_view(state, theme) {
        stack = stack.child(mp.pin(None, None, Some(0.0), Some(52.0)));
    }

    wrap_composer_lane(state, stack)
}

fn wrap_composer_lane(state: &UiState, content: El) -> El {
    let pad_x = if state.right_panel_open {
        layout::CHAT_PAD_X_NARROW
    } else {
        layout::CHAT_PAD_X
    };
    let mut lane = col()
        .key("composer-lane")
        .w_full()
        .min_w(0.0)
        .px(pad_x)
        .pb(16.0)
        .pt(6.0)
        .child(content);

    if let Some(max_w) = state.settings.chat_width.max_width_px() {
        lane = lane.max_w(max_w + pad_x * 2.0);
    }

    let right_clearance = if state.thread_details_open && !state.right_panel_open {
        layout::THREAD_DETAILS_W + 12.0
    } else {
        0.0
    };

    col()
        .key("composer-root")
        .w_full()
        .min_w(0.0)
        .pr(right_clearance)
        .items_center()
        .child(lane)
}

fn subagent_bar_view(thread: &ThreadVm, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;
    let parent_id = thread.parent_thread_id.clone();

    let mut bar = row()
        .key("provider-subagent-bar")
        .w_full()
        .h(44.0)
        .px(14.0)
        .gap(10.0)
        .items_center()
        .justify_between()
        .radius(radii::XL)
        .fill(p.surface)
        .border(1.0, p.border)
        .border_layout()
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(icon(icons::provider_icon(&thread.provider_id), 15.0).color(p.accent))
                .child(text(&thread.model_label).font(ty.xs_medium).color(p.text))
                .child(text("· Runs on its own").font(ty.xs).color(p.text_muted)),
        );

    if let Some(pid) = parent_id {
        bar = bar.child(
            row()
                .key("subagent-open-parent")
                .h(26.0)
                .px(10.0)
                .gap(5.0)
                .items_center()
                .radius(radii::MD)
                .fill(p.toolbar_control)
                .border(1.0, p.border)
                .hover(p.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| s.dispatch(UiAction::SelectThread(pid.clone())))
                .child(icon(&icons::ARROW_UP_LEFT, 12.0).color(p.text_muted))
                .child(text("Open parent").font(ty.xs_medium).color(p.text)),
        );
    }

    bar
}

#[cfg(test)]
mod tests {
    use super::controls_bar::{PrimaryCtaKind, resolve_primary_cta};
    use crate::ui::state::{
        FollowUpBehavior, PendingUserInputVm, ThreadStatus, UserInputOptionVm,
        UserInputQuestionVm, state_for_scene,
    };

    #[test]
    fn primary_cta_resolves_across_idle_working_and_input_states() {
        let mut s = state_for_scene("active-chat-dark").unwrap();
        // Idle active thread -> Send.
        assert_eq!(resolve_primary_cta(&s), PrimaryCtaKind::Send);

        // Working with prompt -> Queue / Steer.
        s.threads[0].status = ThreadStatus::Working;
        s.composer.prompt.replace_text("Follow up");
        assert_eq!(resolve_primary_cta(&s), PrimaryCtaKind::Queue);

        s.settings.follow_up_behavior = FollowUpBehavior::Steer;
        assert_eq!(resolve_primary_cta(&s), PrimaryCtaKind::Steer);

        // Working with empty prompt -> Stop.
        s.composer.prompt.clear();
        assert_eq!(resolve_primary_cta(&s), PrimaryCtaKind::Stop);

        // PendingApproval with empty prompt -> Stop (red circular Stop button).
        let s_app = state_for_scene("approval-and-plan").unwrap();
        assert_eq!(resolve_primary_cta(&s_app), PrimaryCtaKind::Stop);

        // Pending user input -> SubmitInput.
        let mut s_input = state_for_scene("active-chat-dark").unwrap();
        s_input.composer.pending_user_input = Some(PendingUserInputVm {
            request_id: "req-1".into(),
            active_index: 0,
            questions: vec![UserInputQuestionVm {
                id: "q1".into(),
                prompt_markdown: "Choice?".into(),
                multi_select: false,
                options: vec![UserInputOptionVm {
                    id: "a".into(),
                    label: "A".into(),
                    description: None,
                    selected: true,
                }],
                custom_answer: String::new(),
            }],
        });
        assert_eq!(resolve_primary_cta(&s_input), PrimaryCtaKind::SubmitInput);
    }

    #[test]
    fn composer_triggers_and_popup_apply_work_for_mentions_slash_and_skills() {
        use super::command_menu::apply_popup_item;
        use super::editor::sync_composer_triggers;
        use crate::ui::state::{ComposerPopupKind, InteractionMode};

        let mut s = state_for_scene("files-and-terminal").unwrap();

        // `@` mention trigger and replacement
        s.composer.prompt.replace_text("Inspect @mod");
        sync_composer_triggers(&mut s);
        assert_eq!(s.composer.popup_kind, Some(ComposerPopupKind::Mention));
        assert!(!s.composer.popup_items.is_empty());
        let first = s.composer.popup_items[0].clone();
        apply_popup_item(&mut s, &first);
        assert!(s.composer.prompt.text.starts_with("Inspect @"));
        assert!(s.composer.popup_kind.is_none());

        // `/` slash command trigger and execution (`/plan`)
        s.composer.prompt.replace_text("/pl");
        sync_composer_triggers(&mut s);
        assert_eq!(s.composer.popup_kind, Some(ComposerPopupKind::SlashCommand));
        let plan_item = s
            .composer
            .popup_items
            .iter()
            .find(|i| i.label == "/plan")
            .cloned()
            .unwrap();
        apply_popup_item(&mut s, &plan_item);
        assert_eq!(s.composer.interaction_mode, InteractionMode::Plan);
        assert!(s.composer.prompt.text.is_empty());

        // `$` skill trigger (fallback when workspace_skills is empty + real workspace_skills)
        s.composer.prompt.replace_text("Use $tdd");
        sync_composer_triggers(&mut s);
        assert_eq!(s.composer.popup_kind, Some(ComposerPopupKind::Skill));
        assert!(s.composer.popup_items.iter().any(|i| i.label == "$tdd"));

        s.workspace_skills = vec!["my-custom-skill".into(), "$release-check".into()];
        s.composer.prompt.replace_text("Run $my");
        sync_composer_triggers(&mut s);
        assert_eq!(s.composer.popup_kind, Some(ComposerPopupKind::Skill));
        assert_eq!(s.composer.popup_items.len(), 1);
        assert_eq!(s.composer.popup_items[0].label, "$my-custom-skill");
    }

    #[test]
    fn mention_race_fix_keeps_popup_open_and_attaches_file_chip() {
        use std::sync::Arc;

        use super::command_menu::apply_popup_item;
        use super::editor::sync_composer_triggers;
        use crate::ui::state::{
            ComposerAttachmentKind, ComposerPopupItemVm, ComposerPopupKind, UiCommand,
            VecCommandSink,
        };

        let sink = Arc::new(VecCommandSink::new());
        let mut s = state_for_scene("active-chat-dark")
            .unwrap()
            .with_command_sink(sink.clone());

        // File tree is empty, so local match is empty — popup MUST remain open for async results!
        s.composer.prompt.replace_text("Check @async_file_xyz");
        sync_composer_triggers(&mut s);
        assert_eq!(s.composer.popup_kind, Some(ComposerPopupKind::Mention));
        assert!(
            sink.take()
                .iter()
                .any(|c| matches!(c, UiCommand::SearchWorkspaceFiles { query } if query == "async_file_xyz"))
        );

        // Selecting a file mention attaches a real ComposerAttachmentKind::File chip without dupes.
        let item = ComposerPopupItemVm {
            id: "mention-file-src/ui/composer/model_picker.rs".into(),
            label: "@src/ui/composer/model_picker.rs".into(),
            detail: "File".into(),
            icon_name: "file-text".into(),
        };
        apply_popup_item(&mut s, &item);
        assert_eq!(s.composer.attachments.len(), 1);
        assert_eq!(s.composer.attachments[0].kind, ComposerAttachmentKind::File);
        assert_eq!(s.composer.attachments[0].label, "model_picker.rs");
        assert_eq!(
            s.composer.attachments[0].path_or_detail,
            "src/ui/composer/model_picker.rs"
        );
    }

    #[test]
    fn model_picker_filters_providers_and_resolves_dynamic_efforts() {
        use super::model_picker::{
            active_model_vm, humanize_effort_label, is_picker_visible_provider, model_effort_ids,
        };

        let s = state_for_scene("model-picker").unwrap();
        let visible_ids: Vec<&str> = s
            .providers
            .iter()
            .filter(|p| is_picker_visible_provider(p))
            .map(|p| p.id.as_str())
            .collect();
        assert!(visible_ids.contains(&"codex"));
        assert!(visible_ids.contains(&"claude"));
        assert!(!visible_ids.contains(&"copilot")); // NotInstalled & disabled

        let active = active_model_vm(&s).expect("active model gpt-5.4");
        assert_eq!(active.id, "gpt-5.4");
        assert_eq!(
            model_effort_ids(active),
            &["low", "medium", "high", "xhigh"]
        );
        assert_eq!(humanize_effort_label("xhigh"), "Extra High");
        assert_eq!(humanize_effort_label("ultrathink"), "Ultrathink");
    }

    #[test]
    fn model_picker_and_branch_picker_build_cleanly_in_all_states() {
        use super::branch_toolbar::branch_toolbar_view;
        use super::model_picker::model_picker_popover_view;
        use crate::ui::theme::{AppearanceMode, DiffColorScheme, ThemePreset, TypographyConfig};

        let theme = crate::ui::theme::ResolvedTheme::resolve(
            ThemePreset::Stock,
            AppearanceMode::Dark,
            true,
            DiffColorScheme::RedGreen,
            TypographyConfig::default(),
        );

        let mut s = state_for_scene("model-picker").unwrap();
        assert!(model_picker_popover_view(&s, &theme).is_some());

        // Permissions popover open inside model picker.
        s.model_picker_permissions_menu_open = true;
        assert!(model_picker_popover_view(&s, &theme).is_some());

        // Branch picker open with many branches.
        s.composer.branch_picker_open = true;
        s.composer.available_branches = (0..25).map(|i| format!("feat/branch-{i}")).collect();
        let _ = branch_toolbar_view(&s, &theme);
    }
}
