//! Floating `@`-mention / `/`-command / `$`-skill popup menu above the composer,
//! replacing the active trailing trigger token cleanly, attaching `@file` chips,
//! and executing built-in slash commands.

use rune::{Cursor, El, ScrollSpec, col, icon, row, text};
use rune_kit::ScrollBar;

use crate::ui::state::{
    ComposerAttachmentKind, ComposerAttachmentVm, ComposerPopupItemVm, ComposerPopupKind,
    ComposerState, RightPanelTabKind, SettingsCategory, UiAction, UiState,
};
use crate::ui::theme::{ResolvedTheme, dialog_shadows, icons, radii};

/// Apply a selected `@`/`/`/`$` popup item: execute slash commands, attach `@file` chips,
/// or replace the active trailing token.
pub fn apply_popup_item(state: &mut UiState, item: &ComposerPopupItemVm) {
    match item.label.as_str() {
        "/plan" => {
            state.composer.prompt.clear();
            state.dispatch(UiAction::CloseComposerPopup);
            state.dispatch(UiAction::ToggleInteractionMode);
            return;
        }
        "/compact" => {
            state.composer.prompt.clear();
            state.dispatch(UiAction::CloseComposerPopup);
            state.dispatch(UiAction::ToggleCompactBeforeSend);
            return;
        }
        "/model" => {
            state.composer.prompt.clear();
            state.dispatch(UiAction::CloseComposerPopup);
            state.dispatch(UiAction::ToggleModelPicker);
            return;
        }
        "/clear" => {
            state.composer.prompt.clear();
            state.dispatch(UiAction::CloseComposerPopup);
            return;
        }
        "/side" => {
            state.composer.prompt.clear();
            state.dispatch(UiAction::CloseComposerPopup);
            state.dispatch(UiAction::OpenRightPanelTab {
                kind: RightPanelTabKind::SideChat,
                title: "Side chat".to_string(),
                target_ref: None,
            });
            return;
        }
        "/diff" => {
            state.composer.prompt.clear();
            state.dispatch(UiAction::CloseComposerPopup);
            state.dispatch(UiAction::OpenRightPanelTab {
                kind: RightPanelTabKind::Changes,
                title: "Diff".to_string(),
                target_ref: None,
            });
            return;
        }
        "/terminal" => {
            state.composer.prompt.clear();
            state.dispatch(UiAction::CloseComposerPopup);
            state.dispatch(UiAction::ToggleTerminalDrawer);
            return;
        }
        "/new" => {
            state.composer.prompt.clear();
            state.dispatch(UiAction::CloseComposerPopup);
            let project_id = state.active_project().map(|p| p.id.clone());
            let env_mode = state.composer.env_mode;
            state.dispatch(UiAction::CreateNewThread {
                project_id,
                env_mode,
            });
            return;
        }
        "/usage" => {
            state.composer.prompt.clear();
            state.dispatch(UiAction::CloseComposerPopup);
            state.dispatch(UiAction::OpenUsage);
            return;
        }
        "/settings" => {
            state.composer.prompt.clear();
            state.dispatch(UiAction::CloseComposerPopup);
            state.dispatch(UiAction::OpenSettings(SettingsCategory::General));
            return;
        }
        _ => {}
    }

    // Attach a real file chip when selecting an `@file` mention (avoiding duplicates).
    if let Some(rel_path) = item.id.strip_prefix("mention-file-") {
        let already = state
            .composer
            .attachments
            .iter()
            .any(|a| a.kind == ComposerAttachmentKind::File && a.path_or_detail == rel_path);
        if !already {
            let filename = rel_path
                .rsplit(['/', '\\'])
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or(rel_path)
                .to_string();
            let id = format!("att-mention-{}", state.composer.attachments.len() + 1);
            state.dispatch(UiAction::AddAttachment(ComposerAttachmentVm {
                id,
                kind: ComposerAttachmentKind::File,
                label: filename,
                path_or_detail: rel_path.to_string(),
            }));
        }
    }

    let current = state.composer.prompt.text.clone();
    let prefix_len = current
        .rfind(|c: char| c.is_whitespace())
        .map(|i| i + 1)
        .unwrap_or(0);
    let mut next = String::with_capacity(prefix_len + item.label.len() + 2);
    next.push_str(&current[..prefix_len]);
    next.push_str(&item.label);
    next.push(' ');
    state.composer.prompt.replace_text(&next);
    state.dispatch(UiAction::CloseComposerPopup);
}

