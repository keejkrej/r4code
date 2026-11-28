//! Composer footer controls bar matching real T3 Code (`t3code-active-chat-dark/light.png`
//! and `t3code-approval-and-plan.png`):
//! - Left: ONLY paperclip icon opening native file picker (`tx.open_files`)
//! - Right: borderless `[provider-icon] Sonnet 4.6`, `[lock] Supervised`, `[mic]`,
//!   and `32px` circular glowing indigo-violet `↑` Send button (or `32px` circular red Stop button).

use rune::{Cursor, El, FileDialogOptions, Shadow, Tx, icon, row, text};

use crate::ui::state::{
    ComposerAttachmentKind, ComposerAttachmentVm, FollowUpBehavior, ThreadStatus, ToastKind,
    UiAction, UiState,
};
use crate::ui::theme::{ResolvedTheme, icons, layout, provider_brand_color, radii};

use super::editor::submit_composer_prompt;
use super::model_picker::{active_model_vm, humanize_effort_label, model_effort_ids};
use super::permissions::permissions_chip_view;

/// Primary CTA mode computed from current composer & thread state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimaryCtaKind {
    Send,
    Stop,
    Queue,
    Steer,
    SaveQueued,
    SubmitInput,
    Resume,
}

pub fn resolve_primary_cta(state: &UiState) -> PrimaryCtaKind {
    if state.composer.pending_user_input.is_some() {
        return PrimaryCtaKind::SubmitInput;
    }
    if state.composer.editing_queued_id.is_some() {
        return PrimaryCtaKind::SaveQueued;
    }
    let has_content = !state.composer.prompt.text.trim().is_empty()
        || !state.composer.attachments.is_empty();
    let status = state
        .active_thread()
        .map(|t| t.status)
        .unwrap_or(ThreadStatus::Idle);

    if matches!(status, ThreadStatus::Working | ThreadStatus::PendingApproval) {
        if has_content {
            match state.settings.follow_up_behavior {
                FollowUpBehavior::Queue => PrimaryCtaKind::Queue,
                FollowUpBehavior::Steer => PrimaryCtaKind::Steer,
            }
        } else {
            PrimaryCtaKind::Stop
        }
    } else if state.composer.resumable_interrupted && !has_content {
        PrimaryCtaKind::Resume
    } else {
        PrimaryCtaKind::Send
    }
}

