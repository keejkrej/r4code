//! Workspace File Explorer (`Mod+P`) matching `t3code-files-preview.png` 1:1:
//! collapsible workspace tree with colored language/file icons, `.gitignore` dimming,
//! git status indicators, `[refresh] Search files [x]` header, and live subfolder expansion.

use rune::{Color, Cursor, Cx, El, Key, KeyEvent, ScrollSpec, Tx, col, icon, row, text, text_input};
use rune_kit::ScrollBar;

use crate::ui::state::{
    CommandPaletteMode, ComposerAttachmentKind, ComposerAttachmentVm, DiffFileStatus, FileNodeVm,
    ToastKind, UiAction, UiState,
};
use crate::ui::theme::{DiffPalette, ResolvedTheme, UiPalette, icons, radii};

use super::tabs::file_badge_icon_and_color;

/// Render the Right Panel `Files` tab body (full-width workspace tree).
pub fn file_explorer_view(state: &UiState, theme: &ResolvedTheme, _cx: &mut Cx<UiState>) -> El {
    file_tree_pane(state, theme, false, None)
}

/// Reusable File Explorer pane used both as the standalone `Files` tab and as the
/// collapsible right-side tree (~35%) inside `FilePreview` (`t3code-files-preview.png`).
pub fn file_tree_pane(
    state: &UiState,
    theme: &ResolvedTheme,
    compact_sidebar: bool,
    on_close: Option<fn()>,
) -> El {
    let pal = &theme.palette;
    let query = state.file_tree_filter_edit.text.trim();
    let has_filter = !query.is_empty();
    let visible_nodes = filter_tree_nodes(&state.file_tree, query);
    let active_preview_path = state.file_preview.as_ref().map(|p| p.path.as_str());

    let filter_input = text_input(&state.file_tree_filter_edit, theme.ty.xs)
        .key(if compact_sidebar {
            "fp-tree-filter-input"
        } else {
            "file-tree-filter-input"
        })
        .label("Filter workspace files")
        .single_line()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .color(pal.text)
        .placeholder("Search files", pal.placeholder)
        .on_edit(|s: &mut UiState| &mut s.file_tree_filter_edit)
        .on_input_key(|s: &mut UiState, ev: &KeyEvent, _tx: &mut Tx| {
            if matches!(ev.key, Key::Escape) && !s.file_tree_filter_edit.text.is_empty() {
                s.file_tree_filter_edit.clear();
                return true;
            }
            false
        });

    let mut search_row = row()
        .key(if compact_sidebar {
            "fp-tree-search-row"
        } else {
            "file-tree-filter-bar"
        })
        .w_full()
        .h(36.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .fill(pal.canvas)
        .child(
            row()
                .key(if compact_sidebar {
                    "fp-tree-refresh"
                } else {
                    "ft-refresh"
                })
                .label("Refresh workspace files")
                .size(22.0, 22.0)
                .center()
                .radius(radii::SM)
                .hover_fill(pal.toolbar_control_hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| {
                    s.dispatch(UiAction::RefreshFileTree);
                })
                .child(icon(&icons::REFRESH_CW, 13.0).color(pal.icon_muted)),
        )
        .child(
            row()
                .key(if compact_sidebar {
                    "fp-tree-filter-box"
                } else {
                    "file-tree-filter-box"
                })
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .h(24.0)
                .px(4.0)
                .gap(4.0)
                .center_y()
                .radius(radii::SM)
                .child(filter_input),
        );

    if has_filter {
        search_row = search_row.child(
            row()
                .key(if compact_sidebar {
                    "fp-tree-filter-clear"
                } else {
                    "file-tree-filter-clear"
                })
                .label("Clear file filter")
                .size(20.0, 20.0)
                .center()
                .radius(radii::SM)
                .hover_fill(pal.toolbar_control_hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| {
                    s.file_tree_filter_edit.clear();
                })
                .child(icon(&icons::X, 11.5).color(pal.icon_muted)),
        );
    }

    if let Some(close_fn) = on_close {
        search_row = search_row.child(
            row()
                .key("fp-tree-close")
                .label("Hide file tree")
                .size(22.0, 22.0)
                .center()
                .radius(radii::SM)
                .hover_fill(pal.toolbar_control_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |_s: &mut UiState| close_fn())
                .child(icon(&icons::X, 13.0).color(pal.icon_muted)),
        );
    } else {
        search_row = search_row.child(
            row()
                .key("file-tree-search-content")
                .label("Search in project (Ctrl+Shift+F)")
                .size(24.0, 24.0)
                .center()
                .radius(radii::SM)
                .hover_fill(pal.toolbar_control_hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| {
                    s.dispatch(UiAction::OpenCommandPalette(
                        CommandPaletteMode::ProjectSearch,
                    ));
                })
                .child(icon(&icons::TEXT_SEARCH, 13.5).color(pal.icon_muted)),
        );
    }

    let list_body = if visible_nodes.is_empty() {
        col()
            .key("file-tree-empty")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .center()
            .gap(8.0)
            .padding(20.0)
            .child(icon(&icons::FOLDER, 20.0).color(pal.icon_muted))
            .child(
                text(if has_filter {
                    "No matching files"
                } else {
                    "No files loaded"
                })
                .font(theme.ty.xs)
                .color(pal.text_muted),
            )
    } else {
        let mut items_col = col()
            .key(if compact_sidebar {
                "fp-tree-rows"
            } else {
                "file-tree-rows"
            })
            .w_full()
            .px(6.0)
            .py(4.0)
            .gap(1.0);

        for node in visible_nodes {
            let selected = active_preview_path == Some(node.path.as_str());
            items_col = items_col.child(file_tree_row(node, selected, compact_sidebar, theme));
        }

        col()
            .key(if compact_sidebar {
                "fp-tree-scroll"
            } else {
                "file-tree-scroll"
            })
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .scroll(ScrollSpec::default())
            .child(items_col)
            .scroll_bar(&theme.kit)
    };

    col()
        .key(if compact_sidebar {
            "fp-tree-pane"
        } else {
            "file-explorer-panel"
        })
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .w_full()
        .h_full()
        .fill(pal.canvas)
        .child(search_row)
        .child(list_body)
}

/// Filter flattened `FileNodeVm` entries so descendants of collapsed directories stay hidden.
pub fn visible_tree_nodes(nodes: &[FileNodeVm]) -> Vec<&FileNodeVm> {
    let mut visible = Vec::with_capacity(nodes.len());
    let mut collapsed_depth: Option<u16> = None;

    for node in nodes {
        if let Some(cd) = collapsed_depth {
            if node.depth > cd {
                continue;
            }
            collapsed_depth = None;
        }
        visible.push(node);
        if node.is_dir && !node.expanded {
            collapsed_depth = Some(node.depth);
        }
    }
    visible
}

/// Filter `FileNodeVm` entries in place by case-insensitive substring on `name` or `path`,
/// preserving ancestor directories for matching descendants. When `query` is empty, delegates
/// to [`visible_tree_nodes`].
pub fn filter_tree_nodes<'a>(nodes: &'a [FileNodeVm], query: &str) -> Vec<&'a FileNodeVm> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return visible_tree_nodes(nodes);
    }

    let mut include = vec![false; nodes.len()];
    for (idx, node) in nodes.iter().enumerate() {
        if node.name.to_ascii_lowercase().contains(&q)
            || node.path.to_ascii_lowercase().contains(&q)
        {
            include[idx] = true;
            let mut target_depth = node.depth;
            let mut back = idx;
            while back > 0 && target_depth > 0 {
                back -= 1;
                if nodes[back].is_dir && nodes[back].depth < target_depth {
                    include[back] = true;
                    target_depth = nodes[back].depth;
                }
            }
        }
    }

    nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| include[i].then_some(n))
        .collect()
}

