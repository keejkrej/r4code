//! Centered glass Command Palette (`576x420 px`, `r: 16 px`) matching real T3 Code 1:1
//! (`t3code-command-palette.png`):
//! - No mode tab strip above the search input
//! - Placeholder `"Search commands, projects, and threads..."`
//! - Clean monochrome right-aligned shortcut text on rows, boxed keycaps only in footer
//! - Live `SearchWorkspaceFiles`, `SearchWorkspaceContents`, and hover theme preview

use rune::{
    Color, Cursor, El, Key, KeyEvent, ScrollSpec, Tx, col, el, icon, row, spacer, text, text_input,
};
use rune_kit::{Keybind, KeybindVariant, ScrollBar};

use crate::ui::sidebar::thread_list::highlight_spans;
use crate::ui::state::{
    CommandPaletteItemVm, CommandPaletteMode, DialogVm, RightPanelTabKind, SettingsCategory,
    UiAction, UiState, WorkspaceEnvMode,
};
use crate::ui::theme::{
    AppearanceMode, ResolvedTheme, ThemePreset, dialog_shadows, icons, layout, radii,
};

/// Render the centered Command Palette overlay with blurred scrim (`576x420`, `r: 16px`).
pub fn command_palette_view(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let cp = &state.command_palette;

    let mode_icon = match cp.mode {
        CommandPaletteMode::Commands => &icons::SEARCH,
        CommandPaletteMode::Files => &icons::FILE_TEXT,
        CommandPaletteMode::ProjectSearch => &icons::TEXT_SEARCH,
        CommandPaletteMode::ThemePicker => &icons::PAINTBRUSH,
        CommandPaletteMode::AddProject => &icons::FOLDER_PLUS,
    };

    let placeholder = match cp.mode {
        CommandPaletteMode::Commands => "Search commands, projects, and threads...",
        CommandPaletteMode::Files => "Search files in workspace...",
        CommandPaletteMode::ProjectSearch => "Search text across project...",
        CommandPaletteMode::ThemePicker => "Search themes...",
        CommandPaletteMode::AddProject => "Enter workspace path...",
    };

    let mode_for_input = cp.mode;
    let input = text_input(&cp.query, theme.ty.sm)
        .key("cp-query-input")
        .label("Command palette search")
        .single_line()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .color(pal.text)
        .placeholder(placeholder, pal.placeholder)
        .on_edit(|s: &mut UiState| &mut s.command_palette.query)
        .on_input_key(move |s: &mut UiState, ev: &KeyEvent, _: &mut Tx| match ev.key {
            Key::Escape => {
                s.dispatch(UiAction::SetPalettePreviewTheme(None));
                s.dispatch(UiAction::CloseCommandPalette);
                true
            }
            Key::Down => {
                s.dispatch(UiAction::StepCommandPaletteSelection(1));
                if mode_for_input == CommandPaletteMode::ThemePicker {
                    if let Some(&preset) = ThemePreset::ALL.get(s.command_palette.selected_index) {
                        s.dispatch(UiAction::SetPalettePreviewTheme(Some(preset)));
                    }
                }
                true
            }
            Key::Up => {
                s.dispatch(UiAction::StepCommandPaletteSelection(-1));
                if mode_for_input == CommandPaletteMode::ThemePicker {
                    if let Some(&preset) = ThemePreset::ALL.get(s.command_palette.selected_index) {
                        s.dispatch(UiAction::SetPalettePreviewTheme(Some(preset)));
                    }
                }
                true
            }
            Key::Enter => {
                if mode_for_input == CommandPaletteMode::ThemePicker {
                    let q = s.command_palette.query.text.trim().to_ascii_lowercase();
                    let matches: Vec<ThemePreset> = ThemePreset::ALL
                        .into_iter()
                        .filter(|p| q.is_empty() || p.label().to_ascii_lowercase().contains(&q))
                        .collect();
                    if let Some(&preset) = matches
                        .get(s.command_palette.selected_index.min(matches.len().saturating_sub(1)))
                    {
                        s.dispatch(UiAction::SetPalettePreviewTheme(None));
                        s.dispatch(UiAction::SetThemePreset(preset));
                        s.dispatch(UiAction::CloseCommandPalette);
                    }
                    return true;
                }
                let items = filter_palette_items(s);
                let idx = s
                    .command_palette
                    .selected_index
                    .min(items.len().saturating_sub(1));
                if let Some(item) = items.get(idx) {
                    execute_palette_item(s, &item.id);
                }
                true
            }
            _ => {
                let q = s.command_palette.query.text.clone();
                match mode_for_input {
                    CommandPaletteMode::Files => s.dispatch(UiAction::SearchWorkspaceFiles(q)),
                    CommandPaletteMode::ProjectSearch => {
                        s.dispatch(UiAction::SearchWorkspaceContents(q))
                    }
                    _ => {}
                }
                false
            }
        });

    let mut search_row = row()
        .key("cp-search-row")
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(10.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border)
        .border_layout()
        .child(icon(mode_icon, 15.0).color(pal.icon_muted))
        .child(input);

    if !cp.query.text.is_empty() {
        search_row = search_row.child(
            row()
                .key("cp-clear-query")
                .role("button")
                .label("Clear query")
                .size(20.0, 20.0)
                .center()
                .radius(radii::SM)
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| s.command_palette.query.clear())
                .child(icon(&icons::X, 12.0).color(pal.icon_muted)),
        );
    }

    let body = if cp.mode == CommandPaletteMode::ThemePicker {
        render_theme_picker_body(state, theme)
    } else {
        render_grouped_items_body(state, theme)
    };

    // Compact footer legend matching `t3code-command-palette.png`: `[↑][↓] Navigate  [Enter] Select  [Esc] Close`
    let footer = row()
        .key("cp-footer")
        .w_full()
        .h(38.0)
        .px(14.0)
        .gap(14.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], pal.border)
        .border_layout()
        .child(legend_hint(&["↑", "↓"], "Navigate", theme))
        .child(legend_hint(&["Enter"], "Select", theme))
        .child(legend_hint(&["Esc"], "Close", theme))
        .child(spacer());

    let mut panel = col()
        .key("command-palette-panel")
        .role("dialog")
        .label("Command Palette")
        .w(layout::COMMAND_PALETTE_W)
        .max_w(layout::COMMAND_PALETTE_W)
        .h(layout::COMMAND_PALETTE_H)
        .min_h(0.0)
        .radius(radii::XXL)
        .fill(pal.command_palette_bg)
        .border(1.0, pal.border)
        .border_layout()
        .modal(true, |s: &mut UiState| {
            s.dispatch(UiAction::SetPalettePreviewTheme(None));
            s.dispatch(UiAction::CloseCommandPalette);
        })
        .child(
            col()
                .w_full()
                .h_full()
                .min_h(0.0)
                .clip_rounded(radii::XXL - 1.0)
                .child(search_row)
                .child(body)
                .child(footer),
        );

    for sh in dialog_shadows(theme.mode) {
        panel = panel.box_shadow(sh);
    }

    el().key("command-palette-overlay")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .child(
            el().key("command-palette-scrim")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(pal.dialog_scrim)
                .backdrop_blur(8.0)
                .on_background_press(|s: &mut UiState| {
                    s.dispatch(UiAction::SetPalettePreviewTheme(None));
                    s.dispatch(UiAction::CloseCommandPalette);
                }),
        )
        .child(
            col()
                .key("command-palette-center")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .pt(90.0)
                .px(16.0)
                .items_center()
                .child(panel),
        )
}

