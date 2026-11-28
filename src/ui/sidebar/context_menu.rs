//! Ephemeral UI-local state and floating menus for the sidebar:
//! - Thread context menu (all T3 Code actions + real RFC3339 Snooze + real clipboard Copy submenus)
//! - Per-project "Show more" folder expansion state & bottom Settled drawer toggle
//! - Inline rename uses `UiState.inline_rename_edit` directly (no `thread_local!` TextEdit clones!)

use std::cell::RefCell;
use std::collections::HashSet;

use chrono::{Datelike, Duration, TimeZone, Utc, Weekday};
use rune::{Color, Cursor, El, Icon, Tx, col, el, icon, row, text};
use rune_kit::{Keybind, KeybindVariant};

use crate::ui::state::{
    DialogVm, SettingsCategory, ThreadStatus, ThreadVm, ToastKind, UiAction, UiState,
    WorkspaceEnvMode,
};
use crate::ui::theme::{ResolvedTheme, dialog_shadows, icons, radii};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextSubmenu {
    Snooze,
    Copy,
}

#[derive(Clone, Debug)]
pub struct OpenThreadMenu {
    pub thread_id: String,
    pub x: f32,
    pub y: f32,
    pub submenu: Option<ContextSubmenu>,
}

#[derive(Default)]
struct SidebarEphemeral {
    thread_menu: Option<OpenThreadMenu>,
    expanded_folder_all: HashSet<String>,
    settled_drawer_open: bool,
}

thread_local! {
    static EPHEMERAL: RefCell<SidebarEphemeral> = RefCell::new(SidebarEphemeral::default());
}

pub fn open_thread_menu(thread_id: String, x: f32, y: f32) {
    EPHEMERAL.with(|cell| {
        let mut st = cell.borrow_mut();
        st.thread_menu = Some(OpenThreadMenu {
            thread_id,
            x,
            y,
            submenu: None,
        });
    });
}

pub fn set_thread_menu_submenu(submenu: Option<ContextSubmenu>) {
    EPHEMERAL.with(|cell| {
        if let Some(menu) = &mut cell.borrow_mut().thread_menu {
            menu.submenu = if menu.submenu == submenu {
                None
            } else {
                submenu
            };
        }
    });
}

pub fn close_all_sidebar_popovers() {
    EPHEMERAL.with(|cell| {
        cell.borrow_mut().thread_menu = None;
    });
}

pub fn has_open_sidebar_popover() -> bool {
    EPHEMERAL.with(|cell| cell.borrow().thread_menu.is_some())
}

pub fn is_folder_showing_all(project_id: &str) -> bool {
    EPHEMERAL.with(|cell| cell.borrow().expanded_folder_all.contains(project_id))
}

pub fn toggle_folder_show_all(project_id: &str) {
    EPHEMERAL.with(|cell| {
        let mut st = cell.borrow_mut();
        if !st.expanded_folder_all.remove(project_id) {
            st.expanded_folder_all.insert(project_id.to_string());
        }
    });
}

pub fn is_settled_drawer_open() -> bool {
    EPHEMERAL.with(|cell| cell.borrow().settled_drawer_open)
}

pub fn toggle_settled_drawer() {
    EPHEMERAL.with(|cell| {
        let mut st = cell.borrow_mut();
        st.settled_drawer_open = !st.settled_drawer_open;
    });
}

