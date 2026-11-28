//! Compact Floating Thread Details Card (`280px`, `r: 14px`) matching real `t3code` 1:1.
//! Renders the 6 crisp single-line rows split by 1 subtle divider, with lightweight inline
//! expanders on click for project scripts and branch selection.

use std::cell::Cell;

use rune::{Color, Cursor, Cx, El, Shadow, col, el, icon, row, spacer, text};

use crate::ui::state::{
    DialogVm, DiffScope, ProjectScriptVm, RightPanelTabKind, ToastKind, UiAction, UiState,
};
use crate::ui::theme::{
    ResolvedTheme, ThemeMode, icons, layout, radii, rgb, rgba, running_terminal_indicator,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum DetailsDrawer {
    None,
    Scripts,
    Branches,
}

thread_local! {
    static OPEN_DRAWER: Cell<DetailsDrawer> = const { Cell::new(DetailsDrawer::None) };
}

fn toggle_drawer(target: DetailsDrawer) {
    OPEN_DRAWER.with(|c| {
        if c.get() == target {
            c.set(DetailsDrawer::None);
        } else {
            c.set(target);
        }
    });
}

fn current_drawer() -> DetailsDrawer {
    OPEN_DRAWER.with(Cell::get)
}

/// Render the compact floating Thread Details card (`280px` wide, `r: 14px`, ~`231px` tall).
pub fn thread_details_view(state: &UiState, theme: &ResolvedTheme, _cx: &mut Cx<UiState>) -> El {
    if !state.thread_details_open {
        return el().key("thread-details-closed").size(0.0, 0.0);
    }

    let pal = &theme.palette;
    let diff = &theme.diff;
    let details = &state.thread_details;
    let open_drawer = current_drawer();

    let card_bg = match theme.mode {
        ThemeMode::Dark => rgb(0x0d0d0f),
        ThemeMode::Light => pal.surface,
    };
    let card_shadow = match theme.mode {
        ThemeMode::Dark => Shadow {
            x: 0.0,
            y: 12.0,
            blur: 32.0,
            spread: -12.0,
            color: rgba(0, 0, 0, 0.72),
            inset: false,
        },
        ThemeMode::Light => Shadow {
            x: 0.0,
            y: 8.0,
            blur: 24.0,
            spread: -8.0,
            color: rgba(0, 0, 0, 0.14),
            inset: false,
        },
    };

    let env_label = state
        .active_thread()
        .and_then(|t| t.environment_label.clone())
        .unwrap_or_else(|| state.composer.environment_label.clone());
    let workspace_path = state
        .active_thread()
        .and_then(|t| t.worktree_path.as_deref())
        .unwrap_or(details.workspace_path.as_str())
        .to_string();

    let scripts: &[ProjectScriptVm] = if !details.scripts.is_empty() {
        &details.scripts
    } else if let Some(proj) = state.active_project() {
        &proj.scripts
    } else {
        &[]
    };
    let primary_script = scripts.first();

    // Row 1: [server] Local  ...  [folder]
    let ws_copy = workspace_path.clone();
    let row_local = row()
        .key("td-row-local")
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(radii::LG)
        .hover_fill(pal.toolbar_control_hover)
        .cursor(Cursor::Pointer)
        .on_press_tx(move |s: &mut UiState, tx| {
            if !ws_copy.is_empty() {
                tx.copy(ws_copy.clone());
                s.notify(ToastKind::Info, format!("Copied {ws_copy}"));
            }
        })
        .child(icon(&icons::SERVER, 15.0).color(pal.icon_muted))
        .child(
            text(env_label)
                .font(theme.ty.xs_medium)
                .color(pal.text_muted)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            row()
                .key("td-open-folder-btn")
                .label("Open workspace files")
                .size(24.0, 24.0)
                .center()
                .radius(radii::SM)
                .hover_fill(pal.accent_surface)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| {
                    s.dispatch(UiAction::OpenRightPanelTab {
                        kind: RightPanelTabKind::Files,
                        title: "Files".to_string(),
                        target_ref: None,
                    });
                })
                .child(icon(&icons::FOLDER, 14.0).color(pal.icon_muted)),
        );

    // Row 2: [external-link] Open in editor  ...  [chevron-down]
    let row_editor = row()
        .key("td-row-editor")
        .label(format!("Open in {}", details.favorite_editor))
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(radii::LG)
        .hover_fill(pal.toolbar_control_hover)
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut UiState| s.dispatch(UiAction::OpenInFavoriteEditor))
        .child(icon(&icons::EXTERNAL_LINK, 15.0).color(pal.icon_muted))
        .child(
            text("Open in editor")
                .font(theme.ty.xs_medium)
                .color(pal.text_muted)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(icon(&icons::CHEVRON_DOWN, 13.0).color(pal.icon_muted));

    // Row 3: [flask-conical] Test (primary script)  ...  [chevron-down]
    let script_label = primary_script
        .map(|sc| sc.name.clone())
        .unwrap_or_else(|| "Scripts".to_string());
    let script_running = primary_script.is_some_and(|sc| sc.running);
    let primary_script_id = primary_script.map(|sc| sc.id.clone());

    let mut row_script = row()
        .key("td-row-script")
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(radii::LG)
        .hover_fill(pal.toolbar_control_hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut UiState| {
            if let Some(id) = primary_script_id.clone() {
                if script_running {
                    s.dispatch(UiAction::StopProjectScript(id));
                } else {
                    s.dispatch(UiAction::RunProjectScript(id));
                }
            } else {
                toggle_drawer(DetailsDrawer::Scripts);
            }
        })
        .child(
            icon(&icons::FLASK_CONICAL, 15.0).color(if script_running {
                running_terminal_indicator(theme.mode)
            } else {
                pal.text
            }),
        )
        .child(
            text(script_label)
                .font(theme.ty.xs_medium)
                .color(pal.text)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        );

    if script_running {
        row_script = row_script.child(
            el().size(6.0, 6.0)
                .radius(radii::FULL)
                .fill(running_terminal_indicator(theme.mode)),
        );
    }

    row_script = row_script.child(
        row()
            .key("td-scripts-expand")
            .label("Show project scripts")
            .size(22.0, 22.0)
            .center()
            .radius(radii::SM)
            .hover_fill(pal.accent_surface)
            .cursor(Cursor::Pointer)
            .on_press(|_s: &mut UiState| toggle_drawer(DetailsDrawer::Scripts))
            .child(
                icon(
                    if open_drawer == DetailsDrawer::Scripts {
                        &icons::CHEVRON_UP
                    } else {
                        &icons::CHEVRON_DOWN
                    },
                    13.0,
                )
                .color(pal.icon_muted),
            ),
    );

    // Subtle divider between workspace rows and git rows.
    let divider = col()
        .w_full()
        .py(4.0)
        .px(4.0)
        .child(el().h(1.0).w_full().fill(pal.border));

    // Row 4: [git-branch] feat/sidebar-resize  ...  [chevron-down]
    let branch_label = if details.branch.is_empty() {
        state.composer.branch.clone()
    } else {
        details.branch.clone()
    };
    let row_branch = row()
        .key("td-row-branch")
        .label(format!("Switch branch ({branch_label})"))
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(radii::LG)
        .hover_fill(pal.toolbar_control_hover)
        .cursor(Cursor::Pointer)
        .on_press(|_s: &mut UiState| toggle_drawer(DetailsDrawer::Branches))
        .child(icon(&icons::GIT_BRANCH, 15.0).color(pal.icon_muted))
        .child(
            text(branch_label.clone())
                .font(theme.ty.xs_medium)
                .color(pal.text_muted)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            icon(
                if open_drawer == DetailsDrawer::Branches {
                    &icons::CHEVRON_UP
                } else {
                    &icons::CHEVRON_DOWN
                },
                13.0,
            )
            .color(pal.icon_muted),
        );

    // Row 5: [github] Commit, push & PR  ...  [chevron-down]
    let row_commit = row()
        .key("td-row-commit")
        .label("Commit, push and PR")
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(radii::LG)
        .hover_fill(pal.toolbar_control_hover)
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut UiState| {
            s.dispatch(UiAction::OpenDialog(DialogVm::Commit {
                message: String::new(),
                push_after: false,
                create_pr_after: false,
            }));
        })
        .child(icon(&icons::GITHUB, 15.0).color(pal.text))
        .child(
            text("Commit, push & PR")
                .font(theme.ty.xs_medium)
                .color(pal.text)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(icon(&icons::CHEVRON_DOWN, 13.0).color(pal.icon_muted));

    // Row 6: [diff] Changes Uncommitted (or vs main)  ...  +17 -4
    let changes_sub = match state.diff_scope {
        DiffScope::WorkingTree => "Uncommitted".to_string(),
        DiffScope::BranchRange => format!(
            "vs {}",
            state
                .active_project()
                .map(|p| p.default_branch.as_str())
                .unwrap_or("main")
        ),
        DiffScope::Checkpoint => "Checkpoint".to_string(),
        DiffScope::ToolCall => "Tool call".to_string(),
    };
    let (add_count, del_count) = if details.git_additions > 0 || details.git_deletions > 0 {
        (details.git_additions, details.git_deletions)
    } else {
        (
            state.diff_files.iter().map(|f| f.additions).sum(),
            state.diff_files.iter().map(|f| f.deletions).sum(),
        )
    };

    let row_changes = row()
        .key("td-row-changes")
        .label("Open diff panel")
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(radii::LG)
        .hover_fill(pal.toolbar_control_hover)
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut UiState| {
            s.dispatch(UiAction::OpenRightPanelTab {
                kind: RightPanelTabKind::Changes,
                title: "Diff".to_string(),
                target_ref: None,
            });
        })
        .child(icon(&icons::DIFF, 15.0).color(pal.text))
        .child(
            row()
                .gap(6.0)
                .center_y()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text("Changes")
                        .font(theme.ty.xs_medium)
                        .color(pal.text)
                        .nowrap(),
                )
                .child(
                    text(changes_sub)
                        .font(theme.ty.xs)
                        .color(pal.text_muted)
                        .truncate()
                        .min_w(0.0),
                ),
        )
        .child(
            row()
                .gap(5.0)
                .center_y()
                .child(if add_count > 0 {
                    text(format!("+{add_count}"))
                        .font(theme.ty.tnum_xs)
                        .color(diff.add_fg)
                        .nowrap()
                } else {
                    el().w(0.0)
                })
                .child(if del_count > 0 {
                    text(format!("-{del_count}"))
                        .font(theme.ty.tnum_xs)
                        .color(diff.del_fg)
                        .nowrap()
                } else {
                    el().w(0.0)
                }),
        );

    let mut card = col()
        .key("td-floating-card")
        .w(layout::THREAD_DETAILS_W)
        .h_fit()
        .padding(6.0)
        .gap(1.0)
        .fill(card_bg)
        .radius(layout::THREAD_DETAILS_CARD_RADIUS)
        .border(1.0, pal.border)
        .border_layout()
        .box_shadow(card_shadow)
        .child(row_local)
        .child(row_editor)
        .child(row_script);

    if open_drawer == DetailsDrawer::Scripts {
        card = card.child(inline_scripts_list(scripts, theme));
    }

    card = card.child(divider).child(row_branch);

    if open_drawer == DetailsDrawer::Branches {
        card = card.child(inline_branches_list(state, &branch_label, theme));
    }

    card = card.child(row_commit).child(row_changes);

    col()
        .key("thread-details-panel")
        .w(layout::THREAD_DETAILS_W)
        .h_fit()
        .child(card)
}

