//! Overlays: Command Palette (`Mod+K`/`Mod+P`/`Mod+Shift+F`), Settings modal (`1280x820`,
//! 22 categories), Usage & Limits modal (`1280x820`), confirmation/utility dialogs, and
//! sidebar popovers.

pub mod command_palette;
pub mod dialogs;
pub mod settings_modal;
pub mod usage_view;

use rune::{Cx, El, el};

use crate::ui::sidebar::context_menu::{has_open_sidebar_popover, sidebar_popover_overlay};
use crate::ui::sidebar::project_menu::project_filter_popover_overlay;
use crate::ui::state::UiState;
use crate::ui::theme::ResolvedTheme;

/// Mount all active modal overlays, popovers, and dialogs above the shell.
/// Toast notifications are hosted exclusively by `src/ui/shell/toasts.rs`.
pub fn overlays_view(state: &UiState, theme: &ResolvedTheme, _cx: &mut Cx<UiState>) -> El {
    let sidebar_pop = sidebar_popover_overlay(state, theme);
    let project_pop = project_filter_popover_overlay(state, theme);
    let any_modal = state.settings_open
        || state.usage_open
        || state.command_palette.open
        || state.active_dialog.is_some()
        || sidebar_pop.is_some()
        || project_pop.is_some()
        || has_open_sidebar_popover();

    if !any_modal {
        return el().key("overlays-empty").size(0.0, 0.0);
    }

    let mut root = el()
        .key("overlays-host")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full();

    if let Some(pop) = sidebar_pop {
        root = root.child(pop);
    }
    if let Some(pop) = project_pop {
        root = root.child(pop);
    }
    // Mount bottom-to-top to match `shell/shortcuts.rs` layered Escape precedence
    // (topmost dismissed first: dialogs -> command palette -> settings -> usage).
    if state.usage_open {
        root = root.child(usage_view::usage_modal_view(state, theme));
    }
    if state.settings_open {
        root = root.child(settings_modal::settings_modal_view(state, theme));
    }
    if state.command_palette.open {
        root = root.child(command_palette::command_palette_view(state, theme));
    }
    if let Some(dialog) = &state.active_dialog {
        root = root.child(dialogs::dialog_overlay_view(dialog, state, theme));
    }

    root
}

#[cfg(test)]
mod tests {
    use super::command_palette::filter_palette_items;
    use super::settings_modal::ALL_SETTINGS_CATEGORIES;
    use super::usage_view::{format_compact_tokens, format_usd};
    use crate::ui::state::{SettingsCategory, state_for_scene};

    #[test]
    fn command_palette_scene_filters_items() {
        let mut state = state_for_scene("command-palette").unwrap();
        let all_items = filter_palette_items(&state);
        assert!(!all_items.is_empty());

        state.command_palette.query.replace_text("diff");
        let filtered = filter_palette_items(&state);
        assert!(
            filtered
                .iter()
                .any(|i| i.label.to_ascii_lowercase().contains("diff")),
            "expected diff command match"
        );
    }

    #[test]
    fn settings_sidebar_covers_all_22_categories_across_5_groups() {
        assert_eq!(ALL_SETTINGS_CATEGORIES.len(), 22);
        let mut groups: Vec<&str> = ALL_SETTINGS_CATEGORIES
            .iter()
            .map(|c| c.group_label())
            .collect();
        groups.dedup();
        assert_eq!(
            groups,
            vec!["Preferences", "Agents", "Code", "Connections", "More"]
        );
        assert!(ALL_SETTINGS_CATEGORIES.contains(&SettingsCategory::Appearance));
        assert!(ALL_SETTINGS_CATEGORIES.contains(&SettingsCategory::Archive));
    }

    #[test]
    fn usage_formatters_render_compact_numbers_and_currency() {
        assert_eq!(format_usd(8.87), "$8.87");
        assert_eq!(format_usd(0.042), "$0.04");
        assert_eq!(format_compact_tokens(3_521_000), "3.52M");
        assert_eq!(format_compact_tokens(537_000), "537K");
        assert_eq!(format_compact_tokens(940), "940");
    }

    #[test]
    fn settings_search_keywords_and_new_overlay_scenes_work() {
        assert!(
            super::settings_modal::category_search_keywords(SettingsCategory::Providers)
                .contains("binary")
        );
        assert!(
            super::settings_modal::category_search_keywords(SettingsCategory::DiffsAndPrs)
                .contains("whitespace")
        );
        let prov = state_for_scene("settings-providers").unwrap();
        assert!(prov.settings_open);
        assert_eq!(prov.settings.active_category, SettingsCategory::Providers);
        assert!(!prov.providers.is_empty());

        let tok = state_for_scene("usage-tokens").unwrap();
        assert!(tok.usage_open);
        assert_eq!(tok.usage.metric, crate::ui::state::UsageMetric::Tokens);
    }
}
