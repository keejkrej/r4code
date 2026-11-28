//! Searchable Settings modal (`1280x820 px`, `r: 16 px`, `#000` dark bg, blurred scrim)
//! matching real T3 Code 1:1 (`t3code-settings-appearance.png`):
//! - Left nav (`240 px`): borderless `Q Search  [/]` + ungrouped top items (`General..SnapShots`)
//!   then `Agents`, `Code`, `Connections`, `More`
//! - Breadcrumb header: `Settings  /  Appearance`
//! - `Color scheme`: 3 large visual mini-UI wireframe preview cards (`System`, `Light`, `Dark`)
//! - `Themes`: 6 cards with dual spherical radial-gradient orbs (`ThemePreset::orbs()`, Sun/Moon
//!   badges, `T3 Code` default, `Create theme` + `+ Add theme` buttons)
//! - Flat unboxed `Interface` rows with value badge pill LEFT of slider track
//! - All 22 categories interactive and persisted via `UiAction` -> `SaveSettings`

use std::cell::Cell;

use rune::{
    Color, Cursor, El, Icon, ScrollSpec, Tx, col, el, icon, row, spacer, text, text_input,
};
use rune_kit::{
    Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Keybind, KeybindVariant,
    ScrollBar, SegmentedControl, Slider,
};

use crate::ui::state::{
    DialogVm, DiffLayoutMode, EffortDisplay, FollowUpBehavior, PermissionMode,
    ProviderHealthStatus, SendShortcut, SettingsCategory, SettingsVm, SidebarMode,
    TimestampFormat, ToastKind, ToolCallVisibility, UiAction, UiState, WorkspaceEnvMode,
};
use crate::ui::theme::{
    AppearanceMode, ChatWidth, DiffColorScheme, ResolvedTheme, ThemeMode, ThemePreset,
    TypographyConfig, dialog_shadows, icons, layout, project_monogram_colors, provider_brand_color,
    radii, rgb,
};

thread_local! {
    static ENV_LIST_MODE: Cell<bool> = const { Cell::new(false) };
}

/// Ordered list of all 22 Settings categories across the 5 navigation groups.
pub const ALL_SETTINGS_CATEGORIES: [SettingsCategory; 22] = [
    // Group 1: Preferences (ungrouped at top of sidebar, matching t3code-settings-appearance.png)
    SettingsCategory::General,
    SettingsCategory::Appearance,
    SettingsCategory::Chat,
    SettingsCategory::DiffsAndPrs,
    SettingsCategory::Keybindings,
    SettingsCategory::Voice,
    SettingsCategory::Snapshots,
    // Group 2: Agents
    SettingsCategory::Providers,
    SettingsCategory::Threads,
    SettingsCategory::Browser,
    SettingsCategory::Devices,
    SettingsCategory::ScheduledTasks,
    // Group 3: Code
    SettingsCategory::Projects,
    SettingsCategory::SourceControl,
    SettingsCategory::Worktrees,
    // Group 4: Connections
    SettingsCategory::Environments,
    SettingsCategory::Sharing,
    SettingsCategory::Secrets,
    // Group 5: More
    SettingsCategory::Maintenance,
    SettingsCategory::Labs,
    SettingsCategory::About,
    SettingsCategory::Archive,
];

/// Keywords covering every individual setting title & description in each category
/// so left-nav search filters across settings items, not just category names.
pub fn category_search_keywords(cat: SettingsCategory) -> &'static str {
    match cat {
        SettingsCategory::General => "notifications alerts toast sidebar project grouping order working confirmations delete discard timestamp editor restore defaults",
        SettingsCategory::Appearance => "color scheme light dark system theme t3 code chat grove ocean ember iris contrast glass opacity chat width typography interface font size smoothing",
        SettingsCategory::Chat => "composer rich text send shortcut enter ctrl follow-up queue steer subagents side chats tool calls activity effort display",
        SettingsCategory::DiffsAndPrs => "diff layout stacked split whitespace expanded collapsed hide test files wrap lines colors red green blue orange pull requests proactive",
        SettingsCategory::Keybindings => "shortcuts hotkeys bindings command palette terminal sidebar search when chord reset",
        SettingsCategory::Voice => "voice dictation microphone speech audio input transcription",
        SettingsCategory::Snapshots => "snapshots checkpoints revert history restore timeline rollback",
        SettingsCategory::Providers => "providers codex claude antigravity cursor opencode pi models custom binary path home shadow launch arguments auth login refresh",
        SettingsCategory::Threads => "threads default permission mode supervised auto full access workspace local worktree auto-settle inactive",
        SettingsCategory::Browser => "browser preview embedded webview localhost url",
        SettingsCategory::Devices => "devices local remote daemon pair host desktop mobile",
        SettingsCategory::ScheduledTasks => "scheduled tasks cron automation background timer health check",
        SettingsCategory::Projects => "projects repositories workspaces scripts t3.json pin branch remove add",
        SettingsCategory::SourceControl => "source control git github cli gh pull requests issues discard commit push",
        SettingsCategory::Worktrees => "worktrees branch creation remote prefix base directory cleanup merged",
        SettingsCategory::Environments => "environments connections map list local remote ssh daemon pair machine",
        SettingsCategory::Sharing => "sharing access loopback peer link remote pairing token permissions",
        SettingsCategory::Secrets => "secrets api keys credentials keychain environment variables redaction",
        SettingsCategory::Maintenance => "maintenance updates provider checks background activity keep awake sleep diagnostics cpu ram disk cache storage logs",
        SettingsCategory::Labs => "labs experimental multi-model comparison boring sidebar project folders beta",
        SettingsCategory::About => "about version engine rune data directory folder welcome page licenses legal",
        SettingsCategory::Archive => "archive archived threads restore history unarchive",
    }
}

/// Render the full Settings modal (`1280x820`, `r: 16px`, blurred scrim).
pub fn settings_modal_view(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;

    let nav = settings_sidebar_nav(state, theme);
    let content = settings_content_pane(state, theme);

    let mut modal = row()
        .key("settings-modal-panel")
        .role("dialog")
        .label("Settings")
        .w(layout::SETTINGS_MODAL_MAX_W)
        .max_w(layout::SETTINGS_MODAL_MAX_W)
        .h(layout::SETTINGS_MODAL_H)
        .max_h(layout::SETTINGS_MODAL_H)
        .min_h(0.0)
        .radius(radii::XXL)
        .fill(pal.dialog_bg)
        .border(1.0, pal.border)
        .border_layout()
        .modal(true, |s: &mut UiState| s.dispatch(UiAction::CloseSettings))
        .child(
            row()
                .w_full()
                .h_full()
                .min_h(0.0)
                .clip_rounded(radii::XXL - 1.0)
                .child(nav)
                .child(content),
        );

    for sh in dialog_shadows(theme.mode) {
        modal = modal.box_shadow(sh);
    }

    el().key("settings-modal-overlay")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .child(
            el().key("settings-modal-scrim")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(pal.dialog_scrim)
                .backdrop_blur(10.0)
                .on_background_press(|s: &mut UiState| s.dispatch(UiAction::CloseSettings)),
        )
        .child(
            col()
                .key("settings-modal-center")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .center()
                .child(modal),
        )
}

fn category_icon(cat: SettingsCategory) -> &'static Icon {
    match cat {
        SettingsCategory::General => &icons::SETTINGS,
        SettingsCategory::Appearance => &icons::PAINTBRUSH,
        SettingsCategory::Chat => &icons::MESSAGES_SQUARE,
        SettingsCategory::DiffsAndPrs => &icons::DIFF,
        SettingsCategory::Keybindings => &icons::CODE_2,
        SettingsCategory::Voice => &icons::MIC,
        SettingsCategory::Snapshots => &icons::HISTORY,
        SettingsCategory::Providers => &icons::BOT,
        SettingsCategory::Threads => &icons::SQUARE_MENU,
        SettingsCategory::Browser => &icons::GLOBE,
        SettingsCategory::Devices => &icons::LAPTOP,
        SettingsCategory::ScheduledTasks => &icons::CALENDAR_CLOCK,
        SettingsCategory::Projects => &icons::FOLDER,
        SettingsCategory::SourceControl => &icons::GIT_BRANCH,
        SettingsCategory::Worktrees => &icons::FOLDER_GIT_2,
        SettingsCategory::Environments => &icons::SERVER,
        SettingsCategory::Sharing => &icons::SHIELD_CHECK,
        SettingsCategory::Secrets => &icons::LOCK,
        SettingsCategory::Maintenance => &icons::WRENCH,
        SettingsCategory::Labs => &icons::FLASK_CONICAL,
        SettingsCategory::About => &icons::CIRCLE_ALERT,
        SettingsCategory::Archive => &icons::ARCHIVE,
    }
}

fn settings_sidebar_nav(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let query = state.settings_search.text.trim().to_ascii_lowercase();

    let search_input = text_input(&state.settings_search, theme.ty.sm)
        .key("settings-nav-search")
        .label("Search settings")
        .single_line()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .color(pal.sidebar_foreground)
        .placeholder("Search", pal.placeholder)
        .on_edit(|s: &mut UiState| &mut s.settings_search);

    // Matches `t3code-settings-appearance.png`: borderless `Q Search   [/]` at top of rail
    let search_header = row()
        .w_full()
        .h(52.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .child(icon(&icons::SEARCH, 14.0).color(pal.icon_muted))
        .child(search_input)
        .child(
            row()
                .size(20.0, 20.0)
                .center()
                .radius(radii::SM)
                .fill(pal.surface_raised)
                .child(text("/").font(theme.ty.t2xs).color(pal.text_muted)),
        );

    let mut nav_list = col()
        .key("settings-nav-list")
        .w_full()
        .px(10.0)
        .pb(16.0)
        .gap(2.0);

    let mut current_group: Option<&str> = None;
    for cat in ALL_SETTINGS_CATEGORIES {
        if !query.is_empty()
            && !cat.label().to_ascii_lowercase().contains(&query)
            && !cat.group_label().to_ascii_lowercase().contains(&query)
            && !category_search_keywords(cat).contains(&query)
        {
            continue;
        }
        let grp = cat.group_label();
        if current_group != Some(grp) {
            current_group = Some(grp);
            // First group ("Preferences") has no heading label in real T3 Code
            if grp != "Preferences" {
                nav_list = nav_list.child(
                    row()
                        .key(format!("settings-nav-grp-{grp}"))
                        .w_full()
                        .px(10.0)
                        .pt(14.0)
                        .pb(4.0)
                        .child(
                            text(grp)
                                .font(theme.ty.t2xs_medium)
                                .color(pal.sidebar_muted_fg),
                        ),
                );
            }
        }

        let active = state.settings.active_category == cat;
        nav_list = nav_list.child(
            row()
                .key(format!("settings-nav-{:?}", cat))
                .role("tab")
                .w_full()
                .h(32.0)
                .px(10.0)
                .gap(9.0)
                .center_y()
                .radius(radii::LG)
                .fill(if active {
                    pal.sidebar_row_active
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| s.dispatch(UiAction::OpenSettings(cat)))
                .child(
                    icon(category_icon(cat), 14.5).color(if active {
                        pal.sidebar_foreground
                    } else {
                        pal.icon_muted
                    }),
                )
                .child(
                    text(cat.label())
                        .font(if active {
                            theme.ty.sm_medium
                        } else {
                            theme.ty.sm
                        })
                        .color(if active {
                            pal.sidebar_foreground
                        } else {
                            pal.sidebar_muted_fg
                        })
                        .truncate()
                        .grow(1.0)
                        .shrink(),
                ),
        );
    }

    col()
        .key("settings-sidebar-nav")
        .w(layout::SETTINGS_NAV_W)
        .h_full()
        .min_h(0.0)
        .fill(pal.surface)
        .border_sides([0.0, 1.0, 0.0, 0.0], pal.border)
        .border_layout()
        .child(search_header)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(
                    nav_list
                        .grow(1.0)
                        .min_h(0.0)
                        .scroll(ScrollSpec::default())
                        .scroll_bar(&theme.kit),
                ),
        )
}

fn settings_content_pane(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let cat = state.settings.active_category;

    // Matches `t3code-settings-general.png` & `t3code-settings-appearance.png`
    let mut top_bar = row()
        .key("settings-content-header")
        .w_full()
        .h(52.0)
        .px(24.0)
        .gap(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border)
        .border_layout()
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(text("Settings").font(theme.ty.sm).color(pal.text_muted))
                .child(text("/").font(theme.ty.sm).color(pal.text_muted.alpha(0.5)))
                .child(text(cat.label()).font(theme.ty.sm_medium).color(pal.text)),
        )
        .child(spacer());

    if cat == SettingsCategory::General {
        top_bar = top_bar.child(
            row()
                .key("settings-restore-defaults-btn")
                .role("button")
                .label("Restore device defaults")
                .h(28.0)
                .px(10.0)
                .gap(6.0)
                .center_y()
                .radius(radii::MD)
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| s.dispatch(UiAction::RestoreDefaultSettings))
                .child(icon(&icons::REFRESH_CW, 13.0).color(pal.icon_muted))
                .child(
                    text("Restore device defaults")
                        .font(theme.ty.xs_medium)
                        .color(pal.text_muted),
                ),
        );
    }

    top_bar = top_bar.child(
        IconButton::new(&icons::X)
            .variant(IconButtonVariant::GhostMuted)
            .control_size(ControlSize::Regular)
            .label("Close settings")
            .on_press(|s: &mut UiState| s.dispatch(UiAction::CloseSettings))
            .build(&theme.kit)
            .key("settings-close-btn"),
    );

    let body = match cat {
        SettingsCategory::General => page_general(state, theme),
        SettingsCategory::Appearance => page_appearance(state, theme),
        SettingsCategory::Chat => page_chat(state, theme),
        SettingsCategory::DiffsAndPrs => page_diffs(state, theme),
        SettingsCategory::Keybindings => page_keybindings(state, theme),
        SettingsCategory::Voice => page_voice(state, theme),
        SettingsCategory::Snapshots => page_snapshots(state, theme),
        SettingsCategory::Providers => page_providers(state, theme),
        SettingsCategory::Threads => page_threads(state, theme),
        SettingsCategory::Browser => page_browser(state, theme),
        SettingsCategory::Devices => page_devices(state, theme),
        SettingsCategory::ScheduledTasks => page_scheduled_tasks(state, theme),
        SettingsCategory::Projects => page_projects(state, theme),
        SettingsCategory::SourceControl => page_source_control(state, theme),
        SettingsCategory::Worktrees => page_worktrees(state, theme),
        SettingsCategory::Environments => page_environments(state, theme),
        SettingsCategory::Sharing => page_sharing(state, theme),
        SettingsCategory::Secrets => page_secrets(state, theme),
        SettingsCategory::Maintenance => page_maintenance(state, theme),
        SettingsCategory::Labs => page_labs(state, theme),
        SettingsCategory::About => page_about(theme),
        SettingsCategory::Archive => page_archive(state, theme),
    };

    col()
        .key("settings-content-pane")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .child(top_bar)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(
                    body.key("settings-body-scroll")
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .scroll(ScrollSpec::default())
                        .scroll_bar(&theme.kit),
                ),
        )
}

