//! Empty, onboarding, and error states for the main workspace canvas
//! (`NoProjectsHero` matching `t3code-empty-welcome.png` 1:1, `NoActiveThreadState`,
//! `WelcomeOnboarding`, and `ErrorBanner`).

use rune::{Cursor, El, TextStyle, col, icon, row, text};

use crate::ui::state::{
    DialogVm, NO_PROJECT_FILTER_ID, ProviderHealthStatus, UiAction, UiState, WorkspaceEnvMode,
};
use crate::ui::theme::{ResolvedTheme, icons, radii};

use super::titlebar::project_monogram;

/// Minimal full-bleed centered hero rendered when no projects are registered
/// (`t3code-empty-welcome.png`: pure canvas, bold ~30px heading, muted subtitle, `+ Add project` CTA).
pub fn no_projects_hero(_state: &UiState, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;
    let hero_title_style = TextStyle::new(30.0, 600.0).lh(38.0);

    let content = col()
        .key("shell-no-projects-hero")
        .max_w(520.0)
        .items_center()
        .gap(8.0)
        .child(
            text("What should we work on?")
                .font(hero_title_style)
                .color(p.text),
        )
        .child(
            text("Add a project to start your first thread.")
                .font(ty.sm)
                .color(p.text_muted),
        )
        .child(
            row()
                .key("hero-cta-row")
                .pt(12.0)
                .center_y()
                .child(
                    row()
                        .key("hero-btn-add-project")
                        .gap(6.0)
                        .h(34.0)
                        .px(14.0)
                        .center_y()
                        .radius(radii::LG)
                        .fill(p.accent)
                        .hover_fill(p.message_action_hover)
                        .cursor(Cursor::Pointer)
                        .on_press(|s: &mut UiState| {
                            s.dispatch(UiAction::OpenDialog(DialogVm::AddProject {
                                path_input: String::new(),
                                error: None,
                            }));
                        })
                        .child(icon(&icons::PLUS, 14.0).color(p.accent_fg))
                        .child(
                            text("Add project")
                                .font(ty.sm_medium)
                                .color(p.accent_fg),
                        ),
                ),
        );

    col()
        .key("shell-hero-canvas")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .w_full()
        .h_full()
        .center()
        .px(24.0)
        .fill(p.canvas)
        .child(content)
}

/// Centered placeholder rendered when projects exist but no thread is currently selected.
pub fn no_active_thread_state(state: &UiState, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;
    let default_proj_id = state
        .sidebar_project_filter
        .as_deref()
        .filter(|id| *id != NO_PROJECT_FILTER_ID)
        .map(str::to_string)
        .or_else(|| state.projects.first().map(|pr| pr.id.clone()));

    let mut content = col()
        .key("shell-no-active-thread")
        .max_w(480.0)
        .items_center()
        .gap(16.0)
        .child(
            col()
                .size(40.0, 40.0)
                .center()
                .radius(radii::XL)
                .fill(p.surface)
                .border(1.0, p.border)
                .border_layout()
                .child(icon(&icons::MESSAGES_SQUARE, 18.0).color(p.icon_muted)),
        )
        .child(
            col()
                .items_center()
                .gap(4.0)
                .child(
                    text("Pick a thread to continue")
                        .font(ty.h2)
                        .color(p.text),
                )
                .child(
                    text("Select an existing thread or create a new one to get started.")
                        .font(ty.sm)
                        .color(p.text_muted),
                ),
        )
        .child(
            row()
                .key("no-thread-new-btn")
                .gap(8.0)
                .h(34.0)
                .px(14.0)
                .center_y()
                .radius(radii::LG)
                .fill(p.surface)
                .hover_fill(p.toolbar_control_hover)
                .border(1.0, p.input)
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::CreateNewThread {
                        project_id: default_proj_id.clone(),
                        env_mode: s.composer.env_mode,
                    });
                })
                .child(icon(&icons::SQUARE_PEN, 14.0).color(p.text))
                .child(text("New thread").font(ty.sm_medium).color(p.text)),
        );

    if !state.projects.is_empty() {
        content = content.child(recent_projects_cards(state, theme));
    }

    col()
        .key("shell-no-thread-canvas")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .w_full()
        .h_full()
        .center()
        .px(24.0)
        .fill(p.canvas)
        .child(content)
}

