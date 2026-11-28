//! Borderless sidebar Search row with Inbox/Folders toggle and New Thread compose action,
//! matching real T3 Code 1:1 (no separate "All projects" dropdown bar).

use rune::{Color, Cursor, El, KeyEvent, Tx, icon, row, text_input};

use crate::ui::state::{SidebarMode, UiAction, UiState, WorkspaceEnvMode};
use crate::ui::theme::{ResolvedTheme, icons, radii};

/// Borderless `Q Search` row + Folder mode toggle + New Thread compose icon.
pub fn search_and_filter_bar(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let has_query = !state.sidebar_search.text.is_empty();
    let has_projects = !state.projects.is_empty();
    let folders_mode = state.settings.sidebar_mode == SidebarMode::ProjectFolders;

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

    let mut top_row = row()
        .key("sidebar-search-row")
        .w_full()
        .px(10.0)
        .pt(6.0)
        .pb(6.0)
        .gap(4.0)
        .center_y()
        .child(search_box);

    // Folder/Inbox mode toggle button (shown when projects exist, matching t3code-empty-welcome vs active)
    if has_projects {
        top_row = top_row.child(
            row()
                .key("sidebar-mode-toggle-btn")
                .role("button")
                .label(if folders_mode {
                    "Switch to activity list"
                } else {
                    "Group by project folders"
                })
                .size(28.0, 28.0)
                .center()
                .radius(radii::MD)
                .fill(if folders_mode {
                    pal.sidebar_row_active
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| {
                    let next = match s.settings.sidebar_mode {
                        SidebarMode::Inbox => SidebarMode::ProjectFolders,
                        SidebarMode::ProjectFolders => SidebarMode::Inbox,
                    };
                    s.dispatch(UiAction::SetSidebarMode(next));
                })
                .child(icon(&icons::FOLDER, 15.0).color(if folders_mode {
                    pal.sidebar_foreground
                } else {
                    pal.icon_muted
                })),
        );
    }

    // New thread compose icon button
    let project_for_new = state.sidebar_project_filter.clone();
    top_row = top_row.child(
        row()
            .key("sidebar-new-thread-btn")
            .role("button")
            .label("New thread")
            .size(28.0, 28.0)
            .center()
            .radius(radii::MD)
            .hover_fill(pal.sidebar_row_hover)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut UiState| {
                let pid = project_for_new
                    .clone()
                    .or_else(|| s.active_project().map(|p| p.id.clone()));
                s.dispatch(UiAction::CreateNewThread {
                    project_id: pid,
                    env_mode: WorkspaceEnvMode::Local,
                });
            })
            .child(icon(&icons::SQUARE_PEN, 15.0).color(pal.icon_muted)),
    );

    top_row
}
