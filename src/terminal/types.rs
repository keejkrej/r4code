use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;

pub const DEFAULT_COLS: u16 = 120;
pub const DEFAULT_ROWS: u16 = 30;
pub const DEFAULT_SCROLLBACK_LINES: usize = 5_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalError {
    NotFound {
        thread_id: String,
        terminal_id: String,
    },
    InvalidCwd(String),
    SpawnFailed(String),
    Io(String),
    Closed {
        thread_id: String,
        terminal_id: String,
    },
    InvalidDimensions {
        cols: u16,
        rows: u16,
    },
}

impl fmt::Display for TerminalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TerminalError::NotFound {
                thread_id,
                terminal_id,
            } => write!(f, "terminal session not found: ({thread_id}, {terminal_id})"),
            TerminalError::InvalidCwd(msg) => write!(f, "invalid terminal cwd: {msg}"),
            TerminalError::SpawnFailed(msg) => write!(f, "failed to spawn terminal: {msg}"),
            TerminalError::Io(msg) => write!(f, "terminal I/O error: {msg}"),
            TerminalError::Closed {
                thread_id,
                terminal_id,
            } => write!(f, "terminal session closed: ({thread_id}, {terminal_id})"),
            TerminalError::InvalidDimensions { cols, rows } => {
                write!(f, "invalid terminal dimensions: {cols}x{rows}")
            }
        }
    }
}

impl std::error::Error for TerminalError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TerminalStatus {
    Starting,
    Running,
    Exited,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSummary {
    pub thread_id: String,
    pub terminal_id: String,
    pub cwd: String,
    pub label: String,
    pub status: TerminalStatus,
    pub pid: Option<u32>,
    pub exit_code: Option<i32>,
    pub has_running_subprocess: bool,
    pub cols: u16,
    pub rows: u16,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TermColor {
    #[default]
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TermCell {
    pub ch: char,
    pub fg: TermColor,
    pub bg: TermColor,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}

impl Default for TermCell {
    fn default() -> Self {
        Self {
            ch: ' ',
            fg: TermColor::Default,
            bg: TermColor::Default,
            bold: false,
            italic: false,
            underline: false,
            inverse: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalScreenSnapshot {
    pub cols: u16,
    pub rows: u16,
    pub cursor_row: u16,
    pub cursor_col: u16,
    pub cursor_visible: bool,
    pub alternate_screen: bool,
    pub scrollback_offset: usize,
    pub lines: Vec<Vec<TermCell>>,
    pub plain_lines: Vec<String>,
    pub scrollback_len: usize,
    pub title: Option<String>,
    pub sequence: u64,
}

#[derive(Debug, Clone)]
pub enum TerminalEvent {
    Output {
        thread_id: String,
        terminal_id: String,
        sequence: u64,
    },
    MetadataChanged(TerminalSummary),
    Closed {
        thread_id: String,
        terminal_id: String,
    },
}

#[derive(Debug, Clone)]
pub struct OpenTerminalInput {
    pub thread_id: String,
    pub terminal_id: String,
    pub cwd: PathBuf,
    pub cols: u16,
    pub rows: u16,
    pub shell: Option<String>,
    pub env: Vec<(String, String)>,
    pub initial_command: Option<String>,
}

impl Default for OpenTerminalInput {
    fn default() -> Self {
        Self {
            thread_id: String::new(),
            terminal_id: "term-1".to_string(),
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            cols: DEFAULT_COLS,
            rows: DEFAULT_ROWS,
            shell: None,
            env: Vec::new(),
            initial_command: None,
        }
    }
}

pub use crate::orchestration::pubsub::{BroadcastBus, Subscription};