/// Complete Appearance page matching `t3code-settings-appearance.png` 1:1:
/// 1. `Color scheme`: 3 large mini-UI wireframe preview cards (System / Light / Dark)
/// 2. `Themes`: 6 dual-orb gradient cards (T3 Code, T3 Chat, Grove, Ocean, Ember, Iris)
/// 3. `Interface`: flat unboxed rows with value badge pill LEFT of blue slider track
/// 4. `Typography`: flat unboxed sliders
fn page_appearance(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let s = &state.settings;

    // 1. Color scheme: 3 visual mini-UI wireframe preview cards
    let scheme_row = row()
        .key("settings-color-scheme-row")
        .w_full()
        .gap(12.0)
        .child(color_scheme_card(
            AppearanceMode::System,
            "System",
            s.appearance == AppearanceMode::System,
            theme,
        ))
        .child(color_scheme_card(
            AppearanceMode::Light,
            "Light",
            s.appearance == AppearanceMode::Light,
            theme,
        ))
        .child(color_scheme_card(
            AppearanceMode::Dark,
            "Dark",
            s.appearance == AppearanceMode::Dark,
            theme,
        ));

    let color_scheme_section = col()
        .key("settings-appearance-color-scheme")
        .w_full()
        .gap(12.0)
        .child(
            text("Color scheme")
                .font(theme.ty.h3)
                .color(pal.text),
        )
        .child(scheme_row);

    // 2. Themes: 6 dual-orb cards + Create theme / + Add theme buttons
    let themes_header = row()
        .w_full()
        .center_y()
        .child(text("Themes").font(theme.ty.h3).color(pal.text))
        .child(spacer())
        .child(
            row()
                .gap(8.0)
                .child(
                    row()
                        .key("settings-create-theme-btn")
                        .role("button")
                        .label("Create theme")
                        .h(30.0)
                        .px(12.0)
                        .gap(6.0)
                        .center()
                        .radius(radii::MD)
                        .fill(pal.surface)
                        .hover_fill(pal.sidebar_row_hover)
                        .border(1.0, pal.border)
                        .border_layout()
                        .cursor(Cursor::Pointer)
                        .on_press(|st: &mut UiState| {
                            st.dispatch(UiAction::PushToast {
                                kind: ToastKind::Info,
                                message: "Custom theme editor coming soon.".into(),
                                action_label: None,
                            });
                        })
                        .child(icon(&icons::PAINTBRUSH, 13.0).color(pal.icon_muted))
                        .child(text("Create theme").font(theme.ty.xs_medium).color(pal.text)),
                )
                .child(
                    row()
                        .key("settings-add-theme-btn")
                        .role("button")
                        .label("Add theme")
                        .h(30.0)
                        .px(12.0)
                        .gap(5.0)
                        .center()
                        .radius(radii::MD)
                        .fill(pal.surface)
                        .hover_fill(pal.sidebar_row_hover)
                        .border(1.0, pal.border)
                        .border_layout()
                        .cursor(Cursor::Pointer)
                        .on_press(|st: &mut UiState| {
                            st.dispatch(UiAction::PushToast {
                                kind: ToastKind::Info,
                                message: "Import custom theme JSON coming soon.".into(),
                                action_label: None,
                            });
                        })
                        .child(icon(&icons::PLUS, 13.0).color(pal.icon_muted))
                        .child(text("Add theme").font(theme.ty.xs_medium).color(pal.text)),
                ),
        );

    let theme_row_1 = row()
        .w_full()
        .gap(12.0)
        .child(theme_orb_card(ThemePreset::Stock, state, theme))
        .child(theme_orb_card(ThemePreset::T3Chat, state, theme))
        .child(theme_orb_card(ThemePreset::Grove, state, theme));

    let theme_row_2 = row()
        .w_full()
        .gap(12.0)
        .child(theme_orb_card(ThemePreset::Ocean, state, theme))
        .child(theme_orb_card(ThemePreset::Ember, state, theme))
        .child(theme_orb_card(ThemePreset::Iris, state, theme));

    let themes_section = col()
        .key("settings-appearance-themes")
        .w_full()
        .gap(12.0)
        .child(themes_header)
        .child(theme_row_1)
        .child(theme_row_2);

    // 3. Interface (flat unboxed rows with value badge pill LEFT of slider track!)
    let contrast_ctrl = value_left_slider(
        "settings-contrast-slider",
        "Contrast",
        format!("{}%", s.contrast_pct),
        s.contrast_pct as f32,
        50.0..=200.0,
        5.0,
        theme,
        |st, val| st.dispatch(UiAction::SetContrastPct(val.round() as u16)),
    );

    let glass_ctrl = value_left_slider(
        "settings-glass-slider",
        "Glass opacity",
        format!("{}%", s.glass_opacity_pct),
        s.glass_opacity_pct as f32,
        40.0..=100.0,
        5.0,
        theme,
        |st, val| st.dispatch(UiAction::SetGlassOpacityPct(val.round() as u16)),
    );

    let width_idx = match s.chat_width {
        ChatWidth::Comfortable => 0,
        ChatWidth::Wide => 1,
        ChatWidth::Full => 2,
    };
    let width_ctrl = SegmentedControl::new(&["Comfortable", "Wide", "Full"], Some(width_idx))
        .label("Chat width")
        .fit()
        .on_pick(|st: &mut UiState, idx: usize, _: &mut Tx| {
            let w = match idx {
                0 => ChatWidth::Comfortable,
                1 => ChatWidth::Wide,
                _ => ChatWidth::Full,
            };
            st.dispatch(UiAction::SetChatWidth(w));
        })
        .build(&theme.kit);

    let interface_section = col()
        .key("settings-appearance-interface")
        .w_full()
        .gap(0.0)
        .child(
            row()
                .w_full()
                .pb(12.0)
                .child(text("Interface").font(theme.ty.h3).color(pal.text)),
        )
        .child(flat_setting_row(
            "row-contrast",
            "Contrast",
            "Adjust the contrast of colors and borders across the interface.",
            contrast_ctrl,
            theme,
        ))
        .child(flat_setting_row(
            "row-glass",
            "Glass opacity",
            "Higher values make menus, dialogs, and the composer more solid.",
            glass_ctrl,
            theme,
        ))
        .child(flat_setting_row(
            "row-chat-width",
            "Chat width",
            "Comfortable (736px), Wide (1152px), or Full conversation lane width.",
            width_ctrl,
            theme,
        ));

    // 4. Typography sliders
    let ty = s.typography;
    let ty_section = col()
        .key("settings-appearance-typography")
        .w_full()
        .gap(0.0)
        .child(
            row()
                .w_full()
                .pt(8.0)
                .pb(12.0)
                .child(text("Typography").font(theme.ty.h3).color(pal.text)),
        )
        .child(typography_slider_row(
            "ty-interface",
            "Interface size",
            "Base UI text scale (12 – 20 px).",
            ty.interface_px,
            12.0..=20.0,
            theme,
            |cur, v| TypographyConfig {
                interface_px: v,
                ..cur
            },
        ))
        .child(typography_slider_row(
            "ty-prompt",
            "Composer prompt",
            "Multiline prompt input size (12 – 20 px).",
            ty.prompt_px,
            12.0..=20.0,
            theme,
            |cur, v| TypographyConfig {
                prompt_px: v,
                ..cur
            },
        ))
        .child(typography_slider_row(
            "ty-code",
            "Code & diffs",
            "Monospace blocks and diff lines (10 – 18 px).",
            ty.code_px,
            10.0..=18.0,
            theme,
            |cur, v| TypographyConfig { code_px: v, ..cur },
        ))
        .child(typography_slider_row(
            "ty-terminal",
            "Terminal",
            "Integrated PTY cell grid font size (8 – 20 px).",
            ty.terminal_px,
            8.0..=20.0,
            theme,
            |cur, v| TypographyConfig {
                terminal_px: v,
                ..cur
            },
        ));

    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(32.0)
        .gap(34.0)
        .child(color_scheme_section)
        .child(themes_section)
        .child(interface_section)
        .child(ty_section)
}

/// Visual mini-UI wireframe preview card for `System`, `Light`, or `Dark` color scheme.
fn color_scheme_card(
    mode: AppearanceMode,
    label: &str,
    active: bool,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;

    let preview = match mode {
        AppearanceMode::Light => mini_ui_wireframe(false),
        AppearanceMode::Dark => mini_ui_wireframe(true),
        AppearanceMode::System => {
            // 50% light left half / 50% dark right half matching `t3code-settings-appearance.png`
            el().w_full()
                .h(128.0)
                .radius(radii::LG)
                .border(1.0, pal.border)
                .border_layout()
                .child(
                    row()
                        .w_full()
                        .h_full()
                        .clip_rounded(radii::LG - 1.0)
                        .child(
                            el().w_frac(0.50)
                                .h_full()
                                .clip_rounded(0.0)
                                .child(mini_ui_wireframe_raw(false)),
                        )
                        .child(
                            el().w_frac(0.50)
                                .h_full()
                                .clip_rounded(0.0)
                                .child(mini_ui_wireframe_right_half_dark()),
                        ),
                )
        }
    };

    col()
        .key(format!("settings-scheme-{label}"))
        .role("radio")
        .label(label)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .padding(8.0)
        .gap(8.0)
        .items_center()
        .radius(12.0)
        .fill(if active {
            pal.accent.alpha(0.06)
        } else {
            pal.surface
        })
        .hover_fill(pal.sidebar_row_hover)
        .border(
            if active { 2.0 } else { 1.0 },
            if active { pal.accent } else { pal.border },
        )
        .border_layout()
        .cursor(Cursor::Pointer)
        .on_press(move |st: &mut UiState| st.dispatch(UiAction::SetAppearanceMode(mode)))
        .child(preview)
        .child(
            text(label)
                .font(if active {
                    theme.ty.xs_medium
                } else {
                    theme.ty.xs
                })
                .color(if active { pal.text } else { pal.text_muted }),
        )
}

fn mini_ui_wireframe(dark: bool) -> El {
    let border = if dark {
        Color::WHITE.alpha(0.10)
    } else {
        rgb(0xe4e4e7)
    };
    el().w_full()
        .h(128.0)
        .radius(radii::LG)
        .border(1.0, border)
        .border_layout()
        .child(
            el().w_full()
                .h_full()
                .clip_rounded(radii::LG - 1.0)
                .child(mini_ui_wireframe_raw(dark)),
        )
}

fn mini_ui_wireframe_raw(dark: bool) -> El {
    let (bg, sb, pill, line, card_bg, border, cta) = if dark {
        (
            rgb(0x09090b),
            rgb(0x121215),
            rgb(0x27272a),
            rgb(0x3f3f46),
            rgb(0x141417),
            Color::WHITE.alpha(0.09),
            rgb(0x6366f1),
        )
    } else {
        (
            rgb(0xffffff),
            rgb(0xf4f4f5),
            rgb(0xe4e4e7),
            rgb(0xd4d4d8),
            rgb(0xffffff),
            rgb(0xe4e4e7),
            rgb(0x6366f1),
        )
    };

    let sb_col = col()
        .w(54.0)
        .h_full()
        .fill(sb)
        .border_sides([0.0, 1.0, 0.0, 0.0], border)
        .padding(8.0)
        .gap(6.0)
        .child(el().w_full().h(10.0).radius(3.0).fill(pill))
        .child(el().w_frac(0.8).h(6.0).radius(3.0).fill(line))
        .child(el().w_frac(0.9).h(6.0).radius(3.0).fill(line))
        .child(el().w_frac(0.7).h(6.0).radius(3.0).fill(line));

    let details_card = col()
        .w(46.0)
        .padding(5.0)
        .gap(5.0)
        .radius(6.0)
        .fill(card_bg)
        .border(1.0, border)
        .child(
            row()
                .gap(4.0)
                .center_y()
                .child(el().size(4.0, 4.0).radius(radii::FULL).fill(rgb(0x34d399)))
                .child(el().w(24.0).h(4.0).radius(2.0).fill(line)),
        )
        .child(
            row()
                .gap(4.0)
                .center_y()
                .child(el().size(4.0, 4.0).radius(radii::FULL).fill(rgb(0x818cf8)))
                .child(el().w(20.0).h(4.0).radius(2.0).fill(line)),
        )
        .child(
            row()
                .gap(4.0)
                .center_y()
                .child(el().size(4.0, 4.0).radius(radii::FULL).fill(rgb(0xf59e0b)))
                .child(el().w(22.0).h(4.0).radius(2.0).fill(line)),
        );

    let main_col = col()
        .grow(1.0)
        .h_full()
        .fill(bg)
        .padding(10.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(
                    col()
                        .grow(1.0)
                        .gap(7.0)
                        .child(
                            row()
                                .w_full()
                                .justify_end()
                                .child(el().w(52.0).h(12.0).radius(6.0).fill(pill)),
                        )
                        .child(el().w(78.0).h(6.0).radius(3.0).fill(line))
                        .child(el().w(62.0).h(6.0).radius(3.0).fill(line)),
                )
                .child(details_card),
        )
        .child(spacer())
        .child(
            row()
                .w_full()
                .h(20.0)
                .px(6.0)
                .center_y()
                .radius(6.0)
                .fill(card_bg)
                .border(1.0, border)
                .child(el().w(44.0).h(4.0).radius(2.0).fill(line))
                .child(spacer())
                .child(el().size(10.0, 10.0).radius(radii::FULL).fill(cta)),
        );

    row().w_full().h_full().child(sb_col).child(main_col)
}

