//! Persisted desktop UI layout, open tabs, drafts, stashed prompts, and navigation history.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

use crate::config::{ConfigError, atomic_write_json, read_json_if_exists};

const MAX_RECENT_PROJECTS: usize = 32;
const MAX_NAV_HISTORY: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RightPanelTabKind {
    Diff,
    Files,
    File,
    Preview,
    Terminal,
    PullRequest,
    Issue,
    Thread,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedRightPanelTab {
    pub id: String,
    pub kind: RightPanelTabKind,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reveal_line: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NavigationEntry {
    pub route: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
}

fn default_true() -> bool {
    true
}
fn default_sidebar_width() -> f32 {
    256.0
}
fn default_right_panel_width() -> f32 {
    540.0
}
fn default_terminal_height() -> f32 {
    260.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedAppState {
    #[serde(default)]
    pub active_environment_id: Option<String>,
    #[serde(default)]
    pub active_project_id: Option<String>,
    #[serde(default)]
    pub active_thread_id: Option<String>,
    #[serde(default = "default_true")]
    pub sidebar_open: bool,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: f32,
    #[serde(default)]
    pub right_panel_open: bool,
    #[serde(default = "default_right_panel_width")]
    pub right_panel_width: f32,
    #[serde(default)]
    pub right_panel_maximized: bool,
    #[serde(default = "default_true")]
    pub thread_details_open: bool,
    #[serde(default)]
    pub terminal_drawer_open: bool,
    #[serde(default = "default_terminal_height")]
    pub terminal_drawer_height: f32,
    #[serde(default)]
    pub recent_project_ids: Vec<String>,
    #[serde(default)]
    pub collapsed_project_ids: Vec<String>,
    #[serde(default)]
    pub open_right_panel_tabs: BTreeMap<String, Vec<PersistedRightPanelTab>>,
    #[serde(default)]
    pub active_right_panel_tab: BTreeMap<String, String>,
    #[serde(default)]
    pub composer_drafts: BTreeMap<String, String>,
    #[serde(default)]
    pub stashed_prompts: BTreeMap<String, String>,
    #[serde(default)]
    pub navigation_history: Vec<NavigationEntry>,
    #[serde(default)]
    pub navigation_index: usize,
}

impl Default for PersistedAppState {
    fn default() -> Self {
        Self {
            active_environment_id: Some("local".to_string()),
            active_project_id: None,
            active_thread_id: None,
            sidebar_open: true,
            sidebar_width: default_sidebar_width(),
            right_panel_open: false,
            right_panel_width: default_right_panel_width(),
            right_panel_maximized: false,
            thread_details_open: true,
            terminal_drawer_open: false,
            terminal_drawer_height: default_terminal_height(),
            recent_project_ids: Vec::new(),
            collapsed_project_ids: Vec::new(),
            open_right_panel_tabs: BTreeMap::new(),
            active_right_panel_tab: BTreeMap::new(),
            composer_drafts: BTreeMap::new(),
            stashed_prompts: BTreeMap::new(),
            navigation_history: Vec::new(),
            navigation_index: 0,
        }
    }
}

impl PersistedAppState {
    pub fn normalize(&mut self) {
        if !self.sidebar_width.is_finite() {
            self.sidebar_width = default_sidebar_width();
        }
        self.sidebar_width = self.sidebar_width.clamp(208.0, 960.0);

        if !self.right_panel_width.is_finite() {
            self.right_panel_width = default_right_panel_width();
        }
        self.right_panel_width = self.right_panel_width.clamp(360.0, 1600.0);

        if !self.terminal_drawer_height.is_finite() {
            self.terminal_drawer_height = default_terminal_height();
        }
        self.terminal_drawer_height = self.terminal_drawer_height.clamp(180.0, 1200.0);

        if self.navigation_history.is_empty() {
            self.navigation_index = 0;
        } else if self.navigation_index >= self.navigation_history.len() {
            self.navigation_index = self.navigation_history.len() - 1;
        }
    }
}

pub struct AppStateStore {
    path: Option<PathBuf>,
    state: RwLock<PersistedAppState>,
}

impl AppStateStore {
    pub fn open(path: &Path) -> Result<Self, ConfigError> {
        let mut state = read_json_if_exists::<PersistedAppState>(path)?.unwrap_or_default();
        state.normalize();
        Ok(Self {
            path: Some(path.to_path_buf()),
            state: RwLock::new(state),
        })
    }

    pub fn in_memory(mut initial: PersistedAppState) -> Self {
        initial.normalize();
        Self {
            path: None,
            state: RwLock::new(initial),
        }
    }

    pub fn get(&self) -> PersistedAppState {
        self.state.read().expect("app_state lock poisoned").clone()
    }

    pub fn update<F: FnOnce(&mut PersistedAppState)>(
        &self,
        f: F,
    ) -> Result<PersistedAppState, ConfigError> {
        let mut guard = self.state.write().expect("app_state lock poisoned");
        let mut next = guard.clone();
        f(&mut next);
        next.normalize();
        if let Some(path) = &self.path {
            atomic_write_json(path, &next)?;
        }
        *guard = next.clone();
        Ok(next)
    }

    pub fn push_recent_project(&self, project_id: &str) -> Result<PersistedAppState, ConfigError> {
        self.update(|s| {
            s.recent_project_ids.retain(|id| id != project_id);
            s.recent_project_ids.insert(0, project_id.to_string());
            s.recent_project_ids.truncate(MAX_RECENT_PROJECTS);
        })
    }

    pub fn set_draft(&self, thread_key: &str, text: &str) -> Result<(), ConfigError> {
        self.update(|s| {
            if text.is_empty() {
                s.composer_drafts.remove(thread_key);
            } else {
                s.composer_drafts
                    .insert(thread_key.to_string(), text.to_string());
            }
        })?;
        Ok(())
    }

    pub fn stash_prompt(&self, thread_key: &str, text: &str) -> Result<(), ConfigError> {
        self.update(|s| {
            if text.is_empty() {
                s.stashed_prompts.remove(thread_key);
            } else {
                s.stashed_prompts
                    .insert(thread_key.to_string(), text.to_string());
            }
        })?;
        Ok(())
    }

    pub fn pop_stashed_prompt(&self, thread_key: &str) -> Result<Option<String>, ConfigError> {
        let mut popped = None;
        self.update(|s| {
            popped = s.stashed_prompts.remove(thread_key);
        })?;
        Ok(popped)
    }

    pub fn push_navigation(&self, entry: NavigationEntry) -> Result<PersistedAppState, ConfigError> {
        self.update(|s| {
            if s.navigation_history.get(s.navigation_index) == Some(&entry) {
                return;
            }
            if !s.navigation_history.is_empty() {
                s.navigation_history.truncate(s.navigation_index + 1);
            }
            s.navigation_history.push(entry);
            if s.navigation_history.len() > MAX_NAV_HISTORY {
                let overflow = s.navigation_history.len() - MAX_NAV_HISTORY;
                s.navigation_history.drain(0..overflow);
            }
            s.navigation_index = s.navigation_history.len().saturating_sub(1);
        })
    }

    pub fn navigate_back(&self) -> Result<Option<NavigationEntry>, ConfigError> {
        let mut target = None;
        self.update(|s| {
            if s.navigation_index > 0 {
                s.navigation_index -= 1;
                target = s.navigation_history.get(s.navigation_index).cloned();
            }
        })?;
        Ok(target)
    }

    pub fn navigate_forward(&self) -> Result<Option<NavigationEntry>, ConfigError> {
        let mut target = None;
        self.update(|s| {
            if s.navigation_index + 1 < s.navigation_history.len() {
                s.navigation_index += 1;
                target = s.navigation_history.get(s.navigation_index).cloned();
            }
        })?;
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn app_state_persists_layout_drafts_stash_and_navigation() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("app-state.json");
        let store = AppStateStore::open(&path).unwrap();

        store
            .update(|s| {
                s.sidebar_width = 100.0; // clamped to 208
                s.right_panel_open = true;
                s.right_panel_width = 620.0;
                s.terminal_drawer_open = true;
                s.terminal_drawer_height = 310.0;
            })
            .unwrap();
        store.push_recent_project("proj-a").unwrap();
        store.push_recent_project("proj-b").unwrap();
        store.push_recent_project("proj-a").unwrap();
        store.set_draft("thread-1", "unfinished prompt").unwrap();
        store.stash_prompt("thread-1", "stashed idea").unwrap();

        let nav1 = NavigationEntry {
            route: "/thread/1".into(),
            project_id: Some("proj-a".into()),
            thread_id: Some("thread-1".into()),
        };
        let nav2 = NavigationEntry {
            route: "/thread/2".into(),
            project_id: Some("proj-b".into()),
            thread_id: Some("thread-2".into()),
        };
        store.push_navigation(nav1.clone()).unwrap();
        store.push_navigation(nav2.clone()).unwrap();
        assert_eq!(store.navigate_back().unwrap(), Some(nav1.clone()));
        assert_eq!(store.navigate_forward().unwrap(), Some(nav2));

        let reopened = AppStateStore::open(&path).unwrap();
        let state = reopened.get();
        assert_eq!(state.sidebar_width, 208.0);
        assert_eq!(state.right_panel_width, 620.0);
        assert_eq!(state.recent_project_ids, vec!["proj-a", "proj-b"]);
        assert_eq!(
            state.composer_drafts.get("thread-1").map(String::as_str),
            Some("unfinished prompt")
        );
        assert_eq!(
            reopened.pop_stashed_prompt("thread-1").unwrap().as_deref(),
            Some("stashed idea")
        );
        assert!(reopened.get().stashed_prompts.is_empty());
    }
}
