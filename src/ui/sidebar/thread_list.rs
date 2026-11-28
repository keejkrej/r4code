//! Scrollable sidebar thread list supporting both:
//! 1. Default Activity / Inbox flat 3-line card list (Settled drawer pinned in footer)
//! 2. Project-Folder ("Boring") grouping (`[Monogram] Project v` + compact 1-line rows)

use rune::{Color, Cursor, El, ScrollSpec, Span, col, icon, row, spacer, text};
use rune_kit::ScrollBar;

use crate::ui::state::{
    DialogVm, NO_PROJECT_FILTER_ID, ProjectVm, SidebarMode, ThreadVm, UiAction, UiState,
};
use crate::ui::theme::{
    ResolvedTheme, ThemeMode, icons, layout, project_monogram_colors, radii,
};

use super::context_menu::{
    is_folder_showing_all, is_settled_drawer_open, toggle_folder_show_all,
};
use super::thread_row::{folder_thread_row_view, thread_row_view};

const PROJECT_FOLDER_PREVIEW_LIMIT: usize = 6;

/// Render the scrollable center region of the sidebar.
pub fn thread_list_view(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let filtered = state.filtered_threads();

    let mut inner = col()
        .key("sidebar-thread-list-inner")
        .w_full()
        .px(layout::SIDEBAR_PAD)
        .pt(2.0)
        .pb(12.0)
        .gap(4.0);

    if state.projects.is_empty() && state.threads.is_empty() {
        inner = inner.child(empty_sidebar_state(theme));
    } else if filtered.is_empty() && !state.sidebar_search.text.trim().is_empty() {
        inner = inner.child(
            col()
                .key("sidebar-no-search-hits")
                .w_full()
                .py(28.0)
                .px(12.0)
                .center()
                .gap(6.0)
                .child(icon(&icons::SEARCH, 18.0).color(pal.icon_muted))
                .child(
                    text("No matching threads")
                        .font(theme.ty.xs_medium)
                        .color(pal.sidebar_foreground),
                )
                .child(
                    text(format!("Nothing matched \"{}\"", state.sidebar_search.text.trim()))
                        .font(theme.ty.t2xs)
                        .color(pal.sidebar_muted_fg)
                        .wrap(),
                ),
        );
    } else {
        match state.settings.sidebar_mode {
            SidebarMode::Inbox => {
                if filtered.is_empty() && state.sidebar_project_filter.is_some() {
                    inner = inner.child(empty_filtered_state(state, theme));
                } else {
                    inner = render_activity_list(inner, state, &filtered, theme);
                }
            }
            SidebarMode::ProjectFolders => {
                inner = render_project_folders(inner, state, &filtered, theme);
            }
        }
    }

    col()
        .key("sidebar-scroll-host")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            inner
                .key("sidebar-thread-scroll")
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .scroll_bar(&theme.kit),
        )
}

fn empty_sidebar_state(theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    col()
        .key("sidebar-empty-state")
        .w_full()
        .pt(28.0)
        .px(10.0)
        .gap(10.0)
        .items_center()
        .child(
            text("No projects yet")
                .font(theme.ty.xs)
                .color(pal.sidebar_muted_fg),
        )
        .child(
            row()
                .key("sidebar-empty-add-project")
                .role("button")
                .label("Add project")
                .h(28.0)
                .px(10.0)
                .gap(5.0)
                .center()
                .radius(radii::MD)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.sidebar_row_hover)
                .border(1.0, pal.border)
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| {
                    s.dispatch(UiAction::OpenDialog(DialogVm::AddProject {
                        path_input: String::new(),
                        error: None,
                    }));
                })
                .child(icon(&icons::PLUS, 12.0).color(pal.sidebar_foreground.alpha(0.85)))
                .child(
                    text("Add project")
                        .font(theme.ty.xs_medium)
                        .color(pal.sidebar_foreground),
                ),
        )
}

fn empty_filtered_state(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let heading = match state.sidebar_project_filter.as_deref() {
        Some(NO_PROJECT_FILTER_ID) => "No threads without a project".to_string(),
        Some(pid) => state
            .projects
            .iter()
            .find(|p| p.id == pid)
            .map(|p| format!("No threads in {}", p.name))
            .unwrap_or_else(|| "No matching threads".to_string()),
        None => "No threads yet".to_string(),
    };

    col()
        .key("sidebar-empty-filtered-state")
        .w_full()
        .pt(28.0)
        .px(10.0)
        .gap(10.0)
        .items_center()
        .child(
            text(heading)
                .font(theme.ty.xs)
                .color(pal.sidebar_muted_fg)
                .wrap(),
        )
        .child(
            row()
                .key("sidebar-clear-project-filter")
                .role("button")
                .label("Show all projects")
                .h(28.0)
                .px(10.0)
                .gap(5.0)
                .center()
                .radius(radii::MD)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.sidebar_row_hover)
                .border(1.0, pal.border)
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| {
                    s.dispatch(UiAction::SetProjectFilter(None));
                })
                .child(
                    text("Show all projects")
                        .font(theme.ty.xs_medium)
                        .color(pal.sidebar_foreground),
                ),
        )
}