/// Render the active composer popup list (`@` mentions, `/` slash commands, `$` skills).
pub fn command_menu_view(composer: &ComposerState, theme: &ResolvedTheme) -> Option<El> {
    let kind = composer.popup_kind?;

    let p = &theme.palette;
    let ty = &theme.ty;
    let title = match kind {
        ComposerPopupKind::Mention => "Mentions (@)",
        ComposerPopupKind::SlashCommand => "Slash Commands (/)",
        ComposerPopupKind::Skill => "Skills ($)",
    };

    let mut rows = col().w_full().gap(2.0);
    if composer.popup_items.is_empty() {
        let empty_label = match kind {
            ComposerPopupKind::Mention => "Searching workspace files…",
            ComposerPopupKind::Skill => "Loading workspace skills…",
            ComposerPopupKind::SlashCommand => "No matching commands",
        };
        rows = rows.child(
            row()
                .w_full()
                .h(28.0)
                .px(8.0)
                .items_center()
                .child(text(empty_label).font(ty.xs).color(p.text_muted)),
        );
    } else {
        for (idx, item) in composer.popup_items.iter().enumerate() {
            let selected = idx == composer.popup_selected;
            let ic = icons::by_name(&item.icon_name).unwrap_or(&icons::FILE_TEXT);
            let item_clone = item.clone();

            rows = rows.child(
                row()
                    .key(format!("cmenu-item-{}", item.id))
                    .w_full()
                    .h(30.0)
                    .px(8.0)
                    .gap(8.0)
                    .items_center()
                    .justify_between()
                    .radius(radii::MD)
                    .fill(if selected {
                        p.sidebar_row_active
                    } else {
                        rune::Color::TRANSPARENT
                    })
                    .hover(p.sidebar_row_hover)
                    .cursor(Cursor::Pointer)
                    .label(format!("Insert {}", item.label))
                    .on_press(move |s: &mut UiState| {
                        apply_popup_item(s, &item_clone);
                    })
                    .child(
                        row()
                            .gap(7.0)
                            .items_center()
                            .shrink()
                            .min_w(0.0)
                            .child(icon(ic, 13.0).color(p.icon_muted))
                            .child(text(&item.label).font(ty.xs_medium).color(p.text).truncate()),
                    )
                    .child(text(&item.detail).font(ty.t2xs).color(p.text_muted)),
            );
        }
    }

    let scroll_list = col()
        .key("composer-command-menu-scroll")
        .w_full()
        .max_h(220.0)
        .child(rows)
        .scroll(ScrollSpec::default())
        .scroll_bar(&theme.kit);

    let mut card = col()
        .key("composer-command-menu")
        .w_full()
        .padding(8.0)
        .gap(4.0)
        .radius(radii::XL)
        .fill(p.surface_overlay)
        .border(1.0, p.input)
        .border_layout()
        .child(
            row()
                .w_full()
                .px(6.0)
                .pb(4.0)
                .items_center()
                .justify_between()
                .child(text(title).font(ty.t2xs_medium).color(p.text_muted))
                .child(text("Esc to close").font(ty.t3xs).color(p.icon_muted)),
        )
        .child(scroll_list);

    for shadow in dialog_shadows(theme.mode) {
        card = card.box_shadow(shadow);
    }

    Some(card)
}