fn mini_ui_wireframe_right_half_dark() -> El {
    let bg = rgb(0x09090b);
    let pill = rgb(0x27272a);
    let line = rgb(0x3f3f46);
    let card_bg = rgb(0x141417);
    let border = Color::WHITE.alpha(0.09);
    let cta = rgb(0x6366f1);

    let details_card = col()
        .w(44.0)
        .padding(5.0)
        .gap(5.0)
        .radius(6.0)
        .fill(card_bg)
        .border(1.0, border)
        .child(
            row()
                .gap(4.0)
                .center_y()
                .child(el().size(4.0, 4.0).radius(radii::FULL).fill(rgb(0x34d399)))
                .child(el().w(22.0).h(4.0).radius(2.0).fill(line)),
        )
        .child(
            row()
                .gap(4.0)
                .center_y()
                .child(el().size(4.0, 4.0).radius(radii::FULL).fill(rgb(0x818cf8)))
                .child(el().w(18.0).h(4.0).radius(2.0).fill(line)),
        )
        .child(
            row()
                .gap(4.0)
                .center_y()
                .child(el().size(4.0, 4.0).radius(radii::FULL).fill(rgb(0xf59e0b)))
                .child(el().w(20.0).h(4.0).radius(2.0).fill(line)),
        );

    col()
        .w_full()
        .h_full()
        .fill(bg)
        .padding(10.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(
                    col()
                        .grow(1.0)
                        .gap(6.0)
                        .child(el().w(36.0).h(10.0).radius(5.0).fill(pill))
                        .child(el().w(44.0).h(6.0).radius(3.0).fill(line)),
                )
                .child(details_card),
        )
        .child(spacer())
        .child(
            row()
                .w_full()
                .h(20.0)
                .px(6.0)
                .center_y()
                .radius(6.0)
                .fill(card_bg)
                .border(1.0, border)
                .child(spacer())
                .child(el().size(10.0, 10.0).radius(radii::FULL).fill(cta)),
        )
}

/// Dual spherical gradient orb card matching `t3code-settings-appearance.png`.
fn theme_orb_card(preset: ThemePreset, state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let active = state.settings.theme_preset == preset;
    let orbs = preset.orbs();
    let is_dark_active = active && theme.mode == ThemeMode::Dark;
    let is_light_active = active && theme.mode == ThemeMode::Light;

    let light_orb = el()
        .size(54.0, 54.0)
        .radius(radii::FULL)
        .fill(orbs.light_bottom)
        .radial_gradient(
            [0.35, 0.28],
            44.0,
            [(0.0, orbs.light_top), (1.0, orbs.light_bottom)],
        )
        .border(
            if active { 2.0 } else { 1.0 },
            if active { pal.accent } else { pal.border },
        )
        .child(if active {
            row()
                .pin(None, Some(-2.0), Some(-2.0), None)
                .size(18.0, 18.0)
                .center()
                .radius(radii::FULL)
                .fill(rgb(0x111114))
                .border(1.0, if is_light_active { pal.accent } else { pal.border })
                .child(icon(&icons::SUN, 10.5).color(Color::WHITE))
        } else {
            el().size(0.0, 0.0)
        });

    let dark_orb = el()
        .size(54.0, 54.0)
        .radius(radii::FULL)
        .fill(orbs.dark_bottom)
        .radial_gradient(
            [0.35, 0.28],
            44.0,
            [(0.0, orbs.dark_top), (1.0, orbs.dark_bottom)],
        )
        .border(
            if active { 2.0 } else { 1.0 },
            if active { pal.accent } else { pal.border },
        )
        .child(if active {
            row()
                .pin(None, Some(-2.0), Some(-2.0), None)
                .size(18.0, 18.0)
                .center()
                .radius(radii::FULL)
                .fill(rgb(0x111114))
                .border(1.0, if is_dark_active { pal.accent } else { pal.border })
                .child(icon(&icons::MOON, 10.5).color(Color::WHITE))
        } else {
            el().size(0.0, 0.0)
        });

    let preset_name = preset.label();

    col()
        .key(format!("settings-theme-card-{}", preset.id()))
        .role("radio")
        .label(preset_name)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .px(14.0)
        .pt(16.0)
        .pb(12.0)
        .gap(12.0)
        .radius(12.0)
        .fill(pal.surface)
        .hover_fill(pal.sidebar_row_hover)
        .border(1.0, if active { pal.border } else { pal.border.alpha(0.7) })
        .border_layout()
        .cursor(Cursor::Pointer)
        .on_press(move |st: &mut UiState| st.dispatch(UiAction::SetThemePreset(preset)))
        .child(
            row()
                .w_full()
                .center()
                .gap(16.0)
                .child(light_orb)
                .child(dark_orb),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    text(preset_name)
                        .font(theme.ty.sm_medium)
                        .color(pal.text)
                        .grow(1.0),
                )
                .child(icon(&icons::COPY, 13.0).color(pal.icon_muted)),
        )
}

fn flat_setting_row(
    key: &str,
    title: &str,
    desc: &str,
    control: El,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    row()
        .key(key)
        .w_full()
        .py(14.0)
        .gap(16.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border.alpha(0.65))
        .border_layout()
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(3.0)
                .child(text(title).font(theme.ty.sm_medium).color(pal.text))
                .child(
                    text(desc)
                        .font(theme.ty.xs)
                        .color(pal.text_muted)
                        .wrap(),
                ),
        )
        .child(control)
}

#[allow(clippy::too_many_arguments)]
fn value_left_slider(
    key: &str,
    label: &str,
    value_text: String,
    value: f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    theme: &ResolvedTheme,
    on_change: impl Fn(&mut UiState, f32) + 'static,
) -> El {
    let pal = &theme.palette;
    row()
        .gap(12.0)
        .center_y()
        .child(
            row()
                .h(24.0)
                .px(8.0)
                .center()
                .radius(radii::SM)
                .fill(pal.surface)
                .border(1.0, pal.border)
                .child(
                    text(value_text.clone())
                        .font(theme.ty.tnum_xs)
                        .color(pal.text),
                ),
        )
        .child(
            Slider::new(key, value)
                .range(range)
                .step(step)
                .width(160.0)
                .label(label)
                .hide_label()
                .value_text(value_text)
                .on_change(move |st: &mut UiState, val: f32, _| on_change(st, val))
                .build(&theme.kit),
        )
}

fn typography_slider_row(
    key: &str,
    label: &str,
    desc: &str,
    value: f32,
    range: std::ops::RangeInclusive<f32>,
    theme: &ResolvedTheme,
    update: fn(TypographyConfig, f32) -> TypographyConfig,
) -> El {
    let ctrl = value_left_slider(
        key,
        label,
        format!("{value:.0} px"),
        value,
        range,
        1.0,
        theme,
        move |st, val| {
            let next = update(st.settings.typography, val.round());
            st.dispatch(UiAction::SetTypography(next));
        },
    );
    flat_setting_row(key, label, desc, ctrl, theme)
}

// --- Shared T3 Code Settings Primitives ---

fn t3_switch(
    key: &str,
    label: &str,
    checked: bool,
    theme: &ResolvedTheme,
    on_toggle: impl Fn(&mut UiState, bool) + 'static,
) -> El {
    let track_bg = if checked {
        rgb(0x3b82f6)
    } else if theme.mode == ThemeMode::Dark {
        rgb(0x27272a)
    } else {
        rgb(0xd4d4d8)
    };
    let next = !checked;
    let thumb = el()
        .size(16.0, 16.0)
        .radius(radii::FULL)
        .fill(Color::WHITE);
    let mut track = row()
        .key(key)
        .role("switch")
        .label(label)
        .w(36.0)
        .h(20.0)
        .px(2.0)
        .center_y()
        .radius(radii::FULL)
        .fill(track_bg)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut UiState| on_toggle(s, next));
    if checked {
        track = track.child(spacer()).child(thumb);
    } else {
        track = track.child(thumb).child(spacer());
    }
    track
}

fn update_settings_field(s: &mut UiState, mutate: impl FnOnce(&mut SettingsVm)) {
    let mut next = s.settings.clone();
    mutate(&mut next);
    s.dispatch(UiAction::UpdateSettings(Box::new(next)));
}

/// Clean divided `SettingsGroup` card matching `t3code-settings-{general,chat,diffs,worktrees,maintenance,about}.png`.
fn settings_group_block(key: &str, title: &str, rows: Vec<El>, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let count = rows.len();
    let mut card = col()
        .key(key)
        .w_full()
        .radius(12.0)
        .fill(pal.surface.alpha(0.65))
        .border(1.0, pal.border)
        .border_layout()
        .clip_rounded(12.0);
    for (idx, r) in rows.into_iter().enumerate() {
        let wrapped = if idx + 1 < count {
            row()
                .w_full()
                .border_sides([0.0, 0.0, 1.0, 0.0], pal.border.alpha(0.7))
                .border_layout()
                .child(r)
        } else {
            row().w_full().child(r)
        };
        card = card.child(wrapped);
    }
    col()
        .w_full()
        .gap(10.0)
        .child(text(title).font(theme.ty.h3).color(pal.text))
        .child(card)
}

fn group_setting_row(
    key: &str,
    title: &str,
    desc: &str,
    control: El,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    row()
        .key(key)
        .w_full()
        .px(16.0)
        .py(13.0)
        .gap(16.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(2.0)
                .child(text(title).font(theme.ty.sm_medium).color(pal.text))
                .child(text(desc).font(theme.ty.xs).color(pal.text_muted).wrap()),
        )
        .child(control)
}

fn scope_bar(project_label: &str, env_label: &str, preposition: &str, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let chip = |lbl: &str, ic: Option<&'static Icon>| -> El {
        let mut r = row()
            .h(26.0)
            .px(9.0)
            .gap(5.0)
            .center_y()
            .radius(radii::MD)
            .fill(pal.surface)
            .border(1.0, pal.border)
            .border_layout();
        if let Some(i) = ic {
            r = r.child(icon(i, 12.0).color(pal.icon_muted));
        }
        r.child(text(lbl).font(theme.ty.xs_medium).color(pal.text))
            .child(icon(&icons::CHEVRON_DOWN, 11.0).color(pal.icon_muted))
    };
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text("Applying settings for")
                .font(theme.ty.xs)
                .color(pal.text_muted),
        )
        .child(chip(project_label, None))
        .child(text(preposition).font(theme.ty.xs).color(pal.text_muted))
        .child(chip(env_label, Some(&icons::SERVER)))
}