/// Convert a snooze preset key into a real RFC3339 UTC timestamp (or lowercase `"indefinite"`),
/// matching `src/app/bridge.rs` snooze parsing.
pub fn snooze_preset_rfc3339(preset_key: &str) -> String {
    let now = Utc::now();
    match preset_key {
        "snooze-1h" => (now + Duration::hours(1)).to_rfc3339(),
        "snooze-3h" => (now + Duration::hours(3)).to_rfc3339(),
        "snooze-eve" => {
            let today_18 = now.date_naive().and_hms_opt(18, 0, 0).unwrap();
            let dt = Utc.from_utc_datetime(&today_18);
            if dt > now {
                dt.to_rfc3339()
            } else {
                (dt + Duration::days(1)).to_rfc3339()
            }
        }
        "snooze-tom" => {
            let tom_09 = (now.date_naive() + Duration::days(1))
                .and_hms_opt(9, 0, 0)
                .unwrap();
            Utc.from_utc_datetime(&tom_09).to_rfc3339()
        }
        "snooze-mon" => {
            let days_to_mon = match now.weekday() {
                Weekday::Mon => 7,
                Weekday::Tue => 6,
                Weekday::Wed => 5,
                Weekday::Thu => 4,
                Weekday::Fri => 3,
                Weekday::Sat => 2,
                Weekday::Sun => 1,
            };
            let mon_09 = (now.date_naive() + Duration::days(days_to_mon))
                .and_hms_opt(9, 0, 0)
                .unwrap();
            Utc.from_utc_datetime(&mon_09).to_rfc3339()
        }
        "snooze-indef" => "indefinite".to_string(),
        _ => (now + Duration::hours(1)).to_rfc3339(),
    }
}

/// Render any active sidebar floating overlay (thread context menu).
/// Mounted at the root overlay layer by `crate::ui::overlays::overlays_view`.
pub fn sidebar_popover_overlay(state: &UiState, theme: &ResolvedTheme) -> Option<El> {
    let menu = EPHEMERAL.with(|cell| cell.borrow().thread_menu.clone());
    if let Some(open) = menu {
        if let Some(thread) = state.threads.iter().find(|t| t.id == open.thread_id) {
            return Some(render_thread_context_menu(state, thread, &open, theme));
        } else {
            close_all_sidebar_popovers();
        }
    }
    None
}

fn menu_surface(key: &str, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let mut e = col()
        .key(key)
        .role("menu")
        .w(232.0)
        .padding(4.0)
        .gap(1.0)
        .radius(radii::LG)
        .fill(pal.surface_overlay)
        .border(1.0, pal.border)
        .border_layout();
    for sh in dialog_shadows(theme.mode) {
        e = e.box_shadow(sh);
    }
    e
}

fn menu_separator(key: &str, pal_border: Color) -> El {
    el().key(key).w_full().h(1.0).my(3.0).fill(pal_border)
}