fn file_tree_row(
    node: &FileNodeVm,
    selected: bool,
    compact_sidebar: bool,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    let diff = &theme.diff;
    let indent = 6.0 + (node.depth as f32) * 14.0;

    let path_press = node.path.clone();
    let path_copy = node.path.clone();
    let path_attach = node.path.clone();
    let name_attach = node.name.clone();
    let is_dir = node.is_dir;

    let text_color = if node.ignored {
        pal.text_muted
    } else if selected {
        pal.text
    } else {
        pal.sidebar_foreground
    };

    let mut row_el = row()
        .key(format!(
            "{}-{}",
            if compact_sidebar { "fpt" } else { "ft-row" },
            node.path
        ))
        .label(node.path.clone())
        .w_full()
        .h(26.0)
        .pl(indent)
        .pr(6.0)
        .gap(6.0)
        .center_y()
        .radius(radii::MD)
        .fill(if selected {
            pal.sidebar_row_active
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if selected {
            pal.sidebar_row_active
        } else {
            pal.sidebar_row_hover
        })
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut UiState| {
            if is_dir {
                s.dispatch(UiAction::ToggleFileDirExpanded(path_press.clone()));
            } else {
                s.dispatch(UiAction::OpenFilePreview {
                    path: path_press.clone(),
                    highlight_line: None,
                });
            }
        });

    if node.ignored {
        row_el = row_el.opacity(0.55);
    }

    if node.is_dir {
        row_el = row_el.child(
            icon(
                if node.expanded {
                    &icons::CHEVRON_DOWN
                } else {
                    &icons::CHEVRON_RIGHT
                },
                12.5,
            )
            .color(pal.icon_muted),
        );
    } else {
        let (file_ic, ic_color) = file_badge_icon_and_color(&node.name, theme);
        row_el = row_el.child(icon(file_ic, 13.5).color(ic_color));
    }

    row_el = row_el.child(
        text(node.name.clone())
            .font(if selected {
                theme.ty.xs_medium
            } else {
                theme.ty.xs
            })
            .color(text_color)
            .truncate()
            .grow(1.0)
            .min_w(0.0),
    );

    if !compact_sidebar {
        if let Some(status) = node.git_status {
            let sc = git_status_color(status, diff, pal);
            row_el = row_el.child(
                row()
                    .px(4.0)
                    .h(16.0)
                    .center()
                    .radius(radii::SM)
                    .fill(sc.alpha(0.15))
                    .child(text(status.code()).font(theme.ty.t3xs).color(sc)),
            );
        }

        row_el = row_el
            .child(
                row()
                    .key(format!("ft-copy-{}", node.path))
                    .label("Copy path")
                    .size(20.0, 20.0)
                    .center()
                    .radius(radii::SM)
                    .hover_fill(pal.toolbar_control_hover)
                    .cursor(Cursor::Pointer)
                    .on_press_tx(move |s: &mut UiState, tx| {
                        tx.copy(path_copy.clone());
                        s.notify(ToastKind::Info, format!("Copied {path_copy}"));
                    })
                    .child(icon(&icons::COPY, 11.0).color(pal.icon_muted)),
            )
            .child(
                row()
                    .key(format!("ft-chat-{}", node.path))
                    .label("Add to chat")
                    .size(20.0, 20.0)
                    .center()
                    .radius(radii::SM)
                    .hover_fill(pal.toolbar_control_hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut UiState| {
                        s.dispatch(UiAction::AddAttachment(ComposerAttachmentVm {
                            id: format!("file-{path_attach}"),
                            kind: if is_dir {
                                ComposerAttachmentKind::Folder
                            } else {
                                ComposerAttachmentKind::File
                            },
                            label: name_attach.clone(),
                            path_or_detail: path_attach.clone(),
                        }));
                        s.notify(ToastKind::Info, format!("Attached {name_attach}"));
                    })
                    .child(icon(&icons::MESSAGE_SQUARE_PLUS, 11.0).color(pal.icon_muted)),
            );
    }

    row_el
}