fn legend_hint(keys: &[&str], label: &str, theme: &ResolvedTheme) -> El {
    row()
        .gap(5.0)
        .center_y()
        .child(
            Keybind::new(keys)
                .variant(KeybindVariant::Neutral)
                .build(&theme.kit),
        )
        .child(
            text(label)
                .font(theme.ty.xs)
                .color(theme.palette.text_muted),
        )
}

fn render_grouped_items_body(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let query = state.command_palette.query.text.trim();
    let items = filter_palette_items(state);

    let mut list = col()
        .key("cp-items-list")
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(2.0);

    if items.is_empty() {
        list = list.child(
            col()
                .key("cp-empty")
                .w_full()
                .py(48.0)
                .center()
                .gap(6.0)
                .child(icon(&icons::SEARCH, 18.0).color(pal.icon_muted))
                .child(
                    text("No matching results")
                        .font(theme.ty.sm_medium)
                        .color(pal.text),
                )
                .child(
                    text("Try a different search term.")
                        .font(theme.ty.xs)
                        .color(pal.text_muted),
                ),
        );
    } else {
        let selected_idx = state
            .command_palette
            .selected_index
            .min(items.len().saturating_sub(1));
        let mut last_group: Option<String> = None;

        for (idx, item) in items.iter().enumerate() {
            if last_group.as_deref() != Some(item.group.as_str()) {
                last_group = Some(item.group.clone());
                list = list.child(
                    row()
                        .key(format!("cp-grp-{idx}-{}", item.group))
                        .w_full()
                        .px(10.0)
                        .pt(if idx == 0 { 2.0 } else { 8.0 })
                        .pb(3.0)
                        .child(
                            text(item.group.clone())
                                .font(theme.ty.t2xs_medium)
                                .color(pal.text_muted),
                        ),
                );
            }

            let selected = idx == selected_idx;
            let ic = icons::by_name(&item.icon_name).unwrap_or(&icons::SPARKLES);
            let item_id = item.id.clone();

            let mut label_el = text(item.label.clone())
                .font(if selected {
                    theme.ty.sm_medium
                } else {
                    theme.ty.sm
                })
                .color(pal.text)
                .truncate();
            if !query.is_empty() {
                let spans =
                    highlight_spans(&item.label, query, pal.search_match, pal.search_match_fg);
                if !spans.is_empty() {
                    label_el = label_el.spans(spans).span_radius(3.0);
                }
            }

            let mut left_col = col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(1.0)
                .child(label_el);
            if let Some(detail) = &item.detail {
                left_col = left_col.child(
                    text(detail.clone())
                        .font(theme.ty.t2xs)
                        .color(pal.text_muted)
                        .truncate(),
                );
            }

            let mut row_el = row()
                .key(format!("cp-row-{idx}-{}", item.id))
                .role("option")
                .w_full()
                .min_h(31.0)
                .px(10.0)
                .py(5.0)
                .gap(10.0)
                .center_y()
                .radius(radii::LG)
                .fill(if selected {
                    pal.sidebar_row_active
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| execute_palette_item(s, &item_id))
                .child(icon(ic, 14.5).color(if selected { pal.text } else { pal.icon_muted }))
                .child(left_col);

            // Clean monochrome right-aligned shortcut text (matches `t3code-command-palette.png`)
            if let Some(sc) = &item.shortcut {
                row_el = row_el.child(
                    text(sc.clone())
                        .font(theme.ty.tnum_xs)
                        .color(pal.text_muted),
                );
            }

            list = list.child(row_el);
        }
    }

    col()
        .key("cp-body-scroll-host")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            col()
                .key("cp-body-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(list)
                .scroll_bar(&theme.kit),
        )
}

fn render_theme_picker_body(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let q = state.command_palette.query.text.trim().to_ascii_lowercase();

    let mut list = col()
        .key("cp-theme-list")
        .w_full()
        .padding(8.0)
        .gap(4.0);

    list = list.child(
        row()
            .w_full()
            .px(8.0)
            .py(4.0)
            .gap(6.0)
            .center_y()
            .child(
                text("Appearance")
                    .font(theme.ty.t2xs_medium)
                    .color(pal.text_muted),
            )
            .child(spacer())
            .children(
                [
                    (AppearanceMode::System, "System"),
                    (AppearanceMode::Light, "Light"),
                    (AppearanceMode::Dark, "Dark"),
                ]
                .into_iter()
                .map(|(mode, label)| {
                    let active = state.settings.appearance == mode;
                    row()
                        .key(format!("cp-app-{label}"))
                        .h(24.0)
                        .px(8.0)
                        .center()
                        .radius(radii::SM)
                        .fill(if active { pal.accent } else { pal.surface })
                        .border(1.0, pal.border)
                        .border_layout()
                        .cursor(Cursor::Pointer)
                        .on_press(move |s: &mut UiState| {
                            s.dispatch(UiAction::SetAppearanceMode(mode))
                        })
                        .child(
                            text(label)
                                .font(theme.ty.t2xs_medium)
                                .color(if active { pal.accent_fg } else { pal.text }),
                        )
                }),
            ),
    );

    for preset in ThemePreset::ALL {
        if !q.is_empty() && !preset.label().to_ascii_lowercase().contains(&q) {
            continue;
        }
        let active = state.palette_preview_theme.unwrap_or(state.settings.theme_preset) == preset;
        let orbs = preset.orbs();
        let orb_pair = row()
            .gap(5.0)
            .center_y()
            .child(
                el().size(14.0, 14.0)
                    .radius(radii::FULL)
                    .radial_gradient([0.35, 0.3], 12.0, [(0.0, orbs.light_top), (1.0, orbs.light_bottom)])
                    .border(1.0, pal.border),
            )
            .child(
                el().size(14.0, 14.0)
                    .radius(radii::FULL)
                    .radial_gradient([0.35, 0.3], 12.0, [(0.0, orbs.dark_top), (1.0, orbs.dark_bottom)])
                    .border(1.0, pal.border),
            );

        list = list.child(
            row()
                .key(format!("cp-theme-{}", preset.id()))
                .role("option")
                .w_full()
                .h(36.0)
                .px(10.0)
                .gap(10.0)
                .center_y()
                .radius(radii::LG)
                .fill(if active {
                    pal.sidebar_row_active
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_hover_change(move |s: &mut UiState, hovered: bool, _: &mut Tx| {
                    if hovered {
                        s.dispatch(UiAction::SetPalettePreviewTheme(Some(preset)));
                    } else if s.palette_preview_theme == Some(preset) {
                        s.dispatch(UiAction::SetPalettePreviewTheme(None));
                    }
                })
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::SetPalettePreviewTheme(None));
                    s.dispatch(UiAction::SetThemePreset(preset));
                    s.dispatch(UiAction::CloseCommandPalette);
                })
                .child(orb_pair)
                .child(
                    text(preset.label())
                        .font(if active {
                            theme.ty.sm_medium
                        } else {
                            theme.ty.sm
                        })
                        .color(pal.text)
                        .grow(1.0),
                )
                .child(if state.settings.theme_preset == preset {
                    icon(&icons::CHECK, 14.0).color(pal.accent)
                } else {
                    el().size(14.0, 14.0)
                }),
        );
    }

    col()
        .key("cp-theme-scroll-host")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            col()
                .key("cp-theme-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(list)
                .scroll_bar(&theme.kit),
        )
}

