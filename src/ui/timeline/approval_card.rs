//! Lightweight inline Pending Approval block matching real T3 Code (`t3code-approval-and-plan.png`):
//! `>_ <command>`, muted reason line, and amber shield `Waiting for approval · Decline  Approve  More`.

use rune::{Cursor, El, col, icon, row, text};

use crate::ui::state::{ApprovalRequestVm, UiAction, UiState};
use crate::ui::theme::{ResolvedTheme, icons, radii};

/// Render a lightweight inline command/permission approval row directly in the timeline.
pub fn approval_card_view(
    thread_id: &str,
    req: &ApprovalRequestVm,
    theme: &ResolvedTheme,
) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;
    let tool_ic = icons::by_name(req.tool_kind.icon_name()).unwrap_or(&icons::TERMINAL);

    // Row 1: `>_ cargo test --workspace -- --nocapture`
    let cmd_row = row()
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .items_center()
        .child(icon(tool_ic, 13.0).color(p.icon_muted))
        .child(
            text(&req.command_or_path)
                .font(ty.code_medium)
                .color(p.text)
                .wrap()
                .selectable(true),
        );

    // Row 3: `[shield] Waiting for approval  ·  Decline  Approve  More`
    let mut status_and_actions = row()
        .w_full()
        .pl(21.0)
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(
            row()
                .gap(5.0)
                .items_center()
                .child(icon(&icons::SHIELD_ALERT, 13.0).color(p.approval_amber))
                .child(
                    text("Waiting for approval")
                        .font(ty.xs_medium)
                        .color(p.approval_amber),
                ),
        )
        .child(text("·").font(ty.xs).color(p.icon_muted));

    for opt in &req.options {
        let tid = thread_id.to_string();
        let rid = req.id.clone();
        let did = opt.id.clone();
        let (fg, font) = if opt.primary {
            (p.text, ty.xs_medium)
        } else {
            (p.text_muted, ty.xs)
        };

        status_and_actions = status_and_actions.child(
            row()
                .key(format!("apr-btn-{}-{}", req.id, opt.id))
                .h(22.0)
                .px(5.0)
                .center()
                .radius(radii::SM)
                .hover(p.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::RespondApproval {
                        thread_id: tid.clone(),
                        request_id: rid.clone(),
                        decision_id: did.clone(),
                    });
                })
                .child(text(&opt.label).font(font).color(fg)),
        );
    }

    let mut block = col()
        .key(format!("approval-card-{}", req.id))
        .w_full()
        .min_w(0.0)
        .py(4.0)
        .gap(4.0)
        .child(cmd_row);

    if !req.detail.is_empty() {
        block = block.child(
            row().w_full().pl(21.0).child(
                text(&req.detail)
                    .font(ty.xs)
                    .color(p.text_muted)
                    .wrap(),
            ),
        );
    }

    if req.process_exited {
        block = block.child(
            row()
                .pl(21.0)
                .gap(6.0)
                .items_center()
                .child(icon(&icons::CIRCLE_ALERT, 12.5).color(p.error_fg))
                .child(
                    text("Provider process exited. Interrupt or restart the run to respond.")
                        .font(ty.xs)
                        .color(p.error_fg),
                ),
        );
    }

    block.child(status_and_actions)
}
