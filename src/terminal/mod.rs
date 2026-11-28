//! Multi-session interactive PTY and VT screen buffer manager.

pub mod manager;
pub mod screen;
pub mod session;
pub mod types;

#[cfg(test)]
mod tests;

pub use manager::TerminalManager;
pub use screen::ScreenBuffer;
pub use session::TerminalSession;
pub use types::{
    DEFAULT_COLS, DEFAULT_ROWS, DEFAULT_SCROLLBACK_LINES, OpenTerminalInput, Subscription,
    TermCell, TermColor, TerminalError, TerminalEvent, TerminalScreenSnapshot, TerminalStatus,
    TerminalSummary,
};
