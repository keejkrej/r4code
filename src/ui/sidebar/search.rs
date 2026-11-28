//! Borderless sidebar Search row with Project Filter & Add Project dropdown trigger
//! and New Thread compose action, matching real T3 Code 1:1.

use rune::{Color, Cursor, El, KeyEvent, Tx, icon, row, text, text_input};

use crate::ui::state::{NO_PROJECT_FILTER_ID, UiAction, UiState, WorkspaceEnvMode};
use crate::ui::theme::{ResolvedTheme, icons, project_monogram_colors, radii};

use super::context_menu::close_all_sidebar_popovers;

/// Borderless `Q Search` row + Project Filter/Add popover button + New Thread compose icon.
pub fn search_and_filter_bar(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let has_query = !state.sidebar_search.text.is_empty();
    let project_menu_open = state.sidebar_project_menu_open;
    let active_filter = state.sidebar_project_filter.as_deref();
    let filtered_project = active_filter
        .filter(|id| *id != NO_PROJECT_FILTER_ID)
        .and_then(|pid| state.projects.iter().find(|p| p.id == pid));
    let filter_no_project = active_filter == Some(NO_PROJECT_FILTER_ID);
    let filter_active = filtered_project.is_some() || filter_no_project;

    let search_input = text_input(&state.sidebar_search, theme.ty.sm)
        .key("sidebar-search-input")
        .label("Search threads")
        .single_line()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .color(pal.sidebar_foreground)
        .placeholder("Search", pal.placeholder)
        .on_edit(|s: &mut UiState| &mut s.sidebar_search)
        .on_input_key(|s: &mut UiState, _ev: &KeyEvent, _: &mut Tx| {
            let q = s.sidebar_search.text.clone();
            s.dispatch(UiAction::SearchThreadsFts(q));
            false
        });

    let mut search_box = row()
        .key("sidebar-search-box")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h(32.0)
        .px(4.0)
        .gap(8.0)
        .center_y()
        .child(icon(&icons::SEARCH, 14.5).color(pal.icon_muted))
        .child(search_input);

    if has_query {
        search_box = search_box.child(
            row()
                .key("sidebar-search-clear")
                .role("button")
                .label("Clear search")
                .size(18.0, 18.0)
                .center()
                .radius(radii::SM)
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| {
                    s.sidebar_search.clear();
                    s.dispatch(UiAction::SearchThreadsFts(String::new()));
                })
                .child(icon(&icons::X, 11.0).color(pal.icon_muted)),
        );
    }

    let filter_label = if let Some(proj) = filtered_project {
        format!("Filter by project: {}", proj.name)
    } else if filter_no_project {
        "Filter by project: No project".to_string()
    } else {
        "Filter by project or add project".to_string()
    };

    let filter_btn_content = if let Some(proj) = filtered_project {
        let (mono_bg, mono_fg) = project_monogram_colors(proj.color_hue, theme.mode);
        row()
            .size(18.0, 18.0)
            .center()
            .radius(radii::SM)
            .fill(mono_bg)
            .child(text(proj.monogram.clone()).font(theme.ty.t4xs).color(mono_fg))
    } else if filter_no_project {
        icon(&icons::MESSAGE_SQUARE_DASHED, 15.0).color(pal.sidebar_foreground)
    } else {
        icon(&icons::FOLDER, 15.0).color(if project_menu_open {
            pal.sidebar_foreground
        } else {
            pal.icon_muted
        })
    };

    let project_filter_btn = row()
        .key("sidebar-project-filter-btn")
        .role("button")
        .label(filter_label)
        .size(28.0, 28.0)
        .center()
        .radius(radii::MD)
        .fill(if project_menu_open || filter_active {
            pal.sidebar_row_active
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(pal.sidebar_row_hover)
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut UiState| {
            close_all_sidebar_popovers();
            s.dispatch(UiAction::ToggleProjectFilterMenu);
        })
        .child(filter_btn_content);

    // New thread compose icon button
    let project_for_new = state.sidebar_project_filter.clone();
    let new_thread_btn = row()
        .key("sidebar-new-thread-btn")
        .role("button")
        .label("New thread")
        .size(28.0, 28.0)
        .center()
        .radius(radii::MD)
        .hover_fill(pal.sidebar_row_hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut UiState| {
            let pid = match project_for_new.as_deref() {
                Some(NO_PROJECT_FILTER_ID) => None,
                Some(id) => Some(id.to_string()),
                None => s.active_project().map(|p| p.id.clone()),
            };
            s.dispatch(UiAction::CreateNewThread {
                project_id: pid,
                env_mode: WorkspaceEnvMode::Local,
            });
        })
        .child(icon(&icons::SQUARE_PEN, 15.0).color(pal.icon_muted));

    row()
        .key("sidebar-search-row")
        .w_full()
        .px(10.0)
        .pt(6.0)
        .pb(6.0)
        .gap(4.0)
        .center_y()
        .child(search_box)
        .child(project_filter_btn)
        .child(new_thread_btn)
}
