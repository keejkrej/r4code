//! Right Panel host (`540px` default, `360px`..`70%vw`, full-height `y: 0..900` with
//! `52px` top tab strip) and compact floating Thread Details card (`280px`).

pub mod diff_view;
pub mod file_preview;
pub mod file_tree;
pub mod tabs;
pub mod thread_details;

use rune::{
    Color, Cursor, Cx, Drag, El, Key, KeyEvent, Phase, ScrollSpec, Tx, col, el, icon, row, spacer,
    text, text_input,
};
use rune_kit::{Markdown, ScrollBar};

use crate::ui::state::{
    ComposerAttachmentKind, ComposerAttachmentVm, IssueItemVm, PrStateVm, PullRequestItemVm,
    RightPanelTabKind, RightPanelTabVm, ThreadStatus, TimelineEntryVm, ToastKind, UiAction,
    UiState,
};
use crate::ui::terminal::viewport::terminal_tab_body;
use crate::ui::theme::{ResolvedTheme, icons, layout, radii, status_pill_style};

/// Public entrypoint for the compact floating Thread Details card (`280px`, `r: 14px`).
pub fn thread_details_view(state: &UiState, theme: &ResolvedTheme, cx: &mut Cx<UiState>) -> El {
    thread_details::thread_details_view(state, theme, cx)
}

/// Public entrypoint for the Tabbed Right Panel (`540px` default, resizable left border,
/// supports Diff / Files / File Preview / PR / Issue / Side-chat / Terminal tabs).
pub fn right_panel_view(state: &UiState, theme: &ResolvedTheme, cx: &mut Cx<UiState>) -> El {
    if !state.right_panel_open {
        return el().key("right-panel-closed").w(0.0).h_full();
    }

    let pal = &theme.palette;

    // Subtle left drag-resize grip (works both standalone and inside shell_view).
    let resize_handle = if state.right_panel_maximized {
        el().key("rp-resize-hidden").w(0.0).h_full()
    } else {
        el().key("rp-resize-handle")
            .w(2.0)
            .h_full()
            .cursor(Cursor::ResizeEw)
            .fill(Color::TRANSPARENT)
            .hover_fill(pal.accent.alpha(0.35))
            .on_drag(|s: &mut UiState, d: &mut Drag, _tx| match d.phase {
                Phase::Down => {
                    d.data = s.right_panel_width;
                }
                Phase::Move => {
                    s.dispatch(UiAction::SetRightPanelWidth(d.data - d.dx));
                }
                Phase::Up => {
                    if d.cancelled() {
                        s.dispatch(UiAction::SetRightPanelWidth(d.data));
                    }
                }
            })
            .on_double_press(|s: &mut UiState| {
                s.dispatch(UiAction::SetRightPanelWidth(layout::RIGHT_PANEL_DEFAULT_W));
            })
    };

    let active_tab = state
        .active_right_tab_id
        .as_deref()
        .and_then(|id| state.right_panel_tabs.iter().find(|t| t.id == id))
        .or_else(|| state.right_panel_tabs.first());

    let content = match active_tab {
        Some(tab) => match tab.kind {
            RightPanelTabKind::Changes => diff_view::diff_panel_view(state, theme, cx),
            RightPanelTabKind::Files => file_tree::file_explorer_view(state, theme, cx),
            RightPanelTabKind::FilePreview => file_preview::file_preview_view(state, theme, cx),
            RightPanelTabKind::PullRequest => pr_detail_tab_view(tab, state, theme),
            RightPanelTabKind::Issue => issue_detail_tab_view(tab, state, theme),
            RightPanelTabKind::SideChat => side_chat_tab_view(tab, state, theme),
            RightPanelTabKind::Terminal => right_panel_terminal_view(state, theme),
        },
        None => empty_right_panel_view(theme),
    };

    let inner = col()
        .key("right-panel-inner")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .h_full()
        .fill(pal.canvas)
        .child(tabs::right_panel_tabs(state, theme, cx))
        .child(content);

    row()
        .key("right-panel-host")
        .w_full()
        .h_full()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .fill(pal.canvas)
        .child(resize_handle)
        .child(inner)
}

fn empty_right_panel_view(theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    col()
        .key("rp-empty")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .center()
        .gap(10.0)
        .padding(24.0)
        .child(
            text("Open a tab to inspect changes or files")
                .font(theme.ty.xs_medium)
                .color(pal.text_muted),
        )
        .child(
            row()
                .gap(8.0)
                .child(empty_open_btn(
                    "rp-empty-diff",
                    &icons::DIFF,
                    "Diff",
                    RightPanelTabKind::Changes,
                    theme,
                ))
                .child(empty_open_btn(
                    "rp-empty-files",
                    &icons::FOLDER_TREE,
                    "Files",
                    RightPanelTabKind::Files,
                    theme,
                )),
        )
}