fn inline_scripts_list(scripts: &[ProjectScriptVm], theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let mut list = col()
        .key("td-inline-scripts")
        .w_full()
        .px(6.0)
        .py(4.0)
        .gap(2.0)
        .radius(radii::MD)
        .fill(pal.canvas);

    if scripts.is_empty() {
        return list.child(
            text("No scripts in t3.json")
                .font(theme.ty.t2xs)
                .color(pal.text_muted),
        );
    }

    for sc in scripts {
        let id = sc.id.clone();
        let running = sc.running;
        list = list.child(
            row()
                .key(format!("td-sc-{}", sc.id))
                .label(if running {
                    format!("Stop {}", sc.name)
                } else {
                    format!("Run {}", sc.name)
                })
                .w_full()
                .h(26.0)
                .px(6.0)
                .gap(6.0)
                .center_y()
                .radius(radii::SM)
                .hover_fill(pal.toolbar_control_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    if running {
                        s.dispatch(UiAction::StopProjectScript(id.clone()));
                    } else {
                        s.dispatch(UiAction::RunProjectScript(id.clone()));
                    }
                })
                .child(
                    icon(
                        if running { &icons::SQUARE } else { &icons::PLAY },
                        11.0,
                    )
                    .color(if running {
                        pal.error_fg
                    } else {
                        pal.icon_muted
                    }),
                )
                .child(
                    text(sc.name.clone())
                        .font(theme.ty.t2xs_medium)
                        .color(pal.text)
                        .nowrap(),
                )
                .child(spacer())
                .child(
                    text(sc.command.clone())
                        .font(theme.ty.t3xs)
                        .color(pal.text_muted)
                        .truncate()
                        .max_w(130.0),
                ),
        );
    }
    list
}

