//! Diff Inspector (`Mod+D`) matching `t3code-diff-and-details.png` 1:1:
//! single compact toolbar (`Changes v vs main v` left; `+17 -4`, refresh, collapse/expand,
//! stacked/split, wrap, hide-tests right), full-width collapsible file accordion rows
//! expanding inline into syntax-highlighted unified or split diff hunks.

use rune::{
    Align, Color, Cursor, Cx, El, Key, KeyEvent, ScrollSpec, Span, col, el, icon, rich, row,
    spacer, text,
};
use rune_kit::ScrollBar;
use rune_kit::syntax::{SyntaxTheme, highlight, lang_for_path};

use crate::ui::state::{
    ComposerAttachmentKind, ComposerAttachmentVm, DialogVm, DiffFileStatus, DiffFileVm,
    DiffHunkVm, DiffLayoutMode, DiffLineKind, DiffLineVm, DiffScope, ToastKind, UiAction, UiState,
};
use crate::ui::theme::{DiffPalette, ResolvedTheme, icons, radii};

/// Render the Right Panel Diff Inspector tab body.
pub fn diff_panel_view(state: &UiState, theme: &ResolvedTheme, _cx: &mut Cx<UiState>) -> El {
    let pal = &theme.palette;

    let visible_files: Vec<&DiffFileVm> = state
        .diff_files
        .iter()
        .filter(|f| !(state.diff_hide_tests && f.is_test_file))
        .collect();

    let total_add: u32 = visible_files.iter().map(|f| f.additions).sum();
    let total_del: u32 = visible_files.iter().map(|f| f.deletions).sum();
    let all_collapsed = !visible_files.is_empty() && visible_files.iter().all(|f| f.collapsed);

    let toolbar = diff_toolbar(state, total_add, total_del, all_collapsed, theme);
    let syntax_theme = SyntaxTheme::from_kit(&theme.kit);
    let diff_list = diff_files_scroll(&visible_files, state, &syntax_theme, theme);

    let mut root = col()
        .key("diff-panel")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .w_full()
        .h_full()
        .fill(pal.canvas)
        .on_key(|s: &mut UiState, ev: &KeyEvent, _tx| {
            if matches!(ev.key, Key::Escape) && s.diff_scope_menu_open {
                s.diff_scope_menu_open = false;
                true
            } else {
                false
            }
        })
        .child(toolbar);

    if state.diff_scope_menu_open {
        root = root.child(scope_picker_strip(state.diff_scope, theme));
    }

    root.child(diff_list)
}

fn scope_label(scope: DiffScope) -> &'static str {
    match scope {
        DiffScope::WorkingTree => "Changes",
        DiffScope::BranchRange => "Branch",
        DiffScope::Checkpoint => "Checkpoint",
        DiffScope::ToolCall => "Tool call",
    }
}