fn empty_open_btn(
    key: &'static str,
    ic: &'static rune::Icon,
    label: &'static str,
    kind: RightPanelTabKind,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    row()
        .key(key)
        .label(format!("Open {label}"))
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
        .on_press(move |s: &mut UiState| {
            s.dispatch(UiAction::OpenRightPanelTab {
                kind,
                title: label.to_string(),
                target_ref: None,
            });
        })
        .child(icon(ic, 13.0).color(pal.text))
        .child(text(label).font(theme.ty.xs_medium).color(pal.text))
}

/// Real Pull Requests tab backed by `state.pull_requests` (and `thread_details.linked_prs`),
/// matching `t3code-pull-requests.png` toolbar (`Q Search...`, `Sort`, `Filters`, `All`, `Refresh`)
/// and clean skeleton loading rows when empty.
fn pr_detail_tab_view(tab: &RightPanelTabVm, state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;

    // Collect real PRs from `state.pull_requests`; fall back to `linked_prs` if none loaded yet.
    let items: Vec<PullRequestItemVm> = if !state.pull_requests.is_empty() {
        state.pull_requests.clone()
    } else {
        state
            .thread_details
            .linked_prs
            .iter()
            .map(|b| PullRequestItemVm {
                number: b.number,
                title: b.title.clone(),
                author: String::new(),
                branch: state.thread_details.branch.clone(),
                state: b.state,
                checks_passed: b.checks_passed,
                url: None,
                updated_at: String::new(),
            })
            .collect()
    };

    let toolbar = row()
        .key("pr-toolbar")
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(6.0)
        .center_y()
        .fill(pal.canvas)
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border)
        .border_layout()
        .child(
            row()
                .key("pr-search-box")
                .label("Search pull requests")
                .grow(1.0)
                .min_w(0.0)
                .h(30.0)
                .px(8.0)
                .gap(6.0)
                .center_y()
                .radius(radii::MD)
                .fill(pal.surface)
                .border(1.0, pal.border)
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| {
                    s.dispatch(UiAction::LoadPullRequests);
                })
                .child(icon(&icons::SEARCH, 13.0).color(pal.icon_muted))
                .child(
                    text("Search pull requests, or label:bug")
                        .font(theme.ty.xs)
                        .color(pal.placeholder)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                ),
        )
        .child(list_toolbar_btn(
            "pr-sort-btn",
            &icons::CHEVRONS_UP_DOWN,
            "Sort",
            "Sort pull requests",
            theme,
            |s| s.dispatch(UiAction::LoadPullRequests),
        ))
        .child(list_toolbar_btn(
            "pr-filters-btn",
            &icons::LIST_PLUS,
            "Filters",
            "Filter pull requests",
            theme,
            |s| s.dispatch(UiAction::LoadPullRequests),
        ))
        .child(list_toolbar_btn(
            "pr-all-btn",
            &icons::GIT_PULL_REQUEST,
            "All",
            "Show all pull requests",
            theme,
            |s| s.dispatch(UiAction::LoadPullRequests),
        ))
        .child(
            row()
                .key("pr-refresh-btn")
                .label("Refresh pull requests")
                .size(30.0, 30.0)
                .center()
                .radius(radii::MD)
                .fill(pal.surface)
                .hover_fill(pal.toolbar_control_hover)
                .border(1.0, pal.border)
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| s.dispatch(UiAction::LoadPullRequests))
                .child(icon(&icons::REFRESH_CW, 13.0).color(pal.icon_muted)),
        );

    let body = if items.is_empty() {
        col()
            .key("pr-empty-state")
            .w_full()
            .px(12.0)
            .py(10.0)
            .gap(12.0)
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(
                        text("No pull requests loaded")
                            .font(theme.ty.xs)
                            .color(pal.text_muted),
                    )
                    .child(spacer())
                    .child(
                        row()
                            .key("pr-load-btn")
                            .label("Load pull requests")
                            .h(24.0)
                            .px(8.0)
                            .gap(5.0)
                            .center()
                            .radius(radii::SM)
                            .fill(pal.toolbar_control)
                            .hover_fill(pal.toolbar_control_hover)
                            .border(1.0, pal.input)
                            .border_layout()
                            .cursor(Cursor::Pointer)
                            .on_press(|s: &mut UiState| s.dispatch(UiAction::LoadPullRequests))
                            .child(icon(&icons::REFRESH_CW, 11.5).color(pal.text))
                            .child(
                                text("Load pull requests")
                                    .font(theme.ty.t2xs_medium)
                                    .color(pal.text)
                                    .nowrap(),
                            ),
                    ),
            )
            .child(tracker_skeleton_rows("pr-skel", theme))
    } else {
        let mut list = col()
            .key("pr-list-items")
            .w_full()
            .padding(12.0)
            .gap(8.0);
        for pr in &items {
            list = list.child(pr_item_card(pr, theme));
        }
        list
    };

    col()
        .key(format!("rp-pr-{}", tab.id))
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .child(toolbar)
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .scroll(ScrollSpec::default())
                .child(body)
                .scroll_bar(&theme.kit),
        )
}

