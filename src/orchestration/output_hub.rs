use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use serde::{Deserialize, Serialize};

use crate::orchestration::ids::{ThreadID, TurnItemID};
use crate::orchestration::pubsub::Subscription;

pub const DEFAULT_COMMAND_OUTPUT_MAX_BYTES: usize = 128 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CommandOutputMode {
    Replace,
    Append,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandOutputFrame {
    pub mode: CommandOutputMode,
    pub data: String,
    pub running: bool,
    pub truncated: bool,
}

struct OutputEntry {
    data: String,
    running: bool,
    truncated: bool,
    next_id: AtomicU64,
    subscribers: Arc<Mutex<Vec<(u64, mpsc::Sender<CommandOutputFrame>)>>>,
}

impl OutputEntry {
    fn new() -> Self {
        Self {
            data: String::new(),
            running: true,
            truncated: false,
            next_id: AtomicU64::new(1),
            subscribers: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn snapshot(&self) -> CommandOutputFrame {
        CommandOutputFrame {
            mode: CommandOutputMode::Replace,
            data: self.data.clone(),
            running: self.running,
            truncated: self.truncated,
        }
    }

    fn publish(&self, frame: CommandOutputFrame) {
        let mut subs = self.subscribers.lock().unwrap_or_else(|e| e.into_inner());
        subs.retain(|(_, tx)| tx.send(frame.clone()).is_ok());
    }

    fn subscribe(&self) -> Subscription<CommandOutputFrame> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        if !self.data.is_empty() || !self.running {
            let _ = tx.send(self.snapshot());
        }
        {
            let mut subs = self.subscribers.lock().unwrap_or_else(|e| e.into_inner());
            subs.push((id, tx));
        }
        let subs_arc = Arc::clone(&self.subscribers);
        Subscription::new(
            id,
            rx,
            Box::new(move || {
                let mut subs = subs_arc.lock().unwrap_or_else(|e| e.into_inner());
                subs.retain(|(sub_id, _)| *sub_id != id);
            }),
        )
    }
}

/// Unpersisted bounded tail stream for live expanded command/tool output rows.
pub struct CommandOutputHub {
    max_bytes_per_item: usize,
    entries: Arc<Mutex<HashMap<(ThreadID, TurnItemID), OutputEntry>>>,
}

impl Default for CommandOutputHub {
    fn default() -> Self {
        Self::new(DEFAULT_COMMAND_OUTPUT_MAX_BYTES)
    }
}

impl CommandOutputHub {
    pub fn new(max_bytes_per_item: usize) -> Self {
        let cap = if max_bytes_per_item == 0 {
            DEFAULT_COMMAND_OUTPUT_MAX_BYTES
        } else {
            max_bytes_per_item
        };
        Self {
            max_bytes_per_item: cap,
            entries: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn append(&self, thread_id: &str, item_id: &str, chunk: &str) {
        if chunk.is_empty() {
            return;
        }
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let entry = guard
            .entry((thread_id.to_string(), item_id.to_string()))
            .or_insert_with(OutputEntry::new);
        entry.running = true;
        entry.data.push_str(chunk);

        let frame = if entry.data.len() > self.max_bytes_per_item {
            let excess = entry.data.len() - self.max_bytes_per_item;
            let mut cut = excess;
            while cut < entry.data.len() && !entry.data.is_char_boundary(cut) {
                cut += 1;
            }
            entry.data.drain(..cut);
            entry.truncated = true;
            CommandOutputFrame {
                mode: CommandOutputMode::Replace,
                data: entry.data.clone(),
                running: true,
                truncated: true,
            }
        } else {
            CommandOutputFrame {
                mode: CommandOutputMode::Append,
                data: chunk.to_string(),
                running: true,
                truncated: entry.truncated,
            }
        };
        entry.publish(frame);
    }

    pub fn finish(&self, thread_id: &str, item_id: &str) {
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let entry = guard
            .entry((thread_id.to_string(), item_id.to_string()))
            .or_insert_with(OutputEntry::new);
        if !entry.running {
            return;
        }
        entry.running = false;
        entry.publish(CommandOutputFrame {
            mode: CommandOutputMode::Append,
            data: String::new(),
            running: false,
            truncated: entry.truncated,
        });
    }

    pub fn snapshot(&self, thread_id: &str, item_id: &str) -> Option<CommandOutputFrame> {
        let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .get(&(thread_id.to_string(), item_id.to_string()))
            .map(OutputEntry::snapshot)
    }

    pub fn subscribe(&self, thread_id: &str, item_id: &str) -> Subscription<CommandOutputFrame> {
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let entry = guard
            .entry((thread_id.to_string(), item_id.to_string()))
            .or_insert_with(OutputEntry::new);
        entry.subscribe()
    }

    pub fn clear_thread(&self, thread_id: &str) {
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|(tid, _), _| tid != thread_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_subscriber_receives_initial_replace_snapshot_without_duplicating_existing() {
        let hub = CommandOutputHub::new(1024);
        let early = hub.subscribe("t1", "item-1");
        hub.append("t1", "item-1", "hello ");
        assert_eq!(early.drain().len(), 1);

        // Late subscriber receives an immediate Replace snapshot containing prior output.
        let late = hub.subscribe("t1", "item-1");
        assert!(early.drain().is_empty(), "existing subscriber must not get duplicate");
        let initial = late.drain();
        assert_eq!(initial.len(), 1);
        assert_eq!(initial[0].mode, CommandOutputMode::Replace);
        assert_eq!(initial[0].data, "hello ");
        assert!(initial[0].running);

        hub.append("t1", "item-1", "world");
        hub.finish("t1", "item-1");
        let tail = late.drain();
        assert_eq!(tail.len(), 2);
        assert_eq!(tail[0].data, "world");
        assert!(!tail[1].running);
    }
}
