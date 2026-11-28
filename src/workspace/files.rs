use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::workspace::tree::resolve_safe_path;
use crate::workspace::types::{FilePreviewKind, FileReadResult, WorkspaceError};

pub const DEFAULT_MAX_READ_BYTES: usize = 2 * 1024 * 1024;
const MIME_SNIFF_BYTES: usize = 8192;
static TMP_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Detects MIME type and preview kind from file extension and leading header bytes.
pub fn detect_mime(path: &Path, header: &[u8]) -> (String, FilePreviewKind) {
    // 1. Magic byte detection for common binary/image formats.
    if header.len() >= 8 && &header[..8] == b"\x89PNG\r\n\x1a\n" {
        return ("image/png".to_string(), FilePreviewKind::Image);
    }
    if header.len() >= 3 && header[0] == 0xFF && header[1] == 0xD8 && header[2] == 0xFF {
        return ("image/jpeg".to_string(), FilePreviewKind::Image);
    }
    if header.len() >= 6 && (&header[..6] == b"GIF87a" || &header[..6] == b"GIF89a") {
        return ("image/gif".to_string(), FilePreviewKind::Image);
    }
    if header.len() >= 12 && &header[..4] == b"RIFF" && &header[8..12] == b"WEBP" {
        return ("image/webp".to_string(), FilePreviewKind::Image);
    }
    if header.len() >= 2 && &header[..2] == b"BM" {
        return ("image/bmp".to_string(), FilePreviewKind::Image);
    }
    if header.len() >= 4 && &header[..4] == b"%PDF" {
        return ("application/pdf".to_string(), FilePreviewKind::Binary);
    }
    if header.len() >= 4 && &header[..4] == b"PK\x03\x04" {
        return ("application/zip".to_string(), FilePreviewKind::Binary);
    }
    if header.len() >= 2 && header[0] == 0x1F && header[1] == 0x8B {
        return ("application/gzip".to_string(), FilePreviewKind::Binary);
    }
    if header.len() >= 4 && &header[..4] == b"\x00asm" {
        return ("application/wasm".to_string(), FilePreviewKind::Binary);
    }

    // 2. Extension-based detection.
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());

    if let Some(ref ext) = ext {
        match ext.as_str() {
            "md" | "markdown" | "mdx" => {
                return ("text/markdown".to_string(), FilePreviewKind::Markdown);
            }
            "png" => return ("image/png".to_string(), FilePreviewKind::Image),
            "jpg" | "jpeg" => return ("image/jpeg".to_string(), FilePreviewKind::Image),
            "gif" => return ("image/gif".to_string(), FilePreviewKind::Image),
            "webp" => return ("image/webp".to_string(), FilePreviewKind::Image),
            "bmp" => return ("image/bmp".to_string(), FilePreviewKind::Image),
            "ico" => return ("image/x-icon".to_string(), FilePreviewKind::Image),
            "avif" => return ("image/avif".to_string(), FilePreviewKind::Image),
            "svg" => return ("image/svg+xml".to_string(), FilePreviewKind::Image),
            "pdf" => return ("application/pdf".to_string(), FilePreviewKind::Binary),
            "zip" => return ("application/zip".to_string(), FilePreviewKind::Binary),
            "gz" | "tgz" => return ("application/gzip".to_string(), FilePreviewKind::Binary),
            "tar" => return ("application/x-tar".to_string(), FilePreviewKind::Binary),
            "wasm" => return ("application/wasm".to_string(), FilePreviewKind::Binary),
            "exe" | "dll" | "so" | "dylib" | "o" | "a" | "lib" | "bin" | "sqlite" | "db" => {
                return ("application/octet-stream".to_string(), FilePreviewKind::Binary);
            }
            "mp3" => return ("audio/mpeg".to_string(), FilePreviewKind::Binary),
            "wav" => return ("audio/wav".to_string(), FilePreviewKind::Binary),
            "mp4" => return ("video/mp4".to_string(), FilePreviewKind::Binary),
            "webm" => return ("video/webm".to_string(), FilePreviewKind::Binary),
            "woff" => return ("font/woff".to_string(), FilePreviewKind::Binary),
            "woff2" => return ("font/woff2".to_string(), FilePreviewKind::Binary),
            "ttf" => return ("font/ttf".to_string(), FilePreviewKind::Binary),
            "json" | "jsonc" => return ("application/json".to_string(), FilePreviewKind::Text),
            "toml" => return ("application/toml".to_string(), FilePreviewKind::Text),
            "yaml" | "yml" => return ("application/yaml".to_string(), FilePreviewKind::Text),
            "xml" => return ("application/xml".to_string(), FilePreviewKind::Text),
            "html" | "htm" => return ("text/html".to_string(), FilePreviewKind::Text),
            "css" => return ("text/css".to_string(), FilePreviewKind::Text),
            "scss" | "sass" => return ("text/x-scss".to_string(), FilePreviewKind::Text),
            "rs" => return ("text/x-rust".to_string(), FilePreviewKind::Text),
            "ts" | "mts" | "cts" => return ("text/typescript".to_string(), FilePreviewKind::Text),
            "tsx" => return ("text/tsx".to_string(), FilePreviewKind::Text),
            "js" | "mjs" | "cjs" => return ("text/javascript".to_string(), FilePreviewKind::Text),
            "jsx" => return ("text/jsx".to_string(), FilePreviewKind::Text),
            "py" => return ("text/x-python".to_string(), FilePreviewKind::Text),
            "go" => return ("text/x-go".to_string(), FilePreviewKind::Text),
            "c" | "h" => return ("text/x-c".to_string(), FilePreviewKind::Text),
            "cc" | "cpp" | "cxx" | "hpp" | "hxx" => {
                return ("text/x-c++".to_string(), FilePreviewKind::Text);
            }
            "java" => return ("text/x-java".to_string(), FilePreviewKind::Text),
            "kt" | "kts" => return ("text/x-kotlin".to_string(), FilePreviewKind::Text),
            "swift" => return ("text/x-swift".to_string(), FilePreviewKind::Text),
            "rb" => return ("text/x-ruby".to_string(), FilePreviewKind::Text),
            "php" => return ("text/x-php".to_string(), FilePreviewKind::Text),
            "cs" => return ("text/x-csharp".to_string(), FilePreviewKind::Text),
            "sh" | "bash" | "zsh" => return ("text/x-shellscript".to_string(), FilePreviewKind::Text),
            "ps1" => return ("text/x-powershell".to_string(), FilePreviewKind::Text),
            "sql" => return ("application/sql".to_string(), FilePreviewKind::Text),
            "csv" => return ("text/csv".to_string(), FilePreviewKind::Text),
            "txt" | "log" | "env" | "gitignore" | "ini" | "cfg" | "conf" | "lock" => {
                return ("text/plain".to_string(), FilePreviewKind::Text);
            }
            _ => {}
        }
    }

    // 3. Content-based binary sniffing fallback.
    if is_likely_binary(header) {
        ("application/octet-stream".to_string(), FilePreviewKind::Binary)
    } else {
        ("text/plain".to_string(), FilePreviewKind::Text)
    }
}

