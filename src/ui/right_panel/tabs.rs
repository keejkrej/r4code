//! Right Panel top `52px` tab strip matching `t3code-diff-and-details.png` &
//! `t3code-files-preview.png` 1:1 (aligns with main titlebar height).

use rune::{Color, Cursor, Cx, El, icon, row, spacer, text};

use crate::ui::state::{RightPanelTabKind, RightPanelTabVm, UiAction, UiState};
use crate::ui::theme::{ResolvedTheme, icons, layout, radii, rgb};

/// Render the `52px` Right Panel header tab bar (`Diff  +` / `Files  mod.rs  +` left;
/// maximize / terminal / close-panel icons right), reserving `cx.chrome_insets().trailing`
/// so Windows caption buttons never overlap the right-aligned panel controls.
pub fn right_panel_tabs(state: &UiState, theme: &ResolvedTheme, cx: &Cx<UiState>) -> El {
    let pal = &theme.palette;
    let trailing_inset = cx.chrome_insets().trailing;
    let active_id = state
        .active_right_tab_id
        .as_deref()
        .or_else(|| state.right_panel_tabs.first().map(|t| t.id.as_str()));

    let mut strip = row()
        .key("rp-tab-items")
        .h_full()
        .gap(4.0)
        .pl(12.0)
        .center_y()
        .no_window_drag();

    for tab in &state.right_panel_tabs {
        let is_active = active_id == Some(tab.id.as_str());
        strip = strip.child(tab_item(tab, is_active, theme));
    }

    // Subtle `+` new tab trigger right next to tabs (opens Files or Changes).
    let next_kind = if state
        .right_panel_tabs
        .iter()
        .any(|t| t.kind == RightPanelTabKind::Files)
    {
        RightPanelTabKind::Changes
    } else {
        RightPanelTabKind::Files
    };
    let next_title = match next_kind {
        RightPanelTabKind::Changes => "Diff",
        _ => "Files",
    };

    strip = strip.child(
        row()
            .key("rp-tab-add")
            .label("New right panel tab (Ctrl+T)")
            .size(26.0, 26.0)
            .center()
            .radius(radii::MD)
            .hover_fill(pal.toolbar_control_hover)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut UiState| {
                s.dispatch(UiAction::OpenRightPanelTab {
                    kind: next_kind,
                    title: next_title.to_string(),
                    target_ref: None,
                });
            })
            .child(icon(&icons::PLUS, 14.0).color(pal.icon_muted)),
    );

    let scroller = row()
        .key("rp-tabs-scroll")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .scroll_x()
        .child(strip);

    let max_icon = if state.right_panel_maximized {
        &icons::MINIMIZE_2
    } else {
        &icons::MAXIMIZE_2
    };
    let max_label = if state.right_panel_maximized {
        "Restore panel (Ctrl+Alt+E)"
    } else {
        "Maximize panel (Ctrl+Alt+E)"
    };

    let controls = row()
        .key("rp-tab-controls")
        .gap(4.0)
        .center_y()
        .pr(trailing_inset + 12.0)
        .no_window_drag()
        .child(chrome_icon_btn(
            "rp-btn-maximize",
            max_icon,
            max_label,
            state.right_panel_maximized,
            theme,
            |s| s.dispatch(UiAction::ToggleRightPanelMaximized),
        ))
        .child(chrome_icon_btn(
            "rp-btn-terminal",
            &icons::PANEL_BOTTOM,
            "Toggle terminal drawer (Ctrl+J)",
            state.terminal_open,
            theme,
            |s| s.dispatch(UiAction::ToggleTerminalDrawer),
        ))
        .child(chrome_icon_btn(
            "rp-btn-close-panel",
            &icons::PANEL_RIGHT,
            "Toggle right panel (Ctrl+Alt+B)",
            true,
            theme,
            |s| s.dispatch(UiAction::ToggleRightPanel),
        ));

    row()
        .key("rp-tabs-bar")
        .w_full()
        .h(layout::TITLEBAR_HEIGHT)
        .center_y()
        .fill(pal.canvas)
        .window_drag()
        .child(scroller)
        .child(spacer().min_w(12.0).h_full().window_drag())
        .child(controls)
}