fn inline_branches_list(state: &UiState, active_branch: &str, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let mut list = col()
        .key("td-inline-branches")
        .w_full()
        .px(6.0)
        .py(4.0)
        .gap(2.0)
        .radius(radii::MD)
        .fill(pal.canvas);

    let branches: Vec<String> = if state.composer.available_branches.is_empty() {
        vec![active_branch.to_string()]
    } else {
        state.composer.available_branches.clone()
    };

    for br in branches.iter().take(8) {
        let is_active = br == active_branch;
        let target = br.clone();
        list = list.child(
            row()
                .key(format!("td-br-{br}"))
                .label(format!("Checkout branch {br}"))
                .w_full()
                .h(26.0)
                .px(6.0)
                .gap(6.0)
                .center_y()
                .radius(radii::SM)
                .fill(if is_active {
                    pal.surface
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.toolbar_control_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::SelectBranch(target.clone()));
                    toggle_drawer(DetailsDrawer::Branches);
                })
                .child(icon(&icons::GIT_BRANCH, 11.5).color(pal.icon_muted))
                .child(
                    text(br.clone())
                        .font(if is_active {
                            theme.ty.t2xs_medium
                        } else {
                            theme.ty.t2xs
                        })
                        .color(if is_active { pal.text } else { pal.text_muted })
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(if is_active {
                    icon(&icons::CHECK, 11.5).color(pal.accent)
                } else {
                    el().w(0.0)
                }),
        );
    }
    list
}