/// Detects a canonical language identifier from a file path for syntax highlighting.
pub fn detect_language(path: &Path) -> Option<&'static str> {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        match name {
            "Dockerfile" => return Some("dockerfile"),
            "Makefile" | "GNUmakefile" => return Some("makefile"),
            "Cargo.toml" | "Cargo.lock" => return Some("toml"),
            "CMakeLists.txt" => return Some("cmake"),
            _ => {}
        }
    }

    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "rs" => Some("rust"),
        "ts" | "mts" | "cts" => Some("typescript"),
        "tsx" => Some("tsx"),
        "js" | "mjs" | "cjs" => Some("javascript"),
        "jsx" => Some("jsx"),
        "py" => Some("python"),
        "go" => Some("go"),
        "c" | "h" => Some("c"),
        "cc" | "cpp" | "cxx" | "hpp" | "hxx" => Some("cpp"),
        "java" => Some("java"),
        "kt" | "kts" => Some("kotlin"),
        "swift" => Some("swift"),
        "rb" => Some("ruby"),
        "php" => Some("php"),
        "cs" => Some("csharp"),
        "json" | "jsonc" => Some("json"),
        "toml" => Some("toml"),
        "yaml" | "yml" => Some("yaml"),
        "xml" | "svg" => Some("xml"),
        "html" | "htm" => Some("html"),
        "css" => Some("css"),
        "scss" | "sass" => Some("scss"),
        "md" | "markdown" | "mdx" => Some("markdown"),
        "sh" | "bash" | "zsh" => Some("bash"),
        "ps1" => Some("powershell"),
        "sql" => Some("sql"),
        "diff" | "patch" => Some("diff"),
        _ => None,
    }
}

