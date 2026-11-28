//! Complete Lucide (`stroke-width="1.75"`, `24x24` viewBox) and custom provider/brand SVG
//! icon registry for `r4code` (`docs/parity-spec.md` §2.4 & §3).

use rune::Icon;

macro_rules! lucide {
    ($const_name:ident, $name:literal, $body:literal) => {
        pub static $const_name: Icon = Icon {
            name: $name,
            view: 24.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                r#"</g>"#
            ),
        };
    };
}

// --- Brand / Wordmark ---
pub static T3_WORDMARK: Icon = Icon {
    name: "t3-wordmark",
    view: 24.0,
    body: r#"<path d="M3 5h10M8 5v14M14.5 7.5c0-1.4 1.3-2.5 3-2.5s3 1 3 2.4c0 1.3-.9 2.2-2.2 2.4 1.5.2 2.5 1.2 2.5 2.7 0 1.7-1.4 2.8-3.3 2.8-1.8 0-3.1-1-3.2-2.5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

// --- Shell / Navigation / Chrome ---
lucide!(PANEL_LEFT, "panel-left", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/>"#);
lucide!(PANEL_RIGHT, "panel-right", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M15 3v18"/>"#);
lucide!(PANEL_BOTTOM, "panel-bottom", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 15h18"/>"#);
lucide!(ARROW_LEFT, "arrow-left", r#"<path d="m12 19-7-7 7-7"/><path d="M19 12H5"/>"#);
lucide!(ARROW_RIGHT, "arrow-right", r#"<path d="M5 12h14"/><path d="m12 5 7 7-7 7"/>"#);
lucide!(ARROW_UP, "arrow-up", r#"<path d="m5 12 7-7 7 7"/><path d="M12 19V5"/>"#);
lucide!(ARROW_DOWN, "arrow-down", r#"<path d="M12 5v14"/><path d="m19 12-7 7-7-7"/>"#);
lucide!(ARROW_UP_LEFT, "arrow-up-left", r#"<path d="M7 17V7h10"/><path d="M17 17 7 7"/>"#);
lucide!(MAXIMIZE_2, "maximize-2", r#"<polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" x2="14" y1="3" y2="10"/><line x1="3" x2="10" y1="21" y2="14"/>"#);
lucide!(MINIMIZE_2, "minimize-2", r#"<polyline points="4 14 10 14 10 20"/><polyline points="20 10 14 10 14 4"/><line x1="14" x2="21" y1="10" y2="3"/><line x1="3" x2="10" y1="21" y2="14"/>"#);
lucide!(SQUARE_MENU, "square-menu", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M7 8h10"/><path d="M7 12h10"/><path d="M7 16h10"/>"#);
lucide!(CHEVRON_LEFT, "chevron-left", r#"<path d="m15 18-6-6 6-6"/>"#);
lucide!(CHEVRON_RIGHT, "chevron-right", r#"<path d="m9 18 6-6-6-6"/>"#);
lucide!(CHEVRON_UP, "chevron-up", r#"<path d="m18 15-6-6-6 6"/>"#);
lucide!(CHEVRON_DOWN, "chevron-down", r#"<path d="m6 9 6 6 6-6"/>"#);
lucide!(CHEVRONS_DOWN_UP, "chevrons-down-up", r#"<path d="m7 20 5-5 5 5"/><path d="m7 4 5 5 5-5"/>"#);
lucide!(CHEVRONS_UP_DOWN, "chevrons-up-down", r#"<path d="m7 15 5 5 5-5"/><path d="m7 9 5-5 5 5"/>"#);
lucide!(X, "x", r#"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"#);
lucide!(PLUS, "plus", r#"<path d="M5 12h14"/><path d="M12 5v14"/>"#);
lucide!(ELLIPSIS, "ellipsis", r#"<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>"#);
lucide!(CHECK, "check", r#"<path d="M20 6 9 17l-5-5"/>"#);

// --- Sidebar / Projects / Threads ---
lucide!(SEARCH, "search", r#"<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>"#);
lucide!(TEXT_SEARCH, "text-search", r#"<path d="M21 6H3"/><path d="M10 12H3"/><path d="M10 18H3"/><circle cx="17" cy="15" r="3"/><path d="m21 19-1.9-1.9"/>"#);
lucide!(FOLDER, "folder", r#"<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>"#);
lucide!(FOLDER_PLUS, "folder-plus", r#"<path d="M12 10v6"/><path d="M9 13h6"/><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>"#);
lucide!(FOLDER_TREE, "folder-tree", r#"<path d="M20 10a1 1 0 0 0 1-1V6a1 1 0 0 0-1-1h-2.5a1 1 0 0 1-.8-.4l-.9-1.2A1 1 0 0 0 15 3h-2a1 1 0 0 0-1 1v5a1 1 0 0 0 1 1Z"/><path d="M20 21a1 1 0 0 0 1-1v-3a1 1 0 0 0-1-1h-2.9a1 1 0 0 1-.88-.55l-.42-.85a1 1 0 0 0-.92-.6H13a1 1 0 0 0-1 1v5a1 1 0 0 0 1 1Z"/><path d="M3 5a2 2 0 0 0 2 2h3"/><path d="M3 3v13a2 2 0 0 0 2 2h3"/>"#);
lucide!(FOLDER_GIT_2, "folder-git-2", r#"<path d="M9 20H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H20a2 2 0 0 1 2 2v5"/><circle cx="13" cy="12" r="2"/><path d="M18 19c-2.8 0-5-2.2-5-5v8"/><circle cx="20" cy="19" r="2"/>"#);
lucide!(SQUARE_PEN, "square-pen", r#"<path d="M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/><path d="M18.375 2.625a1 1 0 0 1 3 3l-9.013 9.014a2 2 0 0 1-.853.505l-2.873.84a.5.5 0 0 1-.62-.62l.84-2.873a2 2 0 0 1 .506-.852z"/>"#);
lucide!(MESSAGE_SQUARE_DASHED, "message-square-dashed", r#"<path d="M10 17H7l-4 4v-7"/><path d="M14 17h1"/><path d="M14 3h1"/><path d="M19 3a2 2 0 0 1 2 2"/><path d="M21 14v1a2 2 0 0 1-2 2"/><path d="M21 9v1"/><path d="M3 9v1"/><path d="M5 3a2 2 0 0 0-2 2"/><path d="M9 3h1"/>"#);
lucide!(MESSAGE_SQUARE_PLUS, "message-square-plus", r#"<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/><path d="M12 7v6"/><path d="M9 10h6"/>"#);
lucide!(MESSAGES_SQUARE, "messages-square", r#"<path d="M14 9a2 2 0 0 1-2 2H6l-4 4V4a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2z"/><path d="M18 9h2a2 2 0 0 1 2 2v11l-4-4h-6a2 2 0 0 1-2-2v-1"/>"#);
lucide!(PIN, "pin", r#"<path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>"#);
lucide!(PIN_OFF, "pin-off", r#"<path d="M12 17v5"/><path d="M15 9.34V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H7.89"/><path d="m2 2 20 20"/><path d="M9 9v1.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h11"/>"#);
lucide!(CIRCLE_CHECK, "circle-check", r#"<circle cx="12" cy="12" r="10"/><path d="m9 12 2 2 4-4"/>"#);
lucide!(CIRCLE_DOT, "circle-dot", r#"<circle cx="12" cy="12" r="10"/><circle cx="12" cy="12" r="1"/>"#);
lucide!(CIRCLE, "circle", r#"<circle cx="12" cy="12" r="10"/>"#);
lucide!(CIRCLE_ALERT, "circle-alert", r#"<circle cx="12" cy="12" r="10"/><line x1="12" x2="12" y1="8" y2="12"/><line x1="12" x2="12.01" y1="16" y2="16"/>"#);
lucide!(ALARM_CLOCK, "alarm-clock", r#"<circle cx="12" cy="13" r="8"/><path d="M12 9v4l2 2"/><path d="M5 3 2 6"/><path d="m22 6-3-3"/>"#);
lucide!(CLOCK, "clock", r#"<circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/>"#);
lucide!(CALENDAR_CLOCK, "calendar-clock", r#"<path d="M21 7.5V6a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h3.5"/><path d="M16 2v4"/><path d="M8 2v4"/><path d="M3 10h5"/><circle cx="16" cy="16" r="6"/><path d="M16 14v2l1 1"/>"#);
lucide!(PENCIL, "pencil", r#"<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/>"#);
lucide!(REFRESH_CW, "refresh-cw", r#"<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>"#);
lucide!(MAIL_OPEN, "mail-open", r#"<path d="M21.2 8.4c.5.38.8.97.8 1.6v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V10a2 2 0 0 1 .8-1.6l8-6a2 2 0 0 1 2.4 0l8 6Z"/><path d="m22 10-8.97 5.7a1.94 1.94 0 0 1-2.06 0L2 10"/>"#);
lucide!(ARCHIVE, "archive", r#"<rect width="20" height="5" x="2" y="3" rx="1"/><path d="M4 8v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8"/><path d="M10 12h4"/>"#);
lucide!(TRASH, "trash", r#"<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/>"#);
lucide!(TRASH_2, "trash-2", r#"<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/><line x1="10" x2="10" y1="11" y2="17"/><line x1="14" x2="14" y1="11" y2="17"/>"#);
lucide!(SETTINGS, "settings", r#"<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>"#);
lucide!(CHART_NO_AXES_COLUMN, "chart-no-axes-column", r#"<line x1="18" x2="18" y1="20" y2="10"/><line x1="12" x2="12" y1="20" y2="4"/><line x1="6" x2="6" y1="20" y2="14"/>"#);
lucide!(HISTORY, "history", r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l4 2"/>"#);

// --- Git / Diff / Files ---
lucide!(GIT_BRANCH, "git-branch", r#"<line x1="6" x2="6" y1="3" y2="15"/><circle cx="18" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><path d="M18 9a9 9 0 0 1-9 9"/>"#);
lucide!(GIT_PULL_REQUEST, "git-pull-request", r#"<circle cx="18" cy="18" r="3"/><circle cx="6" cy="6" r="3"/><path d="M13 6h3a2 2 0 0 1 2 2v7"/><line x1="6" x2="6" y1="9" y2="21"/>"#);
lucide!(GIT_FORK, "git-fork", r#"<circle cx="12" cy="18" r="3"/><circle cx="6" cy="6" r="3"/><circle cx="18" cy="6" r="3"/><path d="M18 9v2c0 .6-.4 1-1 1H7c-.6 0-1-.4-1-1V9"/><path d="M12 12v3"/>"#);
lucide!(GIT_COMMIT, "git-commit", r#"<circle cx="12" cy="12" r="3"/><line x1="3" x2="9" y1="12" y2="12"/><line x1="15" x2="21" y1="12" y2="12"/>"#);
lucide!(ROWS_3, "rows-3", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M21 9H3"/><path d="M21 15H3"/>"#);
lucide!(COLUMNS_2, "columns-2", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M12 3v18"/>"#);
lucide!(FLASK_CONICAL_OFF, "flask-conical-off", r#"<path d="M10 10 4.72 20.55a1 1 0 0 0 .9 1.45h12.76a1 1 0 0 0 .9-1.45l-1.272-2.542"/><path d="M10 2v2.343"/><path d="M14 2v6.343"/><path d="M8.5 2h7"/><path d="M7 16h9"/><line x1="2" x2="22" y1="2" y2="22"/>"#);
lucide!(TEXT_WRAP, "text-wrap", r#"<line x1="3" x2="21" y1="6" y2="6"/><path d="M3 12h15a3 3 0 1 1 0 6h-4"/><polyline points="16 16 14 18 16 20"/><line x1="3" x2="10" y1="18" y2="18"/>"#);
lucide!(COPY, "copy", r#"<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>"#);
lucide!(ROTATE_CCW, "rotate-ccw", r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/>"#);
lucide!(FILE_TEXT, "file-text", r#"<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M10 9H8"/><path d="M16 13H8"/><path d="M16 17H8"/>"#);
lucide!(FILE_PEN, "file-pen", r#"<path d="M12.5 22H18a2 2 0 0 0 2-2V7l-5-5H6a2 2 0 0 0-2 2v9.5"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M13.378 15.626a1 1 0 1 0-3.004-3.004l-5.01 5.012a2 2 0 0 0-.506.854l-.837 2.87a.5.5 0 0 0 .62.62l2.87-.837a2 2 0 0 0 .854-.506z"/>"#);
lucide!(FILE_PLUS, "file-plus", r#"<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M9 15h6"/><path d="M12 18v-6"/>"#);
lucide!(EYE, "eye", r#"<path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0"/><circle cx="12" cy="12" r="3"/>"#);
lucide!(CODE_2, "code-2", r#"<path d="m18 16 4-4-4-4"/><path d="m6 8-4 4 4 4"/><path d="m14.5 4-5 16"/>"#);

// --- Tools / Composer / Terminal / Permissions ---
lucide!(TERMINAL, "terminal", r#"<polyline points="4 17 10 11 4 5"/><line x1="12" x2="20" y1="19" y2="19"/>"#);
lucide!(TERMINAL_SQUARE, "terminal-square", r#"<path d="m7 11 2-2-2-2"/><path d="M11 13h4"/><rect width="18" height="18" x="3" y="3" rx="2" ry="2"/>"#);
lucide!(SQUARE_SPLIT_HORIZONTAL, "square-split-horizontal", r#"<path d="M8 19H5c-1 0-2-1-2-2V7c0-1 1-2 2-2h3"/><path d="M16 5h3c1 0 2 1 2 2v10c0 1-1 2-2 2h-3"/><line x1="12" x2="12" y1="4" y2="20"/>"#);
lucide!(SQUARE_SPLIT_VERTICAL, "square-split-vertical", r#"<path d="M5 8V5c0-1 1-2 2-2h10c1 0 2 1 2 2v3"/><path d="M19 16v3c0 1-1 2-2 2H7c-1 0-2-1-2-2v-3"/><line x1="4" x2="20" y1="12" y2="12"/>"#);
lucide!(GLOBE, "globe", r#"<circle cx="12" cy="12" r="10"/><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"/><path d="M2 12h20"/>"#);
lucide!(BOT, "bot", r#"<path d="M12 8V4H8"/><rect width="16" height="12" x="4" y="8" rx="2"/><path d="M2 14h2"/><path d="M20 14h2"/><path d="M15 13v2"/><path d="M9 13v2"/>"#);
lucide!(WRENCH, "wrench", r#"<path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z"/>"#);
lucide!(LOADER_2, "loader-2", r#"<path d="M21 12a9 9 0 1 1-6.219-8.56"/>"#);
lucide!(SHIELD, "shield", r#"<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/>"#);
lucide!(SHIELD_CHECK, "shield-check", r#"<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/><path d="m9 12 2 2 4-4"/>"#);
lucide!(SHIELD_ALERT, "shield-alert", r#"<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/><path d="M12 8v4"/><path d="M12 16h.01"/>"#);
lucide!(SHIELD_QUESTION, "shield-question", r#"<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/><path d="M9.1 9a3 3 0 0 1 5.82 1c0 2-3 3-3 3"/><path d="M12 17h.01"/>"#);
lucide!(SHIELD_OFF, "shield-off", r#"<path d="m2 2 20 20"/><path d="M5 5a1 1 0 0 0-1 1v7c0 5 3.5 7.5 7.67 8.94a1 1 0 0 0 .67.01c2.35-.82 4.48-1.97 5.9-3.71"/><path d="M9.309 3.652A12.252 12.252 0 0 0 11.24 2.28a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1v7a9.784 9.784 0 0 1-.08 1.264"/>"#);
lucide!(SUN, "sun", r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2"/><path d="M12 20v2"/><path d="m4.93 4.93 1.41 1.41"/><path d="m17.66 17.66 1.41 1.41"/><path d="M2 12h2"/><path d="M20 12h2"/><path d="m6.34 17.66-1.41 1.41"/><path d="m19.07 4.93-1.41 1.41"/>"#);
lucide!(MOON, "moon", r#"<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/>"#);
lucide!(PAINTBRUSH, "paintbrush", r#"<path d="m14.622 17.897-10.68-2.913"/><path d="M18.376 2.622a1 1 0 1 1 3.002 3.002L17.36 9.643a.5.5 0 0 0 0 .707l.944.944a2.41 2.41 0 0 1 0 3.408l-.944.944a.5.5 0 0 1-.707 0L8.354 7.348a.5.5 0 0 1 0-.707l.944-.944a2.41 2.41 0 0 1 3.408 0l.944.944a.5.5 0 0 0 .707 0z"/><path d="M9 8c-1.804 2.71-3.97 3.46-6.583 3.948a.507.507 0 0 0-.302.819l7.32 8.883a1 1 0 0 0 1.185.204C12.735 20.405 16 16.792 16 15"/>"#);
lucide!(WRAP_TEXT, "wrap-text", r#"<line x1="3" x2="21" y1="6" y2="6"/><path d="M3 12h15a3 3 0 1 1 0 6h-4"/><polyline points="16 16 14 18 16 20"/><line x1="3" x2="10" y1="18" y2="18"/>"#);
lucide!(FLASK_CONICAL, "flask-conical", r#"<path d="M10 2v7.527a2 2 0 0 1-.211.896L4.72 20.55a1 1 0 0 0 .9 1.45h12.76a1 1 0 0 0 .9-1.45l-5.069-10.127A2 2 0 0 1 14 9.527V2"/><path d="M8.5 2h7"/><path d="M7 16h10"/>"#);
lucide!(EXTERNAL_LINK, "external-link", r#"<path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>"#);
lucide!(LIST_TODO, "list-todo", r#"<rect x="3" y="5" width="6" height="6" rx="1"/><path d="m3 17 2 2 4-4"/><path d="M13 6h8"/><path d="M13 12h8"/><path d="M13 18h8"/>"#);
lucide!(DIFF, "diff", r#"<path d="M12 3v14"/><path d="M5 10h14"/><path d="M5 21h14"/>"#);
lucide!(GITHUB, "github", r#"<path d="M15 22v-4a4.8 4.8 0 0 0-1-3.5c3 0 6-2 6-5.5.08-1.25-.27-2.48-1-3.5.28-1.15.28-2.35 0-3.5 0 0-1 0-3 1.5-2.64-.5-5.36-.5-8 0C6 2 5 2 5 2c-.3 1.15-.3 2.35 0 3.5A5.403 5.403 0 0 0 4 9c0 3.5 3 5.5 6 5.5-.39.49-.68 1.05-.85 1.65-.17.6-.22 1.23-.15 1.85v4"/><path d="M9 18c-4.51 2-5-2-7-2"/>"#);

// --- Language / File Badge Icons ---
lucide!(RUST_FILE, "rust-file", r#"<circle cx="12" cy="12" r="7.5"/><path d="M9.5 15.5v-7h3.2a2 2 0 0 1 0 4H9.5"/><path d="m12.8 12.5 2.2 3"/><path d="M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2"/>"#);
lucide!(TS_FILE, "ts-file", r#"<rect x="3" y="3" width="18" height="18" rx="3"/><path d="M7.5 9.5h5M10 9.5v6"/><path d="M16.5 10.2c-.6-.5-1.5-.7-2.1-.3-.6.4-.6 1.2 0 1.6l1.7.9c.7.4.7 1.4 0 1.9-.7.5-1.8.4-2.5-.2"/>"#);
lucide!(JSON_FILE, "json-file", r#"<path d="M8 4a2 2 0 0 0-2 2v3a2 2 0 0 1-2 2 2 2 0 0 1 2 2v3a2 2 0 0 0 2 2"/><path d="M16 4a2 2 0 0 1 2 2v3a2 2 0 0 0 2 2 2 2 0 0 0-2 2v3a2 2 0 0 1-2 2"/>"#);
lucide!(MD_FILE, "md-file", r#"<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M7 15V9l2.5 3L12 9v6"/><path d="M16 9v6m-2-2 2 2 2-2"/>"#);
lucide!(SHELL_FILE, "shell-file", r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="m7 10 3 2-3 2"/><path d="M13 14h4"/>"#);
lucide!(LOCK, "lock", r#"<rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>"#);
lucide!(PEN_LINE, "pen-line", r#"<path d="M12 20h9"/><path d="M16.376 3.622a1 1 0 0 1 3.002 3.002L7.368 18.635a2 2 0 0 1-.855.506l-2.872.838a.5.5 0 0 1-.62-.62l.838-2.872a2 2 0 0 1 .506-.854z"/>"#);
lucide!(CLIPBOARD_LIST, "clipboard-list", r#"<rect width="8" height="4" x="8" y="2" rx="1" ry="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/><path d="M12 11h4"/><path d="M12 16h4"/><path d="M8 11h.01"/><path d="M8 16h.01"/>"#);
lucide!(MAP, "map", r#"<path d="M14.106 5.553a2 2 0 0 0 1.788 0l3.659-1.83A1 1 0 0 1 21 4.619v12.764a1 1 0 0 1-.553.894l-4.553 2.277a2 2 0 0 1-1.788 0l-4.212-2.106a2 2 0 0 0-1.788 0l-3.659 1.83A1 1 0 0 1 3 19.381V6.618a1 1 0 0 1 .553-.894l4.553-2.277a2 2 0 0 1 1.788 0z"/><path d="M15 5.764v15"/><path d="M9 3.236v15"/>"#);
lucide!(PAPERCLIP, "paperclip", r#"<path d="m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48"/>"#);
lucide!(STAR, "star", r#"<polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/>"#);
lucide!(MIC, "mic", r#"<path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" x2="12" y1="19" y2="22"/>"#);
lucide!(SQUARE, "square", r#"<rect width="14" height="14" x="5" y="5" rx="2"/>"#);
lucide!(LIST_PLUS, "list-plus", r#"<path d="M11 12H3"/><path d="M16 6H3"/><path d="M16 18H3"/><path d="M18 9v6"/><path d="M21 12h-6"/>"#);
lucide!(CORNER_UP_RIGHT, "corner-up-right", r#"<polyline points="15 14 20 9 15 4"/><path d="M4 20v-7a4 4 0 0 1 4-4h12"/>"#);
lucide!(PLAY, "play", r#"<polygon points="6 3 20 12 6 21 6 3"/>"#);
lucide!(LAPTOP, "laptop", r#"<path d="M20 16V7a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v9m16 0H4m16 0 1.28 2.55a1 1 0 0 1-.9 1.45H3.62a1 1 0 0 1-.9-1.45L4 16"/>"#);
lucide!(SERVER, "server", r#"<rect width="20" height="8" x="2" y="2" rx="2" ry="2"/><rect width="20" height="8" x="2" y="14" rx="2" ry="2"/><line x1="6" x2="6.01" y1="6" y2="6"/><line x1="6" x2="6.01" y1="18" y2="18"/>"#);
lucide!(SPARKLES, "sparkles", r#"<path d="M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z"/>"#);

// --- Provider Emblems (clean geometric glyphs) ---
lucide!(PROVIDER_CLAUDE, "provider-claude", r#"<path d="M12 3v18M4.2 7.5l15.6 9M19.8 7.5l-15.6 9"/>"#);
lucide!(PROVIDER_CODEX, "provider-codex", r#"<polygon points="12 2 20.66 7 20.66 17 12 22 3.34 17 3.34 7"/><circle cx="12" cy="12" r="3"/>"#);
lucide!(PROVIDER_PI, "provider-pi", r#"<path d="M5 7h14"/><path d="M9 7v11"/><path d="M15 7v9a2 2 0 0 0 2 2h1"/>"#);
lucide!(PROVIDER_AGY, "provider-agy", r#"<path d="M12 3 4 20h16Z"/><path d="M8.5 14h7"/>"#);
lucide!(PROVIDER_FX, "provider-fx", r#"<path d="M5 6h7M5 6v12M5 12h5M14 10l5 8M19 10l-5 8"/>"#);
lucide!(PROVIDER_GENERIC, "provider-generic", r#"<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="2.5"/>"#);

/// Resolve a provider emblem icon from provider kind or instance ID.
pub fn provider_icon(provider_id: &str) -> &'static Icon {
    let lower = provider_id.to_ascii_lowercase();
    if lower.contains("claude") {
        &PROVIDER_CLAUDE
    } else if lower.contains("codex") || lower.contains("openai") {
        &PROVIDER_CODEX
    } else if lower == "pi" || lower.starts_with("pi-") || lower.starts_with("pi_") {
        &PROVIDER_PI
    } else if lower.contains("agy") {
        &PROVIDER_AGY
    } else if lower == "fx" || lower.starts_with("fx-") {
        &PROVIDER_FX
    } else {
        &PROVIDER_GENERIC
    }
}

/// Resolve a language badge icon from a fenced language tag or file extension/path.
pub fn language_icon(lang_or_path: &str) -> &'static Icon {
    let lower = lang_or_path.trim().to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or(lower.as_str());
    match ext {
        "rs" | "rust" => &RUST_FILE,
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "typescript" | "javascript" => &TS_FILE,
        "json" | "jsonc" | "yaml" | "yml" | "toml" => &JSON_FILE,
        "md" | "markdown" => &MD_FILE,
        "sh" | "bash" | "zsh" | "ps1" | "pwsh" | "shell" => &SHELL_FILE,
        _ => &CODE_2,
    }
}

/// Resolve a Lucide icon by its kebab-case name.
pub fn by_name(name: &str) -> Option<&'static Icon> {
    match name {
        "t3-wordmark" => Some(&T3_WORDMARK),
        "panel-left" => Some(&PANEL_LEFT),
        "panel-right" => Some(&PANEL_RIGHT),
        "panel-bottom" => Some(&PANEL_BOTTOM),
        "arrow-left" => Some(&ARROW_LEFT),
        "arrow-right" => Some(&ARROW_RIGHT),
        "arrow-up" => Some(&ARROW_UP),
        "arrow-down" => Some(&ARROW_DOWN),
        "arrow-up-left" => Some(&ARROW_UP_LEFT),
        "maximize-2" => Some(&MAXIMIZE_2),
        "minimize-2" => Some(&MINIMIZE_2),
        "square-menu" => Some(&SQUARE_MENU),
        "chevron-left" => Some(&CHEVRON_LEFT),
        "chevron-right" => Some(&CHEVRON_RIGHT),
        "chevron-up" => Some(&CHEVRON_UP),
        "chevron-down" => Some(&CHEVRON_DOWN),
        "chevrons-down-up" => Some(&CHEVRONS_DOWN_UP),
        "chevrons-up-down" => Some(&CHEVRONS_UP_DOWN),
        "x" => Some(&X),
        "plus" => Some(&PLUS),
        "ellipsis" => Some(&ELLIPSIS),
        "check" => Some(&CHECK),
        "search" => Some(&SEARCH),
        "text-search" => Some(&TEXT_SEARCH),
        "folder" => Some(&FOLDER),
        "folder-plus" => Some(&FOLDER_PLUS),
        "folder-tree" => Some(&FOLDER_TREE),
        "folder-git-2" => Some(&FOLDER_GIT_2),
        "square-pen" => Some(&SQUARE_PEN),
        "message-square-dashed" => Some(&MESSAGE_SQUARE_DASHED),
        "message-square-plus" => Some(&MESSAGE_SQUARE_PLUS),
        "messages-square" => Some(&MESSAGES_SQUARE),
        "pin" => Some(&PIN),
        "pin-off" => Some(&PIN_OFF),
        "circle-check" => Some(&CIRCLE_CHECK),
        "circle-dot" => Some(&CIRCLE_DOT),
        "circle" => Some(&CIRCLE),
        "circle-alert" => Some(&CIRCLE_ALERT),
        "alarm-clock" => Some(&ALARM_CLOCK),
        "clock" => Some(&CLOCK),
        "calendar-clock" => Some(&CALENDAR_CLOCK),
        "pencil" => Some(&PENCIL),
        "refresh-cw" => Some(&REFRESH_CW),
        "mail-open" => Some(&MAIL_OPEN),
        "archive" => Some(&ARCHIVE),
        "trash" => Some(&TRASH),
        "trash-2" => Some(&TRASH_2),
        "settings" => Some(&SETTINGS),
        "chart-no-axes-column" => Some(&CHART_NO_AXES_COLUMN),
        "history" => Some(&HISTORY),
        "git-branch" => Some(&GIT_BRANCH),
        "git-pull-request" => Some(&GIT_PULL_REQUEST),
        "git-fork" => Some(&GIT_FORK),
        "git-commit" => Some(&GIT_COMMIT),
        "rows-3" => Some(&ROWS_3),
        "columns-2" => Some(&COLUMNS_2),
        "flask-conical-off" => Some(&FLASK_CONICAL_OFF),
        "text-wrap" => Some(&TEXT_WRAP),
        "copy" => Some(&COPY),
        "rotate-ccw" => Some(&ROTATE_CCW),
        "file-text" => Some(&FILE_TEXT),
        "file-pen" => Some(&FILE_PEN),
        "file-plus" => Some(&FILE_PLUS),
        "eye" => Some(&EYE),
        "code-2" => Some(&CODE_2),
        "terminal" => Some(&TERMINAL),
        "terminal-square" => Some(&TERMINAL_SQUARE),
        "square-split-horizontal" => Some(&SQUARE_SPLIT_HORIZONTAL),
        "square-split-vertical" => Some(&SQUARE_SPLIT_VERTICAL),
        "globe" => Some(&GLOBE),
        "bot" => Some(&BOT),
        "wrench" => Some(&WRENCH),
        "loader-2" => Some(&LOADER_2),
        "shield" => Some(&SHIELD),
        "shield-check" => Some(&SHIELD_CHECK),
        "shield-alert" => Some(&SHIELD_ALERT),
        "shield-question" => Some(&SHIELD_QUESTION),
        "shield-off" => Some(&SHIELD_OFF),
        "sun" => Some(&SUN),
        "moon" => Some(&MOON),
        "paintbrush" => Some(&PAINTBRUSH),
        "wrap-text" => Some(&WRAP_TEXT),
        "flask-conical" => Some(&FLASK_CONICAL),
        "external-link" => Some(&EXTERNAL_LINK),
        "list-todo" => Some(&LIST_TODO),
        "diff" => Some(&DIFF),
        "github" => Some(&GITHUB),
        "rust-file" => Some(&RUST_FILE),
        "ts-file" => Some(&TS_FILE),
        "json-file" => Some(&JSON_FILE),
        "md-file" => Some(&MD_FILE),
        "shell-file" => Some(&SHELL_FILE),
        "lock" => Some(&LOCK),
        "pen-line" => Some(&PEN_LINE),
        "clipboard-list" => Some(&CLIPBOARD_LIST),
        "map" => Some(&MAP),
        "paperclip" => Some(&PAPERCLIP),
        "star" => Some(&STAR),
        "mic" => Some(&MIC),
        "square" => Some(&SQUARE),
        "list-plus" => Some(&LIST_PLUS),
        "corner-up-right" => Some(&CORNER_UP_RIGHT),
        "play" => Some(&PLAY),
        "laptop" => Some(&LAPTOP),
        "server" => Some(&SERVER),
        "sparkles" => Some(&SPARKLES),
        _ => None,
    }
}
