//! File Preview tab (`files-and-terminal` scene) matching `t3code-files-preview.png` 1:1:
//! single breadcrumb bar (`project > src > ui > sidebar > mod.rs` + icon-only controls)
//! above a ~65% syntax-highlighted code viewer (with blue left-edge active line bar)
//! side-by-side with a collapsible ~35% File Explorer tree on the right.

use std::cell::Cell;

use rune::{Color, Cursor, Cx, El, ScrollSpec, Span, col, el, icon, rich, row, spacer, text};
use rune_kit::syntax::{SyntaxTheme, highlight, lang_for_path};
use rune_kit::{Markdown, ScrollBar};

use crate::ui::state::{
    FilePreviewKind, FilePreviewVm, RightPanelTabKind, ToastKind, UiAction, UiState,
};
use crate::ui::theme::{ResolvedTheme, icons, radii};

use super::file_tree::file_tree_pane;

thread_local! {
    static SHOW_PREVIEW_TREE: Cell<bool> = const { Cell::new(true) };
    static PREVIEW_WRAP: Cell<bool> = const { Cell::new(true) };
}

fn hide_preview_tree() {
    SHOW_PREVIEW_TREE.with(|c| c.set(false));
}

fn toggle_preview_tree() {
    SHOW_PREVIEW_TREE.with(|c| c.set(!c.get()));
}

fn toggle_preview_wrap() {
    PREVIEW_WRAP.with(|c| c.set(!c.get()));
}

/// Render the Right Panel `FilePreview` tab body (breadcrumb bar + split code/file-tree).
pub fn file_preview_view(state: &UiState, theme: &ResolvedTheme, _cx: &mut Cx<UiState>) -> El {
    let pal = &theme.palette;

    let Some(preview) = &state.file_preview else {
        return col()
            .key("file-preview-empty")
            .grow(1.0)
            .min_h(0.0)
            .min_w(0.0)
            .w_full()
            .h_full()
            .center()
            .gap(10.0)
            .padding(24.0)
            .fill(pal.canvas)
            .child(icon(&icons::FILE_TEXT, 22.0).color(pal.icon_muted))
            .child(
                text("Select a file to preview")
                    .font(theme.ty.sm_medium)
                    .color(pal.text),
            )
            .child(
                row()
                    .key("file-preview-open-files")
                    .label("Browse workspace files")
                    .h(28.0)
                    .px(10.0)
                    .gap(6.0)
                    .center()
                    .radius(radii::MD)
                    .fill(pal.toolbar_control)
                    .hover_fill(pal.toolbar_control_hover)
                    .border(1.0, pal.input)
                    .border_layout()
                    .cursor(Cursor::Pointer)
                    .on_press(|s: &mut UiState| {
                        s.dispatch(UiAction::OpenRightPanelTab {
                            kind: RightPanelTabKind::Files,
                            title: "Files".to_string(),
                            target_ref: None,
                        });
                    })
                    .child(icon(&icons::FOLDER_TREE, 13.0).color(pal.text))
                    .child(
                        text("Browse workspace files")
                            .font(theme.ty.xs_medium)
                            .color(pal.text),
                    ),
            );
    };

    let show_tree = SHOW_PREVIEW_TREE.with(Cell::get);
    let wrap = PREVIEW_WRAP.with(Cell::get);

    let header = breadcrumb_toolbar(state, preview, show_tree, wrap, theme);

    let viewer = match preview.kind {
        FilePreviewKind::Code => code_preview_body(preview, wrap, theme),
        FilePreviewKind::Markdown => {
            if preview.render_markdown_preview {
                markdown_preview_body(preview, theme)
            } else {
                code_preview_body(preview, wrap, theme)
            }
        }
        FilePreviewKind::Table => table_preview_body(preview, theme),
        FilePreviewKind::Image => image_preview_body(preview, theme),
        FilePreviewKind::Binary => binary_preview_body(preview, theme),
    };

    let mut split_body = row()
        .key("fp-split-body")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .w_full()
        .fill(pal.canvas)
        .child(viewer);

    if show_tree {
        split_body = split_body
            .child(el().w(1.0).h_full().fill(pal.border))
            .child(
                col()
                    .key("fp-right-tree-slot")
                    .w(210.0)
                    .min_w(160.0)
                    .h_full()
                    .min_h(0.0)
                    .child(file_tree_pane(state, theme, true, Some(hide_preview_tree))),
            );
    }

    col()
        .key("file-preview-panel")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .w_full()
        .h_full()
        .fill(pal.canvas)
        .child(header)
        .child(split_body)
}

