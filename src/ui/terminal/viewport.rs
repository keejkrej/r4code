//! Styled VT100 cell-grid viewport with 16-color Dark/Light ANSI palette,
//! 256-color / 24-bit RGB support, bold/italic/underline/inverse, block cursor,
//! scrollback support, and focusable key capture forwarding `UiAction::SendTerminalInput`.

use rune::{
    Color, Cursor, El, Key, KeyEvent, ScrollSpec, Span, Tx, WheelEvent, col, el, rich, row, text,
};
use rune_kit::ScrollBar;

use crate::ui::state::{
    TerminalCellVm, TerminalColorVm, TerminalGridVm, TerminalPaneVm, TerminalTabVm, ToastKind,
    UiAction, UiState,
};
use crate::ui::theme::{ResolvedTheme, UiPalette, rgba};

/// Resolve a `TerminalColorVm` against the active theme's 16-color ANSI table,
/// the standard xterm 256-color palette (6x6x6 cube + 24-step grayscale), or truecolor RGB.
pub fn resolve_terminal_color(
    color: TerminalColorVm,
    is_fg: bool,
    palette: &UiPalette,
) -> Color {
    match color {
        TerminalColorVm::Default => {
            if is_fg {
                palette.terminal_fg
            } else {
                palette.canvas
            }
        }
        TerminalColorVm::Ansi(idx) => resolve_ansi_256(idx, palette),
        TerminalColorVm::Rgb(r, g, b) => rgba(r, g, b, 1.0),
    }
}

fn resolve_ansi_256(idx: u8, palette: &UiPalette) -> Color {
    if idx < 16 {
        return palette.terminal_ansi[idx as usize];
    }
    if idx < 232 {
        const STEPS: [u8; 6] = [0, 95, 135, 175, 215, 255];
        let v = idx - 16;
        let r = STEPS[(v / 36) as usize];
        let g = STEPS[((v / 6) % 6) as usize];
        let b = STEPS[(v % 6) as usize];
        return rgba(r, g, b, 1.0);
    }
    let gray = 8u8.saturating_add((idx - 232).saturating_mul(10));
    rgba(gray, gray, gray, 1.0)
}

/// Returns `true` when `ev` is `Ctrl+Shift+C` (copy terminal selection/output).
pub fn is_terminal_copy_shortcut(ev: &KeyEvent) -> bool {
    if !ev.mods.shift {
        return false;
    }
    match &ev.key {
        Key::Command(c) => c.eq_ignore_ascii_case(&'c'),
        Key::Text(s) => ev.mods.ctrl && s.eq_ignore_ascii_case("c"),
        _ => false,
    }
}

/// Returns `true` when `ev` is `Ctrl+Shift+V` (paste clipboard text into terminal).
pub fn is_terminal_paste_shortcut(ev: &KeyEvent) -> bool {
    if !ev.mods.shift {
        return false;
    }
    match &ev.key {
        Key::Command(c) => c.eq_ignore_ascii_case(&'v'),
        Key::Text(s) => ev.mods.ctrl && s.eq_ignore_ascii_case("v"),
        _ => false,
    }
}

/// Keyboard scrollback step (`Shift+PageUp` scrolls back into history, `Shift+PageDown` forward).
pub fn terminal_scrollback_key_delta(ev: &KeyEvent) -> Option<i32> {
    if !ev.mods.shift {
        return None;
    }
    match ev.key {
        Key::PageUp => Some(10),
        Key::PageDown => Some(-10),
        _ => None,
    }
}

/// Convert a wheel `dy` delta into a scrollback line delta for `UiAction::TerminalScrollback`.
/// Positive `dy` (content moving down = scrolling up into history) yields a positive delta;
/// negative `dy` (scrolling down toward live output) yields a negative delta.
pub fn wheel_scrollback_delta(dy: f32, precise: bool) -> i32 {
    if dy.abs() < f32::EPSILON {
        return 0;
    }
    if precise {
        let lines = (dy / 16.0).round() as i32;
        if lines == 0 && dy.abs() >= 4.0 {
            if dy > 0.0 { 1 } else { -1 }
        } else {
            lines.clamp(-24, 24)
        }
    } else {
        let lines = (dy / 16.0).round() as i32;
        if lines == 0 {
            if dy > 0.0 { 3 } else { -3 }
        } else {
            lines.clamp(-12, 12)
        }
    }
}