fn diff_toolbar(
    state: &UiState,
    total_add: u32,
    total_del: u32,
    all_collapsed: bool,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    let diff = &theme.diff;

    let base_branch = state
        .active_project()
        .map(|p| p.default_branch.as_str())
        .unwrap_or("main");
    let current_scope = state.diff_scope;
    let collapse_target = !all_collapsed;

    let left_scope = row()
        .key("diff-scope-controls")
        .gap(6.0)
        .center_y()
        .child(
            row()
                .key("diff-scope-trigger")
                .label("Select diff scope")
                .h(26.0)
                .px(6.0)
                .gap(4.0)
                .center_y()
                .radius(radii::MD)
                .hover_fill(pal.toolbar_control_hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| {
                    s.diff_scope_menu_open = !s.diff_scope_menu_open;
                })
                .child(
                    text(scope_label(current_scope))
                        .font(theme.ty.xs_medium)
                        .color(pal.text)
                        .nowrap(),
                )
                .child(icon(&icons::CHEVRON_DOWN, 12.0).color(pal.icon_muted)),
        )
        .child(
            text("vs")
                .font(theme.ty.xs)
                .color(pal.text_muted)
                .nowrap(),
        )
        .child(
            row()
                .key("diff-base-trigger")
                .label(format!("Compare against {base_branch}"))
                .h(26.0)
                .px(6.0)
                .gap(4.0)
                .center_y()
                .radius(radii::MD)
                .hover_fill(pal.toolbar_control_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    let next = if current_scope == DiffScope::WorkingTree {
                        DiffScope::BranchRange
                    } else {
                        DiffScope::WorkingTree
                    };
                    s.dispatch(UiAction::SetDiffScope(next));
                })
                .child(
                    text(base_branch)
                        .font(theme.ty.xs_medium)
                        .color(pal.text)
                        .nowrap(),
                )
                .child(icon(&icons::CHEVRON_DOWN, 12.0).color(pal.icon_muted)),
        );

    let layout_seg = row()
        .key("diff-layout-seg")
        .h(26.0)
        .padding(2.0)
        .gap(2.0)
        .radius(radii::MD)
        .fill(pal.surface)
        .border(1.0, pal.border)
        .border_layout()
        .child(layout_icon_btn(
            "diff-lay-stacked",
            &icons::ROWS_3,
            "Stacked unified diff",
            state.diff_layout == DiffLayoutMode::Stacked,
            DiffLayoutMode::Stacked,
            theme,
        ))
        .child(layout_icon_btn(
            "diff-lay-split",
            &icons::COLUMNS_2,
            "Side-by-side split diff",
            state.diff_layout == DiffLayoutMode::Split,
            DiffLayoutMode::Split,
            theme,
        ));

    let right_controls = row()
        .key("diff-right-controls")
        .gap(4.0)
        .center_y()
        .child(
            row()
                .gap(4.0)
                .pr(4.0)
                .center_y()
                .child(if total_add > 0 {
                    text(format!("+{total_add}"))
                        .font(theme.ty.tnum_xs)
                        .color(diff.add_fg)
                        .nowrap()
                } else {
                    el().w(0.0)
                })
                .child(if total_del > 0 {
                    text(format!("-{total_del}"))
                        .font(theme.ty.tnum_xs)
                        .color(diff.del_fg)
                        .nowrap()
                } else {
                    el().w(0.0)
                }),
        )
        .child(toggle_icon_btn(
            "diff-refresh",
            &icons::REFRESH_CW,
            "Refresh diff",
            false,
            theme,
            move |s| s.dispatch(UiAction::SetDiffScope(current_scope)),
        ))
        .child(toggle_icon_btn(
            "diff-toggle-collapse-all",
            if all_collapsed {
                &icons::CHEVRONS_UP_DOWN
            } else {
                &icons::CHEVRONS_DOWN_UP
            },
            if all_collapsed {
                "Expand all files"
            } else {
                "Collapse all files"
            },
            all_collapsed,
            theme,
            move |s| s.dispatch(UiAction::CollapseAllDiffFiles(collapse_target)),
        ))
        .child(layout_seg)
        .child(toggle_icon_btn(
            "diff-toggle-wrap",
            &icons::WRAP_TEXT,
            "Wrap lines",
            state.diff_wrap,
            theme,
            |s| s.dispatch(UiAction::ToggleDiffWrap),
        ))
        .child(toggle_icon_btn(
            "diff-toggle-tests",
            &icons::FLASK_CONICAL_OFF,
            "Hide test files",
            state.diff_hide_tests,
            theme,
            |s| s.dispatch(UiAction::ToggleDiffHideTests),
        ));

    row()
        .key("diff-toolbar")
        .w_full()
        .h(38.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(pal.canvas)
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border)
        .border_layout()
        .child(left_scope)
        .child(spacer())
        .child(right_controls)
}