fn list_toolbar_btn(
    key: &'static str,
    ic: &'static rune::Icon,
    label: &'static str,
    a11y_label: &'static str,
    theme: &ResolvedTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    let pal = &theme.palette;
    row()
        .key(key)
        .label(a11y_label)
        .h(30.0)
        .px(8.0)
        .gap(5.0)
        .center()
        .radius(radii::MD)
        .fill(pal.surface)
        .hover_fill(pal.toolbar_control_hover)
        .border(1.0, pal.border)
        .border_layout()
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(icon(ic, 12.5).color(pal.icon_muted))
        .child(
            text(label)
                .font(theme.ty.xs_medium)
                .color(pal.text)
                .nowrap(),
        )
}

fn tracker_skeleton_rows(prefix: &'static str, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let widths: [(f32, f32); 5] = [
        (240.0, 160.0),
        (170.0, 140.0),
        (210.0, 165.0),
        (260.0, 110.0),
        (185.0, 145.0),
    ];

    let mut stack = col().key(format!("{prefix}-list")).w_full().gap(14.0);
    for (idx, (top_w, sub_w)) in widths.iter().enumerate() {
        stack = stack.child(
            row()
                .key(format!("{prefix}-{idx}"))
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    el().size(12.0, 12.0)
                        .radius(radii::FULL)
                        .fill(pal.surface),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(6.0)
                        .child(
                            el().w(*top_w)
                                .max_w(320.0)
                                .h(10.0)
                                .radius(radii::SM)
                                .fill(pal.surface),
                        )
                        .child(
                            el().w(*sub_w)
                                .max_w(240.0)
                                .h(8.0)
                                .radius(radii::SM)
                                .fill(pal.surface.alpha(0.7)),
                        ),
                )
                .child(
                    col()
                        .items_end()
                        .gap(6.0)
                        .child(el().w(34.0).h(8.0).radius(radii::SM).fill(pal.surface))
                        .child(
                            el().w(48.0)
                                .h(8.0)
                                .radius(radii::SM)
                                .fill(pal.surface.alpha(0.7)),
                        ),
                ),
        );
    }
    stack
}

fn pr_item_card(pr: &PullRequestItemVm, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let (state_label, state_color) = match pr.state {
        PrStateVm::Open => ("Open", pal.success_fg),
        PrStateVm::Draft => ("Draft", pal.text_muted),
        PrStateVm::Merged => ("Merged", pal.guest_fg),
        PrStateVm::Closed => ("Closed", pal.error_fg),
    };
    let pr_ref = format!("PR #{}", pr.number);
    let pr_title = pr.title.clone();
    let pr_url = pr.url.clone();

    let mut top = row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(
            row()
                .px(6.0)
                .h(18.0)
                .gap(4.0)
                .center()
                .radius(radii::FULL)
                .fill(state_color.alpha(0.16))
                .child(icon(&icons::GIT_PULL_REQUEST, 11.0).color(state_color))
                .child(
                    text(state_label)
                        .font(theme.ty.t3xs)
                        .color(state_color)
                        .nowrap(),
                ),
        )
        .child(
            text(format!("#{}", pr.number))
                .font(theme.ty.tnum_2xs)
                .color(pal.text_muted)
                .nowrap(),
        )
        .child(spacer())
        .child(
            icon(
                if pr.checks_passed {
                    &icons::CIRCLE_CHECK
                } else {
                    &icons::CIRCLE_ALERT
                },
                13.0,
            )
            .color(if pr.checks_passed {
                pal.success_fg
            } else {
                pal.warning_fg
            }),
        );

    if let Some(url) = pr_url {
        top = top.child(
            row()
                .key(format!("pr-ext-{}", pr.number))
                .label(format!("Open PR #{} in browser", pr.number))
                .size(20.0, 20.0)
                .center()
                .radius(radii::SM)
                .hover_fill(pal.toolbar_control_hover)
                .cursor(Cursor::Pointer)
                .on_press_tx(move |_s: &mut UiState, tx| {
                    let _ = tx.open_url(&url);
                })
                .child(icon(&icons::EXTERNAL_LINK, 11.5).color(pal.icon_muted)),
        );
    }

    let mut meta = row().w_full().gap(8.0).center_y();
    if !pr.branch.is_empty() {
        meta = meta.child(
            row()
                .gap(4.0)
                .center_y()
                .child(icon(&icons::GIT_BRANCH, 11.0).color(pal.icon_muted))
                .child(
                    text(pr.branch.clone())
                        .font(theme.ty.t3xs)
                        .color(pal.text_muted)
                        .truncate(),
                ),
        );
    }
    if !pr.author.is_empty() {
        meta = meta.child(
            text(format!("@{}", pr.author))
                .font(theme.ty.t3xs)
                .color(pal.text_muted)
                .nowrap(),
        );
    }
    meta = meta.child(spacer());
    if !pr.updated_at.is_empty() {
        meta = meta.child(
            text(pr.updated_at.clone())
                .font(theme.ty.t3xs)
                .color(pal.icon_muted)
                .nowrap(),
        );
    }

    col()
        .key(format!("pr-card-{}", pr.number))
        .label(format!("Attach PR #{} to chat", pr.number))
        .w_full()
        .padding(10.0)
        .gap(6.0)
        .radius(radii::LG)
        .fill(pal.surface)
        .hover_fill(pal.toolbar_control_hover)
        .border(1.0, pal.border)
        .border_layout()
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut UiState| {
            s.dispatch(UiAction::AddAttachment(ComposerAttachmentVm {
                id: format!("pr-{}", pr_ref),
                kind: ComposerAttachmentKind::File,
                label: pr_ref.clone(),
                path_or_detail: format!("{pr_ref}: {pr_title}"),
            }));
            s.notify(ToastKind::Info, format!("Attached {pr_ref} to chat"));
        })
        .child(top)
        .child(
            text(pr.title.clone())
                .font(theme.ty.xs_medium)
                .color(pal.text)
                .wrap(),
        )
        .child(meta)
}