/// Default Activity list matching `t3code-active-chat-dark.png` & `t3code-active-chat-light.png`:
/// flat 3-line cards without verbose `Pinned / Working / Active` section chrome.
fn render_activity_list(
    mut root: El,
    state: &UiState,
    filtered: &[&ThreadVm],
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    let mut jump_counter: usize = 1;

    // Active / non-settled threads (pinned first, then active/working)
    let mut active_threads: Vec<&ThreadVm> = filtered
        .iter()
        .copied()
        .filter(|t| !t.settled)
        .collect();
    active_threads.sort_by_key(|t| !t.pinned);

    for thread in active_threads {
        let jump = if jump_counter <= 9 {
            let n = jump_counter;
            jump_counter += 1;
            Some(n)
        } else {
            None
        };
        root = root.child(thread_row_view(thread, state, theme, jump, true));
    }

    // If user expanded the bottom Settled drawer, show settled threads cleanly at the bottom
    if is_settled_drawer_open() {
        let settled: Vec<&ThreadVm> = filtered.iter().copied().filter(|t| t.settled).collect();
        if !settled.is_empty() {
            root = root.child(
                row()
                    .key("sidebar-settled-expanded-hdr")
                    .w_full()
                    .px(10.0)
                    .pt(8.0)
                    .pb(2.0)
                    .child(
                        text("Settled")
                            .font(theme.ty.t2xs_medium)
                            .color(pal.sidebar_muted_fg),
                    ),
            );
            for thread in settled.iter().take(state.settled_visible_limit) {
                root = root.child(thread_row_view(thread, state, theme, None, true));
            }
            if settled.len() > state.settled_visible_limit {
                let remaining = settled.len() - state.settled_visible_limit;
                root = root.child(
                    row()
                        .key("sidebar-settled-show-more")
                        .role("button")
                        .w_full()
                        .h(26.0)
                        .px(10.0)
                        .center_y()
                        .radius(radii::MD)
                        .hover_fill(pal.sidebar_row_hover)
                        .cursor(Cursor::Pointer)
                        .on_press(|s: &mut UiState| s.settled_visible_limit += 25)
                        .child(
                            text(format!("Show more ({remaining})"))
                                .font(theme.ty.t2xs_medium)
                                .color(pal.sidebar_muted_fg),
                        ),
                );
            }
        }
    }

    root
}

