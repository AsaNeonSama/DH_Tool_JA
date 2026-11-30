use dh_server_launcher::format::{format_seconds, sanitize_log_text, truncate_utf8_chars};

#[test]
fn formats_seconds_matching_ts() {
    assert_eq!(format_seconds(1000), "1s");
    assert_eq!(format_seconds(5000), "5s");
    assert_eq!(format_seconds(250), "0.25s");
    assert_eq!(format_seconds(1500), "1.5s");
    assert_eq!(format_seconds(999), "1s");
}

#[test]
fn sanitizes_control_chars_and_truncates() {
    assert_eq!(sanitize_log_text("a\t\nb\x1b[31mc", 64), "a b[31mc");
    assert_eq!(sanitize_log_text("あいうえお", 4), "あいう…");
    assert_eq!(sanitize_log_text("hello", 5), "hello");
    assert_eq!(sanitize_log_text("hello", 0), "");
    assert_eq!(sanitize_log_text("hello", 1), "…");
    assert_eq!(sanitize_log_text("  a   b  ", 10), "a b");
}

#[test]
fn truncates_multibyte_utf8_on_char_boundaries_without_panicking() {
    assert_eq!(truncate_utf8_chars("船長と医者", 0), "");
    assert_eq!(truncate_utf8_chars("船長と医者", 1), "…");
    assert_eq!(truncate_utf8_chars("船長と医者", 3), "船長…");
    assert_eq!(truncate_utf8_chars("船長と医者", 5), "船長と医者");
    assert_eq!(truncate_utf8_chars("船長と医者", 10), "船長と医者");
    assert_eq!(truncate_utf8_chars("🚢⚓🔥🧭", 3), "🚢⚓…");
}
