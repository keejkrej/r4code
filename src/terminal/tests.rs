use super::*;
use std::time::{Duration, Instant};

fn test_shell() -> Option<String> {
    #[cfg(windows)]
    {
        Some("cmd.exe".to_string())
    }
    #[cfg(not(windows))]
    {
        Some("/bin/sh".to_string())
    }
}

fn echo_cmd(text: &str) -> Vec<u8> {
    #[cfg(windows)]
    {
        format!("echo {text}\r\n").into_bytes()
    }
    #[cfg(not(windows))]
    {
        format!("echo {text}\n").into_bytes()
    }
}

fn exit_cmd(code: i32) -> Vec<u8> {
    #[cfg(windows)]
    {
        format!("exit {code}\r\n").into_bytes()
    }
    #[cfg(not(windows))]
    {
        format!("exit {code}\n").into_bytes()
    }
}

fn wait_for_screen_contains(
    mgr: &TerminalManager,
    thread_id: &str,
    term_id: &str,
    needle: &str,
    timeout: Duration,
) -> TerminalScreenSnapshot {
    let deadline = Instant::now() + timeout;
    loop {
        let snap = mgr.snapshot(thread_id, term_id).expect("snapshot");
        if snap.plain_lines.iter().any(|line| line.contains(needle)) {
            return snap;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {needle:?} in terminal output:\n{}",
            snap.plain_lines.join("\n")
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn screen_buffer_parses_ansi_colors_attrs_title_and_scrollback() {
    let mut buf = ScreenBuffer::new(40, 4, 20);
    // Set window title via OSC 2, write styled ANSI / 256-color / RGB text.
    buf.process(b"\x1b]2;r4code-term\x07");
    buf.process(b"\x1b[1;3;4;7;31;44mRED\x1b[0m ");
    buf.process(b"\x1b[38;5;208mIDX\x1b[0m ");
    buf.process(b"\x1b[38;2;10;20;30;48;2;40;50;60mRGB\x1b[0m\r\n");

    let snap = buf.snapshot(None, 1);
    assert_eq!(snap.cols, 40);
    assert_eq!(snap.rows, 4);
    assert_eq!(snap.title.as_deref(), Some("r4code-term"));
    assert_eq!(snap.plain_lines[0], "RED IDX RGB");
    assert!(!snap.alternate_screen);
    assert!(snap.cursor_visible);

    // Check "RED" cell styles
    let r_cell = &snap.lines[0][0];
    assert_eq!(r_cell.ch, 'R');
    assert_eq!(r_cell.fg, TermColor::Indexed(1));
    assert_eq!(r_cell.bg, TermColor::Indexed(4));
    assert!(r_cell.bold);
    assert!(r_cell.italic);
    assert!(r_cell.underline);
    assert!(r_cell.inverse);

    // Check 256-color "IDX"
    let i_cell = &snap.lines[0][4];
    assert_eq!(i_cell.ch, 'I');
    assert_eq!(i_cell.fg, TermColor::Indexed(208));

    // Check 24-bit RGB "RGB"
    let rgb_cell = &snap.lines[0][8];
    assert_eq!(rgb_cell.ch, 'R');
    assert_eq!(rgb_cell.fg, TermColor::Rgb(10, 20, 30));
    assert_eq!(rgb_cell.bg, TermColor::Rgb(40, 50, 60));

    // Push enough lines to populate bounded scrollback.
    for i in 0..12 {
        buf.process(format!("line-{i:02}\r\n").as_bytes());
    }
    let live = buf.snapshot(None, 2);
    assert!(live.scrollback_len >= 8, "expected scrollback lines, got {}", live.scrollback_len);
    assert_eq!(live.scrollback_offset, 0);

    // Scroll back into history and verify earlier lines reappear.
    let clamped = buf.set_scrollback(usize::MAX);
    assert_eq!(clamped, live.scrollback_len);
    let scrolled = buf.snapshot(None, 3);
    assert_eq!(scrolled.scrollback_offset, clamped);
    assert!(!scrolled.cursor_visible, "cursor hidden while scrolled back");
    assert!(
        scrolled.plain_lines.iter().any(|l| l.contains("RED IDX RGB")),
        "expected earliest line in scrollback: {:?}",
        scrolled.plain_lines
    );

    // Alternate screen toggle
    buf.set_scrollback(0);
    buf.process(b"\x1b[?1049hALT-BUFFER");
    let alt = buf.snapshot(None, 4);
    assert!(alt.alternate_screen);
    assert_eq!(alt.plain_lines[0], "ALT-BUFFER");
    buf.process(b"\x1b[?1049l");
    assert!(!buf.snapshot(None, 5).alternate_screen);

    // Clear resets buffer and scrollback
    buf.clear();
    let cleared = buf.snapshot(None, 6);
    assert_eq!(cleared.scrollback_len, 0);
    assert!(cleared.plain_lines.iter().all(|l| l.is_empty()));
}

#[test]
fn real_pty_spawn_echo_resize_clear_and_exit() {
    let mgr = TerminalManager::new();
    let sub = mgr.subscribe();
    let dir = tempfile::tempdir().expect("tempdir");

    let summary = mgr
        .open(OpenTerminalInput {
            thread_id: "thread-1".to_string(),
            terminal_id: "term-1".to_string(),
            cwd: dir.path().to_path_buf(),
            cols: 80,
            rows: 24,
            shell: test_shell(),
            env: vec![("R4CODE_TEST_MARKER".to_string(), "ok".to_string())],
            initial_command: None,
        })
        .expect("open pty");
    assert_eq!(summary.status, TerminalStatus::Running);
    assert_eq!((summary.cols, summary.rows), (80, 24));
    assert!(summary.pid.is_some());

    // Echo deterministic marker and verify output arrives in VT buffer + event stream.
    let marker = "R4CODE_PTY_ECHO_42";
    mgr.write_input("thread-1", "term-1", &echo_cmd(marker))
        .expect("write echo");
    let snap = wait_for_screen_contains(
        &mgr,
        "thread-1",
        "term-1",
        marker,
        Duration::from_secs(8),
    );
    assert!(snap.sequence > 0);

    let events = sub.drain();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, TerminalEvent::Output { thread_id, terminal_id, .. } if thread_id == "thread-1" && terminal_id == "term-1")),
        "expected Output event on subscription"
    );

    // Resize PTY and verify dimensions update in both summary and snapshot.
    mgr.resize("thread-1", "term-1", 100, 32).expect("resize");
    let resized = mgr.snapshot("thread-1", "term-1").expect("snapshot");
    assert_eq!((resized.cols, resized.rows), (100, 32));
    let info = mgr.get("thread-1", "term-1").expect("summary");
    assert_eq!((info.cols, info.rows), (100, 32));

    // Clear screen buffer.
    mgr.clear("thread-1", "term-1").expect("clear");
    let after_clear = mgr.snapshot("thread-1", "term-1").expect("after clear");
    assert!(!after_clear.plain_lines.iter().any(|l| l.contains(marker)));

    // Exit the shell cleanly and verify status & exit code tracking.
    mgr.write("thread-1", "term-1", &exit_cmd(0))
        .expect("write exit");
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let current = mgr.get("thread-1", "term-1").expect("summary");
        if current.status == TerminalStatus::Exited {
            assert_eq!(current.exit_code, Some(0));
            assert!(!current.has_running_subprocess);
            break;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for PTY exit; status={:?}",
            current.status
        );
        std::thread::sleep(Duration::from_millis(25));
    }

    mgr.close("thread-1", "term-1").expect("close");
    assert!(mgr.list_sessions(Some("thread-1")).is_empty());
}