fn scope_picker_strip(active: DiffScope, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let items = [
        ("Working tree", DiffScope::WorkingTree),
        ("Branch vs base", DiffScope::BranchRange),
        ("Turn checkpoint", DiffScope::Checkpoint),
        ("Tool call", DiffScope::ToolCall),
    ];

    let mut strip = row()
        .key("diff-scope-picker")
        .w_full()
        .px(12.0)
        .py(6.0)
        .gap(6.0)
        .center_y()
        .fill(pal.surface)
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border)
        .border_layout();

    for (label, scope) in items {
        let is_active = scope == active;
        strip = strip.child(
            row()
                .key(format!("diff-scope-opt-{label}"))
                .h(22.0)
                .px(8.0)
                .center()
                .radius(radii::SM)
                .fill(if is_active {
                    pal.toolbar_control_hover
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.toolbar_control_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::SetDiffScope(scope));
                })
                .child(
                    text(label)
                        .font(if is_active {
                            theme.ty.t2xs_medium
                        } else {
                            theme.ty.t2xs
                        })
                        .color(if is_active { pal.text } else { pal.text_muted })
                        .nowrap(),
                ),
        );
    }

    strip
}

fn layout_icon_btn(
    key: &'static str,
    ic: &'static rune::Icon,
    label: &'static str,
    active: bool,
    mode: DiffLayoutMode,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    row()
        .key(key)
        .label(label)
        .size(22.0, 20.0)
        .center()
        .radius(radii::SM)
        .fill(if active {
            pal.toolbar_control_hover
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(pal.toolbar_control_hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut UiState| s.dispatch(UiAction::SetDiffLayout(mode)))
        .child(icon(ic, 13.0).color(if active { pal.text } else { pal.icon_muted }))
}

fn toggle_icon_btn(
    key: &'static str,
    ic: &'static rune::Icon,
    label: &'static str,
    active: bool,
    theme: &ResolvedTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    let pal = &theme.palette;
    row()
        .key(key)
        .label(label)
        .size(24.0, 24.0)
        .center()
        .radius(radii::SM)
        .fill(if active {
            pal.surface
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(pal.toolbar_control_hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(icon(ic, 13.5).color(if active { pal.text } else { pal.icon_muted }))
}

fn diff_files_scroll(
    files: &[&DiffFileVm],
    state: &UiState,
    syntax_theme: &SyntaxTheme,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;

    if files.is_empty() {
        return col()
            .key("diff-empty")
            .grow(1.0)
            .min_h(0.0)
            .min_w(0.0)
            .center()
            .gap(8.0)
            .padding(24.0)
            .child(icon(&icons::DIFF, 22.0).color(pal.icon_muted))
            .child(
                text("No changes")
                    .font(theme.ty.sm_medium)
                    .color(pal.text),
            )
            .child(
                text("Working tree changes and turn diffs will appear here.")
                    .font(theme.ty.xs)
                    .color(pal.text_muted),
            );
    }

    let mut stack = col()
        .key("diff-cards-stack")
        .w_full()
        .py(6.0)
        .gap(2.0);

    for file in files {
        stack = stack.child(diff_file_accordion(file, state, syntax_theme, theme));
    }

    col()
        .key("diff-content-scroll")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .w_full()
        .scroll(ScrollSpec::default())
        .child(stack)
        .scroll_bar(&theme.kit)
}

fn diff_file_accordion(
    file: &DiffFileVm,
    state: &UiState,
    syntax_theme: &SyntaxTheme,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    let diff = &theme.diff;
    let status_color = diff_status_color(file.status, diff, pal);
    let path_toggle = file.path.clone();
    let path_copy = file.path.clone();
    let path_open = file.path.clone();
    let path_stage = file.path.clone();
    let path_discard = file.path.clone();
    let path_comment = file.path.clone();

    let display_path = match &file.old_path {
        Some(old) => format!("{old} → {}", file.path),
        None => file.path.clone(),
    };

    let mut header = row()
        .key(format!("diff-hdr-{}", file.path))
        .w_full()
        .min_h(34.0)
        .px(12.0)
        .py(4.0)
        .gap(8.0)
        .center_y()
        .hover_fill(pal.toolbar_control_hover)
        .child(
            row()
                .key(format!("diff-collapse-{}", file.path))
                .label(format!("Toggle diff for {}", file.path))
                .gap(8.0)
                .center_y()
                .grow(1.0)
                .min_w(0.0)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::ToggleDiffFileCollapsed(path_toggle.clone()));
                })
                .child(
                    icon(
                        if file.collapsed {
                            &icons::CHEVRON_RIGHT
                        } else {
                            &icons::CHEVRON_DOWN
                        },
                        13.0,
                    )
                    .color(pal.icon_muted),
                )
                .child(icon(&icons::CIRCLE_DOT, 14.0).color(status_color))
                .child(
                    text(display_path)
                        .font(theme.ty.xs_medium)
                        .color(pal.text)
                        .truncate_middle()
                        .grow(1.0)
                        .min_w(0.0),
                ),
        );

    if !file.collapsed {
        header = header.child(
            row()
                .gap(2.0)
                .center_y()
                .child(
                    row()
                        .key(format!("diff-stage-{}", file.path))
                        .label(if file.staged { "Unstage file" } else { "Stage file" })
                        .h(20.0)
                        .px(6.0)
                        .center()
                        .radius(radii::SM)
                        .fill(if file.staged {
                            diff.add_line_bg
                        } else {
                            Color::TRANSPARENT
                        })
                        .hover_fill(pal.toolbar_control_hover)
                        .cursor(Cursor::Pointer)
                        .on_press(move |s: &mut UiState| {
                            s.dispatch(UiAction::ToggleStageFile(path_stage.clone()));
                        })
                        .child(
                            text(if file.staged { "Staged" } else { "Stage" })
                                .font(theme.ty.t3xs)
                                .color(if file.staged {
                                    diff.add_fg
                                } else {
                                    pal.text_muted
                                })
                                .nowrap(),
                        ),
                )
                .child(small_action_btn(
                    &format!("diff-comment-{}", file.path),
                    &icons::MESSAGE_SQUARE_PLUS,
                    "Add inline review comment to chat",
                    theme,
                    move |s, _tx| {
                        s.dispatch(UiAction::AddAttachment(ComposerAttachmentVm {
                            id: format!("review-{}", path_comment),
                            kind: ComposerAttachmentKind::File,
                            label: format!("Review: {path_comment}"),
                            path_or_detail: path_comment.clone(),
                        }));
                        s.notify(
                            ToastKind::Info,
                            format!("Added review reference for {path_comment}"),
                        );
                    },
                ))
                .child(small_action_btn(
                    &format!("diff-open-{}", file.path),
                    &icons::EYE,
                    "Preview file",
                    theme,
                    move |s, _tx| {
                        s.dispatch(UiAction::OpenFilePreview {
                            path: path_open.clone(),
                            highlight_line: None,
                        });
                    },
                ))
                .child(small_action_btn(
                    &format!("diff-copy-{}", file.path),
                    &icons::COPY,
                    "Copy file path",
                    theme,
                    move |s, tx| {
                        tx.copy(path_copy.clone());
                        s.notify(ToastKind::Info, format!("Copied {path_copy}"));
                    },
                ))
                .child(small_action_btn(
                    &format!("diff-discard-{}", file.path),
                    &icons::ROTATE_CCW,
                    "Discard file changes",
                    theme,
                    move |s, _tx| {
                        s.dispatch(UiAction::OpenDialog(DialogVm::Confirm {
                            id: format!("discard-{path_discard}"),
                            title: format!("Discard changes in {path_discard}?"),
                            body: "Unstaged changes in this file will be reverted to HEAD."
                                .to_string(),
                            confirm_label: "Discard".to_string(),
                            destructive: true,
                        }));
                    },
                )),
        );
    }

    // Right-aligned `-del +add` stats (matching `t3code-diff-and-details.png`).
    header = header.child(
        row()
            .gap(5.0)
            .center_y()
            .child(if file.deletions > 0 {
                text(format!("-{}", file.deletions))
                    .font(theme.ty.tnum_xs)
                    .color(diff.del_fg)
                    .nowrap()
            } else {
                el().w(0.0)
            })
            .child(if file.additions > 0 {
                text(format!("+{}", file.additions))
                    .font(theme.ty.tnum_xs)
                    .color(diff.add_fg)
                    .nowrap()
            } else {
                el().w(0.0)
            }),
    );

    if file.collapsed {
        return col()
            .key(format!("diff-card-{}", file.path))
            .w_full()
            .child(header);
    }

    let lang = lang_for_path(&file.path);

    let mut body_inner = col().w_full().clip_rounded(radii::LG - 1.0);

    // Inline review comments banner if composer has review references for this file.
    for att in state
        .composer
        .attachments
        .iter()
        .filter(|a| a.path_or_detail.starts_with(&file.path))
    {
        body_inner = body_inner.child(
            row()
                .key(format!("diff-inline-comment-{}", att.id))
                .w_full()
                .px(10.0)
                .py(6.0)
                .gap(8.0)
                .center_y()
                .fill(pal.update_surface)
                .border_sides([0.0, 0.0, 1.0, 0.0], pal.border)
                .border_layout()
                .child(icon(&icons::MESSAGES_SQUARE, 12.5).color(pal.update_fg))
                .child(
                    text(format!("Inline comment queued: {}", att.label))
                        .font(theme.ty.t2xs_medium)
                        .color(pal.update_fg)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                ),
        );
    }

    for (hunk_idx, hunk) in file.hunks.iter().enumerate() {
        body_inner = body_inner.child(render_hunk(
            &file.path,
            hunk_idx,
            hunk,
            lang,
            state.diff_layout,
            state.diff_wrap,
            syntax_theme,
            theme,
        ));
    }

    let body_card = col()
        .key(format!("diff-body-{}", file.path))
        .w_full()
        .radius(radii::LG)
        .fill(pal.code_bg)
        .border(1.0, pal.border)
        .border_layout()
        .child(body_inner);

    col()
        .key(format!("diff-card-{}", file.path))
        .w_full()
        .child(header)
        .child(col().w_full().px(12.0).pb(8.0).child(body_card))
}

#[allow(clippy::too_many_arguments)]
fn render_hunk(
    file_path: &str,
    hunk_idx: usize,
    hunk: &DiffHunkVm,
    lang: Option<&str>,
    layout_mode: DiffLayoutMode,
    wrap: bool,
    syntax_theme: &SyntaxTheme,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;

    let hunk_header = row()
        .key(format!("diff-hunk-hdr-{file_path}-{hunk_idx}"))
        .w_full()
        .px(10.0)
        .py(4.0)
        .fill(pal.surface)
        .border_sides(
            [if hunk_idx > 0 { 1.0 } else { 0.0 }, 0.0, 1.0, 0.0],
            pal.border,
        )
        .border_layout()
        .child(
            text(hunk.header.clone())
                .font(theme.ty.code)
                .color(pal.text_muted)
                .truncate(),
        );

    let mut hunk_col = col()
        .key(format!("diff-hunk-{file_path}-{hunk_idx}"))
        .w_full()
        .child(hunk_header);

    match layout_mode {
        DiffLayoutMode::Stacked => {
            for (line_idx, line) in hunk.lines.iter().enumerate() {
                hunk_col = hunk_col.child(render_stacked_line(
                    file_path,
                    hunk_idx,
                    line_idx,
                    line,
                    lang,
                    wrap,
                    syntax_theme,
                    theme,
                ));
            }
        }
        DiffLayoutMode::Split => {
            let pairs = pair_split_lines(&hunk.lines);
            for (pair_idx, (left, right)) in pairs.into_iter().enumerate() {
                hunk_col = hunk_col.child(render_split_row(
                    file_path,
                    hunk_idx,
                    pair_idx,
                    left,
                    right,
                    lang,
                    wrap,
                    syntax_theme,
                    theme,
                ));
            }
        }
    }

    hunk_col
}

#[allow(clippy::too_many_arguments)]
fn render_stacked_line(
    file_path: &str,
    hunk_idx: usize,
    line_idx: usize,
    line: &DiffLineVm,
    lang: Option<&str>,
    wrap: bool,
    syntax_theme: &SyntaxTheme,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    let diff = &theme.diff;

    let (row_bg, gutter_accent, sign, sign_color) = match line.kind {
        DiffLineKind::Added => (diff.add_line_bg, diff.add_accent, "+", diff.add_fg),
        DiffLineKind::Removed => (diff.del_line_bg, diff.del_accent, "-", diff.del_fg),
        DiffLineKind::Context => (Color::TRANSPARENT, Color::TRANSPARENT, " ", pal.icon_muted),
        DiffLineKind::HunkHeader => (pal.surface, pal.accent, "@", pal.text_muted),
    };

    let old_str = line.old_line.map(|n| n.to_string()).unwrap_or_default();
    let new_str = line.new_line.map(|n| n.to_string()).unwrap_or_default();

    let code_el = highlighted_code_el(&line.text, lang, wrap, syntax_theme, theme);

    let line_ref = line.new_line.or(line.old_line).unwrap_or(1);
    let comment_path = file_path.to_string();

    row()
        .key(format!("diff-l-{file_path}-{hunk_idx}-{line_idx}"))
        .w_full()
        .min_h(21.0)
        .fill(row_bg)
        .items_start()
        .child(el().w(3.0).h_full().min_h(21.0).fill(gutter_accent))
        .child(
            row()
                .w(28.0)
                .px(4.0)
                .py(1.0)
                .justify_end()
                .child(
                    text(old_str)
                        .font(theme.ty.tnum_2xs)
                        .color(pal.icon_muted)
                        .nowrap(),
                ),
        )
        .child(
            row()
                .w(28.0)
                .px(4.0)
                .py(1.0)
                .justify_end()
                .child(
                    text(new_str)
                        .font(theme.ty.tnum_2xs)
                        .color(pal.icon_muted)
                        .nowrap(),
                ),
        )
        .child(
            text(sign)
                .w(14.0)
                .py(1.0)
                .font(theme.ty.code_medium)
                .color(sign_color)
                .align(Align::Center)
                .nowrap(),
        )
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .pr(6.0)
                .py(1.0)
                .clip_rounded(0.0)
                .child(code_el),
        )
        .child(
            row()
                .key(format!("diff-l-cmt-{file_path}-{hunk_idx}-{line_idx}"))
                .label(format!("Comment on line {line_ref}"))
                .size(20.0, 20.0)
                .center()
                .opacity(0.45)
                .hover_fill(pal.toolbar_control_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    let target = format!("{comment_path}:L{line_ref}");
                    s.dispatch(UiAction::AddAttachment(ComposerAttachmentVm {
                        id: format!("review-{target}"),
                        kind: ComposerAttachmentKind::File,
                        label: target.clone(),
                        path_or_detail: target.clone(),
                    }));
                    s.notify(ToastKind::Info, format!("Comment target {target} added"));
                })
                .child(icon(&icons::PLUS, 10.5).color(pal.icon_muted)),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_split_row(
    file_path: &str,
    hunk_idx: usize,
    pair_idx: usize,
    left: Option<&DiffLineVm>,
    right: Option<&DiffLineVm>,
    lang: Option<&str>,
    wrap: bool,
    syntax_theme: &SyntaxTheme,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;

    row()
        .key(format!("diff-sp-{file_path}-{hunk_idx}-{pair_idx}"))
        .w_full()
        .min_h(21.0)
        .items_stretch()
        .child(render_split_cell(
            file_path,
            hunk_idx,
            pair_idx,
            left,
            true,
            lang,
            wrap,
            syntax_theme,
            theme,
        ))
        .child(el().w(1.0).h_full().fill(pal.border))
        .child(render_split_cell(
            file_path,
            hunk_idx,
            pair_idx,
            right,
            false,
            lang,
            wrap,
            syntax_theme,
            theme,
        ))
}

#[allow(clippy::too_many_arguments)]
fn render_split_cell(
    file_path: &str,
    hunk_idx: usize,
    pair_idx: usize,
    line: Option<&DiffLineVm>,
    is_left: bool,
    lang: Option<&str>,
    wrap: bool,
    syntax_theme: &SyntaxTheme,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    let diff = &theme.diff;

    let Some(line) = line else {
        return row()
            .grow(1.0)
            .min_w(0.0)
            .min_h(21.0)
            .fill(pal.surface.alpha(0.35));
    };

    let (bg, accent, sign, sign_color) = match line.kind {
        DiffLineKind::Removed => (diff.del_line_bg, diff.del_accent, "-", diff.del_fg),
        DiffLineKind::Added => (diff.add_line_bg, diff.add_accent, "+", diff.add_fg),
        _ => (Color::TRANSPARENT, Color::TRANSPARENT, " ", pal.icon_muted),
    };
    let line_num_opt = if is_left {
        line.old_line
    } else {
        line.new_line
    };
    let line_num = line_num_opt.map(|n| n.to_string()).unwrap_or_default();
    let line_ref = line_num_opt
        .or(if is_left {
            line.new_line
        } else {
            line.old_line
        })
        .unwrap_or(1);
    let side = if is_left { "l" } else { "r" };
    let comment_path = file_path.to_string();

    row()
        .grow(1.0)
        .min_w(0.0)
        .min_h(21.0)
        .fill(bg)
        .items_start()
        .child(el().w(3.0).h_full().min_h(21.0).fill(accent))
        .child(
            row()
                .w(28.0)
                .px(4.0)
                .py(1.0)
                .justify_end()
                .child(
                    text(line_num)
                        .font(theme.ty.tnum_2xs)
                        .color(pal.icon_muted)
                        .nowrap(),
                ),
        )
        .child(
            text(sign)
                .w(14.0)
                .py(1.0)
                .font(theme.ty.code_medium)
                .color(sign_color)
                .align(Align::Center)
                .nowrap(),
        )
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .pr(4.0)
                .py(1.0)
                .clip_rounded(0.0)
                .child(highlighted_code_el(&line.text, lang, wrap, syntax_theme, theme)),
        )
        .child(
            row()
                .key(format!(
                    "diff-sp-cmt-{side}-{file_path}-{hunk_idx}-{pair_idx}"
                ))
                .label(format!("Comment on line {line_ref}"))
                .size(20.0, 20.0)
                .center()
                .opacity(0.45)
                .hover_fill(pal.toolbar_control_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    let target = format!("{comment_path}:L{line_ref}");
                    s.dispatch(UiAction::AddAttachment(ComposerAttachmentVm {
                        id: format!("review-{target}"),
                        kind: ComposerAttachmentKind::File,
                        label: target.clone(),
                        path_or_detail: target.clone(),
                    }));
                    s.notify(ToastKind::Info, format!("Comment target {target} added"));
                })
                .child(icon(&icons::PLUS, 10.5).color(pal.icon_muted)),
        )
}