fn breadcrumb_toolbar(
    state: &UiState,
    preview: &FilePreviewVm,
    show_tree: bool,
    wrap: bool,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    let project_name = state.active_project().map(|p| p.name.as_str());

    let mut segments: Vec<&str> = Vec::new();
    if let Some(pname) = project_name {
        segments.push(pname);
    }
    for seg in preview.path.split(['/', '\\']).filter(|s| !s.is_empty()) {
        segments.push(seg);
    }

    let mut crumbs = row()
        .key("fp-breadcrumbs")
        .grow(1.0)
        .min_w(0.0)
        .gap(5.0)
        .center_y();

    for (idx, seg) in segments.iter().enumerate() {
        if idx > 0 {
            crumbs = crumbs.child(icon(&icons::CHEVRON_RIGHT, 11.0).color(pal.icon_muted));
        }
        let is_last = idx + 1 == segments.len();
        crumbs = crumbs.child(
            text(*seg)
                .font(if is_last {
                    theme.ty.xs_medium
                } else {
                    theme.ty.xs
                })
                .color(if is_last { pal.text } else { pal.text_muted })
                .nowrap(),
        );
    }

    let open_path = preview.path.clone();
    let open_line = preview.highlight_line;
    let copy_path = preview.path.clone();

    let mut actions = row().key("fp-actions").gap(4.0).center_y();

    // Open-in-editor split pill icon button (matching `t3code-files-preview.png`).
    actions = actions.child(
        row()
            .key("fp-open-editor")
            .label("Open file in editor")
            .h(24.0)
            .px(6.0)
            .gap(4.0)
            .center_y()
            .radius(radii::MD)
            .fill(pal.surface)
            .hover_fill(pal.toolbar_control_hover)
            .border(1.0, pal.border)
            .border_layout()
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut UiState| {
                s.dispatch(UiAction::OpenFileInEditor {
                    path: open_path.clone(),
                    line: open_line,
                });
            })
            .child(icon(&icons::EXTERNAL_LINK, 12.5).color(pal.text_muted))
            .child(icon(&icons::CHEVRON_DOWN, 11.0).color(pal.icon_muted)),
    );

    if preview.kind == FilePreviewKind::Markdown {
        actions = actions.child(icon_action_btn(
            "fp-md-toggle",
            if preview.render_markdown_preview {
                &icons::CODE_2
            } else {
                &icons::EYE
            },
            if preview.render_markdown_preview {
                "Show raw markdown"
            } else {
                "Preview rendered markdown"
            },
            preview.render_markdown_preview,
            theme,
            |s, _tx| s.dispatch(UiAction::ToggleMarkdownPreviewMode),
        ));
    }

    actions = actions
        .child(icon_action_btn(
            "fp-wrap-toggle",
            &icons::WRAP_TEXT,
            "Toggle line wrap",
            wrap,
            theme,
            |_s, _tx| toggle_preview_wrap(),
        ))
        .child(icon_action_btn(
            "fp-copy-path",
            &icons::COPY,
            "Copy file path",
            false,
            theme,
            move |s, tx| {
                tx.copy(copy_path.clone());
                s.notify(ToastKind::Info, format!("Copied {copy_path}"));
            },
        ))
        .child(icon_action_btn(
            "fp-tree-toggle",
            &icons::FOLDER_TREE,
            "Toggle file tree sidebar",
            show_tree,
            theme,
            |_s, _tx| toggle_preview_tree(),
        ));

    row()
        .key("fp-toolbar")
        .w_full()
        .h(36.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(pal.canvas)
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border)
        .border_layout()
        .child(crumbs)
        .child(spacer())
        .child(actions)
}

fn icon_action_btn(
    key: &'static str,
    ic: &'static rune::Icon,
    label: &'static str,
    active: bool,
    theme: &ResolvedTheme,
    on_press: impl Fn(&mut UiState, &mut rune::Tx) + 'static,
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
        .on_press_tx(on_press)
        .child(icon(ic, 13.5).color(if active { pal.text } else { pal.icon_muted }))
}

fn code_preview_body(preview: &FilePreviewVm, wrap: bool, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let syntax_theme = SyntaxTheme::from_kit(&theme.kit);
    let lang = preview
        .language
        .as_deref()
        .or_else(|| lang_for_path(&preview.path));

    let mut lines_col = col()
        .key("fp-code-lines")
        .w_full()
        .py(8.0)
        .selection_group(true);

    for (idx, line) in preview.content.lines().enumerate() {
        let line_no = (idx + 1) as u32;
        let is_hl = preview.highlight_line == Some(line_no);
        let row_bg = if is_hl {
            pal.accent.alpha(0.18)
        } else {
            Color::TRANSPARENT
        };
        let gutter_bar = if is_hl {
            pal.accent
        } else {
            Color::TRANSPARENT
        };

        let spans: Vec<Span> = if let Some(l) = lang {
            let found = highlight(Some(l), line);
            syntax_theme.spans(&found, 0)
        } else {
            Vec::new()
        };

        let mut code_el = if spans.is_empty() {
            text(line)
        } else {
            rich(line, spans)
        }
        .font(theme.ty.code)
        .color(pal.code_fg)
        .selectable(true)
        .grow(1.0)
        .min_w(0.0);

        code_el = if wrap {
            code_el.wrap()
        } else {
            code_el.nowrap()
        };

        lines_col = lines_col.child(
            row()
                .key(format!("fp-line-{line_no}"))
                .w_full()
                .min_h(21.0)
                .fill(row_bg)
                .items_start()
                .child(el().w(2.5).h_full().min_h(21.0).fill(gutter_bar))
                .child(
                    row()
                        .w(36.0)
                        .px(8.0)
                        .py(1.0)
                        .justify_end()
                        .child(
                            text(line_no.to_string())
                                .font(theme.ty.tnum_2xs)
                                .color(if is_hl { pal.text } else { pal.icon_muted })
                                .nowrap(),
                        ),
                )
                .child(
                    row()
                        .grow(1.0)
                        .min_w(0.0)
                        .pr(12.0)
                        .py(1.0)
                        .clip_rounded(0.0)
                        .child(code_el),
                ),
        );
    }

    col()
        .key("fp-code-scroll")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .w_full()
        .fill(pal.canvas)
        .scroll(ScrollSpec::default())
        .child(lines_col)
        .scroll_bar(&theme.kit)
}