fn page_general(state: &UiState, theme: &ResolvedTheme) -> El {
    let s = &state.settings;

    let notif_toggle = t3_switch(
        "sw-notifications",
        "Thread notifications",
        s.notifications_enabled,
        theme,
        |st, v| update_settings_field(st, |cfg| cfg.notifications_enabled = v),
    );

    let sidebar_idx = match s.sidebar_mode {
        SidebarMode::Inbox => 0,
        SidebarMode::ProjectFolders => 1,
    };
    let sidebar_ctrl = SegmentedControl::new(&["Activity", "Project folders"], Some(sidebar_idx))
        .label("Sidebar layout")
        .width(Some(230.0))
        .on_pick(|st: &mut UiState, idx: usize, _: &mut Tx| {
            st.dispatch(UiAction::SetSidebarMode(if idx == 0 {
                SidebarMode::Inbox
            } else {
                SidebarMode::ProjectFolders
            }));
        })
        .build(&theme.kit);

    let grouping_idx = match s.sidebar_grouping.as_str() {
        "project" => 1,
        _ => 0,
    };
    let grouping_ctrl = SegmentedControl::new(&["Activity", "Project"], Some(grouping_idx))
        .label("Project grouping")
        .width(Some(190.0))
        .on_pick(|st: &mut UiState, idx: usize, _: &mut Tx| {
            let val = if idx == 1 { "project" } else { "activity" }.to_string();
            update_settings_field(st, |cfg| cfg.sidebar_grouping = val);
        })
        .build(&theme.kit);

    let ts_idx = match s.timestamp_format {
        TimestampFormat::Locale => 0,
        TimestampFormat::H12 => 1,
        TimestampFormat::H24 => 2,
    };
    let ts_ctrl = SegmentedControl::new(&["Locale", "12h", "24h"], Some(ts_idx))
        .label("Timestamp format")
        .width(Some(200.0))
        .on_pick(|st: &mut UiState, idx: usize, _: &mut Tx| {
            let fmt = match idx {
                0 => TimestampFormat::Locale,
                1 => TimestampFormat::H12,
                _ => TimestampFormat::H24,
            };
            st.dispatch(UiAction::SetTimestampFormat(fmt));
        })
        .build(&theme.kit);

    let editors = ["VS Code", "Cursor", "Zed", "Windsurf"];
    let ed_idx = editors
        .iter()
        .position(|e| e.eq_ignore_ascii_case(&s.default_editor))
        .unwrap_or(0);
    let editor_ctrl = SegmentedControl::new(&editors, Some(ed_idx))
        .label("Default editor")
        .fit()
        .on_pick(move |st: &mut UiState, idx: usize, _: &mut Tx| {
            let chosen = editors.get(idx).copied().unwrap_or("VS Code");
            st.dispatch(UiAction::SetDefaultEditor(chosen.to_string()));
        })
        .build(&theme.kit);

    let confirm_del = t3_switch(
        "sw-confirm-delete",
        "Delete confirmation",
        s.confirm_delete_thread,
        theme,
        |st, v| update_settings_field(st, |cfg| cfg.confirm_delete_thread = v),
    );
    let confirm_discard = t3_switch(
        "sw-confirm-discard",
        "Discard confirmation",
        s.confirm_discard_changes,
        theme,
        |st, v| update_settings_field(st, |cfg| cfg.confirm_discard_changes = v),
    );

    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(settings_group_block(
            "gen-notifications",
            "Notifications",
            vec![group_setting_row(
                "row-notifications",
                "Thread notifications",
                "System and in-app alerts when a thread finishes, fails, or needs approval.",
                notif_toggle,
                theme,
            )],
            theme,
        ))
        .child(settings_group_block(
            "gen-sidebar",
            "Sidebar",
            vec![
                group_setting_row(
                    "row-sidebar-mode",
                    "Sidebar layout",
                    "Use flat Activity cards or collapsible Project Folders.",
                    sidebar_ctrl,
                    theme,
                ),
                group_setting_row(
                    "row-sidebar-grouping",
                    "Project grouping",
                    "Order and group sidebar threads by recent activity or repository.",
                    grouping_ctrl,
                    theme,
                ),
                group_setting_row(
                    "row-timestamps",
                    "Timestamp format",
                    "How message and activity times are formatted.",
                    ts_ctrl,
                    theme,
                ),
            ],
            theme,
        ))
        .child(settings_group_block(
            "gen-confirmations",
            "Confirmations",
            vec![
                group_setting_row(
                    "row-confirm-delete",
                    "Delete confirmation",
                    "Ask before deleting a thread and its chat history.",
                    confirm_del,
                    theme,
                ),
                group_setting_row(
                    "row-confirm-discard",
                    "Discard confirmation",
                    "Ask before discarding uncommitted file changes in the diff inspector.",
                    confirm_discard,
                    theme,
                ),
            ],
            theme,
        ))
        .child(settings_group_block(
            "gen-editor",
            "Editor",
            vec![group_setting_row(
                "row-default-editor",
                "Default editor",
                "Editor opened by Ctrl+O and \"Open in editor\" buttons.",
                editor_ctrl,
                theme,
            )],
            theme,
        ))
}

fn page_chat(state: &UiState, theme: &ResolvedTheme) -> El {
    let s = &state.settings;

    let send_idx = match s.send_shortcut {
        SendShortcut::Enter => 0,
        SendShortcut::ModEnter => 1,
        SendShortcut::ModEnterMultiline => 2,
    };
    let send_ctrl = SegmentedControl::new(&["Enter", "Ctrl+Enter", "Multiline"], Some(send_idx))
        .label("Send shortcut")
        .width(Some(250.0))
        .on_pick(|st: &mut UiState, idx: usize, _: &mut Tx| {
            let v = match idx {
                0 => SendShortcut::Enter,
                1 => SendShortcut::ModEnter,
                _ => SendShortcut::ModEnterMultiline,
            };
            st.dispatch(UiAction::SetSendShortcut(v));
        })
        .build(&theme.kit);

    let follow_idx = match s.follow_up_behavior {
        FollowUpBehavior::Queue => 0,
        FollowUpBehavior::Steer => 1,
    };
    let follow_ctrl = SegmentedControl::new(&["Queue", "Steer"], Some(follow_idx))
        .label("Follow-up behavior")
        .width(Some(180.0))
        .on_pick(|st: &mut UiState, idx: usize, _: &mut Tx| {
            st.dispatch(UiAction::SetFollowUpBehavior(if idx == 0 {
                FollowUpBehavior::Queue
            } else {
                FollowUpBehavior::Steer
            }));
        })
        .build(&theme.kit);

    let vis_idx = match s.tool_visibility {
        ToolCallVisibility::ShowAll => 0,
        ToolCallVisibility::HideSuccessful => 1,
        ToolCallVisibility::HideAll => 2,
        ToolCallVisibility::Zen => 3,
    };
    let vis_ctrl = SegmentedControl::new(&["Show all", "Errors", "Hidden", "Zen"], Some(vis_idx))
        .label("Tool calls in chat")
        .width(Some(270.0))
        .on_pick(|st: &mut UiState, idx: usize, _: &mut Tx| {
            let v = match idx {
                0 => ToolCallVisibility::ShowAll,
                1 => ToolCallVisibility::HideSuccessful,
                2 => ToolCallVisibility::HideAll,
                _ => ToolCallVisibility::Zen,
            };
            st.dispatch(UiAction::SetToolCallVisibility(v));
        })
        .build(&theme.kit);

    let effort_idx = match s.effort_display {
        EffortDisplay::Label => 0,
        EffortDisplay::Bars => 1,
    };
    let effort_ctrl = SegmentedControl::new(&["Label", "Bars"], Some(effort_idx))
        .label("Reasoning effort display")
        .width(Some(180.0))
        .on_pick(|st: &mut UiState, idx: usize, _: &mut Tx| {
            st.dispatch(UiAction::SetEffortDisplay(if idx == 0 {
                EffortDisplay::Label
            } else {
                EffortDisplay::Bars
            }));
        })
        .build(&theme.kit);

    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(settings_group_block(
            "chat-composer",
            "Composer",
            vec![
                group_setting_row(
                    "row-send-key",
                    "Send shortcut",
                    "Choose when Enter sends a prompt or inserts a new line.",
                    send_ctrl,
                    theme,
                ),
                group_setting_row(
                    "row-effort-disp",
                    "Effort display",
                    "Show reasoning effort as text labels or rising signal bars.",
                    effort_ctrl,
                    theme,
                ),
            ],
            theme,
        ))
        .child(settings_group_block(
            "chat-followups",
            "Follow-ups",
            vec![group_setting_row(
                "row-follow-up",
                "Follow-up behavior",
                "Queue follow-ups while the agent runs or steer the current run.",
                follow_ctrl,
                theme,
            )],
            theme,
        ))
        .child(settings_group_block(
            "chat-activity",
            "Activity",
            vec![group_setting_row(
                "row-tool-vis",
                "Tool calls in chat",
                "Hide the commands, edits, and searches agents run. Approvals, questions, and errors always show.",
                vis_ctrl,
                theme,
            )],
            theme,
        ))
}

fn page_diffs(state: &UiState, theme: &ResolvedTheme) -> El {
    let s = &state.settings;
    let layout_idx = match s.diff_layout {
        DiffLayoutMode::Stacked => 0,
        DiffLayoutMode::Split => 1,
    };
    let layout_ctrl = SegmentedControl::new(&["Stacked", "Split"], Some(layout_idx))
        .label("Diff layout")
        .width(Some(190.0))
        .on_pick(|st: &mut UiState, idx: usize, _: &mut Tx| {
            st.dispatch(UiAction::SetDiffLayout(if idx == 0 {
                DiffLayoutMode::Stacked
            } else {
                DiffLayoutMode::Split
            }));
        })
        .build(&theme.kit);

    let ws_ctrl = t3_switch(
        "sw-diff-ws",
        "Hide whitespace changes",
        s.diff_hide_whitespace,
        theme,
        |st, v| update_settings_field(st, |cfg| cfg.diff_hide_whitespace = v),
    );

    let exp_ctrl = SegmentedControl::new(
        &["Collapsed", "Expanded"],
        Some(if s.diff_default_expanded { 1 } else { 0 }),
    )
    .label("Default diff file state")
    .width(Some(200.0))
    .on_pick(|st: &mut UiState, idx: usize, _: &mut Tx| {
        update_settings_field(st, |cfg| cfg.diff_default_expanded = idx == 1);
    })
    .build(&theme.kit);

    let hide_tests_ctrl = t3_switch(
        "sw-diff-tests",
        "Hide test files",
        s.diff_hide_test_files,
        theme,
        |st, _| st.dispatch(UiAction::ToggleDiffHideTests),
    );

    let wrap_ctrl = t3_switch(
        "sw-diff-wrap",
        "Wrap long diff lines",
        s.diff_wrap_lines,
        theme,
        |st, _| st.dispatch(UiAction::ToggleDiffWrap),
    );

    let color_idx = match s.diff_color_scheme {
        DiffColorScheme::RedGreen => 0,
        DiffColorScheme::BlueOrange => 1,
    };
    let color_ctrl = SegmentedControl::new(&["Red & green", "Blue & orange"], Some(color_idx))
        .label("Diff colors")
        .width(Some(230.0))
        .on_pick(|st: &mut UiState, idx: usize, _: &mut Tx| {
            st.dispatch(UiAction::SetDiffColorScheme(if idx == 0 {
                DiffColorScheme::RedGreen
            } else {
                DiffColorScheme::BlueOrange
            }));
        })
        .build(&theme.kit);

    let open_prs_ctrl = t3_switch(
        "sw-open-prs",
        "Open pull requests in r4code",
        s.open_prs_in_app,
        theme,
        |st, v| update_settings_field(st, |cfg| cfg.open_prs_in_app = v),
    );

    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(settings_group_block(
            "diffs-main",
            "Diffs",
            vec![
                group_setting_row(
                    "row-diff-layout",
                    "Diff layout",
                    "Show diffs stacked or side by side. The toggle in the diff toolbar changes this too.",
                    layout_ctrl,
                    theme,
                ),
                group_setting_row(
                    "row-diff-ws",
                    "Hide whitespace changes",
                    "Set whether the diff panel ignores whitespace-only edits by default.",
                    ws_ctrl,
                    theme,
                ),
                group_setting_row(
                    "row-diff-exp",
                    "Default diff file state",
                    "Start with files expanded or collapsed when opening diffs.",
                    exp_ctrl,
                    theme,
                ),
                group_setting_row(
                    "row-diff-tests",
                    "Hide test files",
                    "Filter out test files from the changed files accordion by default.",
                    hide_tests_ctrl,
                    theme,
                ),
                group_setting_row(
                    "row-diff-wrap",
                    "Wrap long lines",
                    "Wrap long code lines inside diff hunks instead of scrolling horizontally.",
                    wrap_ctrl,
                    theme,
                ),
                group_setting_row(
                    "row-diff-colors",
                    "Diff colors",
                    "Choose colors for additions and deletions, including change counts.",
                    color_ctrl,
                    theme,
                ),
            ],
            theme,
        ))
        .child(settings_group_block(
            "diffs-prs",
            "Pull requests",
            vec![group_setting_row(
                "row-open-prs",
                "Open pull requests in r4code",
                "Clicking a pull request link opens it inside r4code's inspector instead of an external browser.",
                open_prs_ctrl,
                theme,
            )],
            theme,
        ))
}