fn highlighted_code_el(
    code: &str,
    lang: Option<&str>,
    wrap: bool,
    syntax_theme: &SyntaxTheme,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    let spans: Vec<Span> = if let Some(l) = lang {
        let found = highlight(Some(l), code);
        syntax_theme.spans(&found, 0)
    } else {
        Vec::new()
    };

    let el_text = if spans.is_empty() {
        text(code)
    } else {
        rich(code, spans)
    }
    .font(theme.ty.code)
    .color(pal.code_fg)
    .selectable(true)
    .grow(1.0)
    .min_w(0.0);

    if wrap {
        el_text.wrap()
    } else {
        el_text.nowrap()
    }
}

/// Pair consecutive Removed and Added lines side-by-side for Split Diff rendering.
pub fn pair_split_lines(lines: &[DiffLineVm]) -> Vec<(Option<&DiffLineVm>, Option<&DiffLineVm>)> {
    let mut pairs = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        match lines[i].kind {
            DiffLineKind::Context | DiffLineKind::HunkHeader => {
                pairs.push((Some(&lines[i]), Some(&lines[i])));
                i += 1;
            }
            DiffLineKind::Removed => {
                let rem_start = i;
                while i < lines.len() && lines[i].kind == DiffLineKind::Removed {
                    i += 1;
                }
                let add_start = i;
                while i < lines.len() && lines[i].kind == DiffLineKind::Added {
                    i += 1;
                }
                let rem = &lines[rem_start..add_start];
                let add = &lines[add_start..i];
                let max_len = rem.len().max(add.len());
                for k in 0..max_len {
                    pairs.push((rem.get(k), add.get(k)));
                }
            }
            DiffLineKind::Added => {
                pairs.push((None, Some(&lines[i])));
                i += 1;
            }
        }
    }
    pairs
}

