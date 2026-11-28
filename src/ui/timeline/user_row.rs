//! User message bubble row matching real T3 Code (`t3code-active-chat-dark/light.png`).

use rune::{Color, Cursor, El, Tx, col, icon, row, text};

use crate::ui::state::{DialogVm, ToastKind, UiAction, UiState, UserMessageVm};
use crate::ui::theme::{ResolvedTheme, icons, radii};

/// Render a right-aligned user message bubble with hover-revealed Copy/Revert/Fork actions.
pub fn user_message_row(
    thread_id: &str,
    msg: &UserMessageVm,
    is_find_match: bool,
    is_active_find_match: bool,
    theme: &ResolvedTheme,
) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;

    let bubble_border = if is_active_find_match {
        p.search_match_active
    } else if is_find_match {
        p.search_match
    } else if theme.is_dark() {
        p.border
    } else {
        Color::TRANSPARENT
    };

    let mut bubble = col()
        .key(format!("user-bubble-{}", msg.id))
        .w_fit()
        .max_w(480.0)
        .px(16.0)
        .py(11.0)
        .gap(6.0)
        .radius(radii::XXL)
        .fill(p.message_surface)
        .border(1.0, bubble_border)
        .border_layout();

    if let Some(source) = &msg.automation_source {
        bubble = bubble.child(
            row()
                .gap(6.0)
                .items_center()
                .pb(2.0)
                .child(icon(&icons::CALENDAR_CLOCK, 13.0).color(p.text_muted))
                .child(
                    text(format!("Triggered by {source}"))
                        .font(ty.t2xs_medium)
                        .color(p.text_muted),
                ),
        );
    }

    if !msg.chips.is_empty() {
        let mut chips = row().gap(6.0).flex_wrap().items_center();
        for (idx, chip) in msg.chips.iter().enumerate() {
            let chip_icon = match chip.kind.as_str() {
                "pr" => &icons::GIT_PULL_REQUEST,
                "terminal" => &icons::TERMINAL,
                "folder" => &icons::FOLDER,
                _ => &icons::FILE_TEXT,
            };
            chips = chips.child(
                row()
                    .key(format!("uchip-{}-{idx}", msg.id))
                    .h(22.0)
                    .px(7.0)
                    .gap(4.0)
                    .items_center()
                    .radius(radii::SM)
                    .fill(p.surface)
                    .border(1.0, p.border)
                    .border_layout()
                    .child(icon(chip_icon, 11.0).color(p.text_muted))
                    .child(text(&chip.label).font(ty.t2xs_medium).color(p.text_muted)),
            );
        }
        bubble = bubble.child(chips);
    }

    if !msg.images.is_empty() {
        let mut thumbs = row().gap(6.0).flex_wrap().items_center();
        for img in &msg.images {
            let fname = img.filename.clone();
            let path = img.path.clone();
            thumbs = thumbs.child(
                row()
                    .key(format!("uimg-{}", img.id))
                    .h(34.0)
                    .px(8.0)
                    .gap(6.0)
                    .items_center()
                    .radius(radii::LG)
                    .fill(p.surface)
                    .border(1.0, p.border)
                    .border_layout()
                    .hover(p.sidebar_row_hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut UiState| {
                        s.dispatch(UiAction::OpenDialog(DialogVm::ExpandedImage {
                            filename: fname.clone(),
                            path: path.clone(),
                        }));
                    })
                    .child(icon(&icons::EYE, 13.0).color(p.text_muted))
                    .child(
                        text(format!("{} ({}×{})", img.filename, img.width, img.height))
                            .font(ty.t2xs)
                            .color(p.text_muted),
                    ),
            );
        }
        bubble = bubble.child(thumbs);
    }

    bubble = bubble.child(
        text(&msg.text)
            .font(ty.sm)
            .color(p.message_foreground)
            .wrap()
            .selectable(true)
            .selection_color(theme.kit.selection()),
    );

    // Hover-revealed subtle action footer (hidden at rest for clean T3 Code parity).
    let copy_text = msg.text.clone();
    let tid_fork = thread_id.to_string();
    let mid_fork = msg.id.clone();

    let mut actions = row()
        .h(18.0)
        .gap(4.0)
        .items_center()
        .justify_end()
        .group_opacity(0.0, 1.0)
        .child(
            text(&msg.timestamp)
                .font(ty.tnum_2xs)
                .color(p.text_muted),
        )
        .child(action_icon_btn(
            format!("ucopy-{}", msg.id),
            "Copy message",
            &icons::COPY,
            theme,
            move |s: &mut UiState, tx: &mut Tx| {
                tx.copy(copy_text.clone());
                s.dispatch(UiAction::PushToast {
                    kind: ToastKind::Info,
                    message: "Copied message".to_string(),
                    action_label: None,
                });
            },
        ));

    if let Some(chk) = &msg.checkpoint_id {
        let tid_chk = thread_id.to_string();
        let chk_id = chk.clone();
        actions = actions.child(action_icon_btn(
            format!("urevert-{}", msg.id),
            "Revert to checkpoint",
            &icons::ROTATE_CCW,
            theme,
            move |s: &mut UiState, _| {
                s.dispatch(UiAction::RevertCheckpoint {
                    thread_id: tid_chk.clone(),
                    checkpoint_id: chk_id.clone(),
                });
            },
        ));
    }

    actions = actions.child(action_icon_btn(
        format!("ufork-{}", msg.id),
        "Fork from here",
        &icons::GIT_FORK,
        theme,
        move |s: &mut UiState, _| {
            s.dispatch(UiAction::ForkThreadFromMessage {
                thread_id: tid_fork.clone(),
                message_id: mid_fork.clone(),
            });
        },
    ));

    col()
        .key(format!("user-row-{}", msg.id))
        .w_full()
        .items_end()
        .gap(2.0)
        .hover_group()
        .child(bubble)
        .child(actions)
}

fn action_icon_btn(
    key: String,
    help: &'static str,
    ic: &'static rune::Icon,
    theme: &ResolvedTheme,
    on_press: impl Fn(&mut UiState, &mut Tx) + 'static,
) -> El {
    row()
        .key(key)
        .size(20.0, 20.0)
        .center()
        .radius(radii::SM)
        .hover(theme.palette.sidebar_row_hover)
        .cursor(Cursor::Pointer)
        .label(help)
        .help(help)
        .on_press_tx(on_press)
        .child(icon(ic, 11.5).color(theme.palette.icon_muted))
}