fn page_keybindings(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let q = state
        .settings_keybindings_search
        .text
        .trim()
        .to_ascii_lowercase();

    let base_rows: Vec<(String, String, String, Option<String>, bool)> =
        if state.settings.keybindings.is_empty() {
            vec![
                ("Command Palette: Toggle", "commandPalette.toggle", "Ctrl+K", None, false),
                ("Editor: Open Favorite", "editor.openFavorite", "Ctrl+O", None, false),
                ("File Picker: Toggle", "filePicker.toggle", "Ctrl+P", Some("!terminalFocus"), false),
                ("Project Search: Toggle", "projectSearch.toggle", "Ctrl+Shift+F", Some("!terminalFocus"), false),
                ("Right Panel: Toggle", "rightPanel.toggle", "Ctrl+Alt+B", None, false),
                ("Sidebar: Toggle", "sidebar.toggle", "Ctrl+B", None, false),
                ("Diff Panel: Toggle", "diff.toggle", "Ctrl+D", Some("!terminalFocus"), false),
                ("Terminal: Toggle", "terminal.toggle", "Ctrl+J", None, false),
                ("Usage & Limits: Open", "usage.open", "Ctrl+U", Some("!terminalFocus"), false),
                ("Settings: Open", "settings.open", "Ctrl+,", None, false),
            ]
            .into_iter()
            .map(|(l, c, ch, w, cu)| (l.to_string(), c.to_string(), ch.to_string(), w.map(String::from), cu))
            .collect()
        } else {
            state
                .settings
                .keybindings
                .iter()
                .map(|k| {
                    (
                        k.label.clone(),
                        k.command.clone(),
                        k.chord.clone(),
                        k.when_clause.clone(),
                        k.customized,
                    )
                })
                .collect()
        };

    let search_bar = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            row()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .h(34.0)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .radius(radii::MD)
                .fill(pal.surface)
                .border(1.0, pal.border)
                .border_layout()
                .child(icon(&icons::SEARCH, 13.5).color(pal.icon_muted))
                .child(
                    text_input(&state.settings_keybindings_search, theme.ty.xs)
                        .key("settings-kb-search")
                        .label("Search keybindings")
                        .single_line()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .color(pal.text)
                        .placeholder("Search keybindings", pal.placeholder)
                        .on_edit(|s: &mut UiState| &mut s.settings_keybindings_search),
                ),
        )
        .child(
            Button::new("Add keybinding")
                .variant(ButtonVariant::Outline)
                .icon(&icons::PLUS)
                .control_size(ControlSize::Regular)
                .on_press(|s: &mut UiState| {
                    s.dispatch(UiAction::UpsertKeybinding {
                        command: "thread.new".to_string(),
                        key: "Ctrl+Shift+N".to_string(),
                        when: Some("!terminalFocus".to_string()),
                    });
                })
                .build(&theme.kit),
        )
        .child(
            Button::new("Reset defaults")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(|s: &mut UiState| s.dispatch(UiAction::ResetKeybindings))
                .build(&theme.kit),
        );

    let mut row_els = Vec::new();
    for (idx, (label, cmd, chord, when_clause, customized)) in base_rows.into_iter().enumerate() {
        if !q.is_empty()
            && !label.to_ascii_lowercase().contains(&q)
            && !cmd.to_ascii_lowercase().contains(&q)
            && !chord.to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        let caps: Vec<&str> = chord.split('+').collect();
        let when_label = when_clause.as_deref().unwrap_or("Always");
        let cmd_for_edit = cmd.clone();
        let when_for_edit = when_clause.clone();
        let next_chord = if chord == "Ctrl+K" {
            "Ctrl+Shift+P".to_string()
        } else {
            chord.clone()
        };

        let mut title_row = row()
            .gap(6.0)
            .center_y()
            .child(text(label).font(theme.ty.sm_medium).color(pal.text));
        if customized {
            title_row = title_row.child(
                row()
                    .px(5.0)
                    .py(1.0)
                    .radius(radii::SM)
                    .fill(pal.surface_raised)
                    .border(1.0, pal.border)
                    .child(text("Custom").font(theme.ty.t3xs).color(pal.text_muted)),
            );
        }

        row_els.push(
            row()
                .key(format!("kb-row-{idx}"))
                .w_full()
                .px(16.0)
                .py(12.0)
                .gap(12.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(3.0)
                        .child(title_row)
                        .child(
                            row()
                                .gap(6.0)
                                .center_y()
                                .child(text("When").font(theme.ty.t2xs).color(pal.text_muted))
                                .child(
                                    text(when_label)
                                        .font(theme.ty.tnum_2xs)
                                        .color(pal.text_muted),
                                ),
                        ),
                )
                .child(
                    row()
                        .key(format!("kb-rebind-{idx}"))
                        .role("button")
                        .label(format!("Rebind {cmd}"))
                        .cursor(Cursor::Pointer)
                        .on_press(move |s: &mut UiState| {
                            s.dispatch(UiAction::UpsertKeybinding {
                                command: cmd_for_edit.clone(),
                                key: next_chord.clone(),
                                when: when_for_edit.clone(),
                            });
                        })
                        .child(
                            Keybind::new(&caps)
                                .variant(KeybindVariant::Neutral)
                                .build(&theme.kit),
                        ),
                ),
        );
    }

    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(18.0)
        .child(scope_bar("All projects", "All environments", "across", theme))
        .child(text("Keybindings").font(theme.ty.h3).color(pal.text))
        .child(search_bar)
        .child(settings_group_block("kb-nav-group", "Navigation", row_els, theme))
}

/// 2-Column Master-Detail Providers view matching `t3code-settings-providers.png`
/// and `t3code-settings-providers-models.png` 1:1.
fn page_providers(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;

    let selected_id = state
        .selected_settings_provider_id
        .as_deref()
        .or_else(|| state.providers.first().map(|p| p.id.as_str()));

    let last_checked = state
        .providers
        .iter()
        .find_map(|p| (!p.last_checked.is_empty()).then_some(p.last_checked.as_str()))
        .unwrap_or("just now");

    // Top section header: `Providers  +` (left) | `[refresh] Checked ...` (right)
    let header_bar = row()
        .key("settings-providers-header")
        .w_full()
        .center_y()
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(text("Providers").font(theme.ty.h3).color(pal.text))
                .child(
                    row()
                        .key("settings-add-provider-hdr")
                        .role("button")
                        .label("Add provider")
                        .size(22.0, 22.0)
                        .center()
                        .radius(radii::SM)
                        .hover_fill(pal.sidebar_row_hover)
                        .cursor(Cursor::Pointer)
                        .on_press(|s: &mut UiState| s.dispatch(UiAction::RefreshProviders))
                        .child(icon(&icons::PLUS, 13.0).color(pal.icon_muted)),
                ),
        )
        .child(spacer())
        .child(
            row()
                .key("settings-refresh-providers-btn")
                .role("button")
                .label("Refresh provider status")
                .h(26.0)
                .px(8.0)
                .gap(6.0)
                .center_y()
                .radius(radii::MD)
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| s.dispatch(UiAction::RefreshProviders))
                .child(icon(&icons::REFRESH_CW, 12.5).color(pal.icon_muted))
                .child(
                    text(format!("Checked {last_checked}"))
                        .font(theme.ty.xs)
                        .color(pal.text_muted),
                ),
        );

    // --- Left Master Column (`272px`) ---
    let mut master_list = col().key("providers-master-list").w_full();
    for prov in &state.providers {
        let is_selected = selected_id == Some(prov.id.as_str());
        let pid_sel = prov.id.clone();
        let pid_sw = prov.id.clone();
        let brand = provider_brand_color(&prov.id, theme.mode);
        let ver_str = prov
            .version
            .as_deref()
            .filter(|v| !v.is_empty())
            .map(|v| {
                if v.starts_with('v') {
                    v.to_string()
                } else {
                    format!("v{v}")
                }
            });
        let status_summary = if !prov.auth_detail.is_empty() {
            prov.auth_detail.clone()
        } else if !prov.auth_label.is_empty() {
            match prov.status {
                ProviderHealthStatus::Ready => format!("Authenticated · {}", prov.auth_label),
                ProviderHealthStatus::NotInstalled => "Not installed".to_string(),
                ProviderHealthStatus::Disabled => "Disabled".to_string(),
                ProviderHealthStatus::Error => format!("Needs auth · {}", prov.auth_label),
                ProviderHealthStatus::Warning => format!("Limited · {}", prov.auth_label),
            }
        } else {
            match prov.status {
                ProviderHealthStatus::Ready => "Ready".to_string(),
                ProviderHealthStatus::NotInstalled => "Not installed".to_string(),
                ProviderHealthStatus::Disabled => "Disabled".to_string(),
                ProviderHealthStatus::Error => "Error".to_string(),
                ProviderHealthStatus::Warning => "Warning".to_string(),
            }
        };

        let mut name_row = row()
            .gap(6.0)
            .center_y()
            .child(
                text(prov.name.clone())
                    .font(theme.ty.sm_medium)
                    .color(if prov.enabled {
                        pal.text
                    } else {
                        pal.text_muted
                    })
                    .truncate(),
            );
        if let Some(ver) = ver_str {
            name_row = name_row.child(
                text(ver)
                    .font(theme.ty.tnum_2xs)
                    .color(pal.text_muted)
                    .truncate(),
            );
        }

        let mut sub_row = row().gap(5.0).center_y();
        if matches!(
            prov.status,
            ProviderHealthStatus::Warning | ProviderHealthStatus::Error
        ) {
            let dot = if prov.status == ProviderHealthStatus::Error {
                pal.error_fg
            } else {
                pal.warning_fg
            };
            sub_row = sub_row.child(el().size(6.0, 6.0).radius(radii::FULL).fill(dot));
        }
        sub_row = sub_row.child(
            text(status_summary)
                .font(theme.ty.t2xs)
                .color(pal.text_muted)
                .truncate(),
        );

        master_list = master_list.child(
            row()
                .key(format!("settings-provider-row-{}", prov.id))
                .w_full()
                .min_h(68.0)
                .px(14.0)
                .py(12.0)
                .gap(10.0)
                .center_y()
                .fill(if is_selected {
                    pal.sidebar_row_active
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(if is_selected {
                    pal.sidebar_row_active
                } else {
                    pal.sidebar_row_hover
                })
                .border_sides([0.0, 0.0, 1.0, 0.0], pal.border.alpha(0.55))
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::SelectSettingsProvider(pid_sel.clone()));
                })
                .child(icon(icons::provider_icon(&prov.id), 16.0).color(brand))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(3.0)
                        .child(name_row)
                        .child(sub_row),
                )
                .child(t3_switch(
                    &format!("sw-prov-{}", prov.id),
                    &format!("Enable {}", prov.name),
                    prov.enabled,
                    theme,
                    move |s, checked| {
                        s.dispatch(UiAction::ToggleProviderEnabled {
                            provider_id: pid_sw.clone(),
                            enabled: checked,
                        });
                    },
                )),
        );
    }

    master_list = master_list.child(
        row()
            .key("settings-add-provider-row")
            .role("button")
            .label("Add provider")
            .w_full()
            .h(44.0)
            .px(14.0)
            .gap(10.0)
            .center_y()
            .hover_fill(pal.sidebar_row_hover)
            .cursor(Cursor::Pointer)
            .on_press(|s: &mut UiState| s.dispatch(UiAction::RefreshProviders))
            .child(icon(&icons::PLUS, 14.0).color(pal.text_muted))
            .child(text("Add provider").font(theme.ty.sm).color(pal.text_muted)),
    );

    let master_col = col()
        .key("providers-master-col")
        .w(272.0)
        .h_full()
        .min_h(0.0)
        .fill(pal.surface.alpha(0.45))
        .border_sides([0.0, 1.0, 0.0, 0.0], pal.border)
        .border_layout()
        .child(
            master_list
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .scroll_bar(&theme.kit),
        );

    // --- Right Detail Column ---
    let detail_content = if let Some(prov) = state
        .providers
        .iter()
        .find(|p| Some(p.id.as_str()) == selected_id)
    {
        render_provider_detail_pane(state, prov, theme)
    } else {
        col()
            .w_full()
            .padding(24.0)
            .child(
                text("No providers configured.")
                    .font(theme.ty.sm)
                    .color(pal.text_muted),
            )
    };

    let detail_col = col()
        .key("providers-detail-col")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .child(
            detail_content
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .scroll_bar(&theme.kit),
        );

    let split_card = row()
        .key("settings-providers-split")
        .w_full()
        .h(580.0)
        .min_h(480.0)
        .radius(12.0)
        .fill(pal.surface.alpha(0.55))
        .border(1.0, pal.border)
        .border_layout()
        .child(
            row()
                .w_full()
                .h_full()
                .min_h(0.0)
                .clip_rounded(11.0)
                .child(master_col)
                .child(detail_col),
        );

    col()
        .w_full()
        .max_w(940.0)
        .px(56.0)
        .py(24.0)
        .gap(16.0)
        .child(scope_bar("All projects", "Local", "on", theme))
        .child(header_bar)
        .child(split_card)
}

