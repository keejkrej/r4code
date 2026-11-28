//! Proposed Plan card matching real T3 Code (`t3code-approval-and-plan.png`):
//! clean dark rounded card (`r:12px`), compact `Plan` pill + title + circular `...` overflow button.

use std::cell::RefCell;
use std::collections::HashSet;

use rune::{Cursor, El, Tx, col, icon, row, text};

use crate::ui::state::{DialogVm, ProposedPlanVm, ToastKind, UiAction, UiState};
use crate::ui::theme::{ResolvedTheme, dialog_shadows, icons, radii};

use super::markdown::render_markdown;

thread_local! {
    static OPEN_PLAN_MENUS: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Render a Proposed Plan card matching `t3code-approval-and-plan.png`.
pub fn plan_card_view(
    thread_id: &str,
    plan: &ProposedPlanVm,
    theme: &ResolvedTheme,
) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;
    let menu_open = OPEN_PLAN_MENUS.with(|m| m.borrow().contains(&plan.id));

    let pid_menu = plan.id.clone();
    let tid_toggle = thread_id.to_string();
    let pid_toggle = plan.id.clone();
    let copy_src = plan.markdown.clone();
    let pid_save = plan.id.clone();
    let tid_impl = thread_id.to_string();
    let pid_impl = plan.id.clone();

    let overflow_btn = row()
        .key(format!("plan-more-{}", plan.id))
        .size(26.0, 26.0)
        .center()
        .radius(radii::FULL)
        .fill(if menu_open {
            p.sidebar_row_active
        } else {
            p.toolbar_control
        })
        .border(1.0, p.border)
        .border_layout()
        .hover(p.sidebar_row_hover)
        .cursor(Cursor::Pointer)
        .label("Plan actions")
        .help("Plan actions")
        .on_press(move |_s: &mut UiState| {
            OPEN_PLAN_MENUS.with(|m| {
                let mut guard = m.borrow_mut();
                if !guard.remove(&pid_menu) {
                    guard.insert(pid_menu.clone());
                }
            });
        })
        .child(icon(&icons::ELLIPSIS, 13.0).color(p.text_muted));

    let header = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(10.0)
        .child(
            row()
                .gap(8.0)
                .items_center()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(
                    row()
                        .h(22.0)
                        .px(7.0)
                        .items_center()
                        .radius(radii::SM)
                        .fill(p.toolbar_control)
                        .border(1.0, p.border)
                        .child(text("Plan").font(ty.t2xs_medium).color(p.text)),
                )
                .child(
                    text(&plan.title)
                        .font(ty.sm_semibold)
                        .color(p.text)
                        .truncate(),
                ),
        )
        .child(overflow_btn);

    let mut card = col()
        .key(format!("plan-card-{}", plan.id))
        .w_full()
        .min_w(0.0)
        .px(16.0)
        .py(14.0)
        .gap(12.0)
        .radius(radii::XL)
        .fill(p.surface)
        .border(1.0, p.border)
        .border_layout()
        .child(header);

    if menu_open {
        let pid_close_1 = plan.id.clone();
        let pid_close_2 = plan.id.clone();
        let pid_close_3 = plan.id.clone();
        let pid_close_4 = plan.id.clone();

        let mut menu = col()
            .key(format!("plan-menu-{}", plan.id))
            .pin(None, Some(44.0), Some(14.0), None)
            .w(176.0)
            .padding(4.0)
            .gap(2.0)
            .radius(radii::LG)
            .fill(p.surface_overlay)
            .border(1.0, p.input)
            .border_layout()
            .child(menu_row(
                format!("plan-impl-{}", plan.id),
                if plan.implemented { "Implemented" } else { "Implement plan" },
                if plan.implemented { &icons::CHECK } else { &icons::PLAY },
                theme,
                move |s: &mut UiState, _| {
                    close_plan_menu(&pid_close_1);
                    s.dispatch(UiAction::ImplementPlan {
                        thread_id: tid_impl.clone(),
                        plan_id: pid_impl.clone(),
                    });
                },
            ))
            .child(menu_row(
                format!("plan-copy-{}", plan.id),
                "Copy markdown",
                &icons::COPY,
                theme,
                move |s: &mut UiState, tx: &mut Tx| {
                    close_plan_menu(&pid_close_2);
                    tx.copy(copy_src.clone());
                    s.dispatch(UiAction::PushToast {
                        kind: ToastKind::Info,
                        message: "Copied plan".to_string(),
                        action_label: None,
                    });
                },
            ))
            .child(menu_row(
                format!("plan-save-{}", plan.id),
                "Save to file…",
                &icons::FILE_PLUS,
                theme,
                move |s: &mut UiState, _| {
                    close_plan_menu(&pid_close_3);
                    s.dispatch(UiAction::OpenDialog(DialogVm::SavePlan {
                        plan_id: pid_save.clone(),
                        relative_path: "docs/plan.md".to_string(),
                    }));
                },
            ))
            .child(menu_row(
                format!("plan-toggle-{}", plan.id),
                if plan.expanded { "Collapse" } else { "Expand" },
                if plan.expanded { &icons::CHEVRON_UP } else { &icons::CHEVRON_DOWN },
                theme,
                move |s: &mut UiState, _| {
                    close_plan_menu(&pid_close_4);
                    s.dispatch(UiAction::TogglePlanExpanded {
                        thread_id: tid_toggle.clone(),
                        plan_id: pid_toggle.clone(),
                    });
                },
            ));

        for shadow in dialog_shadows(theme.mode) {
            menu = menu.box_shadow(shadow);
        }
        card = card.child(menu);
    }

    if plan.expanded {
        card = card.child(render_markdown(
            format!("plan-md-{}", plan.id),
            &plan.markdown,
            false,
            false,
            theme,
        ));
    }

    card
}

fn close_plan_menu(plan_id: &str) {
    OPEN_PLAN_MENUS.with(|m| {
        m.borrow_mut().remove(plan_id);
    });
}

fn menu_row(
    key: String,
    label: &'static str,
    ic: &'static rune::Icon,
    theme: &ResolvedTheme,
    on_press: impl Fn(&mut UiState, &mut Tx) + 'static,
) -> El {
    row()
        .key(key)
        .w_full()
        .h(28.0)
        .px(8.0)
        .gap(8.0)
        .items_center()
        .radius(radii::SM)
        .hover(theme.palette.sidebar_row_hover)
        .cursor(Cursor::Pointer)
        .on_press_tx(on_press)
        .child(icon(ic, 12.5).color(theme.palette.icon_muted))
        .child(text(label).font(theme.ty.xs_medium).color(theme.palette.text))
}
