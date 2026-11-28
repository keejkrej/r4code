//! Assistant message row matching real T3 Code (`t3code-active-chat-dark/light.png`):
//! clean full-width Markdown prose with hover-revealed metadata & Copy strip.

use rune::{Cursor, El, Tx, col, icon, row, text};

use crate::ui::state::{AssistantMessageVm, ToastKind, UiAction, UiState};
use crate::ui::theme::{ResolvedTheme, icons, radii};

use super::markdown::render_markdown;

/// Render a full-width assistant response with rendered Markdown and hover-only metadata footer.
pub fn assistant_message_row(
    msg: &AssistantMessageVm,
    is_find_match: bool,
    is_active_find_match: bool,
    theme: &ResolvedTheme,
) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;

    let body = render_markdown(
        format!("asst-md-{}", msg.id),
        &msg.markdown,
        msg.streaming,
        false,
        theme,
    );

    let copy_md = msg.markdown.clone();
    let copy_btn = row()
        .key(format!("asst-copy-{}", msg.id))
        .h(20.0)
        .px(6.0)
        .gap(4.0)
        .items_center()
        .radius(radii::SM)
        .hover(p.sidebar_row_hover)
        .cursor(Cursor::Pointer)
        .label("Copy response")
        .help("Copy response")
        .on_press_tx(move |s: &mut UiState, tx: &mut Tx| {
            tx.copy(copy_md.clone());
            s.dispatch(UiAction::PushToast {
                kind: ToastKind::Info,
                message: "Copied response".to_string(),
                action_label: None,
            });
        })
        .child(icon(&icons::COPY, 11.5).color(p.icon_muted))
        .child(text("Copy").font(ty.t2xs).color(p.text_muted));

    let mut meta = row()
        .h(18.0)
        .gap(6.0)
        .items_center()
        .group_opacity(0.0, 1.0)
        .child(copy_btn)
        .child(
            text(&msg.model_label)
                .font(ty.t2xs_medium)
                .color(p.secondary_label),
        );

    if !msg.duration_label.is_empty() {
        meta = meta
            .child(text("·").font(ty.t2xs).color(p.icon_muted))
            .child(text(&msg.duration_label).font(ty.tnum_2xs).color(p.text_muted));
    }
    if !msg.tokens_label.is_empty() {
        meta = meta
            .child(text("·").font(ty.t2xs).color(p.icon_muted))
            .child(text(&msg.tokens_label).font(ty.tnum_2xs).color(p.text_muted));
    }
    if !msg.timestamp.is_empty() {
        meta = meta
            .child(text("·").font(ty.t2xs).color(p.icon_muted))
            .child(text(&msg.timestamp).font(ty.tnum_2xs).color(p.text_muted));
    }

    let mut container = col()
        .key(format!("asst-row-{}", msg.id))
        .w_full()
        .min_w(0.0)
        .gap(2.0)
        .hover_group();

    if is_active_find_match {
        container = container
            .pl(8.0)
            .border_sides([0.0, 0.0, 0.0, 2.0], p.search_match_active);
    } else if is_find_match {
        container = container
            .pl(8.0)
            .border_sides([0.0, 0.0, 0.0, 2.0], p.search_match);
    }

    if msg.streaming {
        container = container.child(
            row()
                .gap(5.0)
                .items_center()
                .pb(4.0)
                .child(icon(&icons::LOADER_2, 12.0).color(p.text_muted))
                .child(text("Working for 0s").font(ty.xs).color(p.text_muted)),
        );
    }

    container.child(body).child(meta)
}
