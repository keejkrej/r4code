//! Assistant & plan Markdown renderer built on `rune_kit::Markdown` + `MarkdownStyle`,
//! matching real T3 Code's seamless code blocks (language icon top-left, wrap + copy icons
//! top-right, no text header bar) and clickable inline file links (`t3code-active-chat-dark/light.png`).

use std::cell::RefCell;
use std::collections::HashSet;

use rune::{Color, Cursor, El, Tx, col, icon, row};
use rune_kit::{Markdown, MarkdownStyle};

use crate::ui::state::{ToastKind, UiAction, UiState};
use crate::ui::theme::{ResolvedTheme, icons, radii, rgb, rgba};

thread_local! {
    static WRAPPED_CODE_FRAMES: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Build a `MarkdownStyle` tailored to `ResolvedTheme` and real T3 Code styling.
pub fn markdown_style(theme: &ResolvedTheme) -> MarkdownStyle {
    let p = &theme.palette;
    let d = &theme.diff;
    let dark = theme.is_dark();
    let inline_bg = if dark {
        rgba(255, 255, 255, 0.09)
    } else {
        rgba(0, 0, 0, 0.06)
    };
    let link_color = if dark { rgb(0x38bdf8) } else { rgb(0x0369a1) };

    MarkdownStyle::from_kit(&theme.kit)
        .text(p.text)
        .muted(p.text_muted)
        .link(link_color)
        .inline_code_bg(inline_bg)
        .code_block(p.code_bg, Color::TRANSPARENT)
        .code_block_text(p.code_fg)
        .quote_rule(p.border)
        .rule(p.border)
        .body_font(theme.ty.sm)
        .code_block_font(theme.ty.code)
        .heading_font(1, theme.ty.h1)
        .heading_font(2, theme.ty.h2)
        .heading_font(3, theme.ty.h3)
        .heading_font(4, theme.ty.h4)
        .diff(d.add_line_bg, d.del_line_bg)
        .diff_text(d.add_fg, d.del_fg)
        .code_block_radius(0.0)
        .table_rules(p.border)
        .table_header_text(p.text_muted)
}

fn lang_badge_color(lang: &str, dark: bool) -> Color {
    match lang.trim().to_ascii_lowercase().as_str() {
        "rs" | "rust" => rgb(0xdea584),
        "ts" | "tsx" | "typescript" => rgb(0x3178c6),
        "js" | "jsx" | "javascript" => rgb(0xeab308),
        "json" | "toml" | "yaml" | "yml" => rgb(0xf59e0b),
        "sh" | "bash" | "zsh" | "ps1" | "pwsh" => rgb(0x34d399),
        _ => {
            if dark {
                rgb(0xa1a1aa)
            } else {
                rgb(0x71717a)
            }
        }
    }
}

/// Rewrite inline backtick workspace file paths (e.g. `` `src/ui/sidebar/mod.rs` ``)
/// outside fenced code blocks into clickable `r4file://` links displaying the basename
/// (`mod.rs`), matching real T3 Code's cyan inline file links.
fn linkify_inline_file_paths(src: &str) -> String {
    let mut out = String::with_capacity(src.len() + 32);
    let mut in_fence = false;
    for (idx, line) in src.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            out.push_str(line);
            continue;
        }
        if in_fence {
            out.push_str(line);
            continue;
        }
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'`' {
                if let Some(rel_end) = line[i + 1..].find('`') {
                    let inner = &line[i + 1..i + 1 + rel_end];
                    if looks_like_workspace_file(inner) {
                        let base = inner.rsplit('/').next().unwrap_or(inner);
                        out.push('[');
                        out.push_str(base);
                        out.push_str("](r4file://");
                        out.push_str(inner);
                        out.push(')');
                        i += rel_end + 2;
                        continue;
                    }
                }
            }
            let ch = line[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn looks_like_workspace_file(s: &str) -> bool {
    if !s.contains('/') || s.contains(' ') || s.contains('(') || s.starts_with("http") {
        return false;
    }
    let Some(ext) = s.rsplit('.').next() else {
        return false;
    };
    matches!(
        ext,
        "rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "json" | "toml" | "yaml" | "yml" | "md" | "css"
    )
}

/// Render Markdown prose with T3 Code's seamless rounded code cards (top-left language icon,
/// top-right wrap & copy icons, no text header bar) and clickable inline file links.
pub fn render_markdown(
    key: impl Into<String>,
    src: &str,
    streaming: bool,
    wrap_code: bool,
    theme: &ResolvedTheme,
) -> El {
    let style = markdown_style(theme);
    let p = theme.palette;
    let dark = theme.is_dark();
    let key_str = key.into();
    let card_border = p.border;
    let muted = p.icon_muted;
    let hover = p.sidebar_row_hover;
    let accent = p.accent;
    let processed = linkify_inline_file_paths(src);
    let key_for_frame = key_str.clone();

    Markdown::new(&processed)
        .streaming(streaming)
        .selectable(true)
        .wrap_code(wrap_code)
        .wrap_anywhere(true)
        .on_link(|s: &mut UiState, href: &str| {
            if let Some(rel) = href.strip_prefix("r4file://") {
                s.dispatch(UiAction::OpenFilePreview {
                    path: rel.to_string(),
                    highlight_line: None,
                });
            } else if href.starts_with("http://") || href.starts_with("https://") {
                let _ = open::that(href);
            }
        })
        .code_frame(move |card, frame| {
            let lang = frame
                .language
                .filter(|l| !l.trim().is_empty())
                .unwrap_or("text")
                .to_string();
            let lang_ic = icons::language_icon(&lang);
            let lang_color = lang_badge_color(&lang, dark);
            let code_to_copy = frame.source.to_string();
            let frame_id = format!("{key_for_frame}-f{}", frame.index);
            let is_wrapped = WRAPPED_CODE_FRAMES.with(|set| set.borrow().contains(&frame_id));
            let frame_id_toggle = frame_id.clone();

            let top_bar = row()
                .w_full()
                .min_w(0.0)
                .h(32.0)
                .px(12.0)
                .pt(6.0)
                .items_center()
                .justify_between()
                .child(icon(lang_ic, 14.0).color(lang_color))
                .child(
                    row()
                        .gap(4.0)
                        .items_center()
                        .child(code_icon_btn(
                            format!("wrap-code-{frame_id}"),
                            "Toggle line wrap",
                            &icons::WRAP_TEXT,
                            if is_wrapped { accent } else { muted },
                            hover,
                            move |_s: &mut UiState, _| {
                                WRAPPED_CODE_FRAMES.with(|set| {
                                    let mut guard = set.borrow_mut();
                                    if !guard.remove(&frame_id_toggle) {
                                        guard.insert(frame_id_toggle.clone());
                                    }
                                });
                            },
                        ))
                        .child(code_icon_btn(
                            format!("copy-code-{frame_id}"),
                            "Copy code block",
                            &icons::COPY,
                            muted,
                            hover,
                            move |s: &mut UiState, tx: &mut Tx| {
                                tx.copy(code_to_copy.clone());
                                s.dispatch(UiAction::PushToast {
                                    kind: ToastKind::Info,
                                    message: "Copied code block".to_string(),
                                    action_label: None,
                                });
                            },
                        )),
                );

            col()
                .key(format!("code-frame-{}", frame.index))
                .w_full()
                .min_w(0.0)
                .radius(radii::XL)
                .border(1.0, card_border)
                .border_layout()
                .fill(p.code_bg)
                .child(
                    col()
                        .w_full()
                        .min_w(0.0)
                        .clip_rounded(radii::XL - 1.0)
                        .child(top_bar)
                        .child(card.w_full().min_w(0.0)),
                )
        })
        .render(&style)
        .key(key_str)
}

fn code_icon_btn(
    key: String,
    help: &'static str,
    ic: &'static rune::Icon,
    ink: Color,
    hover: Color,
    on_press: impl Fn(&mut UiState, &mut Tx) + 'static,
) -> El {
    row()
        .key(key)
        .size(24.0, 24.0)
        .center()
        .radius(radii::SM)
        .hover(hover)
        .cursor(Cursor::Pointer)
        .label(help)
        .help(help)
        .on_press_tx(on_press)
        .child(icon(ic, 13.0).color(ink))
}