/// Real Issues tab backed by `state.issues`, matching `t3code-issues.png` toolbar
/// (`Q Search issues`, `Sort`, `Filters`, `Views`, `Refresh`) and skeleton rows when empty.
fn issue_detail_tab_view(tab: &RightPanelTabVm, state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;

    let toolbar = row()
        .key("issues-toolbar")
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(6.0)
        .center_y()
        .fill(pal.canvas)
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border)
        .border_layout()
        .child(
            row()
                .key("issues-search-box")
                .label("Search issues")
                .grow(1.0)
                .min_w(0.0)
                .h(30.0)
                .px(8.0)
                .gap(6.0)
                .center_y()
                .radius(radii::MD)
                .fill(pal.surface)
                .border(1.0, pal.border)
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| {
                    s.dispatch(UiAction::LoadIssues);
                })
                .child(icon(&icons::SEARCH, 13.0).color(pal.icon_muted))
                .child(
                    text("Search issues")
                        .font(theme.ty.xs)
                        .color(pal.placeholder)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                ),
        )
        .child(list_toolbar_btn(
            "issues-sort-btn",
            &icons::CHEVRONS_UP_DOWN,
            "Sort",
            "Sort issues",
            theme,
            |s| s.dispatch(UiAction::LoadIssues),
        ))
        .child(list_toolbar_btn(
            "issues-filters-btn",
            &icons::LIST_PLUS,
            "Filters",
            "Filter issues",
            theme,
            |s| s.dispatch(UiAction::LoadIssues),
        ))
        .child(list_toolbar_btn(
            "issues-views-btn",
            &icons::CLIPBOARD_LIST,
            "Views",
            "Issue views",
            theme,
            |s| s.dispatch(UiAction::LoadIssues),
        ))
        .child(
            row()
                .key("issues-refresh-btn")
                .label("Refresh issues")
                .size(30.0, 30.0)
                .center()
                .radius(radii::MD)
                .fill(pal.surface)
                .hover_fill(pal.toolbar_control_hover)
                .border(1.0, pal.border)
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| s.dispatch(UiAction::LoadIssues))
                .child(icon(&icons::REFRESH_CW, 13.0).color(pal.icon_muted)),
        );

    let body = if state.issues.is_empty() {
        col()
            .key("issues-empty-state")
            .w_full()
            .px(12.0)
            .py(10.0)
            .gap(12.0)
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(
                        text("No issues loaded")
                            .font(theme.ty.xs)
                            .color(pal.text_muted),
                    )
                    .child(spacer())
                    .child(
                        row()
                            .key("issues-load-btn")
                            .label("Load issues")
                            .h(24.0)
                            .px(8.0)
                            .gap(5.0)
                            .center()
                            .radius(radii::SM)
                            .fill(pal.toolbar_control)
                            .hover_fill(pal.toolbar_control_hover)
                            .border(1.0, pal.input)
                            .border_layout()
                            .cursor(Cursor::Pointer)
                            .on_press(|s: &mut UiState| s.dispatch(UiAction::LoadIssues))
                            .child(icon(&icons::REFRESH_CW, 11.5).color(pal.text))
                            .child(
                                text("Load issues")
                                    .font(theme.ty.t2xs_medium)
                                    .color(pal.text)
                                    .nowrap(),
                            ),
                    ),
            )
            .child(tracker_skeleton_rows("issues-skel", theme))
    } else {
        let mut list = col()
            .key("issues-list-items")
            .w_full()
            .padding(12.0)
            .gap(8.0);
        for issue in &state.issues {
            list = list.child(issue_item_card(issue, theme));
        }
        list
    };

    col()
        .key(format!("rp-issue-{}", tab.id))
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .child(toolbar)
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .scroll(ScrollSpec::default())
                .child(body)
                .scroll_bar(&theme.kit),
        )
}

