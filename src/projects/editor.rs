//! Cross-platform external editor, file explorer, and terminal detection + launching.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::projects::ProjectError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EditorKind {
    Cursor,
    VsCode,
    Zed,
    Windsurf,
    IntelliJ,
    Finder,
    Terminal,
    Custom,
}

impl EditorKind {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Cursor => "Cursor",
            Self::VsCode => "VS Code",
            Self::Zed => "Zed",
            Self::Windsurf => "Windsurf",
            Self::IntelliJ => "IntelliJ IDEA",
            Self::Finder => {
                if cfg!(windows) {
                    "File Explorer"
                } else if cfg!(target_os = "macos") {
                    "Finder"
                } else {
                    "File Manager"
                }
            }
            Self::Terminal => "Terminal",
            Self::Custom => "Custom",
        }
    }

    fn cli_candidates(self) -> &'static [&'static str] {
        match self {
            Self::Cursor => &["cursor"],
            Self::VsCode => &["code", "code-insiders"],
            Self::Zed => &["zed", "zeditor"],
            Self::Windsurf => &["windsurf"],
            Self::IntelliJ => &["idea", "idea64"],
            Self::Finder | Self::Terminal | Self::Custom => &[],
        }
    }
}

fn resolve_on_path(binary: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    #[cfg(windows)]
    let exts: Vec<String> = env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string())
        .split(';')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect();

    for dir in env::split_paths(&path_var) {
        let direct = dir.join(binary);
        if direct.is_file() {
            return Some(direct);
        }
        #[cfg(windows)]
        {
            for ext in &exts {
                let candidate = dir.join(format!("{binary}{ext}"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn find_editor_binary(editor: EditorKind) -> Option<PathBuf> {
    for bin in editor.cli_candidates() {
        if let Some(found) = resolve_on_path(bin) {
            return Some(found);
        }
    }

    #[cfg(windows)]
    {
        if let Some(local_app_data) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            let candidates: &[&str] = match editor {
                EditorKind::Cursor => &["Programs\\cursor\\Cursor.exe"],
                EditorKind::VsCode => &["Programs\\Microsoft VS Code\\Code.exe"],
                EditorKind::Zed => &["Programs\\Zed\\Zed.exe"],
                EditorKind::Windsurf => &["Programs\\Windsurf\\Windsurf.exe"],
                EditorKind::IntelliJ => &[],
                _ => &[],
            };
            for rel in candidates {
                let path = local_app_data.join(rel);
                if path.is_file() {
                    return Some(path);
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let app_paths: &[&str] = match editor {
            EditorKind::Cursor => &["/Applications/Cursor.app"],
            EditorKind::VsCode => &["/Applications/Visual Studio Code.app"],
            EditorKind::Zed => &["/Applications/Zed.app"],
            EditorKind::Windsurf => &["/Applications/Windsurf.app"],
            EditorKind::IntelliJ => &["/Applications/IntelliJ IDEA.app"],
            _ => &[],
        };
        for app in app_paths {
            let p = Path::new(app);
            if p.exists() {
                return Some(p.to_path_buf());
            }
        }
    }

    None
}

/// Detects editors installed on the current host (always includes `Finder` and `Terminal`).
pub fn detect_installed_editors() -> Vec<EditorKind> {
    let mut detected = Vec::new();
    for kind in [
        EditorKind::Cursor,
        EditorKind::VsCode,
        EditorKind::Zed,
        EditorKind::Windsurf,
        EditorKind::IntelliJ,
    ] {
        if find_editor_binary(kind).is_some() {
            detected.push(kind);
        }
    }
    detected.push(EditorKind::Finder);
    detected.push(EditorKind::Terminal);
    detected
}

/// Opens a file or workspace directory in the specified editor, optionally jumping to `line`.
pub fn open_in_editor(
    editor: EditorKind,
    path: &Path,
    line: Option<u32>,
    custom_cmd: Option<&str>,
) -> Result<(), ProjectError> {
    let path_str = path.to_string_lossy().to_string();

    match editor {
        EditorKind::Finder => {
            let target = if path.is_file() {
                path.parent().unwrap_or(path)
            } else {
                path
            };
            open::that(target)
                .map_err(|err| ProjectError::EditorUnavailable(format!("failed to open file manager: {err}")))
        }
        EditorKind::Terminal => open_system_terminal(path),
        EditorKind::Custom => {
            let template = custom_cmd
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    ProjectError::EditorUnavailable("custom editor command is empty".into())
                })?;
            let rendered = template
                .replace("{path}", &path_str)
                .replace("{line}", &line.unwrap_or(1).to_string());
            spawn_detached_shell(&rendered)
        }
        EditorKind::Cursor | EditorKind::VsCode | EditorKind::Windsurf => {
            let bin = find_editor_binary(editor).ok_or_else(|| {
                ProjectError::EditorUnavailable(format!("{} not found", editor.display_name()))
            })?;
            let args: Vec<String> = match line {
                Some(ln) => vec!["--goto".to_string(), format!("{path_str}:{ln}")],
                None => vec![path_str],
            };
            spawn_editor_binary(&bin, &args)
        }
        EditorKind::Zed => {
            let bin = find_editor_binary(editor)
                .ok_or_else(|| ProjectError::EditorUnavailable("Zed not found".into()))?;
            let target = match line {
                Some(ln) => format!("{path_str}:{ln}"),
                None => path_str,
            };
            spawn_editor_binary(&bin, &[target])
        }
        EditorKind::IntelliJ => {
            let bin = find_editor_binary(editor)
                .ok_or_else(|| ProjectError::EditorUnavailable("IntelliJ IDEA not found".into()))?;
            let mut args = Vec::new();
            if let Some(ln) = line {
                args.push("--line".to_string());
                args.push(ln.to_string());
            }
            args.push(path_str);
            spawn_editor_binary(&bin, &args)
        }
    }
}

fn spawn_editor_binary(bin: &Path, args: &[String]) -> Result<(), ProjectError> {
    #[cfg(target_os = "macos")]
    if bin.extension().and_then(|e| e.to_str()) == Some("app") || bin.is_dir() {
        let mut cmd = Command::new("open");
        cmd.arg("-a").arg(bin);
        if !args.is_empty() {
            cmd.arg("--args").args(args);
        }
        return cmd
            .spawn()
            .map(|_| ())
            .map_err(|err| ProjectError::EditorUnavailable(err.to_string()));
    }

    let mut cmd = Command::new(bin);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if bin
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
        {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|err| ProjectError::EditorUnavailable(err.to_string()))
}

fn open_system_terminal(path: &Path) -> Result<(), ProjectError> {
    let dir = if path.is_file() {
        path.parent().unwrap_or(path)
    } else {
        path
    };

    #[cfg(windows)]
    {
        if let Some(wt) = resolve_on_path("wt") {
            return Command::new(wt)
                .args(["-d", &dir.to_string_lossy()])
                .spawn()
                .map(|_| ())
                .map_err(|err| ProjectError::EditorUnavailable(err.to_string()));
        }
        Command::new("cmd")
            .args(["/C", "start", "powershell"])
            .current_dir(dir)
            .spawn()
            .map(|_| ())
            .map_err(|err| ProjectError::EditorUnavailable(err.to_string()))
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["-a", "Terminal", &dir.to_string_lossy()])
            .spawn()
            .map(|_| ())
            .map_err(|err| ProjectError::EditorUnavailable(err.to_string()))
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for term in ["x-terminal-emulator", "gnome-terminal", "konsole", "xterm"] {
            if let Some(bin) = resolve_on_path(term) {
                return Command::new(bin)
                    .current_dir(dir)
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| ProjectError::EditorUnavailable(err.to_string()));
            }
        }
        Err(ProjectError::EditorUnavailable(
            "no system terminal found".into(),
        ))
    }
}

fn spawn_detached_shell(rendered: &str) -> Result<(), ProjectError> {
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", rendered]);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = Command::new("sh");
        c.args(["-c", rendered]);
        c
    };
    cmd.spawn()
        .map(|_| ())
        .map_err(|err| ProjectError::EditorUnavailable(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_installed_editors_always_includes_finder_and_terminal() {
        let editors = detect_installed_editors();
        assert!(editors.contains(&EditorKind::Finder));
        assert!(editors.contains(&EditorKind::Terminal));
    }

    #[test]
    fn custom_editor_rejects_empty_command() {
        let err = open_in_editor(EditorKind::Custom, Path::new("."), None, Some("   ")).unwrap_err();
        assert!(matches!(err, ProjectError::EditorUnavailable(_)));
    }
}
