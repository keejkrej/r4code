//! Context strip below the composer (shown on draft/new threads or when picking a branch):
//! Host/Environment, Workspace Mode (Local / Worktree), and scrollable Branch picker
//! with inline branch search & custom `+ Create branch` / `+ Create worktree` name input.

use std::cell::RefCell;

use rune::{Color, Cursor, El, Key, KeyEvent, ScrollSpec, col, el, icon, row, text};
use rune_kit::ScrollBar;

use crate::ui::state::{SettingsCategory, UiAction, UiState, WorkspaceEnvMode};
use crate::ui::theme::{ResolvedTheme, dialog_shadows, icons, radii};

thread_local! {
    /// Inline filter / new-branch name input for the branch picker popover.
    static BRANCH_FILTER_INPUT: RefCell<String> = const { RefCell::new(String::new()) };
}

fn current_branch_filter() -> String {
    BRANCH_FILTER_INPUT.with(|b| b.borrow().clone())
}

fn clear_branch_filter() {
    BRANCH_FILTER_INPUT.with(|b| b.borrow_mut().clear());
}

/// Render the compact context strip beneath the composer card.
pub fn branch_toolbar_view(state: &UiState, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;
    let c = &state.composer;

    let env_icon = match c.env_mode {
        WorkspaceEnvMode::Local => &icons::FOLDER,
        WorkspaceEnvMode::NewWorktree => &icons::FOLDER_GIT_2,
        WorkspaceEnvMode::PreviousWorktree => &icons::HISTORY,
    };

    let next_env = match c.env_mode {
        WorkspaceEnvMode::Local => WorkspaceEnvMode::NewWorktree,
        WorkspaceEnvMode::NewWorktree => WorkspaceEnvMode::PreviousWorktree,
        WorkspaceEnvMode::PreviousWorktree => WorkspaceEnvMode::Local,
    };

    let show_host_chip = state.environments.len() > 1
        || state.environments.first().is_some_and(|e| !e.is_local);

    let mut left_controls = row().gap(8.0).items_center();
    if show_host_chip {
        left_controls = left_controls.child(
            row()
                .key("bt-host")
                .h(22.0)
                .px(6.0)
                .gap(5.0)
                .items_center()
                .radius(radii::SM)
                .hover(p.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .label("Environment / Host")
                .help("Environment / Host (Ctrl+Shift+H)")
                .on_press(|s: &mut UiState| {
                    s.dispatch(UiAction::OpenSettings(SettingsCategory::Environments));
                })
                .child(icon(&icons::LAPTOP, 12.0).color(p.icon_muted))
                .child(
                    text(&c.environment_label)
                        .font(ty.t2xs_medium)
                        .color(p.text_muted),
                ),
        );
    }

    left_controls = left_controls
        .child(
            row()
                .key("bt-env-mode")
                .h(22.0)
                .px(6.0)
                .gap(5.0)
                .items_center()
                .radius(radii::SM)
                .hover(p.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .label("Workspace mode")
                .help("Workspace mode (Ctrl+Shift+X)")
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::SetWorkspaceEnvMode(next_env));
                })
                .child(icon(env_icon, 12.0).color(p.icon_muted))
                .child(
                    text(c.env_mode.label())
                        .font(ty.t2xs_medium)
                        .color(p.text_muted),
                ),
        )
        .child(
            row()
                .key("bt-branch")
                .h(22.0)
                .px(6.0)
                .gap(5.0)
                .items_center()
                .radius(radii::SM)
                .fill(if c.branch_picker_open {
                    p.sidebar_row_active
                } else {
                    Color::TRANSPARENT
                })
                .hover(p.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .label("Select branch")
                .help("Select branch (Ctrl+Shift+G)")
                .on_press(|s: &mut UiState| {
                    clear_branch_filter();
                    s.dispatch(UiAction::ToggleBranchPicker);
                })
                .child(icon(&icons::GIT_BRANCH, 12.0).color(p.icon_muted))
                .child(text(&c.branch).font(ty.t2xs_medium).color(p.text_muted))
                .child(icon(&icons::CHEVRON_DOWN, 11.0).color(p.icon_muted)),
        );

    let strip = row()
        .key("composer-branch-toolbar")
        .w_full()
        .px(4.0)
        .pt(6.0)
        .gap(8.0)
        .items_center()
        .justify_between()
        .child(left_controls);

    let mut root = col().w_full().gap(4.0).child(strip);

    if c.branch_picker_open {
        let raw_filter = current_branch_filter();
        let trimmed_filter = raw_filter.trim().to_string();
        let filter_lower = trimmed_filter.to_ascii_lowercase();

        let filtered_branches: Vec<&String> = c
            .available_branches
            .iter()
            .filter(|b| {
                filter_lower.is_empty() || b.to_ascii_lowercase().contains(&filter_lower)
            })
            .collect();

        let fallback_branch = format!("feat/thread-{}", state.threads.len() + 1);
        let create_name = if trimmed_filter.is_empty() {
            fallback_branch.clone()
        } else {
            trimmed_filter.replace(' ', "-")
        };

        // Focusable inline filter / new-branch name input.
        let mut filter_box = row()
            .key("branch-filter-input")
            .w_full()
            .h(28.0)
            .px(8.0)
            .gap(6.0)
            .items_center()
            .justify_between()
            .radius(radii::MD)
            .fill(p.surface_raised)
            .border(1.0, p.border)
            .border_layout()
            .tab_index(0)
            .focus_ring(1.5, 1.0, p.accent)
            .cursor(Cursor::Text)
            .label("Filter or enter new branch name")
            .on_key({
                let first_match = filtered_branches.first().map(|s| (*s).clone());
                let create_default = create_name.clone();
                move |s: &mut UiState, ev: &KeyEvent, _| match &ev.key {
                    Key::Text(ch) if !ev.mods.cmd && !ev.mods.alt => {
                        let clean: String = ch
                            .chars()
                            .filter(|c| !c.is_control() && *c != '\n' && *c != '\r')
                            .collect();
                        if !clean.is_empty() {
                            BRANCH_FILTER_INPUT.with(|b| b.borrow_mut().push_str(&clean));
                            return true;
                        }
                        false
                    }
                    Key::Backspace => {
                        BRANCH_FILTER_INPUT.with(|b| {
                            b.borrow_mut().pop();
                        });
                        true
                    }
                    Key::Escape => {
                        if !current_branch_filter().is_empty() {
                            clear_branch_filter();
                        } else {
                            s.dispatch(UiAction::ToggleBranchPicker);
                        }
                        true
                    }
                    Key::Enter => {
                        let typed = current_branch_filter().trim().to_string();
                        clear_branch_filter();
                        if !typed.is_empty()
                            && !s.composer.available_branches.iter().any(|b| b == &typed)
                        {
                            s.dispatch(UiAction::CreateBranch {
                                name: typed.replace(' ', "-"),
                                worktree: false,
                            });
                        } else if let Some(b) = &first_match {
                            s.dispatch(UiAction::SelectBranch(b.clone()));
                        } else {
                            s.dispatch(UiAction::CreateBranch {
                                name: create_default.clone(),
                                worktree: false,
                            });
                        }
                        true
                    }
                    _ => false,
                }
            })
            .child(
                row()
                    .gap(6.0)
                    .items_center()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .child(icon(&icons::SEARCH, 12.0).color(p.icon_muted))
                    .child(
                        text(if raw_filter.is_empty() {
                            "Filter or create branch…"
                        } else {
                            &raw_filter
                        })
                        .font(ty.xs)
                        .color(if raw_filter.is_empty() {
                            p.icon_muted
                        } else {
                            p.text
                        })
                        .truncate(),
                    ),
            );

        if !raw_filter.is_empty() {
            filter_box = filter_box.child(
                row()
                    .key("branch-filter-clear")
                    .size(18.0, 18.0)
                    .center()
                    .radius(radii::SM)
                    .hover(p.sidebar_row_hover)
                    .cursor(Cursor::Pointer)
                    .label("Clear branch filter")
                    .on_press(|_s: &mut UiState| clear_branch_filter())
                    .child(icon(&icons::X, 10.5).color(p.icon_muted)),
            );
        }

        let mut branch_rows = col().w_full().gap(2.0);
        if filtered_branches.is_empty() {
            branch_rows = branch_rows.child(
                row()
                    .w_full()
                    .h(26.0)
                    .px(8.0)
                    .items_center()
                    .child(
                        text("No matching branches — press Enter to create")
                            .font(ty.t2xs)
                            .color(p.text_muted),
                    ),
            );
        } else {
            for b in filtered_branches {
                let active = b == &c.branch;
                let b_clone = b.clone();
                branch_rows = branch_rows.child(
                    row()
                        .key(format!("branch-opt-{b}"))
                        .w_full()
                        .h(26.0)
                        .px(8.0)
                        .gap(6.0)
                        .items_center()
                        .justify_between()
                        .radius(radii::SM)
                        .fill(if active {
                            p.sidebar_row_active
                        } else {
                            Color::TRANSPARENT
                        })
                        .hover(p.sidebar_row_hover)
                        .cursor(Cursor::Pointer)
                        .label(format!("Switch to branch {b}"))
                        .on_press(move |s: &mut UiState| {
                            clear_branch_filter();
                            s.dispatch(UiAction::SelectBranch(b_clone.clone()));
                        })
                        .child(
                            row()
                                .gap(6.0)
                                .items_center()
                                .shrink()
                                .min_w(0.0)
                                .child(icon(&icons::GIT_BRANCH, 12.0).color(p.icon_muted))
                                .child(text(b).font(ty.xs).color(p.text).truncate()),
                        )
                        .child(if active {
                            icon(&icons::CHECK, 12.0).color(p.accent)
                        } else {
                            el().size(12.0, 12.0)
                        }),
                );
            }
        }

        let scrollable_branches = col()
            .key("branch-picker-scroll")
            .w_full()
            .max_h(196.0)
            .child(branch_rows)
            .scroll(ScrollSpec::default())
            .scroll_bar(&theme.kit);

        let create_branch_label = if trimmed_filter.is_empty() {
            format!("Create branch ({create_name})")
        } else {
            format!("Create branch \"{create_name}\"")
        };
        let create_wt_label = if trimmed_filter.is_empty() {
            format!("Create worktree ({create_name})")
        } else {
            format!("Create worktree \"{create_name}\"")
        };
        let next_branch_name = create_name.clone();
        let next_wt_name = create_name;

        let mut popover = col()
            .key("branch-picker-popover")
            .w(272.0)
            .padding(6.0)
            .gap(4.0)
            .radius(radii::LG)
            .fill(p.surface_overlay)
            .border(1.0, p.input)
            .border_layout()
            .child(filter_box)
            .child(scrollable_branches)
            .child(
                col()
                    .w_full()
                    .pt(4.0)
                    .gap(2.0)
                    .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
                    .child(
                        row()
                            .key("branch-create-new")
                            .w_full()
                            .h(26.0)
                            .px(8.0)
                            .gap(6.0)
                            .items_center()
                            .radius(radii::SM)
                            .hover(p.sidebar_row_hover)
                            .cursor(Cursor::Pointer)
                            .label(create_branch_label.clone())
                            .on_press(move |s: &mut UiState| {
                                clear_branch_filter();
                                s.dispatch(UiAction::CreateBranch {
                                    name: next_branch_name.clone(),
                                    worktree: false,
                                });
                            })
                            .child(icon(&icons::PLUS, 12.0).color(p.accent))
                            .child(
                                text(create_branch_label)
                                    .font(ty.xs_medium)
                                    .color(p.text)
                                    .truncate(),
                            ),
                    )
                    .child(
                        row()
                            .key("branch-create-worktree")
                            .w_full()
                            .h(26.0)
                            .px(8.0)
                            .gap(6.0)
                            .items_center()
                            .radius(radii::SM)
                            .hover(p.sidebar_row_hover)
                            .cursor(Cursor::Pointer)
                            .label(create_wt_label.clone())
                            .on_press(move |s: &mut UiState| {
                                clear_branch_filter();
                                s.dispatch(UiAction::CreateBranch {
                                    name: next_wt_name.clone(),
                                    worktree: true,
                                });
                            })
                            .child(icon(&icons::FOLDER_GIT_2, 12.0).color(p.accent))
                            .child(
                                text(create_wt_label)
                                    .font(ty.xs_medium)
                                    .color(p.text)
                                    .truncate(),
                            ),
                    ),
            );

        for shadow in dialog_shadows(theme.mode) {
            popover = popover.box_shadow(shadow);
        }

        root = root.child(popover.pin(Some(0.0), None, None, Some(30.0)));
    }

    root
}