fn issue_item_card(issue: &IssueItemVm, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let state_color = if issue.open {
        pal.success_fg
    } else {
        pal.guest_fg
    };
    let issue_ref = format!("Issue #{}", issue.number);
    let issue_title = issue.title.clone();
    let issue_url = issue.url.clone();

    let mut top = row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(
            row()
                .px(6.0)
                .h(18.0)
                .gap(4.0)
                .center()
                .radius(radii::FULL)
                .fill(state_color.alpha(0.16))
                .child(icon(&icons::CIRCLE_DOT, 11.0).color(state_color))
                .child(
                    text(if issue.open { "Open" } else { "Closed" })
                        .font(theme.ty.t3xs)
                        .color(state_color)
                        .nowrap(),
                ),
        )
        .child(
            text(format!("#{}", issue.number))
                .font(theme.ty.tnum_2xs)
                .color(pal.text_muted)
                .nowrap(),
        )
        .child(spacer());

    if let Some(url) = issue_url {
        top = top.child(
            row()
                .key(format!("issue-ext-{}", issue.number))
                .label(format!("Open issue #{} in browser", issue.number))
                .size(20.0, 20.0)
                .center()
                .radius(radii::SM)
                .hover_fill(pal.toolbar_control_hover)
                .cursor(Cursor::Pointer)
                .on_press_tx(move |_s: &mut UiState, tx| {
                    let _ = tx.open_url(&url);
                })
                .child(icon(&icons::EXTERNAL_LINK, 11.5).color(pal.icon_muted)),
        );
    }

    let mut card = col()
        .key(format!("issue-card-{}", issue.number))
        .label(format!("Attach issue #{} to chat", issue.number))
        .w_full()
        .padding(10.0)
        .gap(6.0)
        .radius(radii::LG)
        .fill(pal.surface)
        .hover_fill(pal.toolbar_control_hover)
        .border(1.0, pal.border)
        .border_layout()
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut UiState| {
            s.dispatch(UiAction::AddAttachment(ComposerAttachmentVm {
                id: format!("issue-{}", issue_ref),
                kind: ComposerAttachmentKind::File,
                label: issue_ref.clone(),
                path_or_detail: format!("{issue_ref}: {issue_title}"),
            }));
            s.notify(ToastKind::Info, format!("Attached {issue_ref} to chat"));
        })
        .child(top)
        .child(
            text(issue.title.clone())
                .font(theme.ty.xs_medium)
                .color(pal.text)
                .wrap(),
        );

    if !issue.labels.is_empty() {
        let mut labels_row = row().w_full().gap(4.0).flex_wrap();
        for lbl in &issue.labels {
            labels_row = labels_row.child(
                row()
                    .px(6.0)
                    .h(18.0)
                    .center()
                    .radius(radii::FULL)
                    .fill(pal.toolbar_control)
                    .border(1.0, pal.border)
                    .border_layout()
                    .child(text(lbl.clone()).font(theme.ty.t3xs).color(pal.text_muted)),
            );
        }
        card = card.child(labels_row);
    }

    if !issue.author.is_empty() || !issue.updated_at.is_empty() {
        card = card.child(
            row()
                .w_full()
                .gap(8.0)
                .child(
                    text(if issue.author.is_empty() {
                        String::new()
                    } else {
                        format!("@{}", issue.author)
                    })
                    .font(theme.ty.t3xs)
                    .color(pal.text_muted),
                )
                .child(spacer())
                .child(
                    text(issue.updated_at.clone())
                        .font(theme.ty.t3xs)
                        .color(pal.icon_muted),
                ),
        );
    }

    card
}