fn markdown_preview_body(preview: &FilePreviewVm, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let md = Markdown::new(&preview.content).build(&theme.kit);

    col()
        .key("fp-md-scroll")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .w_full()
        .fill(pal.canvas)
        .scroll(ScrollSpec::default())
        .child(col().w_full().padding(16.0).child(md))
        .scroll_bar(&theme.kit)
}

fn table_preview_body(preview: &FilePreviewVm, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let sep = if preview.path.ends_with(".tsv") {
        '\t'
    } else {
        ','
    };

    let mut table_col = col().key("fp-table-rows").w_full().padding(12.0).gap(2.0);

    for (r_idx, line) in preview.content.lines().take(200).enumerate() {
        let is_hdr = r_idx == 0;
        let mut r = row()
            .key(format!("fp-tr-{r_idx}"))
            .w_full()
            .px(8.0)
            .py(5.0)
            .gap(10.0)
            .radius(radii::SM)
            .fill(if is_hdr {
                pal.surface
            } else if r_idx % 2 == 0 {
                pal.surface.alpha(0.4)
            } else {
                Color::TRANSPARENT
            });

        for cell in line.split(sep) {
            r = r.child(
                text(cell.trim())
                    .font(if is_hdr {
                        theme.ty.t2xs_medium
                    } else {
                        theme.ty.tnum_2xs
                    })
                    .color(if is_hdr { pal.text } else { pal.text_muted })
                    .truncate()
                    .grow(1.0)
                    .min_w(0.0),
            );
        }
        table_col = table_col.child(r);
    }

    col()
        .key("fp-table-scroll")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .w_full()
        .scroll(ScrollSpec::default())
        .child(table_col)
        .scroll_bar(&theme.kit)
}

fn image_preview_body(preview: &FilePreviewVm, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    col()
        .key("fp-image-body")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .center()
        .padding(20.0)
        .gap(10.0)
        .child(
            col()
                .w(280.0)
                .padding(20.0)
                .center()
                .gap(8.0)
                .radius(radii::XL)
                .fill(pal.surface)
                .border(1.0, pal.border)
                .border_layout()
                .child(icon(&icons::EYE, 28.0).color(pal.info_fg))
                .child(
                    text(preview.path.clone())
                        .font(theme.ty.xs_medium)
                        .color(pal.text)
                        .truncate(),
                )
                .child(
                    text(format!("Image · {}", format_bytes(preview.size_bytes)))
                        .font(theme.ty.tnum_2xs)
                        .color(pal.text_muted),
                ),
        )
}

fn binary_preview_body(preview: &FilePreviewVm, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let open_path = preview.path.clone();
    col()
        .key("fp-binary-body")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .center()
        .padding(20.0)
        .child(
            col()
                .w(300.0)
                .padding(20.0)
                .center()
                .gap(10.0)
                .radius(radii::XL)
                .fill(pal.surface)
                .border(1.0, pal.border)
                .border_layout()
                .child(icon(&icons::ARCHIVE, 26.0).color(pal.icon_muted))
                .child(
                    text("Binary file preview unavailable")
                        .font(theme.ty.sm_medium)
                        .color(pal.text),
                )
                .child(
                    text(format!(
                        "{} · {}",
                        preview.path,
                        format_bytes(preview.size_bytes)
                    ))
                    .font(theme.ty.tnum_2xs)
                    .color(pal.text_muted),
                )
                .child(
                    row()
                        .key("fp-binary-open")
                        .label("Open in external editor")
                        .h(28.0)
                        .px(12.0)
                        .gap(6.0)
                        .center()
                        .radius(radii::MD)
                        .fill(pal.toolbar_control)
                        .hover_fill(pal.toolbar_control_hover)
                        .border(1.0, pal.input)
                        .border_layout()
                        .cursor(Cursor::Pointer)
                        .on_press(move |s: &mut UiState| {
                            s.dispatch(UiAction::OpenFileInEditor {
                                path: open_path.clone(),
                                line: None,
                            });
                        })
                        .child(icon(&icons::EXTERNAL_LINK, 13.0).color(pal.text))
                        .child(
                            text("Open in editor")
                                .font(theme.ty.xs_medium)
                                .color(pal.text),
                        ),
                ),
        )
}

pub(crate) fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1_024 {
        format!("{:.1} KB", bytes as f64 / 1_024.0)
    } else {
        format!("{bytes} B")
    }
}
