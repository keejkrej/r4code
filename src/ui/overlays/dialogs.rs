//! Utility & confirmation dialogs (`Confirm`, `CustomSnooze`, `AddProject`, `SavePlan`,
//! `Commit`, `ExpandedImage`) and floating bottom-right Toast notification stack.
//!
//! All text inputs bind directly to live mutable `TextEdit` fields on `UiState` with `.on_edit`
//! (zero `thread_local!` clones).

use std::path::Path;
use std::sync::{Arc, OnceLock};

use rune::{
    Color, Cursor, El, FileDialogOptions, ImageCache, SurfaceFit, Tx, col, el, icon, row, spacer,
    text, text_input,
};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant};

use crate::ui::sidebar::context_menu::snooze_preset_rfc3339;
use crate::ui::state::{DialogVm, TimelineEntryVm, ToastKind, UiAction, UiState};
use crate::ui::theme::{ResolvedTheme, dialog_shadows, icons, radii};

/// Render an active `DialogVm` modal over the blurred dialog scrim.
pub fn dialog_overlay_view(dialog: &DialogVm, state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;

    let card = match dialog {
        DialogVm::Confirm {
            id,
            title,
            body,
            confirm_label,
            destructive,
        } => render_confirm_dialog(id, title, body, confirm_label, *destructive, theme),
        DialogVm::CustomSnooze {
            thread_id,
            preset_label,
        } => render_custom_snooze_dialog(thread_id, preset_label, theme),
        DialogVm::AddProject { error, .. } => {
            render_add_project_dialog(state, error.as_deref(), theme)
        }
        DialogVm::SavePlan { plan_id, .. } => render_save_plan_dialog(state, plan_id, theme),
        DialogVm::Commit { .. } => render_commit_dialog(state, theme),
        DialogVm::ExpandedImage { filename, path } => {
            render_expanded_image_dialog(filename, path, theme)
        }
    };

    el().key("active-dialog-overlay")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .child(
            el().key("active-dialog-scrim")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(pal.dialog_scrim)
                .backdrop_blur(6.0)
                .on_background_press(|s: &mut UiState| s.dispatch(UiAction::CloseDialog)),
        )
        .child(
            col()
                .key("active-dialog-center")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .padding(24.0)
                .center()
                .child(card),
        )
}

fn dialog_shell(
    key: &str,
    title: &str,
    width: f32,
    theme: &ResolvedTheme,
    body: El,
    actions: El,
) -> El {
    let pal = &theme.palette;
    let mut card = col()
        .key(key)
        .role("dialog")
        .label(title)
        .w(width)
        .max_w(width)
        .padding(18.0)
        .gap(14.0)
        .radius(radii::XXL)
        .fill(pal.dialog_bg)
        .border(1.0, pal.border)
        .border_layout()
        .modal(true, |s: &mut UiState| s.dispatch(UiAction::CloseDialog))
        .child(
            row()
                .w_full()
                .center_y()
                .child(text(title).font(theme.ty.h3).color(pal.text))
                .child(spacer())
                .child(
                    IconButton::new(&icons::X)
                        .variant(IconButtonVariant::GhostMuted)
                        .control_size(ControlSize::Regular)
                        .label("Close dialog")
                        .on_press(|s: &mut UiState| s.dispatch(UiAction::CloseDialog))
                        .build(&theme.kit),
                ),
        )
        .child(body)
        .child(actions);

    for sh in dialog_shadows(theme.mode) {
        card = card.box_shadow(sh);
    }
    card
}