#[test]
fn multi_session_isolation_and_clean_drop() {
    let dir = tempfile::tempdir().expect("tempdir");
    {
        let mgr = TerminalManager::new();
        mgr.open(OpenTerminalInput {
            thread_id: "t-a".to_string(),
            terminal_id: "term-1".to_string(),
            cwd: dir.path().to_path_buf(),
            cols: 80,
            rows: 20,
            shell: test_shell(),
            ..Default::default()
        })
        .expect("open t-a/term-1");

        mgr.open(OpenTerminalInput {
            thread_id: "t-a".to_string(),
            terminal_id: "term-2".to_string(),
            cwd: dir.path().to_path_buf(),
            cols: 80,
            rows: 20,
            shell: test_shell(),
            ..Default::default()
        })
        .expect("open t-a/term-2");

        mgr.open(OpenTerminalInput {
            thread_id: "t-b".to_string(),
            terminal_id: "term-1".to_string(),
            cwd: dir.path().to_path_buf(),
            cols: 80,
            rows: 20,
            shell: test_shell(),
            ..Default::default()
        })
        .expect("open t-b/term-1");

        assert_eq!(mgr.list(None).len(), 3);
        assert_eq!(mgr.list(Some("t-a")).len(), 2);
        assert_eq!(mgr.list(Some("t-b")).len(), 1);

        mgr.write("t-a", "term-1", &echo_cmd("ONLY_IN_A1"))
            .expect("write a1");
        mgr.write("t-b", "term-1", &echo_cmd("ONLY_IN_B1"))
            .expect("write b1");

        let snap_a1 = wait_for_screen_contains(
            &mgr,
            "t-a",
            "term-1",
            "ONLY_IN_A1",
            Duration::from_secs(8),
        );
        let snap_b1 = wait_for_screen_contains(
            &mgr,
            "t-b",
            "term-1",
            "ONLY_IN_B1",
            Duration::from_secs(8),
        );
        assert!(!snap_a1.plain_lines.iter().any(|l| l.contains("ONLY_IN_B1")));
        assert!(!snap_b1.plain_lines.iter().any(|l| l.contains("ONLY_IN_A1")));

        // Close all sessions in thread t-a while leaving t-b untouched.
        mgr.close_thread("t-a");
        assert!(mgr.list(Some("t-a")).is_empty());
        assert_eq!(mgr.list(Some("t-b")).len(), 1);

        // Drop mgr with t-b/term-1 still running: must terminate cleanly without hanging.
    }
}