fn git_status_color(status: DiffFileStatus, diff: &DiffPalette, pal: &UiPalette) -> Color {
    match status {
        DiffFileStatus::Added | DiffFileStatus::Untracked => diff.add_fg,
        DiffFileStatus::Deleted => diff.del_fg,
        DiffFileStatus::Modified => diff.modified_icon,
        DiffFileStatus::Renamed => pal.info_fg,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_children_under_collapsed_directories() {
        let nodes = vec![
            FileNodeVm {
                path: "src".into(),
                name: "src".into(),
                depth: 0,
                is_dir: true,
                expanded: false,
                ignored: false,
                git_status: None,
            },
            FileNodeVm {
                path: "src/main.rs".into(),
                name: "main.rs".into(),
                depth: 1,
                is_dir: false,
                expanded: false,
                ignored: false,
                git_status: None,
            },
            FileNodeVm {
                path: "Cargo.toml".into(),
                name: "Cargo.toml".into(),
                depth: 0,
                is_dir: false,
                expanded: false,
                ignored: false,
                git_status: Some(DiffFileStatus::Modified),
            },
        ];
        let visible = visible_tree_nodes(&nodes);
        assert_eq!(visible.len(), 2);
        assert_eq!(visible[0].path, "src");
        assert_eq!(visible[1].path, "Cargo.toml");

        let filtered = filter_tree_nodes(&nodes, "main");
        assert_eq!(filtered.len(), 2);
        assert_eq!(filtered[0].path, "src");
        assert_eq!(filtered[1].path, "src/main.rs");
    }
}