fn render_confirm_dialog(
    id: &str,
    title: &str,
    body_text: &str,
    confirm_label: &str,
    destructive: bool,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    let id_owned = id.to_string();

    let body = text(body_text)
        .font(theme.ty.sm)
        .color(pal.text_muted)
        .wrap()
        .w_full();

    let actions = row()
        .w_full()
        .justify_end()
        .gap(8.0)
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Outline)
                .control_size(ControlSize::Regular)
                .on_press(|s: &mut UiState| s.dispatch(UiAction::CloseDialog))
                .build(&theme.kit),
        )
        .child(
            Button::new(confirm_label)
                .variant(if destructive {
                    ButtonVariant::Danger
                } else {
                    ButtonVariant::Contrast
                })
                .control_size(ControlSize::Regular)
                .on_press(move |s: &mut UiState| {
                    if let Some(tid) = id_owned.strip_prefix("delete-thread:") {
                        s.dispatch(UiAction::DeleteThread(tid.to_string()));
                    } else if let Some(tid) = id_owned.strip_prefix("archive-thread:") {
                        s.dispatch(UiAction::ArchiveThread(tid.to_string()));
                    } else if let Some(path) = id_owned
                        .strip_prefix("discard:")
                        .or_else(|| id_owned.strip_prefix("discard-"))
                    {
                        s.dispatch(UiAction::GitDiscardFile(path.to_string()));
                    }
                    s.dispatch(UiAction::CloseDialog);
                })
                .build(&theme.kit),
        );

    dialog_shell("dialog-confirm", title, 440.0, theme, body, actions)
}

fn render_custom_snooze_dialog(thread_id: &str, preset_label: &str, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let presets = [
        ("snooze-1h", "In 1 hour"),
        ("snooze-3h", "In 3 hours"),
        ("snooze-eve", "Today 18:00"),
        ("snooze-tom", "Tomorrow 09:00"),
        ("snooze-mon", "Monday 09:00"),
        ("snooze-indef", "Indefinitely"),
    ];

    let mut chips = col().w_full().gap(6.0);
    for (preset_key, label) in presets {
        let active = label == preset_label;
        let tid = thread_id.to_string();
        chips = chips.child(
            row()
                .key(format!("snooze-opt-{preset_key}"))
                .role("button")
                .w_full()
                .h(34.0)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .radius(radii::MD)
                .fill(if active {
                    pal.accent.alpha(0.14)
                } else {
                    pal.surface
                })
                .hover_fill(pal.sidebar_row_hover)
                .border(1.0, if active { pal.accent } else { pal.border })
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    let until = snooze_preset_rfc3339(preset_key);
                    s.dispatch(UiAction::SnoozeThread {
                        thread_id: tid.clone(),
                        until: Some(until),
                    });
                    s.dispatch(UiAction::CloseDialog);
                })
                .child(
                    icon(&icons::CLOCK, 14.0).color(if active {
                        pal.accent
                    } else {
                        pal.icon_muted
                    }),
                )
                .child(text(label).font(theme.ty.sm).color(pal.text))
                .child(spacer()),
        );
    }

    let actions = row()
        .w_full()
        .justify_end()
        .gap(8.0)
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Outline)
                .control_size(ControlSize::Regular)
                .on_press(|s: &mut UiState| s.dispatch(UiAction::CloseDialog))
                .build(&theme.kit),
        );

    dialog_shell("dialog-snooze", "Snooze thread", 380.0, theme, chips, actions)
}

