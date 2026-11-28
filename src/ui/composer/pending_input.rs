//! Attached top banners above the composer card:
//! `ComposerPendingUserInputPanel` and system/error/queued-edit banners (`docs/parity-spec.md` §3.4).

use rune::{Cursor, El, col, icon, row, text};

use crate::ui::state::{
    PendingUserInputVm, SystemBannerKind, SystemBannerVm, UiAction, UiState,
};
use crate::ui::theme::{ResolvedTheme, icons, radii, rgb, rgba};

/// Render the multi-question Pending User Input card (`1 of N`, `1..9` key badges,
/// radio/checkbox options, Back / Next / Submit buttons).
pub fn pending_user_input_view(
    panel: &PendingUserInputVm,
    theme: &ResolvedTheme,
) -> Option<El> {
    let q = panel.questions.get(panel.active_index)?;
    let p = &theme.palette;
    let ty = &theme.ty;
    let dark = theme.is_dark();

    let indigo_fg = if dark {
        rgba(165, 180, 252, 0.95)
    } else {
        rgb(0x4f46e5)
    };
    let indigo_border = if dark {
        rgba(165, 180, 252, 0.40)
    } else {
        rgb(0x6366f1)
    };
    let indigo_bg = if dark {
        rgba(99, 102, 241, 0.14)
    } else {
        rgba(99, 102, 241, 0.08)
    };

    let q_idx = panel.active_index;
    let total = panel.questions.len();
    let is_last = q_idx + 1 >= total;

    let header = row()
        .w_full()
        .items_center()
        .justify_between()
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(
                    row()
                        .h(20.0)
                        .px(7.0)
                        .items_center()
                        .radius(radii::SM)
                        .fill(indigo_bg)
                        .border(1.0, indigo_border)
                        .child(
                            text("Awaiting Input")
                                .font(ty.t2xs_medium)
                                .color(indigo_fg),
                        ),
                )
                .child(
                    text(format!("Question {} of {total}", q_idx + 1))
                        .font(ty.tnum_2xs)
                        .color(p.text_muted),
                ),
        )
        .child(
            text(if q.multi_select {
                "Select one or more"
            } else {
                "Press 1–9 or click to select"
            })
            .font(ty.t2xs)
            .color(p.icon_muted),
        );

    let mut options_col = col().w_full().gap(6.0);
    for (i, opt) in q.options.iter().enumerate() {
        let oid = opt.id.clone();
        let row_bg = if opt.selected {
            indigo_bg
        } else {
            p.surface_raised
        };
        let row_border = if opt.selected {
            indigo_border
        } else {
            p.border
        };

        let mut content = col()
            .gap(2.0)
            .grow(1.0)
            .shrink()
            .child(text(&opt.label).font(ty.xs_medium).color(p.text));
        if let Some(desc) = &opt.description {
            content = content.child(text(desc).font(ty.t2xs).color(p.text_muted).wrap());
        }

        options_col = options_col.child(
            row()
                .key(format!("uinput-opt-{q_idx}-{}", opt.id))
                .w_full()
                .px(10.0)
                .py(7.0)
                .gap(8.0)
                .items_center()
                .radius(radii::LG)
                .fill(row_bg)
                .border(1.0, row_border)
                .border_layout()
                .hover(p.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::SelectUserInputOption {
                        question_idx: q_idx,
                        option_id: oid.clone(),
                    });
                })
                .child(
                    row()
                        .size(20.0, 20.0)
                        .center()
                        .radius(radii::SM)
                        .fill(if opt.selected {
                            indigo_border
                        } else {
                            p.toolbar_control
                        })
                        .border(1.0, row_border)
                        .child(
                            text(format!("{}", i + 1))
                                .font(ty.tnum_2xs)
                                .color(if opt.selected { p.accent_fg } else { p.text_muted }),
                        ),
                )
                .child(content)
                .child(if opt.selected {
                    icon(&icons::CHECK, 14.0).color(indigo_fg)
                } else {
                    icon(&icons::CIRCLE, 14.0).color(p.border)
                }),
        );
    }

    let mut footer = row().w_full().items_center().justify_between().pt(2.0);
    footer = footer.child(if q_idx > 0 {
        row()
            .key("uinput-back")
            .h(26.0)
            .px(10.0)
            .gap(4.0)
            .items_center()
            .radius(radii::MD)
            .fill(p.toolbar_control)
            .border(1.0, p.border)
            .hover(p.sidebar_row_hover)
            .cursor(Cursor::Pointer)
            .on_press(|s: &mut UiState| s.dispatch(UiAction::StepUserInputQuestion(-1)))
            .child(icon(&icons::CHEVRON_LEFT, 13.0).color(p.text_muted))
            .child(text("Back").font(ty.xs_medium).color(p.text))
    } else {
        text("Or type a custom reply below…")
            .font(ty.t2xs)
            .color(p.icon_muted)
    });

    footer = footer.child(
        row()
            .key("uinput-next-submit")
            .h(28.0)
            .px(12.0)
            .gap(5.0)
            .center()
            .radius(radii::LG)
            .fill(p.message_action)
            .hover(p.message_action_hover)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut UiState| {
                if is_last {
                    s.dispatch(UiAction::SubmitUserInput);
                } else {
                    s.dispatch(UiAction::StepUserInputQuestion(1));
                }
            })
            .child(
                text(if is_last {
                    "Submit answers"
                } else {
                    "Next question"
                })
                .font(ty.xs_medium)
                .color(p.message_action_fg),
            ),
    );

    Some(
        col()
            .key("composer-pending-user-input")
            .w_full()
            .padding(12.0)
            .gap(8.0)
            .radius(radii::XL)
            .fill(p.surface)
            .border(1.0, indigo_border)
            .border_layout()
            .child(header)
            .child(text(&q.prompt_markdown).font(ty.sm_medium).color(p.text).wrap())
            .child(options_col)
            .child(footer),
    )
}

