//! Floating Project Filter & Add Project popover anchored under the sidebar folder button,
//! matching real T3 Code 1:1 (`Search projects...`, `Add project`, `All projects`,
//! searchable project list with monograms + environment badges, and `No project`).

use rune::{
    Color, Cursor, El, Key, KeyEvent, ScrollSpec, Tx, col, el, icon, row, spacer, text, text_input,
};
use rune_kit::ScrollBar;

use crate::ui::state::{DialogVm, NO_PROJECT_FILTER_ID, ProjectVm, UiAction, UiState};
use crate::ui::theme::{
    ResolvedTheme, dialog_shadows, icons, layout, project_monogram_colors, radii,
};

/// Filter non-archived projects (pinned first) by the popover search query.
pub fn matching_projects<'a>(state: &'a UiState, query: &str) -> Vec<&'a ProjectVm> {
    let q = query.trim().to_ascii_lowercase();
    let mut projects: Vec<&ProjectVm> = state
        .projects
        .iter()
        .filter(|p| !p.archived)
        .filter(|p| {
            q.is_empty()
                || p.name.to_ascii_lowercase().contains(&q)
                || p.path.to_ascii_lowercase().contains(&q)
        })
        .collect();
    projects.sort_by_key(|p| !p.pinned);
    projects
}