fn render_add_project_dialog(
    state: &UiState,
    error: Option<&str>,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;

    let browse_btn = row()
        .key("dialog-add-project-browse")
        .role("button")
        .label("Browse folder")
        .h(34.0)
        .px(10.0)
        .gap(6.0)
        .center()
        .radius(radii::MD)
        .fill(pal.surface)
        .hover_fill(pal.sidebar_row_hover)
        .border(1.0, pal.border)
        .border_layout()
        .cursor(Cursor::Pointer)
        .on_press_tx(|_s: &mut UiState, tx: &mut Tx| {
            tx.open_folder(
                FileDialogOptions {
                    title: "Select project folder".into(),
                    ..Default::default()
                },
                |s: &mut UiState, res, _| {
                    if let Ok(Some(path)) = res {
                        s.dialog_add_project_path_edit
                            .replace_text(&path.display().to_string());
                    }
                },
            );
        })
        .child(icon(&icons::FOLDER, 13.5).color(pal.icon_muted))
        .child(text("Browse…").font(theme.ty.xs_medium).color(pal.text));

    let mut body = col()
        .w_full()
        .gap(10.0)
        .child(
            text("Sources")
                .font(theme.ty.t2xs_medium)
                .color(pal.text_muted),
        )
        .child(
            row()
                .key("dialog-add-project-source-local")
                .role("button")
                .label("Browse local folder on disk")
                .w_full()
                .px(10.0)
                .py(8.0)
                .gap(10.0)
                .center_y()
                .radius(radii::MD)
                .fill(pal.surface)
                .hover_fill(pal.sidebar_row_hover)
                .border(1.0, pal.border)
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press_tx(|_s: &mut UiState, tx: &mut Tx| {
                    tx.open_folder(
                        FileDialogOptions {
                            title: "Select project folder".into(),
                            ..Default::default()
                        },
                        |s: &mut UiState, res, _| {
                            if let Ok(Some(path)) = res {
                                s.dialog_add_project_path_edit
                                    .replace_text(&path.display().to_string());
                            }
                        },
                    );
                })
                .child(icon(&icons::FOLDER_PLUS, 15.0).color(pal.icon_muted))
                .child(
                    col()
                        .grow(1.0)
                        .gap(1.0)
                        .child(text("Local folder").font(theme.ty.sm_medium).color(pal.text))
                        .child(
                            text("Browse a folder on disk")
                                .font(theme.ty.t2xs)
                                .color(pal.text_muted),
                        ),
                )
                .child(icon(&icons::CHEVRON_RIGHT, 13.0).color(pal.icon_muted)),
        )
        .child(
            row()
                .key("dialog-add-project-source-git")
                .role("button")
                .label("Clone from a Git URL")
                .w_full()
                .px(10.0)
                .py(8.0)
                .gap(10.0)
                .center_y()
                .radius(radii::MD)
                .fill(pal.surface)
                .hover_fill(pal.sidebar_row_hover)
                .border(1.0, pal.border)
                .border_layout()
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut UiState| {
                    if s.dialog_add_project_path_edit.text.trim().is_empty() {
                        s.dialog_add_project_path_edit
                            .replace_text("https://github.com/");
                    }
                })
                .child(icon(&icons::GIT_BRANCH, 15.0).color(pal.icon_muted))
                .child(
                    col()
                        .grow(1.0)
                        .gap(1.0)
                        .child(text("Git URL").font(theme.ty.sm_medium).color(pal.text))
                        .child(
                            text("Enter a local path or remote git repository URL below")
                                .font(theme.ty.t2xs)
                                .color(pal.text_muted),
                        ),
                ),
        )
        .child(
            row()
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
                        .border(1.0, pal.input)
                        .border_layout()
                        .child(icon(&icons::FOLDER, 14.0).color(pal.icon_muted))
                        .child(
                            text_input(&state.dialog_add_project_path_edit, theme.ty.xs)
                                .key("dialog-add-project-input")
                                .label("Project workspace path")
                                .single_line()
                                .grow(1.0)
                                .shrink()
                                .min_w(0.0)
                                .color(pal.text)
                                .placeholder("C:\\Users\\you\\workspace\\my-project", pal.placeholder)
                                .on_edit(|s: &mut UiState| &mut s.dialog_add_project_path_edit)
                                .on_submit(|s: &mut UiState, _: &mut Tx| {
                                    let chosen =
                                        s.dialog_add_project_path_edit.text.trim().to_string();
                                    if !chosen.is_empty() {
                                        s.dispatch(UiAction::AddProject(chosen));
                                    }
                                }),
                        ),
                )
                .child(browse_btn),
        );

    if let Some(err) = error {
        body = body.child(text(err).font(theme.ty.t2xs).color(pal.error_fg).wrap());
    }

    let actions = row()
        .w_full()
        .justify_end()
        .gap(8.0)
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Outline)
                .control_size(ControlSize::Regular)
                .on_press(|s: &mut UiState| s.dispatch(UiAction::CloseDialog))
                .build(&theme.kit),
        )
        .child(
            Button::new("Add project")
                .variant(ButtonVariant::Contrast)
                .icon(&icons::FOLDER_PLUS)
                .control_size(ControlSize::Regular)
                .on_press(|s: &mut UiState| {
                    let chosen = s.dialog_add_project_path_edit.text.trim().to_string();
                    if chosen.is_empty() {
                        s.dispatch(UiAction::PushToast {
                            kind: ToastKind::Warning,
                            message: "Please enter or browse for a project folder path.".into(),
                            action_label: None,
                        });
                    } else {
                        s.dispatch(UiAction::AddProject(chosen));
                    }
                })
                .build(&theme.kit),
        );

    dialog_shell("dialog-add-project", "Add project", 520.0, theme, body, actions)
}