/// Project Folders ("Boring") mode matching `t3code-sidebar-folders.png`:
/// `[Monogram] ProjectName   v` collapsible header + compact single-line rows.
fn render_project_folders(
    mut root: El,
    state: &UiState,
    filtered: &[&ThreadVm],
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    let mut jump_counter: usize = 1;
    let active_filter = state.sidebar_project_filter.as_deref();

    let mut ordered_projects: Vec<&ProjectVm> = match active_filter {
        Some(NO_PROJECT_FILTER_ID) => Vec::new(),
        Some(pid) => state
            .projects
            .iter()
            .filter(|p| !p.archived && p.id == pid)
            .collect(),
        None => state.projects.iter().filter(|p| !p.archived).collect(),
    };
    ordered_projects.sort_by_key(|p| !p.pinned);

    for proj in ordered_projects {
        let proj_threads: Vec<&ThreadVm> = filtered
            .iter()
            .copied()
            .filter(|t| !t.settled && t.project_id.as_deref() == Some(proj.id.as_str()))
            .collect();

        let (mono_bg, mono_fg) = project_monogram_colors(proj.color_hue, theme.mode);
        let pid_toggle = proj.id.clone();

        let folder_header = row()
            .key(format!("sidebar-folder-hdr-{}", proj.id))
            .role("button")
            .label(proj.name.clone())
            .w_full()
            .h(30.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(radii::MD)
            .hover_fill(pal.sidebar_row_hover)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut UiState| {
                s.dispatch(UiAction::ToggleProjectExpanded(pid_toggle.clone()));
            })
            .child(
                row()
                    .size(18.0, 18.0)
                    .center()
                    .radius(radii::SM)
                    .fill(mono_bg)
                    .child(text(proj.monogram.clone()).font(theme.ty.t4xs).color(mono_fg)),
            )
            .child(
                text(proj.name.clone())
                    .font(theme.ty.sm_medium)
                    .color(pal.sidebar_foreground)
                    .truncate()
                    .grow(1.0)
                    .shrink(),
            )
            .child(
                icon(
                    if proj.expanded {
                        &icons::CHEVRON_DOWN
                    } else {
                        &icons::CHEVRON_RIGHT
                    },
                    13.0,
                )
                .color(pal.icon_muted),
            );

        let mut folder_col = col()
            .key(format!("sidebar-folder-{}", proj.id))
            .w_full()
            .pb(6.0)
            .gap(2.0)
            .child(folder_header);

        if proj.expanded {
            let show_all = is_folder_showing_all(&proj.id);
            let cap = if show_all {
                proj_threads.len()
            } else {
                PROJECT_FOLDER_PREVIEW_LIMIT
            };

            for thread in proj_threads.iter().take(cap) {
                let jump = if jump_counter <= 9 {
                    let n = jump_counter;
                    jump_counter += 1;
                    Some(n)
                } else {
                    None
                };
                folder_col =
                    folder_col.child(folder_thread_row_view(thread, state, theme, jump));
            }

            if proj_threads.len() > PROJECT_FOLDER_PREVIEW_LIMIT {
                let pid_more = proj.id.clone();
                let label = if show_all {
                    "Show less".to_string()
                } else {
                    format!(
                        "Show more ({})",
                        proj_threads.len() - PROJECT_FOLDER_PREVIEW_LIMIT
                    )
                };
                folder_col = folder_col.child(
                    row()
                        .key(format!("sidebar-folder-more-{}", proj.id))
                        .role("button")
                        .w_full()
                        .h(24.0)
                        .pl(24.0)
                        .pr(8.0)
                        .center_y()
                        .radius(radii::MD)
                        .hover_fill(pal.sidebar_row_hover)
                        .cursor(Cursor::Pointer)
                        .on_press(move |_: &mut UiState| toggle_folder_show_all(&pid_more))
                        .child(
                            text(label)
                                .font(theme.ty.t2xs_medium)
                                .color(pal.sidebar_muted_fg),
                        ),
                );
            }
        }

        root = root.child(folder_col);
    }

    // Unattached / scratch threads (shown under All projects or No project filter)
    let show_unattached = active_filter.is_none() || active_filter == Some(NO_PROJECT_FILTER_ID);
    let unattached: Vec<&ThreadVm> = if show_unattached {
        filtered
            .iter()
            .copied()
            .filter(|t| !t.settled && t.project_id.is_none())
            .collect()
    } else {
        Vec::new()
    };
    if !unattached.is_empty() {
        let mut scratch_col = col()
            .key("sidebar-folder-scratch")
            .w_full()
            .gap(2.0)
            .child(
                row()
                    .w_full()
                    .h(26.0)
                    .px(8.0)
                    .gap(6.0)
                    .center_y()
                    .child(icon(&icons::MESSAGE_SQUARE_DASHED, 12.0).color(pal.icon_muted))
                    .child(
                        text("Without a project")
                            .font(theme.ty.t2xs_medium)
                            .color(pal.sidebar_muted_fg),
                    )
                    .child(spacer()),
            );
        for thread in unattached {
            scratch_col = scratch_col.child(folder_thread_row_view(thread, state, theme, None));
        }
        root = root.child(scratch_col);
    } else if active_filter == Some(NO_PROJECT_FILTER_ID) {
        root = root.child(empty_filtered_state(state, theme));
    }

    root
}

/// Convert a project `color_hue` (`0..360`) into a balanced, legible monogram fill color.
pub fn project_monogram_color(hue_deg: u16, mode: ThemeMode) -> Color {
    project_monogram_colors(hue_deg, mode).0
}

/// Build case-insensitive search match highlight spans over `haystack`.
pub fn highlight_spans(haystack: &str, needle: &str, bg: Color, fg: Color) -> Vec<Span> {
    let q = needle.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let hay_lower = haystack.to_ascii_lowercase();
    let q_lower = q.to_ascii_lowercase();
    if hay_lower.len() != haystack.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut start = 0usize;
    while let Some(pos) = hay_lower[start..].find(&q_lower) {
        let abs = start + pos;
        let end = abs + q_lower.len();
        out.push(Span::new(abs, end).bg(bg, 2.0).color(fg).bold());
        start = end;
        if start >= hay_lower.len() {
            break;
        }
    }
    out
}
