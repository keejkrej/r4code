//! Floating in-thread Find bar (`Mod+F`) wired to `UiAction::UpdateInThreadFindQuery`
//! + subtle left-edge clickable turn indicator (`=`) matching real T3 Code (`t3code-active-chat-dark/light.png`).

use rune::{Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::TextInput;

use crate::ui::state::{TimelineEntryVm, UiAction, UiState};
use crate::ui::theme::{ResolvedTheme, dialog_shadows, icons, radii};

/// Floating top-right in-thread Find bar (`Mod+F`).
pub fn find_bar_view(state: &UiState, theme: &ResolvedTheme) -> Option<El> {
    if !state.in_thread_find_open {
        return None;
    }

    let p = &theme.palette;
    let ty = &theme.ty;
    let counter = if state.in_thread_find_total == 0 {
        "0 / 0".to_string()
    } else {
        format!(
            "{} / {}",
            state.in_thread_find_index + 1,
            state.in_thread_find_total
        )
    };

    let input = TextInput::new(&state.in_thread_find)
        .label("Find in thread")
        .placeholder("Find in thread…")
        .width(Some(180.0))
        .plain()
        .on_edit(|s: &mut UiState| &mut s.in_thread_find)
        .on_change(|s: &mut UiState, _| s.dispatch(UiAction::UpdateInThreadFindQuery))
        .on_submit(|s: &mut UiState, _| s.dispatch(UiAction::StepInThreadFind(1)))
        .build(&theme.kit);

    let mut bar = row()
        .key("timeline-find-bar")
        .pin(None, Some(12.0), Some(16.0), None)
        .h(36.0)
        .px(10.0)
        .gap(6.0)
        .items_center()
        .radius(radii::LG)
        .fill(p.surface_overlay)
        .border(1.0, p.input)
        .border_layout()
        .child(icon(&icons::SEARCH, 14.0).color(p.icon_muted))
        .child(input)
        .child(text(counter).font(ty.tnum_2xs).color(p.text_muted))
        .child(find_btn("find-prev", &icons::CHEVRON_UP, "Previous match", theme, |s| {
            s.dispatch(UiAction::StepInThreadFind(-1));
        }))
        .child(find_btn("find-next", &icons::CHEVRON_DOWN, "Next match", theme, |s| {
            s.dispatch(UiAction::StepInThreadFind(1));
        }))
        .child(find_btn("find-close", &icons::X, "Close find bar", theme, |s| {
            s.dispatch(UiAction::CloseInThreadFind);
        }));

    for shadow in dialog_shadows(theme.mode) {
        bar = bar.box_shadow(shadow);
    }

    Some(bar)
}

fn find_btn(
    key: &'static str,
    ic: &'static rune::Icon,
    help: &'static str,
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
        .child(icon(ic, 13.0).color(theme.palette.icon_muted))
}

/// Subtle minimal left-margin turn indicator (`=`) matching real T3 Code (`t3code-active-chat-dark/light.png`).
/// Each horizontal bar corresponds to a user turn and is clickable to scroll cleanly.
pub fn minimap_rail_view(entries: &[TimelineEntryVm], theme: &ResolvedTheme) -> Option<El> {
    let user_turns: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| matches!(e, TimelineEntryVm::UserMessage(_)))
        .map(|(i, _)| i)
        .collect();
    if user_turns.len() < 2 {
        return None;
    }

    let p = &theme.palette;
    let total = user_turns.len();
    let mut rail = col()
        .key("timeline-minimap")
        .pin(Some(14.0), Some(360.0), None, None)
        .gap(5.0)
        .items_start();

    for (turn_idx, _entry_idx) in user_turns.into_iter().take(12).enumerate() {
        let is_latest = turn_idx + 1 == total;
        rail = rail.child(
            row()
                .key(format!("mm-turn-{turn_idx}"))
                .size(14.0, 8.0)
                .items_center()
                .cursor(Cursor::Pointer)
                .label(format!("Jump to turn {}", turn_idx + 1))
                .on_press_tx(move |_s: &mut UiState, tx: &mut Tx| {
                    if is_latest {
                        tx.scroll_to_bottom("timeline-scroll");
                    } else {
                        tx.scroll_to("timeline-scroll", 0.0, 0.0);
                    }
                })
                .child(
                    el().size(8.0, 2.0)
                        .radius(1.0)
                        .fill(if is_latest { p.text_muted } else { p.icon_muted }),
                ),
        );
    }
    Some(rail)
}