fn render_save_plan_dialog(state: &UiState, plan_id: &str, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let plan_id_owned = plan_id.to_string();

    let body = col()
        .w_full()
        .gap(8.0)
        .child(
            text("Workspace-relative Markdown file path:")
                .font(theme.ty.xs)
                .color(pal.text_muted),
        )
        .child(
            row()
                .w_full()
                .h(34.0)
                .px(10.0)
                .center_y()
                .radius(radii::MD)
                .fill(pal.surface)
                .border(1.0, pal.input)
                .border_layout()
                .child(
                    text_input(&state.dialog_save_plan_path_edit, theme.ty.code)
                        .key("dialog-save-plan-input")
                        .label("Relative plan path")
                        .single_line()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .color(pal.text)
                        .placeholder("docs/plan.md", pal.placeholder)
                        .on_edit(|s: &mut UiState| &mut s.dialog_save_plan_path_edit),
                ),
        );

    let actions = row()
        .w_full()
        .justify_end()
        .gap(8.0)
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Outline)
                .control_size(ControlSize::Regular)
                .on_press(|s: &mut UiState| s.dispatch(UiAction::CloseDialog))
                .build(&theme.kit),
        )
        .child(
            Button::new("Save plan")
                .variant(ButtonVariant::Contrast)
                .control_size(ControlSize::Regular)
                .on_press(move |s: &mut UiState| {
                    let path = s.dialog_save_plan_path_edit.text.trim().to_string();
                    let path = if path.is_empty() {
                        "docs/plan.md".to_string()
                    } else {
                        path
                    };
                    let markdown = s
                        .active_timeline()
                        .iter()
                        .find_map(|entry| match entry {
                            TimelineEntryVm::ProposedPlan(p) if p.id == plan_id_owned => {
                                Some(p.markdown.clone())
                            }
                            _ => None,
                        })
                        .or_else(|| {
                            s.active_timeline().iter().rev().find_map(|entry| match entry {
                                TimelineEntryVm::ProposedPlan(p) => Some(p.markdown.clone()),
                                _ => None,
                            })
                        })
                        .unwrap_or_default();
                    s.dispatch(UiAction::SavePlanToFile { path, markdown });
                })
                .build(&theme.kit),
        );

    dialog_shell(
        "dialog-save-plan",
        "Save plan to workspace",
        440.0,
        theme,
        body,
        actions,
    )
}