fn diff_status_color(
    status: DiffFileStatus,
    diff: &DiffPalette,
    pal: &crate::ui::theme::UiPalette,
) -> Color {
    match status {
        DiffFileStatus::Added | DiffFileStatus::Untracked => diff.add_fg,
        DiffFileStatus::Deleted => diff.del_fg,
        DiffFileStatus::Modified => pal.info_fg,
        DiffFileStatus::Renamed => pal.info_fg,
    }
}

fn small_action_btn(
    key: &str,
    ic: &'static rune::Icon,
    label: &'static str,
    theme: &ResolvedTheme,
    on_press: impl Fn(&mut UiState, &mut rune::Tx) + 'static,
) -> El {
    let pal = &theme.palette;
    row()
        .key(key)
        .label(label)
        .size(20.0, 20.0)
        .center()
        .radius(radii::SM)
        .hover_fill(pal.toolbar_control_hover)
        .cursor(Cursor::Pointer)
        .on_press_tx(on_press)
        .child(icon(ic, 11.5).color(pal.icon_muted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_pairing_aligns_removed_and_added_runs() {
        let lines = vec![
            DiffLineVm {
                kind: DiffLineKind::Context,
                old_line: Some(1),
                new_line: Some(1),
                text: "ctx".into(),
            },
            DiffLineVm {
                kind: DiffLineKind::Removed,
                old_line: Some(2),
                new_line: None,
                text: "old".into(),
            },
            DiffLineVm {
                kind: DiffLineKind::Added,
                old_line: None,
                new_line: Some(2),
                text: "new1".into(),
            },
            DiffLineVm {
                kind: DiffLineKind::Added,
                old_line: None,
                new_line: Some(3),
                text: "new2".into(),
            },
        ];
        let pairs = pair_split_lines(&lines);
        assert_eq!(pairs.len(), 3);
        assert_eq!(pairs[0].0.unwrap().text, "ctx");
        assert_eq!(pairs[0].1.unwrap().text, "ctx");
        assert_eq!(pairs[1].0.unwrap().text, "old");
        assert_eq!(pairs[1].1.unwrap().text, "new1");
        assert!(pairs[2].0.is_none());
        assert_eq!(pairs[2].1.unwrap().text, "new2");
    }
}