/// Render the composer card's sleek bottom controls bar matching real T3 Code 1:1.
pub fn controls_bar_view(state: &UiState, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;
    let c = &state.composer;

    // Left: ONLY paperclip icon wired to Rune's native multi-file picker.
    let attach_btn = row()
        .key("composer-attach")
        .size(28.0, 28.0)
        .center()
        .radius(radii::MD)
        .hover(p.sidebar_row_hover)
        .cursor(Cursor::Pointer)
        .label("Attach files")
        .help("Attach files")
        .on_press_tx(|_s: &mut UiState, tx: &mut Tx| {
            let opts = FileDialogOptions {
                title: "Attach files".to_string(),
                ..Default::default()
            };
            tx.open_files(opts, |s: &mut UiState, result, _| match result {
                Ok(Some(paths)) => {
                    for path in paths {
                        let ext = path
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.to_ascii_lowercase());
                        let kind = if path.is_dir() {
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
                }
                Ok(None) => {}
                Err(err) => {
                    s.dispatch(UiAction::PushToast {
                        kind: ToastKind::Error,
                        message: format!("Could not attach files: {err}"),
                        action_label: None,
                    });
                }
            });
        })
        .child(icon(&icons::PAPERCLIP, 14.0).color(p.icon_muted));

    let mut left = row().gap(4.0).items_center().child(attach_btn);

    if c.stash_count > 0 {
        left = left.child(
            row()
                .key("composer-stash")
                .h(26.0)
                .px(6.0)
                .gap(4.0)
                .items_center()
                .radius(radii::MD)
                .hover(p.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .label("Restore stashed prompt")
                .help("Restore stashed prompt")
                .on_press(|s: &mut UiState| s.dispatch(UiAction::PopStashedPrompt))
                .child(icon(&icons::ARCHIVE, 12.0).color(p.icon_muted))
                .child(
                    text(format!("{}", c.stash_count))
                        .font(ty.tnum_2xs)
                        .color(p.text_muted),
                ),
        );
    }

    // Right group: borderless `[provider logo] Sonnet 4.6 High`, `[lock] Supervised`, `[mic]`, `32px CTA`.
    let active_model = active_model_vm(state);
    let display_model = active_model
        .map(|m| m.short_label.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            c.model_label
                .strip_prefix("Claude ")
                .unwrap_or(&c.model_label)
        });
    let show_effort = active_model.is_some_and(|m| {
        !model_effort_ids(m).is_empty() || m.capabilities.supports_effort
    });
    let effort_suffix = if show_effort && !state.composer_effort_id.trim().is_empty() {
        Some(humanize_effort_label(&state.composer_effort_id))
    } else {
        None
    };
    let trigger_text = match effort_suffix {
        Some(eff) if !eff.is_empty() => format!("{display_model} {eff}"),
        _ => display_model.to_string(),
    };
    let prov_color = provider_brand_color(&c.provider_id, theme.mode);

    let model_trigger = row()
        .key("composer-model-trigger")
        .h(28.0)
        .px(7.0)
        .gap(6.0)
        .items_center()
        .shrink()
        .min_w(0.0)
        .radius(radii::MD)
        .fill(if c.model_picker_open {
            p.sidebar_row_active
        } else {
            rune::Color::TRANSPARENT
        })
        .hover(p.sidebar_row_hover)
        .cursor(Cursor::Pointer)
        .label("Choose model and reasoning effort")
        .help("Choose model & reasoning effort (Ctrl+Shift+M)")
        .on_press(|s: &mut UiState| s.dispatch(UiAction::ToggleModelPicker))
        .child(icon(icons::provider_icon(&c.provider_id), 14.0).color(prov_color))
        .child(
            text(trigger_text)
                .font(ty.xs_medium)
                .color(p.text)
                .truncate(),
        );

    let mut right = row()
        .gap(6.0)
        .items_center()
        .shrink()
        .min_w(0.0)
        .child(model_trigger)
        .child(permissions_chip_view(c.permission_mode, theme));

    if state.thread_details.context_ratio() >= 0.75 || c.compact_before_send {
        right = right.child(
            row()
                .key("composer-compact-toggle")
                .size(28.0, 28.0)
                .center()
                .radius(radii::MD)
                .hover(p.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .label("Compact context before sending")
                .help("Compact context before sending")
                .on_press(|s: &mut UiState| s.dispatch(UiAction::ToggleCompactBeforeSend))
                .child(icon(&icons::MINIMIZE_2, 13.0).color(if c.compact_before_send {
                    p.accent
                } else {
                    p.icon_muted
                })),
        );
    }

    right = right.child(
        row()
            .key("composer-mic")
            .size(28.0, 28.0)
            .center()
            .radius(radii::MD)
            .hover(p.sidebar_row_hover)
            .cursor(Cursor::Pointer)
            .label("Voice dictation")
            .help("Voice dictation (Ctrl+Shift+D)")
            .on_press(|s: &mut UiState| {
                s.dispatch(UiAction::PushToast {
                    kind: ToastKind::Info,
                    message: "Voice dictation requires a microphone provider in Settings -> Voice."
                        .to_string(),
                    action_label: None,
                });
            })
            .child(icon(&icons::MIC, 14.0).color(p.icon_muted)),
    );

    let cta = resolve_primary_cta(state);
    let cta_size = layout::SEND_CTA_SIZE;
    let is_stop = cta == PrimaryCtaKind::Stop;

    let (cta_aria, cta_ic, cta_bg, cta_border, cta_fg) = match cta {
        PrimaryCtaKind::Stop => (
            "Stop active run",
            &icons::SQUARE,
            p.stop_cta_bg,
            p.stop_cta_bg,
            p.stop_cta_fg,
        ),
        PrimaryCtaKind::SubmitInput => (
            "Submit answers",
            &icons::CHECK,
            p.send_cta_bg,
            p.send_cta_border,
            p.send_cta_fg,
        ),
        PrimaryCtaKind::SaveQueued => (
            "Save queued message",
            &icons::CHECK,
            p.send_cta_bg,
            p.send_cta_border,
            p.send_cta_fg,
        ),
        PrimaryCtaKind::Queue => (
            "Queue follow-up message",
            &icons::ARROW_UP,
            p.send_cta_bg,
            p.send_cta_border,
            p.send_cta_fg,
        ),
        PrimaryCtaKind::Steer => (
            "Steer active run",
            &icons::CORNER_UP_RIGHT,
            p.send_cta_bg,
            p.send_cta_border,
            p.send_cta_fg,
        ),
        PrimaryCtaKind::Resume => (
            "Resume run",
            &icons::PLAY,
            p.send_cta_bg,
            p.send_cta_border,
            p.send_cta_fg,
        ),
        PrimaryCtaKind::Send => (
            "Send message",
            &icons::ARROW_UP,
            p.send_cta_bg,
            p.send_cta_border,
            p.send_cta_fg,
        ),
    };

    let mut cta_btn = row()
        .key("composer-primary-cta")
        .size(cta_size, cta_size)
        .center()
        .radius(radii::FULL)
        .fill(cta_bg)
        .border(1.0, cta_border)
        .border_layout()
        .cursor(Cursor::Pointer)
        .label(cta_aria)
        .help(cta_aria)
        .on_press(move |s: &mut UiState| match cta {
            PrimaryCtaKind::Stop => s.dispatch(UiAction::InterruptActiveRun),
            PrimaryCtaKind::SubmitInput => submit_composer_prompt(s, false),
            PrimaryCtaKind::Steer => submit_composer_prompt(s, true),
            PrimaryCtaKind::Send
            | PrimaryCtaKind::Queue
            | PrimaryCtaKind::SaveQueued
            | PrimaryCtaKind::Resume => submit_composer_prompt(s, false),
        })
        .child(icon(cta_ic, if is_stop { 11.0 } else { 15.0 }).color(cta_fg));

    if !is_stop {
        cta_btn = cta_btn.box_shadow(Shadow {
            x: 0.0,
            y: 0.0,
            blur: 14.0,
            spread: -2.0,
            color: p.send_cta_glow,
            inset: false,
        });
    }

    right = right.child(cta_btn);

    row()
        .key("composer-controls-bar")
        .w_full()
        .px(10.0)
        .pb(9.0)
        .pt(4.0)
        .gap(8.0)
        .items_center()
        .justify_between()
        .child(left)
        .child(right)
}
