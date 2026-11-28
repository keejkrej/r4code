//! Keybindings catalog, shortcut parser, `when`-clause AST evaluator, and overlay store.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

use crate::config::{ConfigError, atomic_write_json, read_json_if_exists};

const MAX_KEYBINDINGS_COUNT: usize = 256;
const MAX_WHEN_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeybindingRule {
    pub key: String,
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParsedShortcut {
    pub key: String,
    pub mod_key: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
}

impl ParsedShortcut {
    /// Normalizes `mod_key` into platform-specific `meta` (macOS) or `ctrl` (Windows/Linux).
    pub fn normalized(&self, is_mac: bool) -> Self {
        Self {
            key: self.key.clone(),
            mod_key: false,
            ctrl: self.ctrl || (self.mod_key && !is_mac),
            alt: self.alt,
            shift: self.shift,
            meta: self.meta || (self.mod_key && is_mac),
        }
    }

    pub fn matches(&self, other: &Self, is_mac: bool) -> bool {
        self.normalized(is_mac) == other.normalized(is_mac)
    }

    pub fn format_label(&self, is_mac: bool) -> String {
        let norm = self.normalized(is_mac);
        let mut parts: Vec<String> = Vec::new();
        if norm.ctrl {
            parts.push(if is_mac { "\u{2303}".into() } else { "Ctrl".into() });
        }
        if norm.alt {
            parts.push(if is_mac { "\u{2325}".into() } else { "Alt".into() });
        }
        if norm.shift {
            parts.push(if is_mac { "\u{21e7}".into() } else { "Shift".into() });
        }
        if norm.meta {
            parts.push(if is_mac { "\u{2318}".into() } else { "Meta".into() });
        }
        parts.push(format_key_display(&norm.key));
        if is_mac {
            parts.join("")
        } else {
            parts.join("+")
        }
    }
}

fn format_key_display(key: &str) -> String {
    match key {
        " " => "Space".into(),
        "escape" => "Esc".into(),
        "arrowup" => "Up".into(),
        "arrowdown" => "Down".into(),
        "arrowleft" => "Left".into(),
        "arrowright" => "Right".into(),
        "pageup" => "PageUp".into(),
        "pagedown" => "PageDown".into(),
        s if s.len() == 1 => s.to_uppercase(),
        s => {
            let mut chars = s.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        }
    }
}

fn normalize_key_token(token: &str) -> String {
    match token {
        "space" => " ".into(),
        "esc" => "escape".into(),
        "up" => "arrowup".into(),
        "down" => "arrowdown".into(),
        "left" => "arrowleft".into(),
        "right" => "arrowright".into(),
        other => other.to_string(),
    }
}

/// Parses a shortcut chord string such as `"mod+shift+b"`, `"mod++"`.
pub fn parse_shortcut(raw: &str) -> Option<ParsedShortcut> {
    let mut tokens: Vec<&str> = raw.split('+').map(str::trim).collect();
    let mut trailing_empty = 0usize;
    while matches!(tokens.last(), Some(&"")) {
        trailing_empty += 1;
        tokens.pop();
    }
    if trailing_empty == 2 {
        tokens.push("+");
    } else if trailing_empty != 0 {
        return None;
    }
    if tokens.is_empty() || tokens.iter().any(|t| t.is_empty()) {
        return None;
    }

    let mut key: Option<String> = None;
    let mut mod_key = false;
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut meta = false;

    for raw_tok in tokens {
        let tok = raw_tok.to_ascii_lowercase();
        match tok.as_str() {
            "mod" => mod_key = true,
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            "cmd" | "meta" | "super" => meta = true,
            other => {
                if key.is_some() {
                    return None;
                }
                key = Some(normalize_key_token(other));
            }
        }
    }

    Some(ParsedShortcut {
        key: key?,
        mod_key,
        ctrl,
        alt,
        shift,
        meta,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhenExpr {
    Ident(String),
    Not(Box<WhenExpr>),
    And(Box<WhenExpr>, Box<WhenExpr>),
    Or(Box<WhenExpr>, Box<WhenExpr>),
    Eq(String, String),
    Ne(String, String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Ident(String),
    StringLit(String),
    Not,
    And,
    Or,
    Eq,
    Ne,
    LParen,
    RParen,
}

fn tokenize_when(expr: &str) -> Option<Vec<Token>> {
    let bytes = expr.as_bytes();
    let mut i = 0usize;
    let mut out = Vec::new();
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if expr[i..].starts_with("&&") {
            out.push(Token::And);
            i += 2;
            continue;
        }
        if expr[i..].starts_with("||") {
            out.push(Token::Or);
            i += 2;
            continue;
        }
        if expr[i..].starts_with("==") {
            out.push(Token::Eq);
            i += 2;
            continue;
        }
        if expr[i..].starts_with("!=") {
            out.push(Token::Ne);
            i += 2;
            continue;
        }
        match ch {
            '!' => {
                out.push(Token::Not);
                i += 1;
            }
            '(' => {
                out.push(Token::LParen);
                i += 1;
            }
            ')' => {
                out.push(Token::RParen);
                i += 1;
            }
            '\'' | '"' => {
                let quote = ch;
                i += 1;
                let start = i;
                while i < bytes.len() && bytes[i] as char != quote {
                    i += 1;
                }
                if i >= bytes.len() {
                    return None;
                }
                out.push(Token::StringLit(expr[start..i].to_string()));
                i += 1;
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                let start = i;
                while i < bytes.len() {
                    let b = bytes[i] as char;
                    if b.is_ascii_alphanumeric() || matches!(b, '_' | '.' | '-') {
                        i += 1;
                    } else {
                        break;
                    }
                }
                out.push(Token::Ident(expr[start..i].to_string()));
            }
            _ => return None,
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

struct WhenParser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> WhenParser<'a> {
    fn parse_or(&mut self, depth: usize) -> Option<WhenExpr> {
        if depth > MAX_WHEN_DEPTH {
            return None;
        }
        let mut left = self.parse_and(depth + 1)?;
        while matches!(self.tokens.get(self.pos), Some(Token::Or)) {
            self.pos += 1;
            let right = self.parse_and(depth + 1)?;
            left = WhenExpr::Or(Box::new(left), Box::new(right));
        }
        Some(left)
    }

    fn parse_and(&mut self, depth: usize) -> Option<WhenExpr> {
        if depth > MAX_WHEN_DEPTH {
            return None;
        }
        let mut left = self.parse_unary(depth + 1)?;
        while matches!(self.tokens.get(self.pos), Some(Token::And)) {
            self.pos += 1;
            let right = self.parse_unary(depth + 1)?;
            left = WhenExpr::And(Box::new(left), Box::new(right));
        }
        Some(left)
    }

    fn parse_unary(&mut self, depth: usize) -> Option<WhenExpr> {
        if depth > MAX_WHEN_DEPTH {
            return None;
        }
        let mut not_count = 0usize;
        while matches!(self.tokens.get(self.pos), Some(Token::Not)) {
            self.pos += 1;
            not_count += 1;
            if not_count > MAX_WHEN_DEPTH {
                return None;
            }
        }
        let mut node = self.parse_primary(depth + 1)?;
        for _ in 0..not_count {
            node = WhenExpr::Not(Box::new(node));
        }
        Some(node)
    }

    fn parse_primary(&mut self, depth: usize) -> Option<WhenExpr> {
        if depth > MAX_WHEN_DEPTH {
            return None;
        }
        match self.tokens.get(self.pos)? {
            Token::Ident(name) => {
                let name = name.clone();
                self.pos += 1;
                match self.tokens.get(self.pos) {
                    Some(Token::Eq) => {
                        self.pos += 1;
                        let rhs = self.take_value()?;
                        Some(WhenExpr::Eq(name, rhs))
                    }
                    Some(Token::Ne) => {
                        self.pos += 1;
                        let rhs = self.take_value()?;
                        Some(WhenExpr::Ne(name, rhs))
                    }
                    _ => Some(WhenExpr::Ident(name)),
                }
            }
            Token::LParen => {
                self.pos += 1;
                let expr = self.parse_or(depth + 1)?;
                if !matches!(self.tokens.get(self.pos), Some(Token::RParen)) {
                    return None;
                }
                self.pos += 1;
                Some(expr)
            }
            _ => None,
        }
    }

    fn take_value(&mut self) -> Option<String> {
        match self.tokens.get(self.pos)? {
            Token::StringLit(s) | Token::Ident(s) => {
                let val = s.clone();
                self.pos += 1;
                Some(val)
            }
            _ => None,
        }
    }
}

/// Parses a `when` clause boolean expression (`!`, `&&`, `||`, `==`, `!=`, parentheses).
pub fn parse_when(expr: &str) -> Option<WhenExpr> {
    let tokens = tokenize_when(expr)?;
    let mut parser = WhenParser {
        tokens: &tokens,
        pos: 0,
    };
    let ast = parser.parse_or(0)?;
    if parser.pos != tokens.len() {
        return None;
    }
    Some(ast)
}

/// Evaluates a `WhenExpr` against a set of truthy boolean context keys.
pub fn eval_when(expr: &WhenExpr, active_contexts: &HashSet<String>) -> bool {
    eval_when_with_values(expr, active_contexts, &HashMap::new())
}

/// Evaluates a `WhenExpr` against both boolean context flags and string context values.
pub fn eval_when_with_values(
    expr: &WhenExpr,
    active_contexts: &HashSet<String>,
    values: &HashMap<String, String>,
) -> bool {
    match expr {
        WhenExpr::Ident(name) => match name.as_str() {
            "true" => true,
            "false" => false,
            _ => {
                active_contexts.contains(name)
                    || values
                        .get(name)
                        .is_some_and(|v| !v.is_empty() && v != "false")
            }
        },
        WhenExpr::Not(inner) => !eval_when_with_values(inner, active_contexts, values),
        WhenExpr::And(l, r) => {
            eval_when_with_values(l, active_contexts, values)
                && eval_when_with_values(r, active_contexts, values)
        }
        WhenExpr::Or(l, r) => {
            eval_when_with_values(l, active_contexts, values)
                || eval_when_with_values(r, active_contexts, values)
        }
        WhenExpr::Eq(key, expected) => match values.get(key) {
            Some(actual) => actual == expected,
            None => match expected.as_str() {
                "true" => active_contexts.contains(key),
                "false" => !active_contexts.contains(key),
                _ => false,
            },
        },
        WhenExpr::Ne(key, expected) => !eval_when_with_values(
            &WhenExpr::Eq(key.clone(), expected.clone()),
            active_contexts,
            values,
        ),
    }
}

pub struct KeybindingsStore {
    path: Option<PathBuf>,
    custom_rules: RwLock<Vec<KeybindingRule>>,
}

fn rule(key: &str, command: &str, when: Option<&str>) -> KeybindingRule {
    KeybindingRule {
        key: key.to_string(),
        command: command.to_string(),
        when: when.map(str::to_string),
    }
}

impl KeybindingsStore {
    /// Returns the complete default keybindings table matching `t3code` / `docs/parity-spec.md`.
    pub fn default_rules() -> Vec<KeybindingRule> {
        let mut rules = vec![
            rule("mod+b", "sidebar.toggle", None),
            rule("f6", "workspace.focusNext", None),
            rule("shift+f6", "workspace.focusPrevious", None),
            rule("mod+f6", "workspace.focusNext", None),
            rule("mod+shift+f6", "workspace.focusPrevious", None),
            rule("mod+[", "navigation.back", Some("!terminalFocus")),
            rule("mod+]", "navigation.forward", Some("!terminalFocus")),
            rule("mod+j", "terminal.toggle", None),
            rule("mod+alt+b", "rightPanel.toggle", None),
            rule("mod+alt+e", "rightPanel.toggleMaximized", None),
            rule("mod+shift+b", "threadPanel.toggle", Some("!terminalFocus")),
            rule(
                "mod+t",
                "rightPanel.new",
                Some("rightPanelOpen && !terminalFocus"),
            ),
            rule("mod+d", "terminal.split", Some("terminalFocus")),
            rule(
                "mod+shift+d",
                "terminal.splitVertical",
                Some("terminalFocus"),
            ),
            rule("mod+shift+d", "composer.dictation", Some("!terminalFocus")),
            rule("mod+n", "terminal.new", Some("terminalFocus")),
            rule("mod+w", "terminal.close", Some("terminalFocus")),
            rule(
                "ctrl+alt+[",
                "terminal.previous",
                Some("terminalFocus && !isMac"),
            ),
            rule(
                "ctrl+alt+]",
                "terminal.next",
                Some("terminalFocus && !isMac"),
            ),
            rule(
                "cmd+shift+[",
                "terminal.previous",
                Some("terminalFocus && isMac"),
            ),
            rule(
                "cmd+shift+]",
                "terminal.next",
                Some("terminalFocus && isMac"),
            ),
            rule("mod+w", "rightPanel.close", Some("!terminalFocus")),
            rule("mod+shift+t", "view.reopenClosed", None),
            rule("mod+d", "diff.toggle", Some("!terminalFocus")),
            rule("mod+shift+j", "preview.toggle", None),
            rule("mod+r", "preview.refresh", Some("previewFocus")),
            rule("mod+l", "preview.focusUrl", Some("previewFocus")),
            rule("mod+=", "preview.zoomIn", Some("previewFocus")),
            rule("mod++", "preview.zoomIn", Some("previewFocus")),
            rule("mod+-", "preview.zoomOut", Some("previewFocus")),
            rule("mod+0", "preview.resetZoom", Some("previewFocus")),
            rule("mod+f", "preview.find", Some("previewFocus")),
            rule("mod+k", "commandPalette.toggle", Some("!terminalFocus")),
            rule("mod+p", "filePicker.toggle", Some("!terminalFocus")),
            rule("mod+shift+f", "projectSearch.toggle", Some("!terminalFocus")),
            rule("mod+u", "usage.open", Some("!terminalFocus")),
            rule("mod+alt+a", "theme.select", Some("!terminalFocus")),
            rule("mod+alt+shift+a", "appearance.cycle", Some("!terminalFocus")),
            rule("mod+alt+shift+t", "themeEditor.toggle", None),
            rule("mod+s", "composer.stash", Some("!terminalFocus")),
            rule(
                "mod+shift+enter",
                "thread.steerQueuedMessage",
                Some("!terminalFocus"),
            ),
            rule(
                "alt+arrowup",
                "thread.editQueuedMessage",
                Some("composerFocus"),
            ),
            rule(
                "mod+enter",
                "composer.sendAlternate",
                Some("composerFocus && turnRunning"),
            ),
            rule(
                "mod+enter",
                "composer.sendBackground",
                Some("composerFocus && draftThreadRoute"),
            ),
            rule(
                "mod+alt+enter",
                "composer.sendBackground",
                Some("composerFocus && draftThreadRoute"),
            ),
            rule(
                "mod+alt+enter",
                "composer.sendAndNewThread",
                Some("composerFocus && !draftThreadRoute"),
            ),
            rule("mod+n", "chat.new", Some("!terminalFocus")),
            rule("mod+shift+o", "chat.new", Some("!terminalFocus")),
            rule("mod+shift+n", "chat.newLocal", Some("!terminalFocus")),
            rule(
                "mod+alt+n",
                "chat.newWithoutProject",
                Some("!terminalFocus"),
            ),
            rule(
                "mod+f",
                "chat.find",
                Some("!terminalFocus && !previewFocus"),
            ),
            rule("mod+shift+m", "modelPicker.toggle", Some("!terminalFocus")),
            rule("mod+shift+h", "composer.host", Some("!terminalFocus")),
            rule("mod+shift+e", "composer.effort", Some("!terminalFocus")),
            rule("mod+shift+a", "composer.mode", Some("!terminalFocus")),
            rule("mod+shift+x", "composer.workspace", Some("!terminalFocus")),
            rule("mod+shift+g", "composer.branch", Some("!terminalFocus")),
            rule(
                "mod+shift+l",
                "composer.previousWorktree",
                Some("!terminalFocus"),
            ),
            rule(
                "mod+shift+k",
                "pullRequest.copyNumber",
                Some("!terminalFocus"),
            ),
            rule(
                "mod+shift+arrowup",
                "modelPicker.previousProvider",
                Some("modelPickerOpen"),
            ),
            rule(
                "mod+shift+arrowdown",
                "modelPicker.nextProvider",
                Some("modelPickerOpen"),
            ),
            rule("mod+o", "editor.openFavorite", None),
            rule("mod+shift+[", "thread.previous", None),
            rule("mod+shift+]", "thread.next", None),
            rule(
                "mod+shift+c",
                "thread.copyReference",
                Some("!terminalFocus"),
            ),
            rule("mod+shift+s", "thread.settle", Some("!terminalFocus")),
            rule("mod+shift+p", "thread.pin", Some("!terminalFocus")),
            rule(
                "mod+z",
                "thread.undo",
                Some("!terminalFocus && !editableFocus"),
            ),
            rule("c", "usage.cost", Some("usagePageOpen")),
            rule("t", "usage.tokens", Some("usagePageOpen")),
            rule("l", "usage.limits", Some("usagePageOpen")),
            rule("mod+shift+1", "usage.period.day", Some("usagePageOpen")),
            rule("mod+shift+2", "usage.period.week", Some("usagePageOpen")),
            rule("mod+shift+3", "usage.period.month", Some("usagePageOpen")),
            rule("mod+shift+4", "usage.period.quarter", Some("usagePageOpen")),
        ];

        for i in 1..=9 {
            rules.push(rule(
                &format!("mod+{i}"),
                &format!("thread.jump.{i}"),
                Some("!modelPickerOpen && isDesktop"),
            ));
        }
        for i in 1..=9 {
            rules.push(rule(
                &format!("mod+{i}"),
                &format!("modelPicker.jump.{i}"),
                Some("modelPickerOpen && isDesktop"),
            ));
        }
        rules
    }

    /// Opens or initializes a custom keybindings overlay file (`keybindings.json`).
    pub fn open(path: &Path) -> Result<Self, ConfigError> {
        let custom = read_json_if_exists::<Vec<KeybindingRule>>(path)?.unwrap_or_default();
        Ok(Self {
            path: Some(path.to_path_buf()),
            custom_rules: RwLock::new(custom),
        })
    }

    pub fn in_memory(custom_rules: Vec<KeybindingRule>) -> Self {
        Self {
            path: None,
            custom_rules: RwLock::new(custom_rules),
        }
    }

    pub fn custom_rules(&self) -> Vec<KeybindingRule> {
        self.custom_rules
            .read()
            .expect("keybindings lock poisoned")
            .clone()
    }

    /// Returns merged rules (defaults overridden per-command by custom rules), parsed into ASTs.
    pub fn resolved(&self) -> Vec<(ParsedShortcut, String, Option<WhenExpr>)> {
        let custom = self.custom_rules();
        let overridden: HashSet<&str> = custom.iter().map(|r| r.command.as_str()).collect();
        let mut merged: Vec<KeybindingRule> = Self::default_rules()
            .into_iter()
            .filter(|r| !overridden.contains(r.command.as_str()))
            .collect();
        merged.extend(custom);
        if merged.len() > MAX_KEYBINDINGS_COUNT {
            merged = merged.split_off(merged.len() - MAX_KEYBINDINGS_COUNT);
        }

        let mut compiled = Vec::with_capacity(merged.len());
        for rule in merged {
            let Some(shortcut) = parse_shortcut(&rule.key) else {
                continue;
            };
            let when = match rule.when {
                Some(raw) => match parse_when(&raw) {
                    Some(ast) => Some(ast),
                    None => continue,
                },
                None => None,
            };
            compiled.push((shortcut, rule.command, when));
        }
        compiled
    }

    pub fn upsert(&self, rule: KeybindingRule) -> Result<(), ConfigError> {
        if parse_shortcut(&rule.key).is_none() {
            return Err(ConfigError::Invalid(format!(
                "invalid shortcut key: {}",
                rule.key
            )));
        }
        if let Some(when) = &rule.when
            && parse_when(when).is_none()
        {
            return Err(ConfigError::Invalid(format!("invalid when clause: {when}")));
        }

        let mut guard = self
            .custom_rules
            .write()
            .expect("keybindings lock poisoned");
        let mut next = guard.clone();
        if let Some(existing) = next.iter_mut().find(|r| r.command == rule.command) {
            *existing = rule;
        } else {
            next.push(rule);
        }
        if let Some(path) = &self.path {
            atomic_write_json(path, &next)?;
        }
        *guard = next;
        Ok(())
    }

    pub fn remove(&self, command: &str, key: &str) -> Result<(), ConfigError> {
        let mut guard = self
            .custom_rules
            .write()
            .expect("keybindings lock poisoned");
        let mut next = guard.clone();
        next.retain(|r| !(r.command == command && r.key.eq_ignore_ascii_case(key)));
        if let Some(path) = &self.path {
            atomic_write_json(path, &next)?;
        }
        *guard = next;
        Ok(())
    }

    pub fn reset_defaults(&self) -> Result<(), ConfigError> {
        let mut guard = self
            .custom_rules
            .write()
            .expect("keybindings lock poisoned");
        let next = Vec::new();
        if let Some(path) = &self.path {
            atomic_write_json(path, &next)?;
        }
        *guard = next;
        Ok(())
    }

    /// Matches a pressed shortcut against resolved rules using the current host platform.
    pub fn match_event(
        &self,
        shortcut: &ParsedShortcut,
        active_contexts: &HashSet<String>,
    ) -> Option<String> {
        self.match_event_for_platform(shortcut, active_contexts, cfg!(target_os = "macos"))
    }

    /// Matches a pressed shortcut with an explicit `is_mac` flag and optional string context values.
    pub fn match_event_for_platform(
        &self,
        shortcut: &ParsedShortcut,
        active_contexts: &HashSet<String>,
        is_mac: bool,
    ) -> Option<String> {
        self.match_event_with_values(shortcut, active_contexts, &HashMap::new(), is_mac)
    }

    pub fn match_event_with_values(
        &self,
        shortcut: &ParsedShortcut,
        active_contexts: &HashSet<String>,
        values: &HashMap<String, String>,
        is_mac: bool,
    ) -> Option<String> {
        let mut contexts = active_contexts.clone();
        if is_mac {
            contexts.insert("isMac".to_string());
        } else {
            contexts.remove("isMac");
        }
        let resolved = self.resolved();
        for (rule_shortcut, command, when) in resolved.into_iter().rev() {
            if let Some(ast) = &when
                && !eval_when_with_values(ast, &contexts, values)
            {
                continue;
            }
            if rule_shortcut.matches(shortcut, is_mac) {
                return Some(command);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn default_rules_all_parse_cleanly() {
        let defaults = KeybindingsStore::default_rules();
        let store = KeybindingsStore::in_memory(Vec::new());
        let resolved = store.resolved();
        assert_eq!(resolved.len(), defaults.len());
        assert!(resolved.len() >= 70);
    }

    #[test]
    fn parse_and_format_shortcuts_cross_platform() {
        let sc = parse_shortcut("mod+shift+b").unwrap();
        assert_eq!(sc.format_label(false), "Ctrl+Shift+B");
        assert_eq!(sc.format_label(true), "\u{21e7}\u{2318}B");

        let plus = parse_shortcut("mod++").unwrap();
        assert_eq!(plus.key, "+");
        assert!(plus.mod_key);
    }

    #[test]
    fn when_clause_ast_evaluates_boolean_and_equality_ops() {
        let ast = parse_when("!terminalFocus && (composerFocus || route == 'chat') && mode != 'readonly'")
            .unwrap();
        let mut ctx = HashSet::new();
        let mut vals = HashMap::new();
        vals.insert("route".into(), "chat".into());
        vals.insert("mode".into(), "edit".into());
        assert!(eval_when_with_values(&ast, &ctx, &vals));

        ctx.insert("terminalFocus".into());
        assert!(!eval_when_with_values(&ast, &ctx, &vals));

        ctx.remove("terminalFocus");
        vals.insert("mode".into(), "readonly".into());
        assert!(!eval_when_with_values(&ast, &ctx, &vals));
    }

    #[test]
    fn keybindings_overlay_persists_and_overrides_defaults() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("keybindings.json");
        let store = KeybindingsStore::open(&path).unwrap();

        let ctrl_k = parse_shortcut("ctrl+k").unwrap();
        let ctx = HashSet::new();
        assert_eq!(
            store.match_event_for_platform(&ctrl_k, &ctx, false),
            Some("commandPalette.toggle".into())
        );

        // Terminal focus switches mod+d from diff.toggle to terminal.split
        let ctrl_d = parse_shortcut("ctrl+d").unwrap();
        assert_eq!(
            store.match_event_for_platform(&ctrl_d, &ctx, false),
            Some("diff.toggle".into())
        );
        let mut term_ctx = HashSet::new();
        term_ctx.insert("terminalFocus".into());
        assert_eq!(
            store.match_event_for_platform(&ctrl_d, &term_ctx, false),
            Some("terminal.split".into())
        );

        // Custom override persists to disk
        store
            .upsert(KeybindingRule {
                key: "mod+shift+p".into(),
                command: "commandPalette.toggle".into(),
                when: None,
            })
            .unwrap();

        let reopened = KeybindingsStore::open(&path).unwrap();
        let ctrl_shift_p = parse_shortcut("ctrl+shift+p").unwrap();
        assert_eq!(
            reopened.match_event_for_platform(&ctrl_shift_p, &ctx, false),
            Some("commandPalette.toggle".into())
        );
        // Old default mod+k was overridden for commandPalette.toggle
        assert_eq!(reopened.match_event_for_platform(&ctrl_k, &ctx, false), None);
    }
}
