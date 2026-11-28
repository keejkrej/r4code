//! Floating bottom-right toast notification stack (`Info`, `Success`, `Warning`, `Error`)
//! with optional action button (e.g., `Undo`) and dismiss control.

use rune::{Cursor, El, col, el, icon, row, text};

use crate::ui::state::{ToastKind, ToastVm, UiAction, UiState};
use crate::ui::theme::{ResolvedTheme, dialog_shadows, icons, radii};

/// Builds the floating bottom-right toast stack overlay, or `None` when no toasts are active.
pub fn toasts_overlay(state: &UiState, theme: &ResolvedTheme) -> Option<El> {
    if state.toasts.is_empty() {
        return None;
    }

    let mut stack = col()
        .key("shell-toast-stack")
        .pin(None, None, Some(16.0), Some(16.0))
        .max_w(380.0)
        .gap(8.0);

    for toast in state.toasts.iter().rev().take(4).rev() {
        stack = stack.child(toast_card(toast, theme));
    }

    Some(stack)
}

fn toast_card(toast: &ToastVm, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;

    let (accent_color, glyph) = match toast.kind {
        ToastKind::Info => (p.info_fg, &icons::CIRCLE_DOT),
        ToastKind::Success => (p.success_fg, &icons::CIRCLE_CHECK),
        ToastKind::Warning => (p.warning_fg, &icons::CIRCLE_ALERT),
        ToastKind::Error => (p.error_fg, &icons::CIRCLE_ALERT),
    };

    let mut card = row()
        .key(format!("toast-{}", toast.id))
        .min_w(260.0)
        .max_w(380.0)
        .px(12.0)
        .py(10.0)
        .gap(10.0)
        .center_y()
        .radius(radii::XL)
        .fill(p.surface_overlay)
        .border(1.0, p.border)
        .border_layout();

    for shadow in dialog_shadows(theme.mode) {
        card = card.box_shadow(shadow);
    }

    // Semantic left accent pill
    card = card
        .child(
            el().w(3.0)
                .h(18.0)
                .radius(radii::FULL)
                .fill(accent_color),
        )
        .child(icon(glyph, 15.0).color(accent_color))
        .child(
            text(toast.message.clone())
                .key(format!("toast-msg-{}", toast.id))
                .font(ty.xs_medium)
                .color(p.text)
                .wrap_anywhere()
                .grow(1.0)
                .shrink()
                .min_w(0.0),
        );

    if let Some(ref action_label) = toast.action_label {
        let toast_id = toast.id.clone();
        let is_undo = action_label.eq_ignore_ascii_case("undo");
        card = card.child(
            row()
                .key(format!("toast-action-{}", toast.id))
                .h(24.0)
                .px(8.0)
                .center_y()
                .radius(radii::MD)
                .fill(p.accent_surface)
                .hover_fill(p.toolbar_control_hover)
                .border(1.0, p.border)
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    if is_undo {
                        s.dispatch(UiAction::UndoLastThreadAction);
                    }
                    s.dispatch(UiAction::DismissToast(toast_id.clone()));
                })
                .child(
                    text(action_label.clone())
                        .font(ty.t2xs_medium)
                        .color(p.accent_surface_fg),
                ),
        );
    }

    let dismiss_id = toast.id.clone();
    card.child(
        row()
            .key(format!("toast-dismiss-{}", toast.id))
            .label("Dismiss notification")
            .size(22.0, 22.0)
            .center()
            .radius(radii::SM)
            .cursor(Cursor::Pointer)
            .hover_fill(p.toolbar_control_hover)
            .on_press(move |s: &mut UiState| {
                s.dispatch(UiAction::DismissToast(dismiss_id.clone()));
            })
            .child(icon(&icons::X, 13.0).color(p.icon_muted)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    use crate::ui::theme::{AppearanceMode, DiffColorScheme, ThemePreset, TypographyConfig};

    #[test]
    fn long_unbroken_path_toast_wraps_without_overlapping_dismiss_or_overflowing() {
        let mut state = UiState::default();
        state.toasts.push(ToastVm {
            id: "dup-err".to_string(),
            kind: ToastKind::Error,
            message: "Action failed: project already exists: C:\\Users\\developer\\workspace\\r4code\\extremely\\long\\unbroken\\subdirectory\\name".to_string(),
            action_label: None,
        });
        state.toasts.push(ToastVm {
            id: "with-act".to_string(),
            kind: ToastKind::Info,
            message: "Action failed: C:\\Users\\developer\\workspace\\r4code\\another\\very\\long\\unbroken\\path\\for\\toast".to_string(),
            action_label: Some("Undo".to_string()),
        });

        let mut rt = Runtime::new(
            state,
            |s: &UiState, _| {
                let theme = ResolvedTheme::resolve(
                    ThemePreset::Stock,
                    AppearanceMode::Dark,
                    true,
                    DiffColorScheme::RedGreen,
                    TypographyConfig::default(),
                );
                el().w_full()
                    .h_full()
                    .child(toasts_overlay(s, &theme).expect("toast overlay present"))
            },
            (1280.0, 720.0),
            Env::new(true, 1.0),
        );
        rt.frame(0.0);

        for (id, has_action) in [("dup-err", false), ("with-act", true)] {
            let (card_rect, _) = rt
                .presented(&format!("toast-{id}"))
                .unwrap_or_else(|| panic!("missing toast-{id}"));
            let (msg_rect, _) = rt
                .presented(&format!("toast-msg-{id}"))
                .unwrap_or_else(|| panic!("missing toast-msg-{id}"));
            let (dismiss_rect, _) = rt
                .presented(&format!("toast-dismiss-{id}"))
                .unwrap_or_else(|| panic!("missing toast-dismiss-{id}"));

            let card_right = card_rect[0] + card_rect[2];
            let msg_right = msg_rect[0] + msg_rect[2];
            let dismiss_left = dismiss_rect[0];
            let dismiss_right = dismiss_rect[0] + dismiss_rect[2];

            assert!(
                card_rect[2] <= 380.5,
                "toast-{id} exceeded max width 380: got {}",
                card_rect[2]
            );
            assert!(
                msg_rect[3] > 20.0,
                "toast-msg-{id} should wrap to multiple lines, got height {}",
                msg_rect[3]
            );
            assert!(
                msg_right <= dismiss_left + 0.5,
                "toast-msg-{id} ({msg_right}) overlapped dismiss button ({dismiss_left})"
            );
            assert!(
                dismiss_right <= card_right + 0.5,
                "toast-dismiss-{id} ({dismiss_right}) overflowed toast card ({card_right})"
            );

            if has_action {
                let (action_rect, _) = rt
                    .presented(&format!("toast-action-{id}"))
                    .unwrap_or_else(|| panic!("missing toast-action-{id}"));
                assert!(
                    msg_right <= action_rect[0] + 0.5,
                    "toast-msg-{id} ({msg_right}) overlapped action button ({})",
                    action_rect[0]
                );
                assert!(
                    action_rect[0] + action_rect[2] <= dismiss_left + 0.5,
                    "toast-action-{id} overlapped dismiss button"
                );
            }
        }
    }
}