/// Real Side-chat / Subagent thread tab renderer showing real child thread messages.
fn side_chat_tab_view(tab: &RightPanelTabVm, state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let target_id = tab.target_ref.clone();

    let thread_vm = target_id
        .as_deref()
        .and_then(|id| state.threads.iter().find(|t| t.id == id));
    let linked_child = target_id.as_deref().and_then(|id| {
        state
            .thread_details
            .child_threads
            .iter()
            .find(|(cid, _, _)| cid == id)
    });
    let status = thread_vm
        .map(|t| t.status)
        .or_else(|| linked_child.map(|(_, _, st)| *st))
        .unwrap_or(ThreadStatus::Idle);
    let pill = status_pill_style(status, theme.mode);

    let mut header = row()
        .key("sidechat-hdr")
        .w_full()
        .h(36.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(pal.canvas)
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border)
        .border_layout()
        .child(icon(&icons::BOT, 14.0).color(pal.text_muted))
        .child(
            text(
                thread_vm
                    .map(|t| t.title.clone())
                    .unwrap_or_else(|| tab.title.clone()),
            )
            .font(theme.ty.xs_medium)
            .color(pal.text)
            .truncate()
            .grow(1.0)
            .min_w(0.0),
        );

    if status != ThreadStatus::Idle {
        header = header.child(
            row()
                .gap(4.0)
                .center_y()
                .child(el().size(6.0, 6.0).radius(radii::FULL).fill(pill.dot))
                .child(text(pill.label).font(theme.ty.t2xs).color(pill.text).nowrap()),
        );
    }

    if let Some(tid) = target_id.clone() {
        header = header.child(
            row()
                .key("sidechat-open-main")
                .label("Open thread in main view")
                .h(24.0)
                .px(8.0)
                .gap(4.0)
                .center()
                .radius(radii::SM)
                .fill(pal.toolbar_control)
                .hover_fill(pal.toolbar_control_hover)
                .border(1.0, pal.border)
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::SelectThread(tid.clone()));
                })
                .child(icon(&icons::ARROW_UP_LEFT, 11.5).color(pal.text_muted))
                .child(
                    text("Open in main")
                        .font(theme.ty.t2xs_medium)
                        .color(pal.text)
                        .nowrap(),
                ),
        );
    }

    let entries = target_id
        .as_deref()
        .and_then(|id| state.timeline_by_thread.get(id))
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let body = if entries.is_empty() {
        col()
            .key("sidechat-empty")
            .w_full()
            .padding(24.0)
            .center()
            .gap(8.0)
            .child(icon(&icons::MESSAGES_SQUARE, 22.0).color(pal.icon_muted))
            .child(
                text("No messages in this side chat yet")
                    .font(theme.ty.xs_medium)
                    .color(pal.text_muted),
            )
    } else {
        let mut msg_col = col()
            .key("sidechat-messages")
            .w_full()
            .padding(12.0)
            .gap(10.0);

        for (idx, entry) in entries.iter().enumerate() {
            msg_col = msg_col.child(side_chat_entry_view(idx, entry, theme));
        }
        msg_col
    };

    let send_thread_id = target_id
        .clone()
        .or_else(|| state.active_thread_id.clone())
        .unwrap_or_else(|| tab.id.clone());
    let enter_thread_id = send_thread_id.clone();
    let has_reply_text = !state.side_chat_input_edit.text.trim().is_empty();

    let reply_input = text_input(&state.side_chat_input_edit, theme.ty.xs)
        .key("sidechat-reply-input")
        .label("Reply in side chat")
        .single_line()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .color(pal.text)
        .placeholder("Reply in side chat...", pal.placeholder)
        .on_edit(|s: &mut UiState| &mut s.side_chat_input_edit)
        .on_input_key(move |s: &mut UiState, ev: &KeyEvent, _tx: &mut Tx| {
            if matches!(ev.key, Key::Enter) && !ev.mods.shift {
                let text = s.side_chat_input_edit.text.trim().to_string();
                if !text.is_empty() {
                    s.dispatch(UiAction::SendSideChatMessage {
                        thread_id: enter_thread_id.clone(),
                        text,
                    });
                }
                return true;
            }
            false
        });

    let composer_bar = row()
        .key("sidechat-composer")
        .w_full()
        .px(10.0)
        .py(8.0)
        .fill(pal.canvas)
        .border_sides([1.0, 0.0, 0.0, 0.0], pal.border)
        .border_layout()
        .child(
            row()
                .key("sidechat-composer-box")
                .grow(1.0)
                .min_w(0.0)
                .px(10.0)
                .py(5.0)
                .gap(8.0)
                .center_y()
                .radius(radii::LG)
                .fill(pal.surface)
                .border(1.0, pal.border)
                .border_layout()
                .child(reply_input)
                .child(
                    row()
                        .key("sidechat-send-btn")
                        .label("Send side chat message")
                        .size(24.0, 24.0)
                        .center()
                        .radius(radii::FULL)
                        .fill(if has_reply_text {
                            pal.accent
                        } else {
                            pal.toolbar_control
                        })
                        .hover_fill(if has_reply_text {
                            pal.accent.alpha(0.85)
                        } else {
                            pal.toolbar_control_hover
                        })
                        .cursor(Cursor::Pointer)
                        .on_press(move |s: &mut UiState| {
                            let text = s.side_chat_input_edit.text.trim().to_string();
                            if !text.is_empty() {
                                s.dispatch(UiAction::SendSideChatMessage {
                                    thread_id: send_thread_id.clone(),
                                    text,
                                });
                            }
                        })
                        .child(icon(&icons::ARROW_UP, 13.0).color(if has_reply_text {
                            pal.accent_fg
                        } else {
                            pal.icon_muted
                        })),
                ),
        );

    col()
        .key(format!("rp-sidechat-{}", tab.id))
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .child(header)
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .scroll(ScrollSpec::stick_bottom())
                .child(body)
                .scroll_bar(&theme.kit),
        )
        .child(composer_bar)
}

