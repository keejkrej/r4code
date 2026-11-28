use crate::terminal::session::TerminalSession;
use crate::terminal::types::{
    BroadcastBus, OpenTerminalInput, Subscription, TerminalError, TerminalEvent,
    TerminalScreenSnapshot, TerminalSummary,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

type SessionKey = (String, String);

pub struct TerminalManager {
    sessions: Mutex<HashMap<SessionKey, Arc<TerminalSession>>>,
    hub: Arc<BroadcastBus<TerminalEvent>>,
}

impl Default for TerminalManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TerminalManager {
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            hub: Arc::new(BroadcastBus::new()),
        }
    }

    pub fn open(&self, input: OpenTerminalInput) -> Result<TerminalSummary, TerminalError> {
        let key = (input.thread_id.clone(), input.terminal_id.clone());

        // If an active session with the same key already exists, reuse it (resizing if requested).
        let existing = {
            let guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            guard.get(&key).cloned()
        };
        if let Some(session) = existing {
            if session.is_running() {
                let summary = session.summary();
                if input.cols > 0
                    && input.rows > 0
                    && (summary.cols != input.cols || summary.rows != input.rows)
                {
                    let _ = session.resize(input.cols, input.rows);
                }
                return Ok(session.summary());
            } else {
                session.close();
            }
        }

        let session = Arc::new(TerminalSession::spawn(input, Arc::clone(&self.hub))?);
        let summary = session.summary();
        let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = guard.insert(key, session) {
            prev.close();
        }
        Ok(summary)
    }

    pub fn write(
        &self,
        thread_id: &str,
        terminal_id: &str,
        bytes: &[u8],
    ) -> Result<(), TerminalError> {
        let session = self.get_session(thread_id, terminal_id)?;
        session.write(bytes)
    }

    /// Alias for [`Self::write`].
    pub fn write_input(
        &self,
        thread_id: &str,
        terminal_id: &str,
        bytes: &[u8],
    ) -> Result<(), TerminalError> {
        self.write(thread_id, terminal_id, bytes)
    }

    pub fn resize(
        &self,
        thread_id: &str,
        terminal_id: &str,
        cols: u16,
        rows: u16,
    ) -> Result<(), TerminalError> {
        let session = self.get_session(thread_id, terminal_id)?;
        session.resize(cols, rows)
    }

    pub fn clear(&self, thread_id: &str, terminal_id: &str) -> Result<(), TerminalError> {
        let session = self.get_session(thread_id, terminal_id)?;
        session.clear();
        Ok(())
    }

    pub fn set_scrollback(
        &self,
        thread_id: &str,
        terminal_id: &str,
        offset: usize,
    ) -> Result<usize, TerminalError> {
        let session = self.get_session(thread_id, terminal_id)?;
        Ok(session.set_scrollback(offset))
    }

    pub fn close(&self, thread_id: &str, terminal_id: &str) -> Result<(), TerminalError> {
        let removed = {
            let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            guard.remove(&(thread_id.to_string(), terminal_id.to_string()))
        };
        let Some(session) = removed else {
            return Err(TerminalError::NotFound {
                thread_id: thread_id.to_string(),
                terminal_id: terminal_id.to_string(),
            });
        };
        session.close();
        Ok(())
    }

    pub fn close_thread(&self, thread_id: &str) {
        let to_close: Vec<Arc<TerminalSession>> = {
            let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            let keys: Vec<SessionKey> = guard
                .keys()
                .filter(|(tid, _)| tid == thread_id)
                .cloned()
                .collect();
            keys.into_iter()
                .filter_map(|k| guard.remove(&k))
                .collect()
        };
        for session in to_close {
            session.close();
        }
    }

    pub fn close_all(&self) {
        let to_close: Vec<Arc<TerminalSession>> = {
            let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            guard.drain().map(|(_, s)| s).collect()
        };
        for session in to_close {
            session.close();
        }
    }

    pub fn list(&self, thread_id: Option<&str>) -> Vec<TerminalSummary> {
        let sessions: Vec<Arc<TerminalSession>> = {
            let guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .iter()
                .filter(|((tid, _), _)| thread_id.is_none_or(|filter| tid == filter))
                .map(|(_, s)| Arc::clone(s))
                .collect()
        };
        let mut summaries: Vec<TerminalSummary> = sessions.into_iter().map(|s| s.summary()).collect();
        summaries.sort_by(|a, b| {
            a.thread_id
                .cmp(&b.thread_id)
                .then_with(|| a.terminal_id.cmp(&b.terminal_id))
        });
        summaries
    }

    /// Alias for [`Self::list`].
    pub fn list_sessions(&self, thread_id: Option<&str>) -> Vec<TerminalSummary> {
        self.list(thread_id)
    }

    pub fn get(&self, thread_id: &str, terminal_id: &str) -> Option<TerminalSummary> {
        self.get_session(thread_id, terminal_id)
            .ok()
            .map(|s| s.summary())
    }

    pub fn screen(
        &self,
        thread_id: &str,
        terminal_id: &str,
        scroll_offset: usize,
    ) -> Result<TerminalScreenSnapshot, TerminalError> {
        let session = self.get_session(thread_id, terminal_id)?;
        Ok(session.snapshot(Some(scroll_offset)))
    }

    /// Returns a screen snapshot using the session's current scrollback offset.
    pub fn snapshot(
        &self,
        thread_id: &str,
        terminal_id: &str,
    ) -> Result<TerminalScreenSnapshot, TerminalError> {
        let session = self.get_session(thread_id, terminal_id)?;
        Ok(session.snapshot(None))
    }

    pub fn subscribe(&self) -> Subscription<TerminalEvent> {
        self.hub.subscribe()
    }

    fn get_session(
        &self,
        thread_id: &str,
        terminal_id: &str,
    ) -> Result<Arc<TerminalSession>, TerminalError> {
        let guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .get(&(thread_id.to_string(), terminal_id.to_string()))
            .cloned()
            .ok_or_else(|| TerminalError::NotFound {
                thread_id: thread_id.to_string(),
                terminal_id: terminal_id.to_string(),
            })
    }
}

impl Drop for TerminalManager {
    fn drop(&mut self) {
        self.close_all();
    }
}
