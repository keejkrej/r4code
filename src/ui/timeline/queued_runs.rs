//! Queued follow-up runs stack with dashed-border bubbles (`docs/parity-spec.md` §3.3).

use rune::{Cursor, El, col, icon, row, text};

use crate::ui::state::{QueuedRunVm, UiAction, UiState};
use crate::ui::theme::{ResolvedTheme, icons, radii};

/// Render queued follow-up message bubbles (dashed borders, up to 3 visible + count note).
pub fn queued_runs_view(queued: &[QueuedRunVm], theme: &ResolvedTheme) -> Option<El> {
    if queued.is_empty() {
        return None;
    }

    let p = &theme.palette;
    let ty = &theme.ty;
    let mut stack = col()
        .key("queued-runs-stack")
        .w_full()
        .items_end()
        .gap(8.0)
        .pt(6.0);

    for item in queued.iter().take(3) {
        let id_steer = item.id.clone();
        let id_edit = item.id.clone();
        let id_rm = item.id.clone();

        let controls = row()
            .gap(4.0)
            .items_center()
            .child(
                row()
                    .key(format!("q-steer-{}", item.id))
                    .h(22.0)
                    .px(7.0)
                    .gap(4.0)
                    .items_center()
                    .radius(radii::SM)
                    .fill(p.toolbar_control)
                    .hover(p.sidebar_row_hover)
                    .cursor(Cursor::Pointer)
                    .help("Send now / Steer (Ctrl+Shift+Enter)")
                    .on_press(move |s: &mut UiState| {
                        s.dispatch(UiAction::SteerQueuedRun(id_steer.clone()));
                    })
                    .child(icon(&icons::ARROW_UP, 11.0).color(p.accent))
                    .child(text("Steer").font(ty.t2xs_medium).color(p.text)),
            )
            .child(queued_icon_btn(
                format!("q-edit-{}", item.id),
                "Edit queued message (Alt+Up)",
                &icons::PENCIL,
                theme,
                move |s: &mut UiState| {
                    s.dispatch(UiAction::EditQueuedRun(id_edit.clone()));
                },
            ))
            .child(queued_icon_btn(
                format!("q-rm-{}", item.id),
                "Remove from queue",
                &icons::X,
                theme,
                move |s: &mut UiState| {
                    s.dispatch(UiAction::RemoveQueuedRun(id_rm.clone()));
                },
            ));

        let bubble = col()
            .key(format!("queued-{}", item.id))
            .w_fit()
            .max_w(580.0)
            .px(12.0)
            .py(8.0)
            .gap(6.0)
            .radius(radii::XXL)
            .fill(p.surface)
            .border(1.0, p.input)
            .border_dash(4.0, 3.0)
            .border_layout()
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap(12.0)
                    .child(
                        row()
                            .gap(5.0)
                            .items_center()
                            .child(icon(&icons::LIST_PLUS, 12.0).color(p.text_muted))
                            .child(text("Queued").font(ty.t2xs_medium).color(p.text_muted)),
                    )
                    .child(controls),
            )
            .child(
                text(&item.text)
                    .font(ty.sm)
                    .color(p.text)
                    .wrap(),
            );

        stack = stack.child(bubble);
    }

    if queued.len() > 3 {
        stack = stack.child(
            text(format!("+ {} more queued", queued.len() - 3))
                .font(ty.t2xs)
                .color(p.text_muted),
        );
    }

    Some(stack)
}

fn queued_icon_btn(
    key: String,
    help: &'static str,
    ic: &'static rune::Icon,
    theme: &ResolvedTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    row()
        .key(key)
        .size(22.0, 22.0)
        .center()
        .radius(radii::SM)
        .hover(theme.palette.sidebar_row_hover)
        .cursor(Cursor::Pointer)
        .label(help)
        .help(help)
        .on_press(on_press)
        .child(icon(ic, 12.0).color(theme.palette.icon_muted))
}