fn render_provider_detail_pane(
    state: &UiState,
    prov: &crate::ui::state::ProviderVm,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    let brand = provider_brand_color(&prov.id, theme.mode);
    let ver_str = prov
        .version
        .as_deref()
        .filter(|v| !v.is_empty())
        .map(|v| {
            if v.starts_with('v') {
                v.to_string()
            } else {
                format!("v{v}")
            }
        })
        .unwrap_or_default();

    let status_text = if !prov.auth_detail.is_empty() {
        prov.auth_detail.clone()
    } else if !prov.auth_label.is_empty() {
        prov.auth_label.clone()
    } else {
        format!("{:?}", prov.status)
    };

    let pid_auth = prov.id.clone();
    let is_ready = prov.status == ProviderHealthStatus::Ready;
    let auth_btn = Button::new(if is_ready { "Sign out" } else { "Sign in" })
        .variant(ButtonVariant::Outline)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut UiState| {
            if is_ready {
                s.dispatch(UiAction::ProviderLogout {
                    provider_id: pid_auth.clone(),
                });
            } else {
                s.dispatch(UiAction::ProviderLogin {
                    provider_id: pid_auth.clone(),
                });
            }
        })
        .build(&theme.kit);

    let pid_save = prov.id.clone();
    let save_runtime_btn = Button::new("Save runtime")
        .variant(ButtonVariant::Outline)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut UiState| {
            let binary_path = s.settings_provider_binary_edit.text.trim().to_string();
            let home_dir = s.settings_provider_home_edit.text.trim().to_string();
            let shadow_home = s.settings_provider_shadow_edit.text.trim().to_string();
            let launch_args = s.settings_provider_args_edit.text.trim().to_string();
            s.dispatch(UiAction::UpdateProviderConfig {
                provider_id: pid_save.clone(),
                binary_path,
                home_dir,
                shadow_home,
                launch_args,
            });
        })
        .build(&theme.kit);

    let runtime_input = |key: &str,
                         label: &str,
                         edit: &rune::TextEdit,
                         placeholder: &str,
                         on_edit: fn(&mut UiState) -> &mut rune::TextEdit|
     -> El {
        row()
            .w(210.0)
            .h(30.0)
            .px(10.0)
            .center_y()
            .radius(radii::MD)
            .fill(pal.dialog_bg)
            .border(1.0, pal.border)
            .border_layout()
            .child(
                text_input(edit, theme.ty.xs)
                    .key(key)
                    .label(label)
                    .single_line()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .color(pal.text)
                    .placeholder(placeholder, pal.placeholder)
                    .on_edit(on_edit),
            )
    };

    // --- Models section (`t3code-settings-providers-models.png`) ---
    let filter_q = state
        .settings_provider_model_filter
        .text
        .trim()
        .to_ascii_lowercase();
    let visible_models: Vec<_> = prov
        .models
        .iter()
        .filter(|m| {
            filter_q.is_empty()
                || m.label.to_ascii_lowercase().contains(&filter_q)
                || m.id.to_ascii_lowercase().contains(&filter_q)
        })
        .collect();
    let all_disabled = !prov.models.is_empty() && prov.models.iter().all(|m| !m.enabled);
    let pid_bulk = prov.id.clone();
    let bulk_models: Vec<(String, bool)> = prov
        .models
        .iter()
        .map(|m| (m.id.clone(), all_disabled))
        .collect();

    let mut models_header = row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(
            row()
                .key("prov-models-bulk-toggle")
                .role("button")
                .label(if all_disabled {
                    "Enable all models"
                } else {
                    "Disable all models"
                })
                .h(24.0)
                .px(6.0)
                .center_y()
                .radius(radii::SM)
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    for (mid, en) in &bulk_models {
                        s.dispatch(UiAction::ToggleModelEnabled {
                            provider_id: pid_bulk.clone(),
                            model_id: mid.clone(),
                            enabled: *en,
                        });
                    }
                })
                .child(
                    text(if all_disabled {
                        "Enable all"
                    } else {
                        "Disable all"
                    })
                    .font(theme.ty.xs_medium)
                    .color(pal.text_muted),
                ),
        )
        .child(
            text(format!("{} models", prov.models.len()))
                .font(theme.ty.tnum_xs)
                .color(pal.text_muted),
        )
        .child(spacer());

    if prov.models.len() > 6 {
        models_header = models_header.child(
            row()
                .w(150.0)
                .h(26.0)
                .px(8.0)
                .gap(5.0)
                .center_y()
                .radius(radii::SM)
                .fill(pal.dialog_bg)
                .border(1.0, pal.border)
                .border_layout()
                .child(icon(&icons::SEARCH, 11.5).color(pal.icon_muted))
                .child(
                    text_input(&state.settings_provider_model_filter, theme.ty.t2xs)
                        .key("settings-prov-model-filter")
                        .label("Filter models")
                        .single_line()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .color(pal.text)
                        .placeholder("Filter models", pal.placeholder)
                        .on_edit(|s: &mut UiState| &mut s.settings_provider_model_filter),
                ),
        );
    }

    let pid_custom = prov.id.clone();
    let custom_add_row = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            row()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .h(28.0)
                .px(8.0)
                .center_y()
                .radius(radii::SM)
                .fill(pal.dialog_bg)
                .border(1.0, pal.border)
                .border_layout()
                .child(
                    text_input(&state.settings_custom_model_edit, theme.ty.xs)
                        .key("settings-custom-model-input")
                        .label("Add custom model slug")
                        .single_line()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .color(pal.text)
                        .placeholder("Add custom model slug…", pal.placeholder)
                        .on_edit(|s: &mut UiState| &mut s.settings_custom_model_edit),
                ),
        )
        .child(
            row()
                .key("settings-add-custom-model-btn")
                .role("button")
                .label("Add custom model")
                .h(28.0)
                .px(10.0)
                .gap(4.0)
                .center_y()
                .radius(radii::SM)
                .fill(pal.surface)
                .hover_fill(pal.sidebar_row_hover)
                .border(1.0, pal.border)
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    let slug = s.settings_custom_model_edit.text.trim().to_string();
                    if !slug.is_empty() {
                        s.dispatch(UiAction::AddCustomModel {
                            provider_id: pid_custom.clone(),
                            display_name: slug.clone(),
                            slug,
                        });
                        s.settings_custom_model_edit.clear();
                    }
                })
                .child(icon(&icons::PLUS, 11.5).color(pal.icon_muted))
                .child(
                    text("Add custom model")
                        .font(theme.ty.t2xs_medium)
                        .color(pal.text),
                ),
        );

    let mut model_rows_col = col().w_full().gap(2.0);
    if visible_models.is_empty() {
        model_rows_col = model_rows_col.child(
            text(if prov.installed {
                "No models reported yet. Click refresh above to query live models."
            } else {
                "Install this provider CLI to discover live models."
            })
            .font(theme.ty.xs)
            .color(pal.text_muted)
            .wrap(),
        );
    } else {
        for m in visible_models {
            let pid_fav = prov.id.clone();
            let mid_fav = m.id.clone();
            let pid_en = prov.id.clone();
            let mid_en = m.id.clone();
            let mut mrow = row()
                .key(format!("prov-model-{}-{}", prov.id, m.id))
                .w_full()
                .h(28.0)
                .px(6.0)
                .gap(8.0)
                .center_y()
                .radius(radii::SM)
                .hover_fill(pal.sidebar_row_hover)
                .child(
                    row()
                        .key(format!("prov-mfav-{}-{}", prov.id, m.id))
                        .role("button")
                        .label(format!("Favorite {}", m.label))
                        .size(20.0, 20.0)
                        .center()
                        .radius(radii::SM)
                        .cursor(Cursor::Pointer)
                        .on_press(move |s: &mut UiState| {
                            s.dispatch(UiAction::ToggleModelFavorite {
                                provider_id: pid_fav.clone(),
                                model_id: mid_fav.clone(),
                            });
                        })
                        .child(icon(&icons::STAR, 11.5).color(if m.favorite {
                            pal.warning_fg
                        } else {
                            pal.icon_muted.alpha(0.55)
                        })),
                )
                .child(
                    row()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(8.0)
                        .center_y()
                        .child(
                            text(m.label.clone())
                                .font(theme.ty.xs_medium)
                                .color(if m.enabled { pal.text } else { pal.text_muted })
                                .truncate(),
                        )
                        .child(
                            text(m.id.clone())
                                .font(theme.ty.tnum_2xs)
                                .color(pal.text_muted.alpha(0.75))
                                .truncate(),
                        ),
                );
            if m.supports_fast || m.capabilities.supports_fast {
                mrow = mrow.child(
                    text("Fast mode")
                        .font(theme.ty.t3xs)
                        .color(pal.text_muted),
                );
            }
            mrow = mrow.child(t3_switch(
                &format!("sw-model-{}-{}", prov.id, m.id),
                &format!("Show {} in picker", m.label),
                m.enabled,
                theme,
                move |s, checked| {
                    s.dispatch(UiAction::ToggleModelEnabled {
                        provider_id: pid_en.clone(),
                        model_id: mid_en.clone(),
                        enabled: checked,
                    });
                },
            ));
            model_rows_col = model_rows_col.child(mrow);
        }
    }

    let mut env_rows = col().w_full().gap(4.0);
    if prov.env_vars.is_empty() {
        env_rows = env_rows.child(
            text("API keys, base URLs, and other per-instance CLI settings.")
                .font(theme.ty.xs)
                .color(pal.text_muted),
        );
    } else {
        for (k, _) in &prov.env_vars {
            env_rows = env_rows.child(
                row()
                    .w_full()
                    .py(3.0)
                    .gap(8.0)
                    .center_y()
                    .child(text(k.clone()).font(theme.ty.tnum_2xs).color(pal.text))
                    .child(spacer())
                    .child(text("••••••••").font(theme.ty.tnum_2xs).color(pal.text_muted)),
            );
        }
    }

    col()
        .key(format!("provider-detail-{}", prov.id))
        .w_full()
        .px(20.0)
        .py(18.0)
        .gap(18.0)
        // Header (`[Icon] Codex    v0.104.0`)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(icon(icons::provider_icon(&prov.id), 18.0).color(brand))
                .child(text(prov.name.clone()).font(theme.ty.h3).color(pal.text))
                .child(spacer())
                .child(text(ver_str).font(theme.ty.tnum_2xs).color(pal.text_muted)),
        )
        // Status
        .child(
            row()
                .w_full()
                .pb(14.0)
                .gap(12.0)
                .center_y()
                .border_sides([0.0, 0.0, 1.0, 0.0], pal.border.alpha(0.6))
                .border_layout()
                .child(
                    col()
                        .grow(1.0)
                        .gap(2.0)
                        .child(text("Status").font(theme.ty.sm_medium).color(pal.text))
                        .child(text(status_text).font(theme.ty.xs).color(pal.text_muted)),
                )
                .child(auth_btn),
        )
        // Display name
        .child(
            row()
                .w_full()
                .pb(14.0)
                .gap(12.0)
                .center_y()
                .border_sides([0.0, 0.0, 1.0, 0.0], pal.border.alpha(0.6))
                .border_layout()
                .child(
                    text("Display name")
                        .font(theme.ty.sm_medium)
                        .color(pal.text)
                        .grow(1.0),
                )
                .child(
                    row()
                        .w(210.0)
                        .h(30.0)
                        .px(10.0)
                        .center_y()
                        .radius(radii::MD)
                        .fill(pal.dialog_bg)
                        .border(1.0, pal.border)
                        .child(text(prov.name.clone()).font(theme.ty.xs).color(pal.text)),
                ),
        )
        // Runtime
        .child(
            col()
                .w_full()
                .gap(12.0)
                .pb(14.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], pal.border.alpha(0.6))
                .border_layout()
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .child(text("Runtime").font(theme.ty.h3).color(pal.text))
                        .child(spacer())
                        .child(save_runtime_btn),
                )
                .child(
                    row()
                        .w_full()
                        .gap(12.0)
                        .center_y()
                        .child(
                            col()
                                .grow(1.0)
                                .gap(1.0)
                                .child(text("Binary path").font(theme.ty.sm_medium).color(pal.text))
                                .child(
                                    text(format!("Path to the {} binary used by this instance.", prov.name))
                                        .font(theme.ty.t2xs)
                                        .color(pal.text_muted),
                                ),
                        )
                        .child(runtime_input(
                            "prov-bin-edit",
                            "Binary path",
                            &state.settings_provider_binary_edit,
                            &prov.kind,
                            |s| &mut s.settings_provider_binary_edit,
                        )),
                )
                .child(
                    row()
                        .w_full()
                        .gap(12.0)
                        .center_y()
                        .child(
                            col()
                                .grow(1.0)
                                .gap(1.0)
                                .child(text("Home path").font(theme.ty.sm_medium).color(pal.text))
                                .child(
                                    text("Custom provider home and config directory.")
                                        .font(theme.ty.t2xs)
                                        .color(pal.text_muted),
                                ),
                        )
                        .child(runtime_input(
                            "prov-home-edit",
                            "Home path",
                            &state.settings_provider_home_edit,
                            "~/.config",
                            |s| &mut s.settings_provider_home_edit,
                        )),
                )
                .child(
                    row()
                        .w_full()
                        .gap(12.0)
                        .center_y()
                        .child(
                            col()
                                .grow(1.0)
                                .gap(1.0)
                                .child(text("Shadow home path").font(theme.ty.sm_medium).color(pal.text))
                                .child(
                                    text("Account-specific isolated home directory.")
                                        .font(theme.ty.t2xs)
                                        .color(pal.text_muted),
                                ),
                        )
                        .child(runtime_input(
                            "prov-shadow-edit",
                            "Shadow home path",
                            &state.settings_provider_shadow_edit,
                            "~/.r4code/shadow",
                            |s| &mut s.settings_provider_shadow_edit,
                        )),
                )
                .child(
                    row()
                        .w_full()
                        .gap(12.0)
                        .center_y()
                        .child(
                            col()
                                .grow(1.0)
                                .gap(1.0)
                                .child(text("Launch arguments").font(theme.ty.sm_medium).color(pal.text))
                                .child(
                                    text("Additional CLI arguments passed on session start.")
                                        .font(theme.ty.t2xs)
                                        .color(pal.text_muted),
                                ),
                        )
                        .child(runtime_input(
                            "prov-args-edit",
                            "Launch arguments",
                            &state.settings_provider_args_edit,
                            "--flag",
                            |s| &mut s.settings_provider_args_edit,
                        )),
                ),
        )
        // Environment
        .child(
            col()
                .w_full()
                .gap(8.0)
                .pb(14.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], pal.border.alpha(0.6))
                .border_layout()
                .child(text("Environment").font(theme.ty.h3).color(pal.text))
                .child(env_rows),
        )
        // Models
        .child(
            col()
                .w_full()
                .gap(10.0)
                .child(text("Models").font(theme.ty.h3).color(pal.text))
                .child(
                    text("Model preferences and custom models are saved on the selected environment and shared across connected devices.")
                        .font(theme.ty.xs)
                        .color(pal.text_muted)
                        .wrap(),
                )
                .child(models_header)
                .child(model_rows_col)
                .child(custom_add_row),
        )
}

