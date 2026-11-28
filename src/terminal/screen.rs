use crate::terminal::types::{
    DEFAULT_SCROLLBACK_LINES, TermCell, TermColor, TerminalScreenSnapshot,
};

#[derive(Default)]
struct TitleCallbacks {
    title: Option<String>,
    icon_name: Option<String>,
    pending_responses: Vec<Vec<u8>>,
}

impl vt100::Callbacks for TitleCallbacks {
    fn set_window_title(&mut self, _: &mut vt100::Screen, title: &[u8]) {
        let parsed = String::from_utf8_lossy(title).trim().to_string();
        if parsed.is_empty() {
            self.title = None;
        } else {
            self.title = Some(parsed);
        }
    }

    fn set_window_icon_name(&mut self, _: &mut vt100::Screen, icon_name: &[u8]) {
        let parsed = String::from_utf8_lossy(icon_name).trim().to_string();
        if parsed.is_empty() {
            self.icon_name = None;
        } else {
            self.icon_name = Some(parsed);
        }
    }

    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        i1: Option<u8>,
        i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        if i2.is_some() {
            return;
        }
        let first_param = params
            .first()
            .and_then(|sub| sub.first().copied())
            .unwrap_or(0);
        match (i1, c, first_param) {
            // DSR: Cursor Position Report (`ESC [ 6 n`) — required by Windows ConPTY
            // (`PSEUDOCONSOLE_INHERIT_CURSOR`) before it flushes shell output.
            (None, 'n', 6) => {
                let (row, col) = screen.cursor_position();
                self.pending_responses
                    .push(format!("\x1b[{};{}R", row + 1, col + 1).into_bytes());
            }
            // DSR: Operating Status (`ESC [ 5 n`) -> OK (`ESC [ 0 n`).
            (None, 'n', 5) => {
                self.pending_responses.push(b"\x1b[0n".to_vec());
            }
            // Primary Device Attributes (`ESC [ c` / `ESC [ 0 c`).
            (None, 'c', 0) => {
                self.pending_responses.push(b"\x1b[?62;c".to_vec());
            }
            _ => {}
        }
    }
}

pub struct ScreenBuffer {
    parser: vt100::Parser<TitleCallbacks>,
    scrollback_limit: usize,
    scrollback_offset: usize,
}

impl ScreenBuffer {
    pub fn new(cols: u16, rows: u16, scrollback_limit: usize) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        let parser = vt100::Parser::new_with_callbacks(
            rows,
            cols,
            scrollback_limit,
            TitleCallbacks::default(),
        );
        Self {
            parser,
            scrollback_limit,
            scrollback_offset: 0,
        }
    }

    pub fn with_default_scrollback(cols: u16, rows: u16) -> Self {
        Self::new(cols, rows, DEFAULT_SCROLLBACK_LINES)
    }

    pub fn process(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.parser.process(bytes);
    }

    /// Drains any terminal query responses (e.g., DSR cursor position reports `\x1b[row;colR`)
    /// generated during [`Self::process`] that should be written back to the PTY input stream.
    pub fn drain_responses(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.parser.callbacks_mut().pending_responses)
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        self.parser.screen_mut().set_size(rows, cols);
        let offset = self.scrollback_offset;
        self.parser.screen_mut().set_scrollback(offset);
        self.scrollback_offset = self.parser.screen().scrollback();
    }

    pub fn clear(&mut self) {
        let (rows, cols) = self.parser.screen().size();
        let existing_title = self.title();
        let mut callbacks = TitleCallbacks::default();
        callbacks.title = existing_title;
        self.parser =
            vt100::Parser::new_with_callbacks(rows, cols, self.scrollback_limit, callbacks);
        self.scrollback_offset = 0;
    }

    pub fn size(&self) -> (u16, u16) {
        let (rows, cols) = self.parser.screen().size();
        (cols, rows)
    }

    pub fn title(&self) -> Option<String> {
        let cb = self.parser.callbacks();
        cb.title.clone().or_else(|| cb.icon_name.clone())
    }

    pub fn scrollback_offset(&self) -> usize {
        self.scrollback_offset
    }

    pub fn set_scrollback(&mut self, offset: usize) -> usize {
        self.parser.screen_mut().set_scrollback(offset);
        let clamped = self.parser.screen().scrollback();
        self.scrollback_offset = clamped;
        clamped
    }

    pub fn scrollback_len(&mut self) -> usize {
        let prev = self.parser.screen().scrollback();
        self.parser.screen_mut().set_scrollback(usize::MAX);
        let max_len = self.parser.screen().scrollback();
        self.parser.screen_mut().set_scrollback(prev);
        max_len
    }

    /// Captures a styled snapshot of the terminal viewport.
    /// When `scroll_offset_override` is `Some(offset)`, captures at that offset without
    /// permanently altering the session's stored scrollback offset.
    pub fn snapshot(
        &mut self,
        scroll_offset_override: Option<usize>,
        sequence: u64,
    ) -> TerminalScreenSnapshot {
        let saved_offset = self.scrollback_offset;
        let scrollback_len = self.scrollback_len();
        let requested_offset = scroll_offset_override.unwrap_or(saved_offset);

        self.parser.screen_mut().set_scrollback(requested_offset);
        let actual_offset = self.parser.screen().scrollback();

        let screen = self.parser.screen();
        let (rows, cols) = screen.size();
        let (cursor_row, cursor_col) = screen.cursor_position();
        let cursor_visible = !screen.hide_cursor() && actual_offset == 0;
        let alternate_screen = screen.alternate_screen();

        let mut lines = Vec::with_capacity(usize::from(rows));
        let mut plain_lines = Vec::with_capacity(usize::from(rows));

        for row in 0..rows {
            let mut row_cells = Vec::with_capacity(usize::from(cols));
            let mut plain = String::with_capacity(usize::from(cols));
            for col in 0..cols {
                let cell = screen.cell(row, col);
                let term_cell = match cell {
                    Some(c) => {
                        let ch = if c.is_wide_continuation() {
                            ' '
                        } else {
                            c.contents().chars().next().unwrap_or(' ')
                        };
                        plain.push(ch);
                        TermCell {
                            ch,
                            fg: map_color(c.fgcolor()),
                            bg: map_color(c.bgcolor()),
                            bold: c.bold(),
                            italic: c.italic(),
                            underline: c.underline(),
                            inverse: c.inverse(),
                        }
                    }
                    None => {
                        plain.push(' ');
                        TermCell::default()
                    }
                };
                row_cells.push(term_cell);
            }
            plain_lines.push(plain.trim_end().to_string());
            lines.push(row_cells);
        }

        let title = self.title();

        // Restore stored scrollback offset if this was an ad-hoc override read.
        if scroll_offset_override.is_some() {
            self.parser.screen_mut().set_scrollback(saved_offset);
        } else {
            self.scrollback_offset = actual_offset;
        }

        TerminalScreenSnapshot {
            cols,
            rows,
            cursor_row,
            cursor_col,
            cursor_visible,
            alternate_screen,
            scrollback_offset: actual_offset,
            lines,
            plain_lines,
            scrollback_len,
            title,
            sequence,
        }
    }
}

fn map_color(color: vt100::Color) -> TermColor {
    match color {
        vt100::Color::Default => TermColor::Default,
        vt100::Color::Idx(idx) => TermColor::Indexed(idx),
        vt100::Color::Rgb(r, g, b) => TermColor::Rgb(r, g, b),
    }
}
