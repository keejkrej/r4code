//! Borderless inline Permissions control matching real T3 Code (`[lock] Supervised`).

use rune::{Color, Cursor, El, col, icon, row, text};

use crate::ui::state::{PermissionMode, UiAction, UiState};
use crate::ui::theme::{ResolvedTheme, icons, radii};

/// Render the borderless inline `[lock] Supervised` permissions trigger inside the composer controls bar.
pub fn permissions_chip_view(mode: PermissionMode, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;
    let ic = icons::by_name(mode.icon_name()).unwrap_or(&icons::LOCK);
    let next = match mode {
        PermissionMode::ApprovalRequired => PermissionMode::AutoAcceptEdits,
        PermissionMode::AutoAcceptEdits => PermissionMode::Auto,
        PermissionMode::Auto => PermissionMode::FullAccess,
        PermissionMode::FullAccess => PermissionMode::ApprovalRequired,
    };

    let (fg, ic_color) = match mode {
        PermissionMode::FullAccess => (p.warning_fg, p.warning_fg),
        _ => (p.text_muted, p.icon_muted),
    };

    row()
        .key("composer-permissions")
        .h(28.0)
        .px(7.0)
        .gap(5.0)
        .items_center()
        .radius(radii::MD)
        .fill(Color::TRANSPARENT)
        .hover(p.sidebar_row_hover)
        .cursor(Cursor::Pointer)
        .label(format!("Permission mode: {}", mode.label()))
        .help(mode.description())
        .on_press(move |s: &mut UiState| s.dispatch(UiAction::SetPermissionMode(next)))
        .child(icon(ic, 13.0).color(ic_color))
        .child(text(mode.label()).font(ty.xs_medium).color(fg))
}

/// 4-option segmented radio group kept available for Settings / modal surfaces.
pub fn permissions_segmented_radio(current: PermissionMode, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;

    let mut group = row().w_full().gap(6.0);
    for mode in PermissionMode::ALL {
        let active = mode == current;
        let ic = icons::by_name(mode.icon_name()).unwrap_or(&icons::SHIELD);
        group = group.child(
            col()
                .key(format!("perm-opt-{mode:?}"))
                .grow(1.0)
                .px(8.0)
                .py(6.0)
                .gap(3.0)
                .radius(radii::MD)
                .fill(if active {
                    p.accent_surface
                } else {
                    p.surface_raised
                })
                .border(
                    1.0,
                    if active {
                        p.accent
                    } else {
                        p.border
                    },
                )
                .border_layout()
                .hover(p.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| s.dispatch(UiAction::SetPermissionMode(mode)))
                .child(
                    row()
                        .gap(5.0)
                        .items_center()
                        .child(icon(ic, 12.0).color(if active {
                            p.accent
                        } else {
                            p.icon_muted
                        }))
                        .child(text(mode.label()).font(ty.t2xs_medium).color(p.text)),
                )
                .child(
                    text(mode.description())
                        .font(ty.t3xs)
                        .color(p.text_muted)
                        .wrap(),
                ),
        );
    }

    col()
        .key("permissions-radio-group")
        .w_full()
        .gap(6.0)
        .pt(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .child(
            text("Permissions")
                .font(ty.t2xs_medium)
                .color(p.text_muted),
        )
        .child(group)
}