#[test]
fn manager_scrollback_initial_command_and_invalid_cwd() {
    let mgr = TerminalManager::new();
    let dir = tempfile::tempdir().expect("tempdir");

    // Non-existent directory must fail cleanly.
    let bad = mgr.open(OpenTerminalInput {
        thread_id: "t-bad".to_string(),
        terminal_id: "term-1".to_string(),
        cwd: dir.path().join("does-not-exist"),
        ..Default::default()
    });
    assert!(matches!(bad, Err(TerminalError::InvalidCwd(_))));

    // Open a tiny 4-row terminal with an initial_command that outputs enough lines to scroll.
    let init_cmd = if cfg!(windows) {
        "for /L %i in (1,1,12) do @echo SCROLL_LINE_%i"
    } else {
        "for i in 1 2 3 4 5 6 7 8 9 10 11 12; do echo SCROLL_LINE_$i; done"
    };
    let s1 = mgr
        .open(OpenTerminalInput {
            thread_id: "t-scroll".to_string(),
            terminal_id: "term-1".to_string(),
            cwd: dir.path().to_path_buf(),
            cols: 60,
            rows: 4,
            shell: test_shell(),
            initial_command: Some(init_cmd.to_string()),
            ..Default::default()
        })
        .expect("open scroll pty");

    // Re-opening same running session is idempotent and resizes if dimensions changed.
    let s2 = mgr
        .open(OpenTerminalInput {
            thread_id: "t-scroll".to_string(),
            terminal_id: "term-1".to_string(),
            cwd: dir.path().to_path_buf(),
            cols: 70,
            rows: 4,
            shell: test_shell(),
            ..Default::default()
        })
        .expect("reopen pty");
    assert_eq!(s1.pid, s2.pid);
    assert_eq!(s2.cols, 70);

    let snap = wait_for_screen_contains(
        &mgr,
        "t-scroll",
        "term-1",
        "SCROLL_LINE_12",
        Duration::from_secs(8),
    );
    assert!(snap.scrollback_len > 0, "expected non-zero scrollback");

    // Ad-hoc screen() read at offset does not mutate stored offset, whereas set_scrollback() does.
    let peeked = mgr.screen("t-scroll", "term-1", snap.scrollback_len).expect("screen peek");
    assert_eq!(peeked.scrollback_offset, snap.scrollback_len);
    assert_eq!(mgr.snapshot("t-scroll", "term-1").unwrap().scrollback_offset, 0);

    let applied = mgr.set_scrollback("t-scroll", "term-1", 2).expect("set_scrollback");
    assert!(applied > 0);
    assert_eq!(mgr.snapshot("t-scroll", "term-1").unwrap().scrollback_offset, applied);

    mgr.close("t-scroll", "term-1").expect("close");
}