/// Filter current palette items across Commands, Files, and ProjectSearch modes.
pub fn filter_palette_items(state: &UiState) -> Vec<CommandPaletteItemVm> {
    let q = state.command_palette.query.text.trim().to_ascii_lowercase();

    // ProjectSearch mode: surface live `workspace_search_hits` when available
    if state.command_palette.mode == CommandPaletteMode::ProjectSearch {
        if !state.workspace_search_hits.is_empty() {
            return state
                .workspace_search_hits
                .iter()
                .map(|hit| CommandPaletteItemVm {
                    id: format!("file:{}:{}", hit.path, hit.line),
                    group: "Search Matches".into(),
                    label: format!("{}:{}", hit.path, hit.line),
                    detail: Some(hit.preview.clone()),
                    icon_name: "text-search".into(),
                    shortcut: None,
                })
                .collect();
        }
        if !state.command_palette.items.is_empty() {
            return state.command_palette.items.clone();
        }
    }

    // Files mode: prefer live `command_palette.items` from `SearchWorkspaceFiles`, falling back to `file_tree`
    if state.command_palette.mode == CommandPaletteMode::Files {
        if !state.command_palette.items.is_empty() {
            return state.command_palette.items.clone();
        }
        let mut files: Vec<CommandPaletteItemVm> = state
            .file_tree
            .iter()
            .filter(|n| !n.is_dir)
            .filter(|n| q.is_empty() || n.path.to_ascii_lowercase().contains(&q))
            .map(|f| CommandPaletteItemVm {
                id: format!("file:{}", f.path),
                group: "Files".into(),
                label: f.path.clone(),
                detail: None,
                icon_name: "file-text".into(),
                shortcut: None,
            })
            .collect();
        files.truncate(30);
        return files;
    }

    let source = if !state.command_palette.items.is_empty() {
        state.command_palette.items.clone()
    } else {
        default_palette_items(state)
    };

    if q.is_empty() {
        return source;
    }

    source
        .into_iter()
        .filter(|item| {
            item.label.to_ascii_lowercase().contains(&q)
                || item.group.to_ascii_lowercase().contains(&q)
                || item
                    .detail
                    .as_deref()
                    .is_some_and(|d| d.to_ascii_lowercase().contains(&q))
        })
        .collect()
}