fn page_projects(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let selected_pid = state.selected_settings_project_id.as_deref();

    let mut rows = Vec::new();
    for proj in &state.projects {
        let (mono_bg, mono_fg) = project_monogram_colors(proj.color_hue, theme.mode);
        let is_sel = selected_pid == Some(proj.id.as_str());
        let pid_select = proj.id.clone();
        rows.push(
            row()
                .key(format!("settings-proj-{}", proj.id))
                .role("button")
                .label(proj.name.clone())
                .w_full()
                .px(16.0)
                .py(12.0)
                .gap(12.0)
                .center_y()
                .fill(if is_sel {
                    pal.sidebar_row_active
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    let next = if s.selected_settings_project_id.as_deref() == Some(pid_select.as_str()) {
                        None
                    } else {
                        Some(pid_select.clone())
                    };
                    s.dispatch(UiAction::SelectSettingsProject(next));
                })
                .child(
                    row()
                        .size(22.0, 22.0)
                        .center()
                        .radius(radii::SM)
                        .fill(mono_bg)
                        .child(text(proj.monogram.clone()).font(theme.ty.t3xs).color(mono_fg)),
                )
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(1.0)
                        .child(text(proj.name.clone()).font(theme.ty.sm_medium).color(pal.text))
                        .child(
                            text(proj.path.clone())
                                .font(theme.ty.t2xs)
                                .color(pal.text_muted)
                                .truncate(),
                        ),
                )
                .child(icon(&icons::CHEVRON_RIGHT, 13.0).color(pal.icon_muted)),
        );
    }

    let mut page = col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(18.0)
        .child(scope_bar("All projects", "All environments", "across", theme))
        .child(
            text("Choose a project to manage its name, icon, checkouts and actions.")
                .font(theme.ty.xs)
                .color(pal.text_muted),
        );

    if !rows.is_empty() {
        page = page.child(settings_group_block("settings-projects-list", "Projects", rows, theme));
    }

    if let Some(proj) = state
        .projects
        .iter()
        .find(|p| Some(p.id.as_str()) == selected_pid)
    {
        let pid_pin = proj.id.clone();
        let pid_rm = proj.id.clone();
        let scripts_summary = if proj.scripts.is_empty() {
            "No scripts defined in t3.json".to_string()
        } else {
            proj.scripts
                .iter()
                .map(|sc| format!("{} ({})", sc.name, sc.command))
                .collect::<Vec<_>>()
                .join("  ·  ")
        };
        page = page.child(settings_group_block(
            "settings-project-detail",
            &proj.name,
            vec![
                group_setting_row(
                    "proj-det-pin",
                    "Pinned in sidebar",
                    "Keep this repository pinned near the top of your sidebar.",
                    t3_switch("sw-proj-pin", "Pin project", proj.pinned, theme, move |s, _| {
                        s.dispatch(UiAction::ToggleProjectPinned(pid_pin.clone()));
                    }),
                    theme,
                ),
                group_setting_row(
                    "proj-det-branch",
                    "Default branch",
                    &proj.path,
                    text(proj.default_branch.clone())
                        .font(theme.ty.tnum_2xs)
                        .color(pal.text_muted),
                    theme,
                ),
                group_setting_row(
                    "proj-det-scripts",
                    "Configured scripts",
                    &scripts_summary,
                    text(format!("{} scripts", proj.scripts.len()))
                        .font(theme.ty.tnum_xs)
                        .color(pal.text_muted),
                    theme,
                ),
                group_setting_row(
                    "proj-det-remove",
                    "Remove project",
                    "Unregister this workspace from r4code (files on disk are untouched).",
                    Button::new("Remove")
                        .variant(ButtonVariant::Outline)
                        .control_size(ControlSize::Small)
                        .on_press(move |s: &mut UiState| {
                            s.dispatch(UiAction::RemoveProject {
                                project_id: pid_rm.clone(),
                            });
                        })
                        .build(&theme.kit),
                    theme,
                ),
            ],
            theme,
        ));
    }

    page.child(
        row().w_full().child(
            Button::new("Add project")
                .variant(ButtonVariant::Contrast)
                .icon(&icons::FOLDER_PLUS)
                .control_size(ControlSize::Regular)
                .on_press(|s: &mut UiState| {
                    s.dispatch(UiAction::OpenDialog(DialogVm::AddProject {
                        path_input: String::new(),
                        error: None,
                    }));
                })
                .build(&theme.kit),
        ),
    )
}

fn page_threads(state: &UiState, theme: &ResolvedTheme) -> El {
    let s = &state.settings;
    let perm_idx = match s.default_runtime_mode {
        PermissionMode::ApprovalRequired => 0,
        PermissionMode::AutoAcceptEdits => 1,
        PermissionMode::Auto => 2,
        PermissionMode::FullAccess => 3,
    };
    let perm_ctrl = SegmentedControl::new(&["Supervised", "Edits", "Auto", "Full"], Some(perm_idx))
        .label("Default permission mode")
        .width(Some(280.0))
        .on_pick(|st: &mut UiState, idx: usize, _: &mut Tx| {
            let mode = match idx {
                0 => PermissionMode::ApprovalRequired,
                1 => PermissionMode::AutoAcceptEdits,
                2 => PermissionMode::Auto,
                _ => PermissionMode::FullAccess,
            };
            update_settings_field(st, |cfg| cfg.default_runtime_mode = mode);
        })
        .build(&theme.kit);

    let env_idx = match s.default_thread_env_mode {
        WorkspaceEnvMode::Local => 0,
        WorkspaceEnvMode::NewWorktree | WorkspaceEnvMode::PreviousWorktree => 1,
    };
    let env_ctrl = SegmentedControl::new(&["Local", "Worktree"], Some(env_idx))
        .label("Default workspace mode")
        .width(Some(190.0))
        .on_pick(|st: &mut UiState, idx: usize, _: &mut Tx| {
            let mode = if idx == 1 {
                WorkspaceEnvMode::NewWorktree
            } else {
                WorkspaceEnvMode::Local
            };
            update_settings_field(st, |cfg| cfg.default_thread_env_mode = mode);
        })
        .build(&theme.kit);

    let settle_ctrl = value_left_slider(
        "settings-auto-settle-slider",
        "Auto-settle days",
        format!("{}d", s.auto_settle_days),
        s.auto_settle_days as f32,
        1.0..=30.0,
        1.0,
        theme,
        |st, val| st.dispatch(UiAction::SetAutoSettleDays(val.round().max(1.0) as u16)),
    );

    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(settings_group_block(
            "threads-defaults",
            "Thread defaults",
            vec![
                group_setting_row(
                    "row-default-perm",
                    "Default permission mode",
                    "Approval level applied when starting new agent threads.",
                    perm_ctrl,
                    theme,
                ),
                group_setting_row(
                    "row-default-env-mode",
                    "Default workspace mode",
                    "Run new threads directly in the local checkout or in an isolated git worktree.",
                    env_ctrl,
                    theme,
                ),
                group_setting_row(
                    "row-auto-settle",
                    "Auto-settle inactive threads",
                    "Automatically move idle threads to Settled after N days.",
                    settle_ctrl,
                    theme,
                ),
            ],
            theme,
        ))
}

fn page_worktrees(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let s = &state.settings;
    let env_idx = match s.default_thread_env_mode {
        WorkspaceEnvMode::Local => 0,
        WorkspaceEnvMode::NewWorktree | WorkspaceEnvMode::PreviousWorktree => 1,
    };
    let env_ctrl = SegmentedControl::new(&["Local", "Worktree"], Some(env_idx))
        .label("Default thread checkout")
        .width(Some(190.0))
        .on_pick(|st: &mut UiState, idx: usize, _: &mut Tx| {
            let mode = if idx == 1 {
                WorkspaceEnvMode::NewWorktree
            } else {
                WorkspaceEnvMode::Local
            };
            update_settings_field(st, |cfg| cfg.default_thread_env_mode = mode);
        })
        .build(&theme.kit);

    let cleanup_ctrl = t3_switch(
        "sw-wt-cleanup",
        "Auto-cleanup merged worktrees",
        s.auto_cleanup_worktrees,
        theme,
        |st, v| update_settings_field(st, |cfg| cfg.auto_cleanup_worktrees = v),
    );

    let base_dir = if s.worktree_base_dir.is_empty() {
        "~/.r4code/worktrees"
    } else {
        s.worktree_base_dir.as_str()
    };

    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(scope_bar("All projects", "All environments", "across", theme))
        .child(settings_group_block(
            "wt-creation",
            "Creation",
            vec![group_setting_row(
                "row-wt-mode",
                "Default checkout mode",
                "Choose whether new threads default to the local branch or a dedicated git worktree.",
                env_ctrl,
                theme,
            )],
            theme,
        ))
        .child(settings_group_block(
            "wt-branches",
            "Branches & Cleanup",
            vec![
                group_setting_row(
                    "row-wt-base",
                    "Worktree base directory",
                    "Directory where managed worktree checkouts are created.",
                    text(base_dir).font(theme.ty.tnum_2xs).color(pal.text_muted),
                    theme,
                ),
                group_setting_row(
                    "row-wt-cleanup",
                    "Auto-cleanup merged worktrees",
                    "Prune worktree folders automatically when their branch is merged or archived.",
                    cleanup_ctrl,
                    theme,
                ),
            ],
            theme,
        ))
}

fn page_source_control(state: &UiState, theme: &ResolvedTheme) -> El {
    let s = &state.settings;
    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(settings_group_block(
            "sc-git",
            "Source control & issues",
            vec![
                group_setting_row(
                    "row-sc-prs",
                    "Open pull requests in r4code",
                    "Inspect pull request diffs, comments, and CI checks inside r4code.",
                    t3_switch("sw-sc-prs", "Open PRs in app", s.open_prs_in_app, theme, |st, v| {
                        update_settings_field(st, |cfg| cfg.open_prs_in_app = v);
                    }),
                    theme,
                ),
                group_setting_row(
                    "row-sc-discard",
                    "Confirm before discarding changes",
                    "Require confirmation before reverting unstaged edits in a file.",
                    t3_switch(
                        "sw-sc-discard",
                        "Confirm discard",
                        s.confirm_discard_changes,
                        theme,
                        |st, v| update_settings_field(st, |cfg| cfg.confirm_discard_changes = v),
                    ),
                    theme,
                ),
                group_setting_row(
                    "row-sc-refresh",
                    "GitHub CLI integration",
                    "Sync pull requests and repository issues via the local `gh` CLI.",
                    row()
                        .gap(8.0)
                        .child(
                            Button::new("Refresh PRs")
                                .variant(ButtonVariant::Outline)
                                .control_size(ControlSize::Small)
                                .on_press(|st: &mut UiState| st.dispatch(UiAction::LoadPullRequests))
                                .build(&theme.kit),
                        )
                        .child(
                            Button::new("Refresh Issues")
                                .variant(ButtonVariant::Outline)
                                .control_size(ControlSize::Small)
                                .on_press(|st: &mut UiState| st.dispatch(UiAction::LoadIssues))
                                .build(&theme.kit),
                        ),
                    theme,
                ),
            ],
            theme,
        ))
}

fn page_environments(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let list_mode = ENV_LIST_MODE.with(|c| c.get());

    let header = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(text("Environments").font(theme.ty.h3).color(pal.text))
        .child(
            SegmentedControl::new(&["Map", "List"], Some(if list_mode { 1 } else { 0 }))
                .label("Environments view")
                .width(Some(120.0))
                .on_pick(|_: &mut UiState, idx: usize, _: &mut Tx| {
                    ENV_LIST_MODE.with(|c| c.set(idx == 1));
                })
                .build(&theme.kit),
        )
        .child(spacer())
        .child(
            Button::new("Add environment")
                .variant(ButtonVariant::Ghost)
                .icon(&icons::PLUS)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut UiState| {
                    s.dispatch(UiAction::PairRemoteDevice {
                        control_plane_url: "http://127.0.0.1:4100".to_string(),
                        code: "local-pair".to_string(),
                    });
                })
                .build(&theme.kit),
        );

    let body = if list_mode {
        let rows: Vec<El> = state
            .environments
            .iter()
            .map(|env| {
                let dot = if env.online {
                    pal.success_fg
                } else {
                    pal.text_muted
                };
                row()
                    .key(format!("settings-env-{}", env.id))
                    .w_full()
                    .px(16.0)
                    .py(12.0)
                    .gap(10.0)
                    .center_y()
                    .child(
                        icon(
                            if env.is_local {
                                &icons::LAPTOP
                            } else {
                                &icons::SERVER
                            },
                            15.0,
                        )
                        .color(pal.icon_muted),
                    )
                    .child(
                        text(env.label.clone())
                            .font(theme.ty.sm_medium)
                            .color(pal.text)
                            .grow(1.0),
                    )
                    .child(el().size(7.0, 7.0).radius(radii::FULL).fill(dot))
                    .child(
                        text(if env.online { "Online" } else { "Offline" })
                            .font(theme.ty.t2xs_medium)
                            .color(dot),
                    )
            })
            .collect();
        settings_group_block("settings-env-list", "Machines", rows, theme)
    } else {
        // Topology Map matching `t3code-settings-environments.png`
        col()
            .key("settings-env-map")
            .w_full()
            .padding(20.0)
            .gap(20.0)
            .radius(12.0)
            .fill(pal.surface.alpha(0.55))
            .border(1.0, pal.border)
            .border_layout()
            .child(
                row()
                    .w_full()
                    .py(28.0)
                    .center()
                    .gap(0.0)
                    .child(
                        row()
                            .h(42.0)
                            .px(16.0)
                            .gap(8.0)
                            .center_y()
                            .radius(radii::FULL)
                            .fill(pal.dialog_bg)
                            .border(1.0, pal.border)
                            .child(icon(&icons::LAPTOP, 14.0).color(pal.icon_muted))
                            .child(text("This app").font(theme.ty.sm_medium).color(pal.text)),
                    )
                    .child(el().w(44.0).h(1.5).fill(pal.success_fg))
                    .child(
                        row()
                            .h(24.0)
                            .px(10.0)
                            .center()
                            .radius(radii::FULL)
                            .fill(pal.dialog_bg)
                            .border(1.0, pal.success_fg.alpha(0.65))
                            .child(text("This device").font(theme.ty.t2xs).color(pal.text)),
                    )
                    .child(el().w(44.0).h(1.5).fill(pal.success_fg))
                    .child(
                        row()
                            .h(54.0)
                            .px(16.0)
                            .gap(10.0)
                            .center_y()
                            .radius(10.0)
                            .fill(pal.dialog_bg)
                            .border(1.0, pal.border)
                            .child(icon(&icons::SERVER, 15.0).color(pal.icon_muted))
                            .child(
                                col()
                                    .gap(1.0)
                                    .child(text("Local").font(theme.ty.sm_medium).color(pal.text))
                                    .child(
                                        text(format!("{} machine(s) online", state.environments.len()))
                                            .font(theme.ty.t2xs)
                                            .color(pal.success_fg),
                                    ),
                            ),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .pt(10.0)
                    .gap(16.0)
                    .center_y()
                    .border_sides([1.0, 0.0, 0.0, 0.0], pal.border.alpha(0.6))
                    .child(
                        row()
                            .gap(5.0)
                            .center_y()
                            .child(el().w(12.0).h(2.0).fill(pal.success_fg))
                            .child(text("In use").font(theme.ty.t2xs).color(pal.text_muted)),
                    )
                    .child(
                        row()
                            .gap(5.0)
                            .center_y()
                            .child(el().w(12.0).h(2.0).fill(pal.border))
                            .child(text("Standby").font(theme.ty.t2xs).color(pal.text_muted)),
                    )
                    .child(spacer())
                    .child(
                        text(format!("{} machine", state.environments.len()))
                            .font(theme.ty.xs_medium)
                            .color(pal.text),
                    ),
            )
    };

    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(18.0)
        .child(header)
        .child(body)
}

