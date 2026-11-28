use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::orchestration::types::Attachment;
use crate::workspace::files::detect_mime;
use crate::workspace::types::WorkspaceError;

static ATT_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Manages `~/.r4code/attachments/<id>-<sanitized_name>` blobs for composer image/file attachments.
#[derive(Debug, Clone)]
pub struct AttachmentStore {
    root: PathBuf,
}

impl AttachmentStore {
    /// Returns the default attachment storage root (`$R4CODE_HOME/attachments` or `~/.r4code/attachments`).
    pub fn default_root() -> PathBuf {
        if let Ok(home) = std::env::var("R4CODE_HOME")
            && !home.trim().is_empty()
        {
            return PathBuf::from(home).join("attachments");
        }
        if let Some(home) = dirs::home_dir() {
            return home.join(".r4code").join("attachments");
        }
        std::env::temp_dir().join("r4code").join("attachments")
    }

    pub fn new(root: PathBuf) -> Result<Self, WorkspaceError> {
        fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn save_bytes(
        &self,
        name: &str,
        mime_type: &str,
        bytes: &[u8],
    ) -> Result<Attachment, WorkspaceError> {
        fs::create_dir_all(&self.root)?;

        let id = generate_attachment_id();
        let sanitized = sanitize_filename(name);
        let file_name = format!("{id}-{sanitized}");
        let dest_path = self.root.join(&file_name);

        fs::write(&dest_path, bytes)?;

        let effective_mime = if mime_type.trim().is_empty() {
            detect_mime(Path::new(&sanitized), bytes).0
        } else {
            mime_type.trim().to_string()
        };

        let attachment_type = if effective_mime.starts_with("image/") {
            "image".to_string()
        } else {
            "file".to_string()
        };

        Ok(Attachment {
            attachment_type,
            id,
            name: if name.trim().is_empty() {
                sanitized
            } else {
                name.to_string()
            },
            mime_type: effective_mime,
            size_bytes: bytes.len() as i64,
            path: dest_path.to_string_lossy().into_owned(),
        })
    }

    pub fn import_file(&self, source_path: &Path) -> Result<Attachment, WorkspaceError> {
        if !source_path.is_file() {
            return Err(WorkspaceError::NotFound(source_path.display().to_string()));
        }
        let bytes = fs::read(source_path)?;
        let name = source_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "attachment".to_string());
        let (mime_type, _) = detect_mime(source_path, &bytes);
        self.save_bytes(&name, &mime_type, &bytes)
    }

    pub fn resolve_path(&self, attachment_id: &str) -> Option<PathBuf> {
        if !is_safe_id(attachment_id) {
            return None;
        }
        let prefix = format!("{attachment_id}-");
        let entries = fs::read_dir(&self.root).ok()?;
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let name = file_name.to_string_lossy();
            if name == attachment_id || name.starts_with(&prefix) {
                let path = entry.path();
                if path.is_file() {
                    return Some(path);
                }
            }
        }
        None
    }

    pub fn read_bytes(&self, attachment_id: &str) -> Result<Vec<u8>, WorkspaceError> {
        let path = self
            .resolve_path(attachment_id)
            .ok_or_else(|| WorkspaceError::NotFound(attachment_id.to_string()))?;
        Ok(fs::read(path)?)
    }

    pub fn delete(&self, attachment_id: &str) -> Result<(), WorkspaceError> {
        if !is_safe_id(attachment_id) {
            return Err(WorkspaceError::InvalidInput(format!(
                "invalid attachment id '{attachment_id}'"
            )));
        }
        if let Some(path) = self.resolve_path(attachment_id) {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    /// Removes attachment files older than `max_age`, returning the count of removed files.
    pub fn cleanup_older_than(&self, max_age: Duration) -> Result<usize, WorkspaceError> {
        if !self.root.exists() {
            return Ok(0);
        }
        let now = SystemTime::now();
        let mut removed = 0usize;
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if let Ok(meta) = entry.metadata()
                && let Ok(modified) = meta.modified()
                && let Ok(age) = now.duration_since(modified)
                && age >= max_age
                && fs::remove_file(&path).is_ok()
            {
                removed += 1;
            }
        }
        Ok(removed)
    }
}

fn generate_attachment_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = ATT_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut rand_bytes = [0u8; 6];
    let _ = getrandom::fill(&mut rand_bytes);
    format!("att_{millis:x}_{seq:x}_{}", hex::encode(rand_bytes))
}

fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && !id.contains('/')
        && !id.contains('\\')
        && !id.contains("..")
        && !id.contains('\0')
}

fn sanitize_filename(name: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("attachment");

    let mut out = String::with_capacity(base.len().min(80));
    for ch in base.chars() {
        if out.len() >= 80 {
            break;
        }
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
            out.push(ch);
        } else if ch.is_whitespace() {
            out.push('_');
        } else {
            out.push('_');
        }
    }

    let trimmed = out.trim_matches('.');
    if trimmed.is_empty() {
        "attachment".to_string()
    } else {
        trimmed.to_string()
    }
}