fn default_palette_items(state: &UiState) -> Vec<CommandPaletteItemVm> {
    let proj_name = state
        .active_project()
        .map(|p| p.name.as_str())
        .unwrap_or("workspace");
    let branch_name = state
        .active_thread()
        .and_then(|t| t.branch.as_deref())
        .unwrap_or("main");

    let mut out = vec![
        CommandPaletteItemVm {
            id: "cmd-new-thread".into(),
            group: "Actions".into(),
            label: format!("New thread in {proj_name}"),
            detail: None,
            icon_name: "square-pen".into(),
            shortcut: Some("Ctrl+Shift+N".into()),
        },
        CommandPaletteItemVm {
            id: "cmd-toggle-diff".into(),
            group: "Actions".into(),
            label: "Toggle Changes / Diff Panel".into(),
            detail: None,
            icon_name: "diff".into(),
            shortcut: Some("Ctrl+D".into()),
        },
        CommandPaletteItemVm {
            id: "cmd-toggle-terminal".into(),
            group: "Actions".into(),
            label: "Toggle Terminal Drawer".into(),
            detail: None,
            icon_name: "terminal".into(),
            shortcut: Some("Ctrl+J".into()),
        },
        CommandPaletteItemVm {
            id: "cmd-new-thread-branch".into(),
            group: "Actions".into(),
            label: format!("New thread on {branch_name}"),
            detail: None,
            icon_name: "message-square-plus".into(),
            shortcut: None,
        },
        CommandPaletteItemVm {
            id: "cmd-change-theme".into(),
            group: "Actions".into(),
            label: "Change Theme…".into(),
            detail: None,
            icon_name: "paintbrush".into(),
            shortcut: Some("Ctrl+Alt+A".into()),
        },
        CommandPaletteItemVm {
            id: "cmd-open-usage".into(),
            group: "Actions".into(),
            label: "Open Usage & Limits".into(),
            detail: None,
            icon_name: "chart-no-axes-column".into(),
            shortcut: Some("Ctrl+U".into()),
        },
        CommandPaletteItemVm {
            id: "cmd-open-settings".into(),
            group: "Actions".into(),
            label: "Open Settings".into(),
            detail: None,
            icon_name: "settings".into(),
            shortcut: Some("Ctrl+,".into()),
        },
        CommandPaletteItemVm {
            id: "cmd-add-project".into(),
            group: "Actions".into(),
            label: "Add Project…".into(),
            detail: None,
            icon_name: "folder-plus".into(),
            shortcut: None,
        },
    ];

    for t in state.threads.iter().filter(|t| !t.archived).take(5) {
        out.push(CommandPaletteItemVm {
            id: format!("thread:{}", t.id),
            group: "Threads".into(),
            label: t.title.clone(),
            detail: Some(t.relative_time.clone()),
            icon_name: "messages-square".into(),
            shortcut: None,
        });
    }

    for f in state.file_tree.iter().filter(|n| !n.is_dir).take(6) {
        out.push(CommandPaletteItemVm {
            id: format!("file:{}", f.path),
            group: "Files".into(),
            label: f.path.clone(),
            detail: None,
            icon_name: "file-text".into(),
            shortcut: None,
        });
    }

    out
}

