use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use tempfile::TempDir;

use crate::workspace::attachments::AttachmentStore;
use crate::workspace::types::{
    EntryKind, FilePreviewKind, SearchContentsInput, SearchEntriesInput, WorkspaceError,
};
use crate::workspace::watcher::WorkspaceWatcher;
use crate::workspace::WorkspaceFs;

fn write_file_raw(root: &Path, rel: &str, bytes: &[u8]) {
    let full = root.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).expect("mkdirs");
    }
    fs::write(full, bytes).expect("write");
}

#[test]
fn path_traversal_is_rejected_across_operations() {
    let root = TempDir::new().expect("tempdir");
    write_file_raw(root.path(), "inside.txt", b"safe");

    let bad_paths = [
        "../outside.txt",
        "sub/../../outside.txt",
        "/etc/passwd",
        r"C:\Windows\System32\drivers\etc\hosts",
        "bad\0name.txt",
    ];

    for bad in bad_paths {
        assert!(
            matches!(
                WorkspaceFs::read_file(root.path(), bad, 1024),
                Err(WorkspaceError::PathTraversal { .. })
            ),
            "expected PathTraversal on read_file({bad:?})"
        );
        assert!(
            matches!(
                WorkspaceFs::write_file(root.path(), bad, "evil"),
                Err(WorkspaceError::PathTraversal { .. })
            ),
            "expected PathTraversal on write_file({bad:?})"
        );
        assert!(
            matches!(
                WorkspaceFs::list_entries(root.path(), Some(bad)),
                Err(WorkspaceError::PathTraversal { .. })
            ),
            "expected PathTraversal on list_entries({bad:?})"
        );
    }
}

#[test]
fn list_entries_and_list_ignored_files_respect_gitignore() {
    let root = TempDir::new().expect("tempdir");
    // Initialize .git folder so `ignore` crate treats `.gitignore` as active gitignore too.
    fs::create_dir_all(root.path().join(".git")).expect("mkdir .git");
    write_file_raw(root.path(), ".gitignore", b"*.log\nbuild/\n");
    write_file_raw(root.path(), "src/main.rs", b"fn main() {}\n");
    write_file_raw(root.path(), "README.md", b"# Hello\n");
    write_file_raw(root.path(), "debug.log", b"log line\n");
    write_file_raw(root.path(), "build/output.bin", b"1234");

    let entries = WorkspaceFs::list_entries(root.path(), None).expect("list root");
    // `.git` must be hidden; directories sorted before files.
    assert!(!entries.iter().any(|e| e.name == ".git"));
    assert_eq!(entries[0].kind, EntryKind::Directory);

    let build_dir = entries.iter().find(|e| e.name == "build").expect("build dir");
    assert!(build_dir.ignored);
    let log_file = entries.iter().find(|e| e.name == "debug.log").expect("debug.log");
    assert!(log_file.ignored);
    let readme = entries.iter().find(|e| e.name == "README.md").expect("README");
    assert!(!readme.ignored);

    let ignored = WorkspaceFs::list_ignored_files(root.path(), None, 50).expect("ignored");
    let ignored_paths: Vec<&str> = ignored.iter().map(|e| e.path.as_str()).collect();
    assert!(ignored_paths.contains(&"debug.log"));
    assert!(ignored_paths.contains(&"build/output.bin"));
    assert!(!ignored_paths.contains(&"README.md"));

    let filtered_ignored =
        WorkspaceFs::list_ignored_files(root.path(), Some("out"), 50).expect("filtered ignored");
    assert_eq!(filtered_ignored.len(), 1);
    assert_eq!(filtered_ignored[0].path, "build/output.bin");
}

#[test]
fn fuzzy_search_entries_respects_gitignore_ranking_and_filters() {
    let root = TempDir::new().expect("tempdir");
    fs::create_dir_all(root.path().join(".git")).expect("mkdir .git");
    write_file_raw(root.path(), ".gitignore", b"dist/\n*.tmp\n");
    write_file_raw(root.path(), "src/AppController.rs", b"");
    write_file_raw(root.path(), "src/app/controller_tests.rs", b"");
    write_file_raw(root.path(), "assets/logo.png", b"\x89PNG\r\n\x1a\n");
    write_file_raw(root.path(), "dist/AppController.js", b"");
    write_file_raw(root.path(), "scratch.tmp", b"");

    let (results, truncated) = WorkspaceFs::search_entries(&SearchEntriesInput {
        cwd: root.path().to_path_buf(),
        query: "AppCtrl".to_string(),
        limit: 10,
        kind: Some(EntryKind::File),
        image_only: false,
    })
    .expect("fuzzy search");

    assert!(!truncated);
    assert!(!results.is_empty());
    assert_eq!(results[0].path, "src/AppController.rs");
    // Gitignored files must not appear.
    assert!(!results.iter().any(|e| e.path.starts_with("dist/")));
    assert!(!results.iter().any(|e| e.path.ends_with(".tmp")));

    // Image-only filter.
    let (images, _) = WorkspaceFs::search_entries(&SearchEntriesInput {
        cwd: root.path().to_path_buf(),
        query: String::new(),
        limit: 10,
        kind: None,
        image_only: true,
    })
    .expect("image search");
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].path, "assets/logo.png");
}