#[allow(clippy::too_many_arguments)]
fn menu_item_row(
    key: &str,
    ic: &'static Icon,
    label: &str,
    shortcut: Option<&str>,
    has_submenu: bool,
    danger: bool,
    disabled: bool,
    theme: &ResolvedTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    let pal = &theme.palette;
    let ink = if disabled {
        pal.text_muted.alpha(0.45)
    } else if danger {
        pal.error_fg
    } else {
        pal.text
    };
    let ic_ink = if disabled {
        pal.icon_muted.alpha(0.45)
    } else if danger {
        pal.error_fg
    } else {
        pal.icon_muted
    };

    let mut r = row()
        .key(key)
        .role("menuitem")
        .w_full()
        .h(28.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(radii::MD)
        .child(icon(ic, 14.0).color(ic_ink))
        .child(
            text(label)
                .font(theme.ty.xs)
                .color(ink)
                .truncate()
                .grow(1.0)
                .shrink(),
        );

    if let Some(sc) = shortcut {
        r = r.child(
            Keybind::new(&[sc])
                .variant(KeybindVariant::Ghost)
                .build(&theme.kit),
        );
    }
    if has_submenu {
        r = r.child(icon(&icons::CHEVRON_RIGHT, 12.0).color(pal.icon_muted));
    }

    if disabled {
        r.disabled(true)
    } else {
        r.cursor(Cursor::Pointer)
            .hover_fill(pal.sidebar_row_hover)
            .on_press(on_press)
    }
}

fn menu_item_row_tx(
    key: &str,
    ic: &'static Icon,
    label: &str,
    theme: &ResolvedTheme,
    on_press: impl Fn(&mut UiState, &mut Tx) + 'static,
) -> El {
    let pal = &theme.palette;
    row()
        .key(key)
        .role("menuitem")
        .w_full()
        .h(28.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(radii::MD)
        .cursor(Cursor::Pointer)
        .hover_fill(pal.sidebar_row_hover)
        .on_press_tx(on_press)
        .child(icon(ic, 14.0).color(pal.icon_muted))
        .child(
            text(label)
                .font(theme.ty.xs)
                .color(pal.text)
                .truncate()
                .grow(1.0)
                .shrink(),
        )
}

fn render_thread_context_menu(
    state: &UiState,
    thread: &ThreadVm,
    open: &OpenThreadMenu,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    let tid = thread.id.clone();
    let project_name = thread
        .project_id
        .as_deref()
        .and_then(|pid| state.projects.iter().find(|p| p.id == pid))
        .map(|p| p.name.clone());
    let branch_label = thread.branch.clone().unwrap_or_else(|| "main".to_string());
    let is_working = thread.status == ThreadStatus::Working;

    let left = open.x.clamp(8.0, 1140.0);
    let top = open.y.clamp(8.0, 440.0);

    let mut card = menu_surface("thread-context-menu", theme);

    // 1. Find in thread
    {
        let tid = tid.clone();
        card = card.child(menu_item_row(
            "ctx-find",
            &icons::TEXT_SEARCH,
            "Find in thread",
            Some("Ctrl+F"),
            false,
            false,
            false,
            theme,
            move |s| {
                close_all_sidebar_popovers();
                s.dispatch(UiAction::SelectThread(tid.clone()));
                s.dispatch(UiAction::OpenInThreadFind);
            },
        ));
    }

    // 2. New thread on <branch>
    {
        let pid = thread.project_id.clone();
        let label = format!("New thread on {branch_label}");
        card = card.child(menu_item_row(
            "ctx-new-branch",
            &icons::MESSAGE_SQUARE_PLUS,
            &label,
            None,
            false,
            false,
            false,
            theme,
            move |s| {
                close_all_sidebar_popovers();
                s.dispatch(UiAction::CreateNewThread {
                    project_id: pid.clone(),
                    env_mode: WorkspaceEnvMode::Local,
                });
            },
        ));
    }

    card = card.child(menu_separator("ctx-sep-1", pal.border));

    // 3. Pin / Unpin
    {
        let tid = tid.clone();
        let next_pinned = !thread.pinned;
        card = card.child(menu_item_row(
            "ctx-pin",
            if thread.pinned {
                &icons::PIN_OFF
            } else {
                &icons::PIN
            },
            if thread.pinned {
                "Unpin thread"
            } else {
                "Pin thread"
            },
            Some("Ctrl+Shift+P"),
            false,
            false,
            false,
            theme,
            move |s| {
                close_all_sidebar_popovers();
                s.dispatch(UiAction::PinThread {
                    thread_id: tid.clone(),
                    pinned: next_pinned,
                });
            },
        ));
    }

    // 4. Settle / Un-settle
    {
        let tid = tid.clone();
        let next_settled = !thread.settled;
        card = card.child(menu_item_row(
            "ctx-settle",
            &icons::CIRCLE_CHECK,
            if thread.settled {
                "Un-settle thread"
            } else {
                "Settle thread"
            },
            Some("Ctrl+Shift+S"),
            false,
            false,
            false,
            theme,
            move |s| {
                close_all_sidebar_popovers();
                s.dispatch(UiAction::SettleThread {
                    thread_id: tid.clone(),
                    settled: next_settled,
                });
            },
        ));
    }

    // 5. Snooze >
    card = card.child(menu_item_row(
        "ctx-snooze",
        &icons::CLOCK,
        if thread.snoozed_until.is_some() {
            "Unsnooze / Resnooze"
        } else {
            "Snooze"
        },
        None,
        true,
        false,
        false,
        theme,
        |_| set_thread_menu_submenu(Some(ContextSubmenu::Snooze)),
    ));

    card = card.child(menu_separator("ctx-sep-2", pal.border));

    // 6. Rename thread (bound to live UiState.inline_rename_edit)
    {
        let tid = tid.clone();
        card = card.child(menu_item_row(
            "ctx-rename",
            &icons::PENCIL,
            "Rename thread",
            None,
            false,
            false,
            false,
            theme,
            move |s| {
                close_all_sidebar_popovers();
                s.dispatch(UiAction::StartInlineRename(tid.clone()));
            },
        ));
    }

    // 7. Regenerate title (dispatches real UiAction::RegenerateThreadTitle)
    {
        let tid = tid.clone();
        card = card.child(menu_item_row(
            "ctx-regen-title",
            &icons::REFRESH_CW,
            "Regenerate title",
            None,
            false,
            false,
            false,
            theme,
            move |s| {
                close_all_sidebar_popovers();
                s.dispatch(UiAction::RegenerateThreadTitle(tid.clone()));
            },
        ));
    }

    // 8. Mark unread
    {
        let tid = tid.clone();
        card = card.child(menu_item_row(
            "ctx-unread",
            &icons::MAIL_OPEN,
            "Mark unread",
            None,
            false,
            false,
            false,
            theme,
            move |s| {
                close_all_sidebar_popovers();
                s.dispatch(UiAction::MarkThreadUnread(tid.clone()));
            },
        ));
    }

    // 9. Filter by <project>
    if let (Some(pid), Some(pname)) = (thread.project_id.clone(), project_name) {
        let label = format!("Filter by {pname}");
        card = card.child(menu_item_row(
            "ctx-filter-proj",
            &icons::FOLDER_TREE,
            &label,
            None,
            false,
            false,
            false,
            theme,
            move |s| {
                close_all_sidebar_popovers();
                s.dispatch(UiAction::SetProjectFilter(Some(pid.clone())));
            },
        ));
    }

    // 10. Copy >
    card = card.child(menu_item_row(
        "ctx-copy",
        &icons::COPY,
        "Copy",
        None,
        true,
        false,
        false,
        theme,
        |_| set_thread_menu_submenu(Some(ContextSubmenu::Copy)),
    ));

    // 11. Project settings
    card = card.child(menu_item_row(
        "ctx-proj-settings",
        &icons::SETTINGS,
        "Project settings",
        None,
        false,
        false,
        false,
        theme,
        |s| {
            close_all_sidebar_popovers();
            s.dispatch(UiAction::OpenSettings(SettingsCategory::Projects));
        },
    ));

    card = card.child(menu_separator("ctx-sep-3", pal.border));

    // 12. Archive thread (disabled while working)
    {
        let tid = tid.clone();
        card = card.child(menu_item_row(
            "ctx-archive",
            &icons::ARCHIVE,
            "Archive thread",
            None,
            false,
            false,
            is_working,
            theme,
            move |s| {
                close_all_sidebar_popovers();
                s.dispatch(UiAction::ArchiveThread(tid.clone()));
            },
        ));
    }

    // 13. Delete (destructive red -> confirm dialog)
    {
        let tid = tid.clone();
        let title = thread.title.clone();
        card = card.child(menu_item_row(
            "ctx-delete",
            &icons::TRASH,
            "Delete",
            None,
            false,
            true,
            false,
            theme,
            move |s| {
                close_all_sidebar_popovers();
                s.dispatch(UiAction::OpenDialog(DialogVm::Confirm {
                    id: format!("delete-thread:{tid}"),
                    title: "Delete thread?".to_string(),
                    body: format!(
                        "Permanently delete \"{title}\"? This removes its local transcript and cannot be undone."
                    ),
                    confirm_label: "Delete thread".to_string(),
                    destructive: true,
                }));
            },
        ));
    }

    let mut container = el()
        .key("thread-context-menu-layer")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .child(
            el().key("thread-context-scrim")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .on_background_press(|_: &mut UiState| close_all_sidebar_popovers()),
        )
        .child(card.absolute(left, top));

    if let Some(sub) = open.submenu {
        let sub_left = (left + 236.0).min(1190.0);
        let sub_el = match sub {
            ContextSubmenu::Snooze => {
                render_snooze_submenu(thread, theme).absolute(sub_left, top + 96.0)
            }
            ContextSubmenu::Copy => {
                render_copy_submenu(state, thread, theme).absolute(sub_left, top + 216.0)
            }
        };
        container = container.child(sub_el);
    }

    container
}

fn render_snooze_submenu(thread: &ThreadVm, theme: &ResolvedTheme) -> El {
    let mut sub = menu_surface("thread-snooze-submenu", theme).w(196.0);
    let presets = [
        ("snooze-1h", "In 1 hour"),
        ("snooze-3h", "In 3 hours"),
        ("snooze-eve", "Today 18:00"),
        ("snooze-tom", "Tomorrow 09:00"),
        ("snooze-mon", "Monday 09:00"),
        ("snooze-indef", "Indefinitely"),
    ];
    if thread.snoozed_until.is_some() {
        let tid = thread.id.clone();
        sub = sub.child(menu_item_row(
            "snooze-clear",
            &icons::ALARM_CLOCK,
            "Wake now",
            None,
            false,
            false,
            false,
            theme,
            move |s| {
                close_all_sidebar_popovers();
                s.dispatch(UiAction::SnoozeThread {
                    thread_id: tid.clone(),
                    until: None,
                });
            },
        ));
        sub = sub.child(menu_separator("snooze-sep-0", theme.palette.border));
    }
    for (key, label) in presets {
        let tid = thread.id.clone();
        sub = sub.child(menu_item_row(
            key,
            &icons::CLOCK,
            label,
            None,
            false,
            false,
            false,
            theme,
            move |s| {
                close_all_sidebar_popovers();
                let until = snooze_preset_rfc3339(key);
                s.dispatch(UiAction::SnoozeThread {
                    thread_id: tid.clone(),
                    until: Some(until),
                });
            },
        ));
    }
    sub = sub.child(menu_separator("snooze-sep-1", theme.palette.border));
    let tid = thread.id.clone();
    sub = sub.child(menu_item_row(
        "snooze-custom",
        &icons::CALENDAR_CLOCK,
        "Custom…",
        None,
        false,
        false,
        false,
        theme,
        move |s| {
            close_all_sidebar_popovers();
            s.dispatch(UiAction::OpenDialog(DialogVm::CustomSnooze {
                thread_id: tid.clone(),
                preset_label: "Tomorrow 09:00".to_string(),
            }));
        },
    ));
    sub
}

fn render_copy_submenu(state: &UiState, thread: &ThreadVm, theme: &ResolvedTheme) -> El {
    let mut sub = menu_surface("thread-copy-submenu", theme).w(184.0);
    let project_path = thread
        .project_id
        .as_deref()
        .and_then(|pid| state.projects.iter().find(|p| p.id == pid))
        .map(|p| p.path.clone());
    let path_val = thread
        .worktree_path
        .clone()
        .or(project_path)
        .unwrap_or_else(|| "Workspace root".to_string());
    let branch_val = thread
        .branch
        .clone()
        .unwrap_or_else(|| "main".to_string());
    let id_val = thread.id.clone();

    let items: [(&str, &str, String); 3] = [
        ("copy-path", "Copy path", path_val),
        ("copy-branch", "Copy branch", branch_val),
        ("copy-id", "Copy thread ID", id_val),
    ];
    for (key, label, value) in items {
        sub = sub.child(menu_item_row_tx(
            key,
            &icons::COPY,
            label,
            theme,
            move |s: &mut UiState, tx: &mut Tx| {
                close_all_sidebar_popovers();
                tx.copy(value.clone());
                s.dispatch(UiAction::PushToast {
                    kind: ToastKind::Success,
                    message: format!("Copied: {value}"),
                    action_label: None,
                });
            },
        ));
    }
    sub
}