/// First-run onboarding card summarizing provider CLI readiness and project import.
pub fn welcome_onboarding(state: &UiState, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;

    let mut provider_rows = col().gap(6.0).w_full();
    for prov in &state.providers {
        let (dot_color, status_text) = provider_status_visual(prov.status, theme);
        provider_rows = provider_rows.child(
            row()
                .key(format!("onboarding-prov-{}", prov.id))
                .w_full()
                .h(36.0)
                .px(10.0)
                .gap(10.0)
                .center_y()
                .radius(radii::MD)
                .fill(p.surface_raised)
                .border(1.0, p.border)
                .border_layout()
                .child(icon(icons::provider_icon(&prov.id), 15.0).color(p.text))
                .child(
                    text(prov.name.clone())
                        .font(ty.sm_medium)
                        .color(p.text)
                        .grow(1.0),
                )
                .child(
                    row()
                        .gap(6.0)
                        .center_y()
                        .child(
                            rune::el()
                                .size(6.0, 6.0)
                                .radius(radii::FULL)
                                .fill(dot_color),
                        )
                        .child(text(status_text).font(ty.t2xs_medium).color(p.text_muted)),
                ),
        );
    }

    col()
        .key("shell-welcome-onboarding")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .w_full()
        .h_full()
        .center()
        .px(24.0)
        .fill(p.canvas)
        .child(
            col()
                .w_full()
                .max_w(520.0)
                .padding(24.0)
                .gap(18.0)
                .radius(radii::XL)
                .fill(p.surface)
                .border(1.0, p.border)
                .border_layout()
                .child(
                    row()
                        .gap(10.0)
                        .center_y()
                        .child(icon(&icons::R4_MARK, 24.0).color(p.text))
                        .child(text("Welcome to R4 Code").font(ty.h2).color(p.text)),
                )
                .child(
                    text("Detected local coding providers and workspace setup:")
                        .font(ty.sm)
                        .color(p.text_muted),
                )
                .child(provider_rows)
                .child(
                    row()
                        .gap(10.0)
                        .center_y()
                        .child(
                            row()
                                .key("onboarding-add-project")
                                .gap(6.0)
                                .h(34.0)
                                .px(14.0)
                                .center_y()
                                .radius(radii::LG)
                                .fill(p.accent)
                                .hover_fill(p.message_action_hover)
                                .cursor(Cursor::Pointer)
                                .on_press(|s: &mut UiState| {
                                    s.dispatch(UiAction::OpenDialog(DialogVm::AddProject {
                                        path_input: String::new(),
                                        error: None,
                                    }));
                                })
                                .child(icon(&icons::FOLDER_PLUS, 14.0).color(p.accent_fg))
                                .child(
                                    text("Add project")
                                        .font(ty.sm_medium)
                                        .color(p.accent_fg),
                                ),
                        )
                        .child(
                            row()
                                .key("onboarding-get-started")
                                .gap(6.0)
                                .h(34.0)
                                .px(14.0)
                                .center_y()
                                .radius(radii::LG)
                                .fill(p.surface_raised)
                                .hover_fill(p.toolbar_control_hover)
                                .border(1.0, p.input)
                                .border_layout()
                                .cursor(Cursor::Pointer)
                                .on_press(|s: &mut UiState| {
                                    s.dispatch(UiAction::CreateNewThread {
                                        project_id: None,
                                        env_mode: WorkspaceEnvMode::Local,
                                    });
                                })
                                .child(text("Get started").font(ty.sm_medium).color(p.text)),
                        ),
                ),
        )
}

/// Reusable inline error banner for shell/workspace-level failures.
pub fn error_banner(
    key: &'static str,
    title: &str,
    detail: Option<&str>,
    action_label: Option<&str>,
    theme: &ResolvedTheme,
    on_action: Option<Box<dyn Fn(&mut UiState) + 'static>>,
) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;

    let mut copy = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(title.to_string()).font(ty.xs_medium).color(p.error_fg));

    if let Some(d) = detail {
        copy = copy.child(text(d.to_string()).font(ty.t2xs).color(p.text_muted));
    }

    let mut banner = row()
        .key(key)
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(10.0)
        .center_y()
        .radius(radii::LG)
        .fill(p.error_surface)
        .border(1.0, p.error.alpha(0.45))
        .border_layout()
        .child(icon(&icons::CIRCLE_ALERT, 15.0).color(p.error_fg))
        .child(copy);

    if let (Some(label), Some(handler)) = (action_label, on_action) {
        banner = banner.child(
            row()
                .key(format!("{key}-action"))
                .h(26.0)
                .px(10.0)
                .center_y()
                .radius(radii::MD)
                .fill(p.surface)
                .hover_fill(p.toolbar_control_hover)
                .border(1.0, p.border)
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| handler(s))
                .child(text(label.to_string()).font(ty.xs_medium).color(p.text)),
        );
    }

    banner
}

fn recent_projects_cards(state: &UiState, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;

    let mut cards = row().key("hero-recent-projects").gap(8.0).wrap();
    for proj in state.projects.iter().filter(|pr| !pr.archived).take(4) {
        let proj_id = proj.id.clone();
        let env_mode = proj.default_env_mode;
        cards = cards.child(
            row()
                .key(format!("hero-proj-{}", proj.id))
                .gap(8.0)
                .h(34.0)
                .px(10.0)
                .center_y()
                .radius(radii::LG)
                .fill(p.surface)
                .hover_fill(p.toolbar_control_hover)
                .border(1.0, p.border)
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::CreateNewThread {
                        project_id: Some(proj_id.clone()),
                        env_mode,
                    });
                })
                .child(project_monogram(proj, theme))
                .child(text(proj.name.clone()).font(ty.xs_medium).color(p.text))
                .child(
                    text(proj.default_branch.clone())
                        .font(ty.t2xs)
                        .color(p.text_muted),
                ),
        );
    }

    col()
        .items_center()
        .gap(8.0)
        .pt(8.0)
        .child(
            text("Recent projects")
                .font(ty.t2xs_medium)
                .color(p.secondary_label),
        )
        .child(cards)
}

fn provider_status_visual(
    status: ProviderHealthStatus,
    theme: &ResolvedTheme,
) -> (rune::Color, &'static str) {
    let p = &theme.palette;
    match status {
        ProviderHealthStatus::Ready => (p.success, "Ready"),
        ProviderHealthStatus::Warning => (p.warning, "Warning"),
        ProviderHealthStatus::Error => (p.error, "Error"),
        ProviderHealthStatus::NotInstalled => (p.icon_muted, "Not installed"),
        ProviderHealthStatus::Disabled => (p.icon_muted, "Disabled"),
    }
}