fn page_maintenance(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let s = &state.settings;
    let td = &state.thread_details;

    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(scope_bar("All projects", "All environments", "across", theme))
        .child(settings_group_block(
            "maint-updates",
            "Updates",
            vec![group_setting_row(
                "row-maint-probe",
                "Provider catalog refresh",
                "Re-probe installed provider CLIs, versions, auth state, and live model catalogs.",
                Button::new("Refresh now")
                    .variant(ButtonVariant::Outline)
                    .control_size(ControlSize::Small)
                    .on_press(|st: &mut UiState| st.dispatch(UiAction::RefreshProviders))
                    .build(&theme.kit),
                theme,
            )],
            theme,
        ))
        .child(settings_group_block(
            "maint-bg",
            "Background activity",
            vec![group_setting_row(
                "row-keep-awake",
                "Keep awake while agents work",
                "Prevent the computer from going to sleep while agent runs are active.",
                t3_switch("sw-keep-awake", "Keep awake", s.keep_awake, theme, |st, v| {
                    update_settings_field(st, |cfg| cfg.keep_awake = v);
                }),
                theme,
            )],
            theme,
        ))
        .child(settings_group_block(
            "maint-diag",
            "Diagnostics",
            vec![group_setting_row(
                "row-diag-host",
                "Host resources",
                "Live CPU, memory, and free disk capacity on this environment.",
                text(format!(
                    "CPU {:.0}%  ·  RAM {:.1}/{:.0} GB  ·  Disk {:.0} GB free",
                    td.cpu_pct, td.ram_used_gb, td.ram_total_gb, td.disk_free_gb
                ))
                .font(theme.ty.tnum_xs)
                .color(pal.text_muted),
                theme,
            )],
            theme,
        ))
}

fn page_voice(state: &UiState, theme: &ResolvedTheme) -> El {
    let s = &state.settings;
    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(settings_group_block(
            "voice-group",
            "Voice input",
            vec![group_setting_row(
                "row-voice-enabled",
                "Enable voice dictation",
                "Show the microphone dictation trigger inside the composer.",
                t3_switch("sw-voice", "Voice input", s.voice_enabled, theme, |st, v| {
                    update_settings_field(st, |cfg| cfg.voice_enabled = v);
                }),
                theme,
            )],
            theme,
        ))
}

fn page_snapshots(state: &UiState, theme: &ResolvedTheme) -> El {
    let s = &state.settings;
    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(settings_group_block(
            "snapshots-group",
            "SnapShots & Checkpoints",
            vec![group_setting_row(
                "row-snapshots-enabled",
                "Automatic turn checkpoints",
                "Capture git tree snapshots before agent turns so you can revert safely.",
                t3_switch(
                    "sw-snapshots",
                    "Automatic checkpoints",
                    s.snapshots_enabled,
                    theme,
                    |st, v| update_settings_field(st, |cfg| cfg.snapshots_enabled = v),
                ),
                theme,
            )],
            theme,
        ))
}

fn page_browser(state: &UiState, theme: &ResolvedTheme) -> El {
    let s = &state.settings;
    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(settings_group_block(
            "browser-group",
            "Browser preview",
            vec![group_setting_row(
                "row-browser-enabled",
                "Allow agent browser tools",
                "Let supported providers launch and inspect local dev server previews.",
                t3_switch(
                    "sw-browser",
                    "Browser preview",
                    s.browser_preview_enabled,
                    theme,
                    |st, v| update_settings_field(st, |cfg| cfg.browser_preview_enabled = v),
                ),
                theme,
            )],
            theme,
        ))
}

fn page_devices(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let rows: Vec<El> = state
        .environments
        .iter()
        .map(|env| {
            group_setting_row(
                &format!("dev-row-{}", env.id),
                &env.label,
                if env.is_local {
                    "Primary desktop workstation running local provider CLIs."
                } else {
                    "Paired remote environment daemon."
                },
                text(if env.online { "Connected" } else { "Offline" })
                    .font(theme.ty.xs_medium)
                    .color(if env.online {
                        pal.success_fg
                    } else {
                        pal.text_muted
                    }),
                theme,
            )
        })
        .collect();

    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(settings_group_block("devices-group", "Paired devices", rows, theme))
}

fn page_scheduled_tasks(state: &UiState, theme: &ResolvedTheme) -> El {
    let s = &state.settings;
    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(settings_group_block(
            "sched-group",
            "Scheduled tasks",
            vec![
                group_setting_row(
                    "row-sched-awake",
                    "Keep awake for scheduled runs",
                    "Prevent host sleep while background agent jobs are executing.",
                    t3_switch("sw-sched-awake", "Keep awake", s.keep_awake, theme, |st, v| {
                        update_settings_field(st, |cfg| cfg.keep_awake = v);
                    }),
                    theme,
                ),
                group_setting_row(
                    "row-sched-probe",
                    "Provider health polling",
                    "Run an immediate status check across enabled CLI providers.",
                    Button::new("Run check")
                        .variant(ButtonVariant::Outline)
                        .control_size(ControlSize::Small)
                        .on_press(|st: &mut UiState| st.dispatch(UiAction::RefreshProviders))
                        .build(&theme.kit),
                    theme,
                ),
            ],
            theme,
        ))
}

fn page_sharing(_state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(settings_group_block(
            "sharing-group",
            "Sharing & access",
            vec![
                group_setting_row(
                    "row-sharing-policy",
                    "Loopback security policy",
                    "Local RPC and device pairing bind strictly to loopback unless explicitly paired.",
                    text("Local only").font(theme.ty.xs_medium).color(pal.success_fg),
                    theme,
                ),
                group_setting_row(
                    "row-sharing-pair",
                    "Pair remote client",
                    "Link a companion device using an ephemeral Ed25519 pairing token.",
                    Button::new("Pair device")
                        .variant(ButtonVariant::Outline)
                        .control_size(ControlSize::Small)
                        .on_press(|st: &mut UiState| {
                            st.dispatch(UiAction::PairRemoteDevice {
                                control_plane_url: "http://127.0.0.1:4100".to_string(),
                                code: "pair-token".to_string(),
                            });
                        })
                        .build(&theme.kit),
                    theme,
                ),
            ],
            theme,
        ))
}

fn page_secrets(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let ready_count = state
        .providers
        .iter()
        .filter(|p| p.status == ProviderHealthStatus::Ready)
        .count();
    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(settings_group_block(
            "secrets-group",
            "Secrets & credentials",
            vec![
                group_setting_row(
                    "row-secrets-storage",
                    "Credential storage",
                    "Provider credentials stay inside each provider CLI's native auth store — r4code never writes plaintext API keys.",
                    text("Native CLI stores")
                        .font(theme.ty.xs_medium)
                        .color(pal.success_fg),
                    theme,
                ),
                group_setting_row(
                    "row-secrets-active",
                    "Authenticated providers",
                    "Providers currently reporting valid credentials on this machine.",
                    text(format!("{ready_count} ready"))
                        .font(theme.ty.tnum_xs)
                        .color(pal.text_muted),
                    theme,
                ),
            ],
            theme,
        ))
}

fn page_labs(state: &UiState, theme: &ResolvedTheme) -> El {
    let s = &state.settings;
    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(settings_group_block(
            "labs-group",
            "Experimental features",
            vec![
                group_setting_row(
                    "row-labs-multi",
                    "Multi-model comparison",
                    "Allow dispatching the same prompt to multiple models side by side.",
                    t3_switch(
                        "sw-labs-multi",
                        "Multi-model comparison",
                        s.labs_multi_model,
                        theme,
                        |st, v| update_settings_field(st, |cfg| cfg.labs_multi_model = v),
                    ),
                    theme,
                ),
                group_setting_row(
                    "row-labs-boring",
                    "Boring sidebar (Project folders)",
                    "Switch the sidebar to compact per-project collapsible folders.",
                    t3_switch(
                        "sw-labs-boring",
                        "Project folders sidebar",
                        s.sidebar_mode == SidebarMode::ProjectFolders,
                        theme,
                        |st, v| {
                            st.dispatch(UiAction::SetSidebarMode(if v {
                                SidebarMode::ProjectFolders
                            } else {
                                SidebarMode::Inbox
                            }));
                        },
                    ),
                    theme,
                ),
                group_setting_row(
                    "row-labs-smoothing",
                    "Subpixel font smoothing",
                    "Prefer crisp native font antialiasing across timeline and code views.",
                    t3_switch(
                        "sw-labs-smooth",
                        "Font smoothing",
                        s.font_smoothing,
                        theme,
                        |st, v| update_settings_field(st, |cfg| cfg.font_smoothing = v),
                    ),
                    theme,
                ),
            ],
            theme,
        ))
}

fn page_archive(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let archived: Vec<_> = state.threads.iter().filter(|t| t.archived).collect();
    let rows: Vec<El> = if archived.is_empty() {
        vec![
            row().w_full().px(16.0).py(16.0).child(
                text("No archived threads. Archived conversations can be restored here at any time.")
                    .font(theme.ty.xs)
                    .color(pal.text_muted)
                    .wrap(),
            ),
        ]
    } else {
        archived
            .into_iter()
            .map(|t| {
                let tid = t.id.clone();
                row()
                    .key(format!("arch-{}", t.id))
                    .w_full()
                    .px(16.0)
                    .py(12.0)
                    .gap(10.0)
                    .center_y()
                    .child(
                        text(t.title.clone())
                            .font(theme.ty.sm)
                            .color(pal.text)
                            .truncate()
                            .grow(1.0),
                    )
                    .child(
                        Button::new("Restore")
                            .variant(ButtonVariant::Outline)
                            .control_size(ControlSize::Small)
                            .on_press(move |s: &mut UiState| {
                                s.dispatch(UiAction::UnarchiveThread(tid.clone()));
                            })
                            .build(&theme.kit),
                    )
            })
            .collect()
    };

    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(settings_group_block("settings-archive-card", "Archived threads", rows, theme))
}

fn page_about(theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let data_dir = crate::config::default_state_dir();
    let data_dir_str = data_dir.display().to_string();
    let dir_for_open = data_dir.clone();

    col()
        .w_full()
        .max_w(860.0)
        .px(72.0)
        .py(28.0)
        .gap(24.0)
        .child(settings_group_block(
            "about-app",
            "App",
            vec![
                group_setting_row(
                    "about-version",
                    "Version",
                    "Current version of the application.",
                    text("0.1.0-rune").font(theme.ty.tnum_2xs).color(pal.text_muted),
                    theme,
                ),
                group_setting_row(
                    "about-data-dir",
                    "Data directory",
                    &data_dir_str,
                    Button::new("Open folder")
                        .variant(ButtonVariant::Outline)
                        .control_size(ControlSize::Small)
                        .on_press(move |s: &mut UiState| {
                            if let Err(err) = open::that(&dir_for_open) {
                                s.dispatch(UiAction::PushToast {
                                    kind: ToastKind::Error,
                                    message: format!("Could not open folder: {err}"),
                                    action_label: None,
                                });
                            }
                        })
                        .build(&theme.kit),
                    theme,
                ),
                group_setting_row(
                    "about-engine",
                    "Renderer",
                    "Zero-WebView native GPU layout & text.",
                    text("Rune + rune-kit").font(theme.ty.xs_medium).color(pal.text),
                    theme,
                ),
            ],
            theme,
        ))
        .child(settings_group_block(
            "about-legal",
            "Legal",
            vec![group_setting_row(
                "about-licenses",
                "Open source licenses",
                "MIT license and third-party Rust crate notices.",
                Button::new("View notices")
                    .variant(ButtonVariant::Outline)
                    .control_size(ControlSize::Small)
                    .on_press(|s: &mut UiState| {
                        s.dispatch(UiAction::PushToast {
                            kind: ToastKind::Info,
                            message: "r4code is MIT licensed. Built with Rust, Rune, SQLite, and portable-pty.".into(),
                            action_label: None,
                        });
                    })
                    .build(&theme.kit),
                theme,
            )],
            theme,
        ))
}