/// Render the floating Project Filter & Add Project popover when `state.sidebar_project_menu_open`
/// is `true`. Mounted at the root overlay layer by `crate::ui::overlays::overlays_view`.
pub fn project_filter_popover_overlay(state: &UiState, theme: &ResolvedTheme) -> Option<El> {
    if !state.sidebar_project_menu_open {
        return None;
    }

    let pal = &theme.palette;
    let query = state.sidebar_project_menu_search.text.trim();
    let q_lower = query.to_ascii_lowercase();

    let show_add = q_lower.is_empty() || "add project".contains(&q_lower);
    let show_all = q_lower.is_empty() || "all projects".contains(&q_lower);
    let show_no_project = q_lower.is_empty()
        || "no project".contains(&q_lower)
        || "scratch".contains(&q_lower)
        || "without a project".contains(&q_lower);
    let projects = matching_projects(state, query);

    let first_submit_filter: Option<Option<String>> = if let Some(first) = projects.first() {
        Some(Some(first.id.clone()))
    } else if show_all {
        Some(None)
    } else if show_no_project {
        Some(Some(NO_PROJECT_FILTER_ID.to_string()))
    } else {
        None
    };

    let multi_env = state.environments.len() > 1;

    // 1. Search header (`Search projects...`)
    let submit_filter = first_submit_filter.clone();
    let search_input = text_input(&state.sidebar_project_menu_search, theme.ty.sm)
        .key("sidebar-project-menu-search")
        .label("Search projects")
        .single_line()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .color(pal.text)
        .placeholder("Search projects...", pal.placeholder)
        .on_edit(|s: &mut UiState| &mut s.sidebar_project_menu_search)
        .on_submit(move |s: &mut UiState, _: &mut Tx| {
            if let Some(filter) = submit_filter.clone() {
                s.dispatch(UiAction::SetProjectFilter(filter));
            }
        })
        .on_input_key(|s: &mut UiState, ev: &KeyEvent, _: &mut Tx| {
            if ev.key == Key::Escape {
                s.dispatch(UiAction::CloseProjectFilterMenu);
                true
            } else {
                false
            }
        });

    let mut search_row = row()
        .key("sidebar-project-menu-search-row")
        .w_full()
        .h(40.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border)
        .border_layout()
        .child(icon(&icons::SEARCH, 14.5).color(pal.icon_muted))
        .child(search_input);

    if !query.is_empty() {
        search_row = search_row.child(
            row()
                .key("sidebar-project-menu-search-clear")
                .role("button")
                .label("Clear project search")
                .size(18.0, 18.0)
                .center()
                .radius(radii::SM)
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| s.sidebar_project_menu_search.clear())
                .child(icon(&icons::X, 11.0).color(pal.icon_muted)),
        );
    }

    // 2. Scrollable items list
    let mut list = col()
        .key("sidebar-project-menu-list")
        .w_full()
        .padding(6.0)
        .gap(2.0);

    let mut row_count = 0usize;

    // 2a. Add project
    if show_add {
        row_count += 1;
        list = list.child(
            row()
                .key("sidebar-project-menu-add")
                .role("menuitem")
                .label("Add project")
                .w_full()
                .h(34.0)
                .px(8.0)
                .gap(10.0)
                .center_y()
                .radius(radii::MD)
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| {
                    s.dispatch(UiAction::CloseProjectFilterMenu);
                    s.dispatch(UiAction::OpenDialog(DialogVm::AddProject {
                        path_input: String::new(),
                        error: None,
                    }));
                })
                .child(
                    row()
                        .size(18.0, 18.0)
                        .center()
                        .child(icon(&icons::FOLDER_PLUS, 15.0).color(pal.icon_muted)),
                )
                .child(
                    text("Add project")
                        .font(theme.ty.sm)
                        .color(pal.text)
                        .truncate()
                        .grow(1.0)
                        .shrink(),
                ),
        );
    }

    // 2b. All projects
    if show_all {
        row_count += 1;
        let selected = state.sidebar_project_filter.is_none();
        let mut leading = el()
            .size(18.0, 18.0)
            .child(
                row()
                    .w_full()
                    .h_full()
                    .center()
                    .child(icon(&icons::FOLDER, 15.0).color(if selected {
                        pal.text
                    } else {
                        pal.icon_muted
                    })),
            );
        if selected {
            leading = leading.child(selected_check_badge(theme));
        }
        list = list.child(
            row()
                .key("sidebar-project-menu-all")
                .role("menuitem")
                .label("All projects")
                .w_full()
                .h(34.0)
                .px(8.0)
                .gap(10.0)
                .center_y()
                .radius(radii::MD)
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| {
                    s.dispatch(UiAction::SetProjectFilter(None));
                })
                .child(leading)
                .child(
                    text("All projects")
                        .font(if selected {
                            theme.ty.sm_medium
                        } else {
                            theme.ty.sm
                        })
                        .color(pal.text)
                        .truncate()
                        .grow(1.0)
                        .shrink(),
                ),
        );
    }

    // 2c. Individual projects
    for proj in projects {
        row_count += 1;
        let selected = state.sidebar_project_filter.as_deref() == Some(proj.id.as_str());
        let (mono_bg, mono_fg) = project_monogram_colors(proj.color_hue, theme.mode);
        let pid = proj.id.clone();

        let mut leading = el()
            .size(18.0, 18.0)
            .child(
                row()
                    .w_full()
                    .h_full()
                    .center()
                    .radius(radii::SM)
                    .fill(mono_bg)
                    .child(text(proj.monogram.clone()).font(theme.ty.t4xs).color(mono_fg)),
            );
        if selected {
            leading = leading.child(selected_check_badge(theme));
        }

        let mut item = row()
            .key(format!("sidebar-project-menu-item-{}", proj.id))
            .role("menuitem")
            .label(proj.name.clone())
            .w_full()
            .h(34.0)
            .px(8.0)
            .gap(10.0)
            .center_y()
            .radius(radii::MD)
            .fill(if selected {
                pal.sidebar_row_active
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(pal.sidebar_row_hover)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut UiState| {
                s.dispatch(UiAction::SetProjectFilter(Some(pid.clone())));
            })
            .child(leading)
            .child(
                text(proj.name.clone())
                    .font(if selected {
                        theme.ty.sm_medium
                    } else {
                        theme.ty.sm
                    })
                    .color(pal.text)
                    .truncate()
                    .shrink(),
            );

        if multi_env || proj.environment_id != "local" {
            let env_ic = if proj.environment_id == "local" {
                &icons::LAPTOP
            } else {
                &icons::SERVER
            };
            item = item.child(icon(env_ic, 12.5).color(pal.icon_muted));
        }

        item = item.child(spacer());

        if selected {
            item = item.child(icon(&icons::CHECK, 13.0).color(pal.accent));
        }

        list = list.child(item);
    }

    // 2d. No project (scratch threads)
    if show_no_project {
        row_count += 1;
        let selected = state.sidebar_project_filter.as_deref() == Some(NO_PROJECT_FILTER_ID);
        let mut leading = el()
            .size(18.0, 18.0)
            .child(
                row()
                    .w_full()
                    .h_full()
                    .center()
                    .child(icon(&icons::MESSAGE_SQUARE_DASHED, 15.0).color(pal.icon_muted)),
            );
        if selected {
            leading = leading.child(selected_check_badge(theme));
        }

        let mut item = row()
            .key("sidebar-project-menu-none")
            .role("menuitem")
            .label("No project")
            .w_full()
            .h(34.0)
            .px(8.0)
            .gap(10.0)
            .center_y()
            .radius(radii::MD)
            .fill(if selected {
                pal.sidebar_row_active
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(pal.sidebar_row_hover)
            .cursor(Cursor::Pointer)
            .on_press(|s: &mut UiState| {
                s.dispatch(UiAction::SetProjectFilter(Some(
                    NO_PROJECT_FILTER_ID.to_string(),
                )));
            })
            .child(leading)
            .child(
                text("No project")
                    .font(if selected {
                        theme.ty.sm_medium
                    } else {
                        theme.ty.sm
                    })
                    .color(if selected { pal.text } else { pal.text_muted })
                    .truncate()
                    .grow(1.0)
                    .shrink(),
            );

        if selected {
            item = item.child(icon(&icons::CHECK, 13.0).color(pal.accent));
        }

        list = list.child(item);
    }

    if row_count == 0 {
        list = list.child(
            row()
                .key("sidebar-project-menu-empty")
                .w_full()
                .py(14.0)
                .center()
                .child(
                    text("No matching projects")
                        .font(theme.ty.xs)
                        .color(pal.text_muted),
                ),
        );
    }

    let list_scroll = col()
        .key("sidebar-project-menu-scroll")
        .w_full()
        .max_h(340.0)
        .min_h(0.0)
        .child(list)
        .scroll(ScrollSpec::default())
        .scroll_bar(&theme.kit);

    let mut card = col()
        .key("sidebar-project-menu")
        .role("menu")
        .label("Filter by project")
        .w(264.0)
        .radius(radii::XL)
        .fill(pal.surface_overlay)
        .border(1.0, pal.border)
        .border_layout()
        .clip_rounded(radii::XL)
        .child(search_row)
        .child(list_scroll);

    for sh in dialog_shadows(theme.mode) {
        card = card.box_shadow(sh);
    }

    let left = (state.sidebar_pane.width() - 78.0).clamp(10.0, 480.0);
    let top = layout::TITLEBAR_HEIGHT + 42.0;

    Some(
        el().key("sidebar-project-menu-layer")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .child(
                el().key("sidebar-project-menu-scrim")
                    .absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .on_background_press(|s: &mut UiState| {
                        s.dispatch(UiAction::CloseProjectFilterMenu);
                    }),
            )
            .child(card.absolute(left, top)),
    )
}

/// Crisp blue circular checkmark badge pinned at bottom-right of the selected item's icon,
/// matching real T3 Code's project filter popover.
fn selected_check_badge(theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    row()
        .absolute(9.0, 9.0)
        .size(11.0, 11.0)
        .center()
        .radius(radii::FULL)
        .fill(pal.accent)
        .child(icon(&icons::CHECK, 7.5).color(pal.accent_fg))
}