fn checkbox_toggle(
    key: &str,
    label: &str,
    checked: bool,
    theme: &ResolvedTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    let pal = &theme.palette;
    row()
        .key(key)
        .role("checkbox")
        .label(label)
        .gap(8.0)
        .py(3.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(
            row()
                .size(16.0, 16.0)
                .center()
                .radius(radii::SM)
                .fill(if checked { pal.accent } else { pal.surface })
                .border(1.0, if checked { pal.accent } else { pal.border })
                .border_layout()
                .child(if checked {
                    icon(&icons::CHECK, 11.0).color(pal.accent_fg)
                } else {
                    el().size(0.0, 0.0)
                }),
        )
        .child(text(label).font(theme.ty.xs).color(pal.text))
}

fn render_commit_dialog(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;

    let body = col()
        .w_full()
        .gap(10.0)
        .child(
            row()
                .w_full()
                .h(36.0)
                .px(10.0)
                .center_y()
                .radius(radii::MD)
                .fill(pal.surface)
                .border(1.0, pal.input)
                .border_layout()
                .child(
                    text_input(&state.dialog_commit_msg_edit, theme.ty.sm)
                        .key("dialog-commit-msg-input")
                        .label("Commit message")
                        .single_line()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .color(pal.text)
                        .placeholder("Commit message…", pal.placeholder)
                        .on_edit(|s: &mut UiState| &mut s.dialog_commit_msg_edit),
                ),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(checkbox_toggle(
                    "dialog-commit-push-toggle",
                    "Push branch to origin after commit",
                    state.dialog_commit_push,
                    theme,
                    |s: &mut UiState| {
                        s.dialog_commit_push = !s.dialog_commit_push;
                        if !s.dialog_commit_push {
                            s.dialog_commit_create_pr = false;
                        }
                    },
                ))
                .child(checkbox_toggle(
                    "dialog-commit-pr-toggle",
                    "Create Pull Request after push",
                    state.dialog_commit_create_pr,
                    theme,
                    |s: &mut UiState| {
                        s.dialog_commit_create_pr = !s.dialog_commit_create_pr;
                        if s.dialog_commit_create_pr {
                            s.dialog_commit_push = true;
                        }
                    },
                )),
        );

    let actions = row()
        .w_full()
        .justify_end()
        .gap(8.0)
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Outline)
                .control_size(ControlSize::Regular)
                .on_press(|s: &mut UiState| s.dispatch(UiAction::CloseDialog))
                .build(&theme.kit),
        )
        .child(
            Button::new("Commit")
                .variant(ButtonVariant::Contrast)
                .icon(&icons::GIT_COMMIT)
                .control_size(ControlSize::Regular)
                .on_press(|s: &mut UiState| {
                    let msg = s.dialog_commit_msg_edit.text.trim().to_string();
                    if msg.is_empty() {
                        s.dispatch(UiAction::PushToast {
                            kind: ToastKind::Warning,
                            message: "Commit message cannot be empty.".into(),
                            action_label: None,
                        });
                    } else {
                        let push = s.dialog_commit_push;
                        let create_pr = s.dialog_commit_create_pr;
                        s.dispatch(UiAction::GitCommit {
                            message: msg,
                            push,
                            create_pr,
                        });
                    }
                })
                .build(&theme.kit),
        );

    dialog_shell("dialog-commit", "Commit changes", 480.0, theme, body, actions)
}

fn dialog_image_cache() -> &'static ImageCache {
    static CACHE: OnceLock<ImageCache> = OnceLock::new();
    CACHE.get_or_init(|| ImageCache::new(Arc::new(|| {})))
}