/// Convert a Rune `KeyEvent` inside a focused terminal pane into VT100 input bytes.
/// Returns `None` for global app shortcuts (such as `Mod+J`) and terminal clipboard/scrollback shortcuts.
pub fn key_event_to_terminal_bytes(ev: &KeyEvent) -> Option<String> {
    if ev.is_command('j') && !ev.mods.shift && !ev.mods.alt {
        return None;
    }
    if is_terminal_copy_shortcut(ev)
        || is_terminal_paste_shortcut(ev)
        || terminal_scrollback_key_delta(ev).is_some()
    {
        return None;
    }

    match &ev.key {
        Key::Text(s) => {
            if ev.mods.ctrl && !ev.mods.alt && s.len() == 1 {
                let b = s.as_bytes()[0].to_ascii_lowercase();
                if b.is_ascii_lowercase() {
                    return Some(String::from((b - b'a' + 1) as char));
                }
            }
            if ev.mods.alt && !ev.mods.ctrl {
                return Some(format!("\x1b{s}"));
            }
            Some(s.clone())
        }
        Key::Command(c) => {
            let ch = c.to_ascii_lowercase();
            if ev.mods.shift && matches!(ch, 'c' | 'v' | 'd') {
                return None;
            }
            if ev.mods.ctrl && ch.is_ascii_lowercase() {
                let ctrl_byte = (ch as u8) - b'a' + 1;
                return Some(String::from(ctrl_byte as char));
            }
            None
        }
        Key::Enter => Some("\r".to_string()),
        Key::Backspace => Some("\x7f".to_string()),
        Key::Tab => Some(if ev.mods.shift {
            "\x1b[Z".to_string()
        } else {
            "\t".to_string()
        }),
        Key::Escape => Some("\x1b".to_string()),
        Key::Up => Some("\x1b[A".to_string()),
        Key::Down => Some("\x1b[B".to_string()),
        Key::Right => Some("\x1b[C".to_string()),
        Key::Left => Some("\x1b[D".to_string()),
        Key::Home => Some("\x1b[H".to_string()),
        Key::End => Some("\x1b[F".to_string()),
        Key::PageUp => Some("\x1b[5~".to_string()),
        Key::PageDown => Some("\x1b[6~".to_string()),
        Key::Delete => Some("\x1b[3~".to_string()),
        Key::Insert => Some("\x1b[2~".to_string()),
        _ => None,
    }
}

fn extract_pane_text_by_id(state: &UiState, pane_id: &str) -> Option<String> {
    for tab in &state.terminal_tabs {
        if let Some(pane) = tab.panes.iter().find(|p| p.id == pane_id) {
            let (out, count) = extract_pane_text(pane);
            if count > 0 {
                return Some(out);
            }
        }
    }
    None
}

/// Extract non-empty visible lines from a terminal pane for "Add to chat".
pub fn extract_pane_text(pane: &TerminalPaneVm) -> (String, usize) {
    let mut lines = Vec::new();
    for row_cells in &pane.grid.lines {
        let s: String = row_cells.iter().map(|c| c.ch).collect();
        let trimmed = s.trim_end();
        if !trimmed.is_empty() {
            lines.push(trimmed.to_string());
        }
    }
    let count = lines.len();
    (lines.join("\n"), count)
}

