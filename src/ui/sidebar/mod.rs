//! Left sidebar: cosmic brand bar, borderless search row, Activity (3-line cards) &
//! Project-Folder ("Boring") thread lists, pinned Settled toggle, context menus, and
//! icon-only footer utility bar — matching real T3 Code 1:1.

pub mod context_menu;
pub mod footer;
pub mod search;
pub mod thread_list;
pub mod thread_row;

use rune::{Color, Cursor, El, col, el, icon, row, text};

use crate::ui::state::{UiAction, UiState};
use crate::ui::theme::{ResolvedTheme, icons, layout, radii};

/// Render the left sidebar (`256 px` default, resizable `208..vw-640`).
pub fn sidebar_view(state: &UiState, theme: &ResolvedTheme, _cx: &mut rune::Cx<UiState>) -> El {
    let pal = &theme.palette;

    let top_bar = sidebar_top_bar(theme);
    let search_bar = search::search_and_filter_bar(state, theme);
    let list = thread_list::thread_list_view(state, theme);
    let bottom = footer::sidebar_footer_view(state, theme);

    col()
        .key("sidebar-root")
        .role("navigation")
        .label("Sidebar")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(pal.sidebar)
        .border_sides([0.0, 1.0, 0.0, 0.0], pal.sidebar_border)
        .border_layout()
        .child(top_bar)
        .child(search_bar)
        .child(list)
        .child(bottom)
}

/// Top `52 px` cosmic indigo-violet nebula brand bar matching real T3 Code in both dark and
/// light themes: collapse toggle + crisp white `T3 Code` wordmark (no back/forward arrows).
fn sidebar_top_bar(theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;

    let toggle_btn = row()
        .key("sidebar-toggle-btn")
        .role("button")
        .label("Toggle sidebar")
        .size(28.0, 28.0)
        .center()
        .radius(radii::MD)
        .hover_fill(Color::WHITE.alpha(0.12))
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut UiState| s.dispatch(UiAction::ToggleSidebar))
        .child(icon(&icons::PANEL_LEFT, 15.0).color(pal.sidebar_brand_fg.alpha(0.88)));

    let brand = row()
        .key("sidebar-brand")
        .gap(5.0)
        .center_y()
        .pl(2.0)
        .cursor(Cursor::Default)
        .child(icon(&icons::T3_WORDMARK, 16.0).color(pal.sidebar_brand_fg))
        .child(
            text("Code")
                .font(theme.ty.sm_medium)
                .color(pal.sidebar_brand_fg.alpha(0.88)),
        );

    let nebula_fade = el()
        .key("sidebar-brand-glow")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .radial_gradient(
            [0.72, 0.18],
            145.0,
            [
                (0.0, pal.sidebar_brand_glow.alpha(0.55)),
                (0.55, pal.sidebar_brand_mid.alpha(0.35)),
                (1.0, Color::TRANSPARENT),
            ],
        )
        .inert();

    let bottom_fade = el()
        .key("sidebar-brand-bottom-fade")
        .absolute(0.0, 34.0)
        .w_full()
        .h(18.0)
        .gradient(Color::TRANSPARENT, pal.sidebar)
        .inert();

    row()
        .key("sidebar-top-bar")
        .w_full()
        .h(layout::TITLEBAR_HEIGHT)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .fill(pal.sidebar_brand_top)
        .linear_gradient(
            2.35,
            [
                (0.0, pal.sidebar_brand_top),
                (0.55, pal.sidebar_brand_mid),
                (1.0, pal.sidebar_brand_top),
            ],
        )
        .child(nebula_fade)
        .child(bottom_fade)
        .child(toggle_btn)
        .child(brand)
}

#[cfg(test)]
mod tests {
    use super::context_menu::snooze_preset_rfc3339;
    use super::thread_list::{highlight_spans, project_monogram_color};
    use crate::ui::state::{SidebarMode, state_for_scene};
    use crate::ui::theme::{ThemeMode, ThemePreset, palette};

    #[test]
    fn search_highlight_spans_find_case_insensitive_matches() {
        let pal = palette(ThemePreset::Stock, ThemeMode::Dark);
        let spans = highlight_spans(
            "Audit OAuth PKCE token refresh for oauth flow",
            "oauth",
            pal.search_match,
            pal.search_match_fg,
        );
        assert_eq!(spans.len(), 2);
        assert_eq!((spans[0].start, spans[0].end), (6, 11));
        assert_eq!((spans[1].start, spans[1].end), (35, 40));
    }

    #[test]
    fn project_monogram_color_stays_legible_in_dark_and_light() {
        let (dark_bg, dark_fg) = crate::ui::theme::project_monogram_colors(220, ThemeMode::Dark);
        let (light_bg, light_fg) = crate::ui::theme::project_monogram_colors(220, ThemeMode::Light);
        assert!(dark_bg.a > 0.05 && dark_fg.a > 0.99);
        assert!(light_bg.a > 0.05 && light_fg.a > 0.99);
        assert_eq!(project_monogram_color(220, ThemeMode::Dark).hex(), dark_bg.hex());
        assert_ne!(dark_fg.hex(), light_fg.hex());
    }

    #[test]
    fn sidebar_folders_scene_uses_project_folders_mode() {
        let state = state_for_scene("sidebar-folders").unwrap();
        assert_eq!(state.settings.sidebar_mode, SidebarMode::ProjectFolders);
        assert!(!state.projects.is_empty());
    }

    #[test]
    fn snooze_presets_produce_valid_rfc3339_or_indefinite() {
        for key in ["snooze-1h", "snooze-3h", "snooze-eve", "snooze-tom", "snooze-mon"] {
            let ts = snooze_preset_rfc3339(key);
            assert!(
                chrono::DateTime::parse_from_rfc3339(&ts).is_ok(),
                "expected valid RFC3339 for {key}, got {ts}"
            );
        }
        assert_eq!(snooze_preset_rfc3339("snooze-indef"), "indefinite");
    }
}