fn side_chat_entry_view(idx: usize, entry: &TimelineEntryVm, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    match entry {
        TimelineEntryVm::UserMessage(u) => row()
            .key(format!("sc-u-{idx}-{}", u.id))
            .w_full()
            .justify_end()
            .child(
                col()
                    .max_w(360.0)
                    .px(10.0)
                    .py(8.0)
                    .radius(radii::XL)
                    .fill(pal.message_surface)
                    .child(
                        text(u.text.clone())
                            .font(theme.ty.xs)
                            .color(pal.message_foreground)
                            .wrap(),
                    ),
            ),
        TimelineEntryVm::AssistantMessage(a) => col()
            .key(format!("sc-a-{idx}-{}", a.id))
            .w_full()
            .gap(4.0)
            .child(Markdown::new(&a.markdown).build(&theme.kit)),
        TimelineEntryVm::WorkLogGroup(w) => row()
            .key(format!("sc-w-{idx}-{}", w.id))
            .w_full()
            .px(8.0)
            .py(4.0)
            .gap(6.0)
            .center_y()
            .child(icon(&icons::WRENCH, 12.0).color(pal.icon_muted))
            .child(
                text(
                    w.thinking_label
                        .clone()
                        .unwrap_or_else(|| format!("{} tool calls", w.items.len())),
                )
                .font(theme.ty.t2xs)
                .color(pal.text_muted),
            ),
        TimelineEntryVm::ProposedPlan(p) => col()
            .key(format!("sc-p-{idx}-{}", p.id))
            .w_full()
            .padding(10.0)
            .gap(4.0)
            .radius(radii::LG)
            .fill(pal.surface)
            .border(1.0, pal.border)
            .border_layout()
            .child(
                text(format!("Plan: {}", p.title))
                    .font(theme.ty.xs_medium)
                    .color(pal.text),
            )
            .child(Markdown::new(&p.markdown).build(&theme.kit)),
        TimelineEntryVm::PendingApproval(a) => row()
            .key(format!("sc-apr-{idx}-{}", a.id))
            .w_full()
            .px(10.0)
            .py(8.0)
            .gap(8.0)
            .center_y()
            .radius(radii::LG)
            .fill(pal.warning_surface)
            .child(icon(&icons::SHIELD_ALERT, 14.0).color(pal.warning_fg))
            .child(
                text(format!("{}: {}", a.title, a.command_or_path))
                    .font(theme.ty.t2xs_medium)
                    .color(pal.warning_fg)
                    .truncate()
                    .grow(1.0)
                    .min_w(0.0),
            ),
        TimelineEntryVm::SubagentCard(sub) => row()
            .key(format!("sc-sub-{idx}-{}", sub.thread_id))
            .w_full()
            .px(8.0)
            .py(6.0)
            .gap(6.0)
            .center_y()
            .radius(radii::MD)
            .fill(pal.surface)
            .child(icon(&icons::BOT, 13.0).color(pal.text_muted))
            .child(text(sub.title.clone()).font(theme.ty.t2xs).color(pal.text)),
        TimelineEntryVm::LifecycleDivider(d) => row()
            .key(format!("sc-div-{idx}-{}", d.id))
            .w_full()
            .center()
            .py(4.0)
            .child(
                text(d.label.clone())
                    .font(theme.ty.t3xs)
                    .color(pal.text_muted),
            ),
        TimelineEntryVm::WorktreeSetup(wt) => row()
            .key(format!("sc-wt-{idx}-{}", wt.id))
            .w_full()
            .px(8.0)
            .py(6.0)
            .gap(6.0)
            .center_y()
            .radius(radii::MD)
            .fill(pal.surface)
            .child(icon(&icons::FOLDER_GIT_2, 13.0).color(pal.text_muted))
            .child(
                text(format!("Worktree {}: {}", wt.branch, wt.script_name))
                    .font(theme.ty.t2xs)
                    .color(pal.text_muted),
            ),
    }
}