/// Build styled text + Rune spans for a single terminal row, handling ANSI/256/RGB,
/// bold, italic, underline, inverse, and an optional cursor cell at `cursor_col`.
pub fn build_terminal_row_spans(
    cells: &[TerminalCellVm],
    cursor_col: Option<u16>,
    palette: &UiPalette,
) -> (String, Vec<Span>) {
    let min_cols = cursor_col.map(|c| c as usize + 1).unwrap_or(0);
    let total_cols = cells.len().max(min_cols).max(1);

    let mut line_text = String::with_capacity(total_cols);
    let mut spans: Vec<Span> = Vec::new();

    #[derive(Clone, Copy, PartialEq)]
    struct CellStyle {
        fg: Color,
        bg: Option<Color>,
        bold: bool,
        italic: bool,
        underline: bool,
    }

    let mut run_start = 0usize;
    let mut run_style: Option<CellStyle> = None;

    let push_run = |spans: &mut Vec<Span>, start: usize, end: usize, st: CellStyle| {
        if start >= end {
            return;
        }
        let mut sp = Span::new(start, end).color(st.fg);
        if let Some(bg) = st.bg {
            sp = sp.bg(bg, 0.0);
        }
        if st.bold {
            sp = sp.weight(700.0);
        }
        if st.italic {
            sp = sp.italic();
        }
        if st.underline {
            sp = sp.underline(st.fg);
        }
        spans.push(sp);
    };

    for col_idx in 0..total_cols {
        let is_cursor = cursor_col.is_some_and(|c| c as usize == col_idx);
        let (ch, cell_style) = if let Some(cell) = cells.get(col_idx) {
            let mut fg = resolve_terminal_color(cell.fg, true, palette);
            let mut bg = match cell.bg {
                TerminalColorVm::Default => None,
                other => Some(resolve_terminal_color(other, false, palette)),
            };
            if cell.inverse {
                let eff_bg = bg.unwrap_or(palette.canvas);
                bg = Some(fg);
                fg = eff_bg;
            }
            if is_cursor {
                bg = Some(palette.terminal_cursor);
                fg = palette.canvas;
            }
            let display_ch = if cell.ch == '\0' { ' ' } else { cell.ch };
            (
                display_ch,
                CellStyle {
                    fg,
                    bg,
                    bold: cell.bold,
                    italic: cell.italic,
                    underline: cell.underline,
                },
            )
        } else {
            let st = if is_cursor {
                CellStyle {
                    fg: palette.canvas,
                    bg: Some(palette.terminal_cursor),
                    bold: false,
                    italic: false,
                    underline: false,
                }
            } else {
                CellStyle {
                    fg: palette.terminal_fg,
                    bg: None,
                    bold: false,
                    italic: false,
                    underline: false,
                }
            };
            (' ', st)
        };

        let byte_start = line_text.len();
        line_text.push(ch);

        match run_style {
            Some(prev) if prev == cell_style => {}
            Some(prev) => {
                push_run(&mut spans, run_start, byte_start, prev);
                run_start = byte_start;
                run_style = Some(cell_style);
            }
            None => {
                run_start = byte_start;
                run_style = Some(cell_style);
            }
        }
    }

    if let Some(prev) = run_style {
        push_run(&mut spans, run_start, line_text.len(), prev);
    }

    (line_text, spans)
}

/// Render all panes of a `TerminalTabVm` (either side-by-side horizontal split or stacked vertical split).
pub fn terminal_tab_body(tab: &TerminalTabVm, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;

    if tab.panes.is_empty() {
        return col()
            .key(format!("term-tab-empty-{}", tab.id))
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .center()
            .fill(pal.canvas)
            .child(
                text("No active terminal pane")
                    .font(theme.ty.xs)
                    .color(pal.text_muted),
            );
    }

    let mut container = if tab.split_vertical {
        col().key(format!("term-panes-v-{}", tab.id))
    } else {
        row().key(format!("term-panes-h-{}", tab.id))
    }
    .grow(1.0)
    .min_h(0.0)
    .min_w(0.0)
    .w_full()
    .h_full()
    .fill(pal.canvas);

    for (idx, pane) in tab.panes.iter().enumerate() {
        if idx > 0 {
            let divider = if tab.split_vertical {
                el().key(format!("term-div-{}-{}", tab.id, idx))
                    .h(1.0)
                    .w_full()
                    .fill(pal.border)
            } else {
                el().key(format!("term-div-{}-{}", tab.id, idx))
                    .w(1.0)
                    .h_full()
                    .fill(pal.border)
            };
            container = container.child(divider);
        }
        container = container.child(terminal_pane_view(pane, theme));
    }

    container
}