#[test]
fn search_contents_supports_case_whole_word_regex_fallback_and_globs() {
    let root = TempDir::new().expect("tempdir");
    fs::create_dir_all(root.path().join(".git")).expect("mkdir .git");
    write_file_raw(root.path(), ".gitignore", b"ignored.rs\n");
    write_file_raw(
        root.path(),
        "src/lib.rs",
        b"pub fn foo_handler() {}\nfn Foo() {}\nlet foobar = 1;\nlet foo = 2;\n",
    );
    write_file_raw(root.path(), "docs/notes.md", b"Mention foo and [unclosed here\n");
    write_file_raw(root.path(), "ignored.rs", b"let foo = 999;\n");
    write_file_raw(root.path(), "blob.bin", b"foo\0binary\0data");

    // 1. Whole-word + case-sensitive
    let res = WorkspaceFs::search_contents(&SearchContentsInput {
        cwd: root.path().to_path_buf(),
        query: "foo".to_string(),
        limit: 50,
        case_sensitive: true,
        whole_word: true,
        use_regex: false,
    })
    .expect("whole word");
    assert!(res.regex_fallback_error.is_none());
    // Should match `let foo = 2;` in src/lib.rs and `Mention foo` in docs/notes.md,
    // NOT `Foo`, `foobar`, `ignored.rs`, or `blob.bin`.
    assert_eq!(res.matches.len(), 2);
    assert!(res.matches.iter().any(|m| m.path == "src/lib.rs" && m.line_number == 4));
    assert!(res.matches.iter().any(|m| m.path == "docs/notes.md" && m.line_number == 1));

    // 2. Regex mode
    let rx = WorkspaceFs::search_contents(&SearchContentsInput {
        cwd: root.path().to_path_buf(),
        query: r"fn\s+\w+_handler".to_string(),
        limit: 50,
        case_sensitive: true,
        whole_word: false,
        use_regex: true,
    })
    .expect("regex");
    assert_eq!(rx.matches.len(), 1);
    assert_eq!(rx.matches[0].line_number, 1);
    assert_eq!(rx.matches[0].match_ranges, vec![(4, 18)]);

    // 3. Invalid regex gracefully falls back to literal match & populates regex_fallback_error
    let fallback = WorkspaceFs::search_contents(&SearchContentsInput {
        cwd: root.path().to_path_buf(),
        query: "[unclosed".to_string(),
        limit: 50,
        case_sensitive: false,
        whole_word: false,
        use_regex: true,
    })
    .expect("regex fallback");
    assert!(fallback.regex_fallback_error.is_some());
    assert_eq!(fallback.matches.len(), 1);
    assert_eq!(fallback.matches[0].path, "docs/notes.md");

    // 4. Glob filter (`*.rs` only)
    let globbed = WorkspaceFs::search_contents_with_globs(
        &SearchContentsInput {
            cwd: root.path().to_path_buf(),
            query: "foo".to_string(),
            limit: 50,
            case_sensitive: false,
            whole_word: true,
            use_regex: false,
        },
        &["*.rs".to_string()],
        &[],
    )
    .expect("globbed");
    assert!(globbed.matches.iter().all(|m| m.path.ends_with(".rs")));
    assert_eq!(globbed.matches.len(), 2);
}

