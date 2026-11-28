//! Left sidebar: cosmic brand bar, borderless search row, Activity (3-line cards) &
//! Project-Folder ("Boring") thread lists, pinned Settled toggle, context menus, and
//! icon-only footer utility bar — matching real T3 Code 1:1.

pub mod context_menu;
pub mod footer;
pub mod project_menu;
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

/// Top `52 px` nebula brand bar: collapse toggle and the R4 Code wordmark.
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
        .label("R4 Code")
        .gap(5.0)
        .center_y()
        .pl(2.0)
        .cursor(Cursor::Default)
        .child(icon(&icons::R4_MARK, 24.0).color(pal.sidebar_brand_fg))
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

    #[test]
    fn project_filter_menu_searches_filters_and_opens_add_project() {
        use super::project_menu::matching_projects;
        use crate::ui::state::{DialogVm, NO_PROJECT_FILTER_ID, UiAction};

        let mut state = state_for_scene("active-chat-dark").unwrap();
        let first_proj_id = state.projects[0].id.clone();
        let total_threads = state.filtered_threads().len();
        assert!(total_threads > 0);

        // Toggle menu open and search by project name
        state.dispatch(UiAction::ToggleProjectFilterMenu);
        assert!(state.sidebar_project_menu_open);
        let hits = matching_projects(&state, &state.projects[0].name);
        assert!(hits.iter().any(|p| p.id == first_proj_id));

        // Selecting a project filters threads and closes the menu
        state.dispatch(UiAction::SetProjectFilter(Some(first_proj_id.clone())));
        assert!(!state.sidebar_project_menu_open);
        assert!(state.sidebar_project_menu_search.text.is_empty());
        assert!(
            state
                .filtered_threads()
                .iter()
                .all(|t| t.project_id.as_deref() == Some(first_proj_id.as_str()))
        );

        // Selecting "No project" shows only unattached threads
        state.dispatch(UiAction::SetProjectFilter(Some(
            NO_PROJECT_FILTER_ID.to_string(),
        )));
        assert!(
            state
                .filtered_threads()
                .iter()
                .all(|t| t.project_id.is_none())
        );

        // Selecting "All projects" restores all threads
        state.dispatch(UiAction::SetProjectFilter(None));
        assert_eq!(state.filtered_threads().len(), total_threads);

        // Opening AddProject dialog closes the project menu
        state.dispatch(UiAction::ToggleProjectFilterMenu);
        assert!(state.sidebar_project_menu_open);
        state.dispatch(UiAction::OpenDialog(DialogVm::AddProject {
            path_input: String::new(),
            error: None,
        }));
        assert!(!state.sidebar_project_menu_open);
        assert!(matches!(state.active_dialog, Some(DialogVm::AddProject { .. })));
    }

    #[test]
    fn project_filter_popover_renders_and_filters_project_folders_headlessly() {
        use rune::{App, Env, Key, KeyEvent, Mods};

        use crate::ui::build_app_spec;
        use crate::ui::state::{DialogVm, SidebarMode, UiState, apply_scene};
        use crate::ui::theme::layout;

        let click = |rt: &mut rune::Runtime<UiState>, key: &str| {
            let (x, y) = rt
                .find(key)
                .unwrap_or_else(|| panic!("expected element '{key}' to be laid out"));
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.016);
        };

        let mut rt = App::new(build_app_spec()).headless_runtime(
            (layout::WINDOW_DEFAULT_W, layout::WINDOW_DEFAULT_H),
            Env::new(true, 2.0),
        );
        assert!(apply_scene(&mut rt.state, "sidebar-folders"));
        rt.frame(0.0);

        // Clicking the folder button opens the project filter popover
        assert!(rt.presented("sidebar-project-filter-btn").is_some());
        click(&mut rt, "sidebar-project-filter-btn");

        assert!(rt.state.sidebar_project_menu_open);
        assert!(rt.presented("sidebar-project-menu").is_some());
        assert!(rt.presented("sidebar-project-menu-search").is_some());
        assert!(rt.presented("sidebar-project-menu-add").is_some());
        assert!(rt.presented("sidebar-project-menu-all").is_some());
        assert!(rt.presented("sidebar-project-menu-none").is_some());

        // Clicking the first project filters threads & hides other project folders in ProjectFolders mode
        let first_id = rt.state.projects[0].id.clone();
        let second_id = rt.state.projects[1].id.clone();
        assert_eq!(rt.state.settings.sidebar_mode, SidebarMode::ProjectFolders);
        click(&mut rt, &format!("sidebar-project-menu-item-{first_id}"));

        assert!(!rt.state.sidebar_project_menu_open);
        assert_eq!(
            rt.state.sidebar_project_filter.as_deref(),
            Some(first_id.as_str())
        );
        assert!(rt.presented("sidebar-project-menu").is_none());
        assert!(rt.presented(&format!("sidebar-folder-{first_id}")).is_some());
        assert!(rt.presented(&format!("sidebar-folder-{second_id}")).is_none());

        // Re-opening and clicking "Add project" opens the AddProject dialog
        click(&mut rt, "sidebar-project-filter-btn");
        assert!(rt.presented("sidebar-project-menu").is_some());
        click(&mut rt, "sidebar-project-menu-add");
        assert!(!rt.state.sidebar_project_menu_open);
        assert!(matches!(
            rt.state.active_dialog,
            Some(DialogVm::AddProject { .. })
        ));
        assert!(rt.presented("dialog-add-project").is_some());

        // Escape closes dialog; then opening popover + Escape closes popover
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        rt.frame(0.016);
        assert!(rt.state.active_dialog.is_none());

        click(&mut rt, "sidebar-project-filter-btn");
        assert!(rt.presented("sidebar-project-menu").is_some());
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        rt.frame(0.016);
        assert!(!rt.state.sidebar_project_menu_open);
        assert!(rt.presented("sidebar-project-menu").is_none());
    }
}