/// Embedded terminal tab inside the Right Panel.
fn right_panel_terminal_view(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let active_tab = state
        .active_terminal_tab_id
        .as_deref()
        .and_then(|id| state.terminal_tabs.iter().find(|t| t.id == id))
        .or_else(|| state.terminal_tabs.first());

    match active_tab {
        Some(tab) => terminal_tab_body(tab, theme),
        None => col()
            .key("rp-term-empty")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .center()
            .gap(8.0)
            .fill(pal.canvas)
            .child(
                text("No terminal session running")
                    .font(theme.ty.xs)
                    .color(pal.text_muted),
            )
            .child(
                row()
                    .key("rp-term-start")
                    .label("Start terminal")
                    .h(26.0)
                    .px(10.0)
                    .gap(6.0)
                    .center()
                    .radius(radii::MD)
                    .fill(pal.toolbar_control)
                    .hover_fill(pal.toolbar_control_hover)
                    .border(1.0, pal.input)
                    .border_layout()
                    .cursor(Cursor::Pointer)
                    .on_press(|s: &mut UiState| s.dispatch(UiAction::NewTerminalTab))
                    .child(icon(&icons::PLUS, 12.5).color(pal.text))
                    .child(text("Start terminal").font(theme.ty.xs_medium).color(pal.text)),
            ),
    }
}

#[cfg(test)]
mod tests {
    use rune::{Env, Runtime};

    use super::*;
    use crate::ui::state::{DiffLayoutMode, state_for_scene};
    use crate::ui::terminal::terminal_drawer_view;

    #[test]
    fn right_panel_details_and_terminal_lay_out_across_scenes_and_themes() {
        for dark in [true, false] {
            // 1. Floating Thread Details card (`active-chat-dark`)
            let mut state_td = state_for_scene("active-chat-dark").unwrap();
            state_td.thread_details_open = true;
            let mut rt_td = Runtime::new(
                state_td,
                |s, cx| {
                    let theme = s.resolved_theme(cx.system_dark());
                    col()
                        .w_full()
                        .h_full()
                        .child(thread_details_view(s, &theme, cx))
                },
                (400.0, 400.0),
                Env::new(dark, 2.0),
            );
            rt_td.frame(0.0);

            // 2. `diff-and-details` (Stacked + Split diff + PR/Issue/SideChat tabs)
            let state = state_for_scene("diff-and-details").unwrap();
            let mut rt = Runtime::new(
                state,
                |s, cx| {
                    let theme = s.resolved_theme(cx.system_dark());
                    col()
                        .w_full()
                        .h_full()
                        .min_h(0.0)
                        .child(right_panel_view(s, &theme, cx))
                },
                (560.0, 860.0),
                Env::new(dark, 2.0),
            );
            rt.frame(0.0);
            rt.state.diff_scope_menu_open = true;
            rt.frame(0.008);
            rt.state.dispatch(UiAction::SetDiffLayout(DiffLayoutMode::Split));
            rt.state.diff_scope_menu_open = false;
            rt.frame(0.016);
            rt.state.pull_requests.clear();
            rt.state.thread_details.linked_prs.clear();
            rt.state.dispatch(UiAction::OpenRightPanelTab {
                kind: RightPanelTabKind::PullRequest,
                title: "Pull Requests".into(),
                target_ref: None,
            });
            rt.frame(0.032);
            rt.state.issues.clear();
            rt.state.dispatch(UiAction::OpenRightPanelTab {
                kind: RightPanelTabKind::Issue,
                title: "Issues".into(),
                target_ref: None,
            });
            rt.frame(0.048);
            rt.state.side_chat_input_edit.replace_text("Follow up check");
            rt.state.dispatch(UiAction::OpenRightPanelTab {
                kind: RightPanelTabKind::SideChat,
                title: "Side chat".into(),
                target_ref: rt.state.active_thread_id.clone(),
            });
            rt.frame(0.064);
            if let Some(tid) = rt.state.active_thread_id.clone() {
                rt.state.dispatch(UiAction::SendSideChatMessage {
                    thread_id: tid,
                    text: "Follow up check".into(),
                });
            }
            rt.frame(0.080);

            // 3. `files-and-terminal` (File Preview + Right Tree Split + Minimal Terminal Drawer)
            let state2 = state_for_scene("files-and-terminal").unwrap();
            let mut rt2 = Runtime::new(
                state2,
                |s, cx| {
                    let theme = s.resolved_theme(cx.system_dark());
                    col()
                        .w_full()
                        .h_full()
                        .min_h(0.0)
                        .child(
                            col()
                                .grow(1.0)
                                .min_h(0.0)
                                .w_full()
                                .child(right_panel_view(s, &theme, cx)),
                        )
                        .child(
                            col()
                                .w_full()
                                .h(layout::TERMINAL_DEFAULT_H)
                                .min_h(0.0)
                                .child(terminal_drawer_view(s, &theme, cx)),
                        )
                },
                (900.0, 760.0),
                Env::new(dark, 2.0),
            );
            rt2.frame(0.0);
            rt2.state.file_tree_filter_edit.replace_text("mod.rs");
            rt2.frame(0.008);
            rt2.state
                .dispatch(UiAction::SelectRightPanelTab("tab-files".into()));
            rt2.frame(0.016);
            rt2.state.file_tree_filter_edit.clear();
            rt2.frame(0.024);
        }
    }
}