/// Render system banners stacked above the composer (error, provider status, usage limit,
/// branch mismatch, fresh session, editing queued message).
pub fn system_banners_view(
    banners: &[SystemBannerVm],
    editing_queued: bool,
    theme: &ResolvedTheme,
) -> Option<El> {
    if banners.is_empty() && !editing_queued {
        return None;
    }

    let p = &theme.palette;
    let ty = &theme.ty;
    let mut stack = col().key("composer-banners").w_full().gap(6.0);

    if editing_queued {
        stack = stack.child(
            row()
                .key("banner-editing-queued")
                .w_full()
                .h(30.0)
                .px(10.0)
                .items_center()
                .justify_between()
                .radius(radii::LG)
                .fill(p.update_surface)
                .border(1.0, p.update)
                .border_layout()
                .child(
                    row()
                        .gap(6.0)
                        .items_center()
                        .child(icon(&icons::PENCIL, 12.0).color(p.update_fg))
                        .child(
                            text("Editing queued message")
                                .font(ty.xs_medium)
                                .color(p.update_fg),
                        ),
                )
                .child(
                    row()
                        .h(20.0)
                        .px(6.0)
                        .center()
                        .radius(radii::SM)
                        .hover(p.sidebar_row_hover)
                        .cursor(Cursor::Pointer)
                        .on_press(|s: &mut UiState| s.dispatch(UiAction::CancelEditQueuedRun))
                        .child(text("Cancel").font(ty.t2xs_medium).color(p.update_fg)),
                ),
        );
    }

    for (idx, b) in banners.iter().enumerate() {
        let (bg, border, fg) = match b.kind {
            SystemBannerKind::Error => (p.error_surface, p.error, p.error_fg),
            SystemBannerKind::UsageLimit
            | SystemBannerKind::ProviderStatus
            | SystemBannerKind::BranchMismatch => {
                (p.warning_surface, p.warning, p.warning_fg)
            }
            SystemBannerKind::FreshSession | SystemBannerKind::QueuedEdit => {
                (p.update_surface, p.update, p.update_fg)
            }
        };

        stack = stack.child(
            row()
                .key(format!("composer-banner-{idx}"))
                .w_full()
                .min_h(32.0)
                .px(10.0)
                .py(6.0)
                .gap(8.0)
                .items_center()
                .justify_between()
                .radius(radii::LG)
                .fill(bg)
                .border(1.0, border)
                .border_layout()
                .child(
                    row()
                        .gap(6.0)
                        .items_center()
                        .grow(1.0)
                        .shrink()
                        .child(icon(&icons::CIRCLE_ALERT, 13.0).color(fg))
                        .child(text(&b.message).font(ty.xs).color(fg).wrap()),
                )
                .child(
                    row()
                        .size(20.0, 20.0)
                        .center()
                        .radius(radii::SM)
                        .hover(p.sidebar_row_hover)
                        .cursor(Cursor::Pointer)
                        .label("Dismiss banner")
                        .on_press(move |s: &mut UiState| s.dispatch(UiAction::DismissBanner(idx)))
                        .child(icon(&icons::X, 12.0).color(fg)),
                ),
        );
    }

    Some(stack)
}