fn execute_palette_item(state: &mut UiState, id: &str) {
    if let Some(tid) = id.strip_prefix("thread:") {
        state.dispatch(UiAction::SelectThread(tid.to_string()));
        state.dispatch(UiAction::CloseCommandPalette);
        return;
    }
    if let Some(rest) = id.strip_prefix("file:") {
        let (path, line) = match rest.rsplit_once(':') {
            Some((p, l)) => match l.parse::<u32>() {
                Ok(n) => (p.to_string(), Some(n)),
                Err(_) => (rest.to_string(), None),
            },
            None => (rest.to_string(), None),
        };
        state.dispatch(UiAction::OpenFilePreview {
            path,
            highlight_line: line,
        });
        state.dispatch(UiAction::CloseCommandPalette);
        return;
    }
    match id {
        "cmd-new-thread" | "cmd-new-thread-branch" => {
            let pid = state.active_project().map(|p| p.id.clone());
            state.dispatch(UiAction::CreateNewThread {
                project_id: pid,
                env_mode: WorkspaceEnvMode::Local,
            });
            state.dispatch(UiAction::CloseCommandPalette);
        }
        "cmd-toggle-diff" => {
            state.dispatch(UiAction::OpenRightPanelTab {
                kind: RightPanelTabKind::Changes,
                title: "Diff".into(),
                target_ref: None,
            });
            state.dispatch(UiAction::CloseCommandPalette);
        }
        "cmd-split-diff" => {
            state.dispatch(UiAction::SetDiffLayout(
                crate::ui::state::DiffLayoutMode::Split,
            ));
            state.dispatch(UiAction::OpenRightPanelTab {
                kind: RightPanelTabKind::Changes,
                title: "Diff".into(),
                target_ref: None,
            });
            state.dispatch(UiAction::CloseCommandPalette);
        }
        "cmd-toggle-terminal" => {
            state.dispatch(UiAction::ToggleTerminalDrawer);
            state.dispatch(UiAction::CloseCommandPalette);
        }
        "cmd-change-theme" => {
            state.dispatch(UiAction::OpenCommandPalette(
                CommandPaletteMode::ThemePicker,
            ));
        }
        "cmd-open-usage" => {
            state.dispatch(UiAction::CloseCommandPalette);
            state.dispatch(UiAction::OpenUsage);
        }
        "cmd-open-settings" => {
            state.dispatch(UiAction::CloseCommandPalette);
            state.dispatch(UiAction::OpenSettings(SettingsCategory::Appearance));
        }
        "set-diffs" => {
            state.dispatch(UiAction::CloseCommandPalette);
            state.dispatch(UiAction::OpenSettings(SettingsCategory::DiffsAndPrs));
        }
        "cmd-add-project" => {
            state.dispatch(UiAction::CloseCommandPalette);
            state.dispatch(UiAction::OpenDialog(DialogVm::AddProject {
                path_input: String::new(),
                error: None,
            }));
        }
        other => {
            if state.threads.iter().any(|t| t.id == other) {
                state.dispatch(UiAction::SelectThread(other.to_string()));
            }
            state.dispatch(UiAction::ExecuteCommandPaletteItem(other.to_string()));
        }
    }
}