fn is_likely_binary(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    if bytes.contains(&0) {
        return true;
    }
    let sample = &bytes[..bytes.len().min(MIME_SNIFF_BYTES)];
    let suspicious = sample
        .iter()
        .filter(|&&b| b < 0x09 || (b > 0x0D && b < 0x20 && b != 0x1B))
        .count();
    suspicious * 10 > sample.len()
}

pub(crate) fn read_file(
    cwd: &Path,
    rel_path: &str,
    max_bytes: usize,
) -> Result<FileReadResult, WorkspaceError> {
    let (_, full_path, norm_rel) = resolve_safe_path(cwd, rel_path, true)?;
    let meta = fs::metadata(&full_path)?;
    if meta.is_dir() {
        return Err(WorkspaceError::InvalidInput(format!(
            "'{norm_rel}' is a directory"
        )));
    }

    let size_bytes = meta.len();
    let cap = if max_bytes == 0 {
        DEFAULT_MAX_READ_BYTES
    } else {
        max_bytes
    };

    let mut file = File::open(&full_path)?;
    let read_limit = cap.saturating_add(1).min(usize::MAX);
    let mut buf = Vec::with_capacity(read_limit.min(size_bytes as usize).min(64 * 1024));
    file.by_ref()
        .take(read_limit as u64)
        .read_to_end(&mut buf)?;

    let truncated = buf.len() > cap;
    if truncated {
        buf.truncate(cap);
    }

    let header = &buf[..buf.len().min(MIME_SNIFF_BYTES)];
    let (mime_type, preview_kind) = detect_mime(&full_path, header);

    let text = match preview_kind {
        FilePreviewKind::Text | FilePreviewKind::Markdown => {
            // If we truncated mid-UTF-8 codepoint, trim trailing incomplete sequence.
            let slice = if truncated {
                trim_incomplete_utf8(&buf)
            } else {
                &buf[..]
            };
            Some(String::from_utf8_lossy(slice).into_owned())
        }
        FilePreviewKind::Image | FilePreviewKind::Binary => None,
    };

    Ok(FileReadResult {
        path: norm_rel,
        mime_type,
        preview_kind,
        size_bytes,
        text,
        truncated,
    })
}

fn trim_incomplete_utf8(bytes: &[u8]) -> &[u8] {
    match std::str::from_utf8(bytes) {
        Ok(_) => bytes,
        Err(err) => {
            if err.error_len().is_none() {
                &bytes[..err.valid_up_to()]
            } else {
                bytes
            }
        }
    }
}

pub(crate) fn write_file(cwd: &Path, rel_path: &str, contents: &str) -> Result<(), WorkspaceError> {
    if rel_path.trim().is_empty() || rel_path.trim() == "." {
        return Err(WorkspaceError::InvalidInput(
            "file path cannot be empty".to_string(),
        ));
    }
    let (_, full_path, _) = resolve_safe_path(cwd, rel_path, false)?;
    if full_path.is_dir() {
        return Err(WorkspaceError::InvalidInput(format!(
            "cannot overwrite directory '{}'",
            rel_path
        )));
    }

    if let Some(parent) = full_path.parent() {
        fs::create_dir_all(parent)?;
    }

    // Atomic write via sibling temp file + rename.
    let parent = full_path.parent().unwrap_or(cwd);
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(
        ".r4code.tmp.{}.{}.{}",
        std::process::id(),
        seq,
        full_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".to_string())
    );
    let tmp_path = parent.join(tmp_name);

    fs::write(&tmp_path, contents.as_bytes())?;
    if let Err(err) = fs::rename(&tmp_path, &full_path) {
        // On Windows, `fs::rename` can fail if destination exists and is held momentarily; fallback copy/write.
        let write_res = fs::write(&full_path, contents.as_bytes());
        let _ = fs::remove_file(&tmp_path);
        write_res.map_err(|_| WorkspaceError::Io(err))?;
    }

    Ok(())
}