/// Render a single minimal focusable VT100 terminal pane.
pub fn terminal_pane_view(pane: &TerminalPaneVm, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let pane_key = format!("term-pane-{}", pane.id);
    let focus_key = pane_key.clone();
    let pane_id_for_key = pane.id.clone();
    let pane_id_for_paste = pane.id.clone();
    let pane_id_for_wheel = pane.id.clone();

    let grid_view = render_terminal_grid(&pane.id, &pane.grid, theme);

    col()
        .key(pane_key)
        .label(format!("Terminal pane {}", pane.title))
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .h_full()
        .fill(pal.canvas)
        .clip_rounded(0.0)
        .focusable(true)
        .cursor(Cursor::Text)
        .on_press_tx(move |_s: &mut UiState, tx| {
            tx.focus(focus_key.clone(), false);
        })
        .on_paste(move |s: &mut UiState, pasted: &str, _tx: &mut Tx| {
            if !pasted.is_empty() {
                s.dispatch(UiAction::TerminalPaste {
                    session_id: pane_id_for_paste.clone(),
                    text: pasted.to_string(),
                });
            }
        })
        .on_wheel(move |s: &mut UiState, ev: WheelEvent, _tx: &mut Tx| {
            let delta = wheel_scrollback_delta(ev.dy, ev.precise);
            if delta != 0 {
                s.dispatch(UiAction::TerminalScrollback {
                    session_id: pane_id_for_wheel.clone(),
                    delta,
                });
                true
            } else {
                false
            }
        })
        .on_key(move |s: &mut UiState, ev: &KeyEvent, tx: &mut Tx| {
            if is_terminal_paste_shortcut(ev) {
                let sid = pane_id_for_key.clone();
                tx.read_clipboard(move |s: &mut UiState, content, _tx| {
                    let pasted = content.text();
                    if !pasted.is_empty() {
                        s.dispatch(UiAction::TerminalPaste {
                            session_id: sid,
                            text: pasted.to_string(),
                        });
                    }
                });
                return true;
            }
            if is_terminal_copy_shortcut(ev) {
                if let Some(out) = extract_pane_text_by_id(s, &pane_id_for_key) {
                    tx.copy(out);
                    s.notify(ToastKind::Info, "Copied terminal output");
                }
                return true;
            }
            if let Some(delta) = terminal_scrollback_key_delta(ev) {
                s.dispatch(UiAction::TerminalScrollback {
                    session_id: pane_id_for_key.clone(),
                    delta,
                });
                return true;
            }
            if let Some(data) = key_event_to_terminal_bytes(ev) {
                s.dispatch(UiAction::SendTerminalInput {
                    pane_id: pane_id_for_key.clone(),
                    data,
                });
                true
            } else {
                false
            }
        })
        .child(grid_view)
}

fn render_terminal_grid(pane_id: &str, grid: &TerminalGridVm, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let total_rows = grid
        .lines
        .len()
        .max(if grid.cursor_visible {
            grid.cursor_row as usize + 1
        } else {
            0
        })
        .max(1);

    let mut lines_col = col()
        .key(format!("term-grid-lines-{pane_id}"))
        .w_full()
        .px(12.0)
        .pt(2.0)
        .pb(8.0)
        .gap(1.0)
        .selection_group(true);

    if grid.lines.is_empty() && !grid.cursor_visible {
        lines_col = lines_col.child(
            text("Shell ready")
                .font(theme.ty.terminal)
                .color(pal.text_muted),
        );
    } else {
        for row_idx in 0..total_rows {
            let cells = grid
                .lines
                .get(row_idx)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let cursor_col = if grid.cursor_visible && grid.cursor_row as usize == row_idx {
                Some(grid.cursor_col)
            } else {
                None
            };
            let (line_text, spans) = build_terminal_row_spans(cells, cursor_col, pal);
            let line_el = rich(line_text, spans)
                .key(format!("term-r-{pane_id}-{row_idx}"))
                .font(theme.ty.terminal)
                .color(pal.terminal_fg)
                .selection_color(pal.terminal_selection)
                .span_radius(1.0)
                .wrap_anywhere()
                .selectable(true)
                .w_full()
                .min_w(0.0);
            lines_col = lines_col.child(line_el);
        }
    }

    col()
        .key(format!("term-scroll-{pane_id}"))
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .w_full()
        .fill(pal.canvas)
        .scroll(ScrollSpec::stick_bottom())
        .child(lines_col)
        .scroll_bar(&theme.kit)
}

#[cfg(test)]
mod tests {
    use rune::Mods;

    use super::*;
    use crate::ui::theme::{ThemeMode, ThemePreset, palette};