fn tab_item(tab: &RightPanelTabVm, active: bool, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let select_id = tab.id.clone();
    let mid_close_id = tab.id.clone();

    let (ic, ic_color) = tab_icon_and_color(tab, active, theme);
    let fg = if active { pal.text } else { pal.text_muted };

    row()
        .key(format!("rp-tab-{}", tab.id))
        .label(format!("{} tab", tab.title))
        .h(30.0)
        .max_w(180.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(radii::MD)
        .fill(Color::TRANSPARENT)
        .hover_fill(pal.toolbar_control_hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut UiState| {
            s.dispatch(UiAction::SelectRightPanelTab(select_id.clone()));
        })
        .on_middle_press(move |s: &mut UiState, _tx| {
            s.dispatch(UiAction::CloseRightPanelTab(mid_close_id.clone()));
        })
        .child(icon(ic, 14.0).color(ic_color))
        .child(
            text(tab.title.clone())
                .font(if active {
                    theme.ty.xs_medium
                } else {
                    theme.ty.xs
                })
                .color(fg)
                .truncate()
                .min_w(0.0),
        )
}

fn tab_icon_and_color(
    tab: &RightPanelTabVm,
    active: bool,
    theme: &ResolvedTheme,
) -> (&'static rune::Icon, Color) {
    let pal = &theme.palette;
    match tab.kind {
        RightPanelTabKind::Changes => (
            &icons::DIFF,
            if active { pal.text } else { pal.icon_muted },
        ),
        RightPanelTabKind::Files => (
            &icons::FOLDER_TREE,
            if active { pal.text } else { pal.icon_muted },
        ),
        RightPanelTabKind::FilePreview => {
            let path = tab.target_ref.as_deref().unwrap_or(&tab.title);
            file_badge_icon_and_color(path, theme)
        }
        RightPanelTabKind::SideChat => (
            &icons::MESSAGES_SQUARE,
            if active { pal.text } else { pal.icon_muted },
        ),
        RightPanelTabKind::Terminal => (
            &icons::TERMINAL,
            if active { pal.text } else { pal.icon_muted },
        ),
        RightPanelTabKind::PullRequest => (
            &icons::GIT_PULL_REQUEST,
            if active { pal.success_fg } else { pal.icon_muted },
        ),
        RightPanelTabKind::Issue => (
            &icons::CIRCLE_DOT,
            if active { pal.success_fg } else { pal.icon_muted },
        ),
    }
}

/// Colored language/file icon matching `t3code-files-preview.png` (Rust orange, TS blue, MD green, TOML neutral).
pub(crate) fn file_badge_icon_and_color(
    path: &str,
    theme: &ResolvedTheme,
) -> (&'static rune::Icon, Color) {
    let pal = &theme.palette;
    let lower = path.trim().to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or(lower.as_str());
    match ext {
        "rs" => (&icons::RUST_FILE, rgb(0xe06c3e)),
        "ts" | "tsx" | "js" | "jsx" => (&icons::TS_FILE, rgb(0x60a5fa)),
        "md" | "markdown" => (&icons::MD_FILE, rgb(0x4ade80)),
        "toml" | "json" | "jsonc" | "yaml" | "yml" => (&icons::JSON_FILE, pal.text_muted),
        "sh" | "bash" | "zsh" | "ps1" => (&icons::SHELL_FILE, pal.success_fg),
        _ => (icons::language_icon(path), pal.icon_muted),
    }
}

fn chrome_icon_btn(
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
        .size(28.0, 28.0)
        .center()
        .radius(radii::MD)
        .fill(if active {
            pal.surface
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(pal.toolbar_control_hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(icon(ic, 15.0).color(if active { pal.text } else { pal.icon_muted }))
}