#[test]
fn read_write_file_mime_language_and_truncation() {
    let root = TempDir::new().expect("tempdir");

    WorkspaceFs::write_file(root.path(), "src/nested/mod.rs", "pub fn hi() -> &'static str { \"👋\" }\n")
        .expect("write nested");

    let rs = WorkspaceFs::read_file(root.path(), "src/nested/mod.rs", 0).expect("read rs");
    assert_eq!(rs.path, "src/nested/mod.rs");
    assert_eq!(rs.preview_kind, FilePreviewKind::Text);
    assert_eq!(rs.language(), Some("rust"));
    assert!(!rs.truncated);
    assert!(rs.text.as_deref().unwrap().contains("👋"));

    // Truncation right inside a 4-byte UTF-8 emoji does not panic or emit garbage.
    let truncated = WorkspaceFs::read_file(root.path(), "src/nested/mod.rs", 33).expect("read trunc");
    assert!(truncated.truncated);
    assert!(truncated.text.is_some());

    // Markdown detection.
    WorkspaceFs::write_file(root.path(), "GUIDE.md", "# Guide\n").expect("write md");
    let md = WorkspaceFs::read_file(root.path(), "GUIDE.md", 0).expect("read md");
    assert_eq!(md.preview_kind, FilePreviewKind::Markdown);
    assert_eq!(md.mime_type, "text/markdown");

    // PNG image detection by magic bytes even without extension.
    write_file_raw(root.path(), "raw_img", b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR");
    let img = WorkspaceFs::read_file(root.path(), "raw_img", 0).expect("read img");
    assert_eq!(img.preview_kind, FilePreviewKind::Image);
    assert_eq!(img.mime_type, "image/png");
    assert!(img.text.is_none());

    // Binary file detection.
    write_file_raw(root.path(), "data.dat", b"\x00\x01\x02\x03\x04");
    let bin = WorkspaceFs::read_file(root.path(), "data.dat", 0).expect("read bin");
    assert_eq!(bin.preview_kind, FilePreviewKind::Binary);
    assert!(bin.text.is_none());
}

#[test]
fn attachment_store_save_import_resolve_delete_and_cleanup() {
    let root = TempDir::new().expect("tempdir");
    let store = AttachmentStore::new(root.path().join("attachments")).expect("store");

    let png_bytes = b"\x89PNG\r\n\x1a\nfake-png-payload";
    let att = store
        .save_bytes("../../my screenshot?.png", "image/png", png_bytes)
        .expect("save png");
    assert_eq!(att.attachment_type, "image");
    assert_eq!(att.mime_type, "image/png");
    assert_eq!(att.size_bytes, png_bytes.len() as i64);

    let resolved = store.resolve_path(&att.id).expect("resolve");
    assert!(resolved.is_file());
    assert!(
        resolved
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("my_screenshot_.png")
    );
    assert_eq!(store.read_bytes(&att.id).expect("read bytes"), png_bytes);

    // Reject traversal IDs.
    assert!(store.resolve_path("../escape").is_none());
    assert!(store.delete("../escape").is_err());

    // Import file from disk.
    let src_file = root.path().join("notes.txt");
    fs::write(&src_file, "hello attachment").expect("write src");
    let imported = store.import_file(&src_file).expect("import");
    assert_eq!(imported.attachment_type, "file");
    assert_eq!(imported.mime_type, "text/plain");
    assert_eq!(
        store.read_bytes(&imported.id).expect("read imported"),
        b"hello attachment"
    );

    // Delete single attachment.
    store.delete(&att.id).expect("delete");
    assert!(store.resolve_path(&att.id).is_none());

    // Cleanup remaining attachments with max_age = 0.
    let removed = store.cleanup_older_than(Duration::ZERO).expect("cleanup");
    assert_eq!(removed, 1);
    assert!(store.resolve_path(&imported.id).is_none());
}

#[test]
fn workspace_watcher_emits_debounced_events() {
    let root = TempDir::new().expect("tempdir");
    let watcher = WorkspaceWatcher::new(Duration::from_millis(50));
    let sub = watcher
        .watch(root.path().to_path_buf())
        .expect("watch tempdir");

    // Brief pause so OS watcher registration settles before write.
    std::thread::sleep(Duration::from_millis(60));
    write_file_raw(root.path(), "src/live.rs", b"pub const LIVE: bool = true;\n");

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut saw_live = false;
    while Instant::now() < deadline {
        if let Ok(evt) = sub.recv_timeout(Duration::from_millis(250))
            && evt
                .changed_paths
                .iter()
                .any(|p| p.contains("live.rs") || p == "src")
        {
            saw_live = true;
            break;
        }
    }

    assert!(saw_live, "expected WorkspaceWatcher to emit event for src/live.rs");
}

#[test]
fn fuzzy_score_handles_unicode_case_folding_expansion_without_panic() {
    // `İ` (U+0130) lowercases to 2 chars (`i` + `\u{307}`), which previously panicked on `orig_chars[ti]`.
    let score = crate::workspace::fuzzy_score("istanbul", "docs/İSTANBUL_Guide.md", "İSTANBUL_Guide.md");
    assert!(score.is_some());
    let score_tail = crate::workspace::fuzzy_score("guide", "docs/İİİİ_Guide.md", "İİİİ_Guide.md");
    assert!(score_tail.is_some());
}