    #[test]
    fn resolves_ansi_16_256_and_rgb_colors() {
        let dark = palette(ThemePreset::Stock, ThemeMode::Dark);
        let light = palette(ThemePreset::Stock, ThemeMode::Light);

        assert_eq!(
            resolve_terminal_color(TerminalColorVm::Ansi(2), true, &dark),
            dark.terminal_ansi[2]
        );
        assert_eq!(
            resolve_terminal_color(TerminalColorVm::Ansi(10), true, &light),
            light.terminal_ansi[10]
        );
        assert_eq!(
            resolve_terminal_color(TerminalColorVm::Default, true, &dark),
            dark.terminal_fg
        );
        assert_eq!(
            resolve_terminal_color(TerminalColorVm::Default, false, &dark),
            dark.canvas
        );
        let cube_red = resolve_terminal_color(TerminalColorVm::Ansi(196), true, &dark);
        assert_eq!(cube_red, rgba(255, 0, 0, 1.0));
        let gray_min = resolve_terminal_color(TerminalColorVm::Ansi(232), true, &dark);
        assert_eq!(gray_min, rgba(8, 8, 8, 1.0));
        assert_eq!(
            resolve_terminal_color(TerminalColorVm::Rgb(0x34, 0x6b, 0xf1), true, &dark),
            rgba(0x34, 0x6b, 0xf1, 1.0)
        );
    }

    #[test]
    fn builds_spans_with_inverse_and_cursor() {
        let dark = palette(ThemePreset::Stock, ThemeMode::Dark);
        let cells = vec![
            TerminalCellVm {
                ch: 'o',
                fg: TerminalColorVm::Ansi(10),
                bg: TerminalColorVm::Default,
                bold: true,
                italic: false,
                underline: false,
                inverse: false,
            },
            TerminalCellVm {
                ch: 'k',
                fg: TerminalColorVm::Ansi(10),
                bg: TerminalColorVm::Default,
                bold: false,
                italic: true,
                underline: true,
                inverse: true,
            },
        ];
        let (text_out, spans) = build_terminal_row_spans(&cells, Some(3), &dark);
        assert_eq!(text_out, "ok  ");
        assert!(spans.len() >= 3);
        assert_eq!(spans[1].bg, Some(dark.terminal_ansi[10]));
        assert_eq!(spans[1].color, Some(dark.canvas));
        assert!(spans[1].italic);
        assert!(spans[1].underline.is_some());
        let cursor_span = spans.last().unwrap();
        assert_eq!(cursor_span.bg, Some(dark.terminal_cursor));
    }

    #[test]
    fn encodes_terminal_keys_and_passes_mod_j_through() {
        let enter = KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        };
        assert_eq!(key_event_to_terminal_bytes(&enter).as_deref(), Some("\r"));

        let up = KeyEvent {
            key: Key::Up,
            mods: Mods::default(),
        };
        assert_eq!(key_event_to_terminal_bytes(&up).as_deref(), Some("\x1b[A"));

        let ctrl_c = KeyEvent {
            key: Key::Command('c'),
            mods: Mods {
                ctrl: true,
                cmd: true,
                ..Mods::default()
            },
        };
        assert_eq!(
            key_event_to_terminal_bytes(&ctrl_c).as_deref(),
            Some("\x03")
        );

        let mod_j = KeyEvent {
            key: Key::Command('j'),
            mods: Mods {
                ctrl: true,
                cmd: true,
                ..Mods::default()
            },
        };
        assert_eq!(key_event_to_terminal_bytes(&mod_j), None);

        let ctrl_shift_v = KeyEvent {
            key: Key::Command('v'),
            mods: Mods {
                ctrl: true,
                shift: true,
                cmd: true,
                ..Mods::default()
            },
        };
        assert!(is_terminal_paste_shortcut(&ctrl_shift_v));
        assert_eq!(key_event_to_terminal_bytes(&ctrl_shift_v), None);

        let ctrl_shift_c = KeyEvent {
            key: Key::Command('c'),
            mods: Mods {
                ctrl: true,
                shift: true,
                cmd: true,
                ..Mods::default()
            },
        };
        assert!(is_terminal_copy_shortcut(&ctrl_shift_c));
        assert_eq!(key_event_to_terminal_bytes(&ctrl_shift_c), None);

        let shift_pgup = KeyEvent {
            key: Key::PageUp,
            mods: Mods {
                shift: true,
                ..Mods::default()
            },
        };
        assert_eq!(terminal_scrollback_key_delta(&shift_pgup), Some(10));
        assert_eq!(key_event_to_terminal_bytes(&shift_pgup), None);

        assert!(wheel_scrollback_delta(48.0, false) > 0);
        assert!(wheel_scrollback_delta(-48.0, false) < 0);
        assert_eq!(wheel_scrollback_delta(0.0, false), 0);
    }
}