fn render_expanded_image_dialog(filename: &str, path: &str, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;

    let preview_box = if Path::new(path).is_file() {
        let img = dialog_image_cache().file(path, 580.0, 2.0);
        // Ensure first-frame pixel availability for user-opened image preview without relying
        // on a secondary wakeup event.
        if img.wait().is_ok() {
            el().key("dialog-expanded-image-pixels")
                .w_full()
                .h(360.0)
                .radius(radii::LG)
                .fill(pal.canvas)
                .border(1.0, pal.border)
                .border_layout()
                .child(
                    el().w_full()
                        .h_full()
                        .clip_rounded(radii::LG - 1.0)
                        .pixels_fit(img.pixels(), SurfaceFit::Fit),
                )
        } else {
            image_fallback_box(filename, path, theme)
        }
    } else {
        image_fallback_box(filename, path, theme)
    };

    let body = col()
        .w_full()
        .gap(8.0)
        .child(preview_box)
        .child(text(path).font(theme.ty.t2xs).color(pal.text_muted).wrap());

    let actions = row()
        .w_full()
        .justify_end()
        .child(
            Button::new("Close")
                .variant(ButtonVariant::Outline)
                .control_size(ControlSize::Regular)
                .on_press(|s: &mut UiState| s.dispatch(UiAction::CloseDialog))
                .build(&theme.kit),
        );

    dialog_shell("dialog-expanded-image", filename, 620.0, theme, body, actions)
}

fn image_fallback_box(filename: &str, path: &str, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    col()
        .w_full()
        .padding(32.0)
        .center()
        .gap(8.0)
        .radius(radii::LG)
        .fill(pal.canvas)
        .border(1.0, pal.border)
        .child(icon(&icons::EYE, 24.0).color(pal.icon_muted))
        .child(text(filename).font(theme.ty.sm_medium).color(pal.text))
        .child(text(path).font(theme.ty.t2xs).color(pal.text_muted).wrap())
}

/// Floating bottom-right Toast notification stack (`info`, `success`, `warning`, `error`).
pub fn toast_stack_overlay(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let mut stack = col()
        .key("overlays-toast-stack")
        .role("region")
        .label("Notifications")
        .pin(None, None, Some(20.0), Some(20.0))
        .gap(8.0);

    for toast in &state.toasts {
        let (ic, accent, bg) = match toast.kind {
            ToastKind::Info => (&icons::CIRCLE_ALERT, pal.info_fg, pal.surface_overlay),
            ToastKind::Success => (&icons::CIRCLE_CHECK, pal.success_fg, pal.surface_overlay),
            ToastKind::Warning => (&icons::CIRCLE_ALERT, pal.warning_fg, pal.warning_surface),
            ToastKind::Error => (&icons::CIRCLE_ALERT, pal.error_fg, pal.error_surface),
        };
        let dismiss_id = toast.id.clone();

        let mut card = row()
            .key(format!("toast-{}", toast.id))
            .role("status")
            .w(320.0)
            .px(12.0)
            .py(10.0)
            .gap(10.0)
            .center_y()
            .radius(radii::LG)
            .fill(bg)
            .border(1.0, accent.alpha(0.35))
            .border_layout()
            .child(icon(ic, 15.0).color(accent))
            .child(
                text(toast.message.clone())
                    .font(theme.ty.xs)
                    .color(pal.text)
                    .wrap_anywhere()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0),
            );

        if let Some(action_label) = &toast.action_label {
            let dismiss_act = toast.id.clone();
            card = card.child(
                row()
                    .role("button")
                    .px(8.0)
                    .h(22.0)
                    .center()
                    .radius(radii::SM)
                    .fill(accent.alpha(0.16))
                    .hover_fill(accent.alpha(0.24))
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut UiState| {
                        s.dispatch(UiAction::DismissToast(dismiss_act.clone()));
                    })
                    .child(
                        text(action_label.clone())
                            .font(theme.ty.t2xs_medium)
                            .color(accent),
                    ),
            );
        }

        card = card.child(
            row()
                .role("button")
                .label("Dismiss")
                .size(20.0, 20.0)
                .center()
                .radius(radii::SM)
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::DismissToast(dismiss_id.clone()));
                })
                .child(icon(&icons::X, 12.0).color(pal.icon_muted)),
        );

        for sh in dialog_shadows(theme.mode) {
            card = card.box_shadow(sh);
        }

        stack = stack.child(card);
    }

    stack
}

#[allow(dead_code)]
fn _keep_color_import(_: Color) {}
