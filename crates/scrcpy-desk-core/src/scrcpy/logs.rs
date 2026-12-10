//! scrcpy console line parsing.
//!
//! scrcpy colourises `INFO:`/`WARN:`/`ERROR:` on a terminal and can interleave
//! `[FFmpeg]` diagnostics. The UI receives plain text lines; this module strips
//! escapes/control characters, classifies the level and bounds long lines so a
//! misbehaving device cannot bloat the log buffer.

use serde::{Deserialize, Serialize};

use crate::text::{is_bidi_control, strip_ansi, truncate_chars};

/// Maximum characters kept per console line before the ellipsis.
pub const MAX_LOG_LINE_CHARS: usize = 4096;

/// The level scrcpy printed, or `Other` for an unprefixed line (including
/// `[FFmpeg] ...` diagnostics).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Info,
    Warn,
    Error,
    Debug,
    Other,
}

impl LogLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
            Self::Debug => "debug",
            Self::Other => "other",
        }
    }

    /// Whether the line should be highlighted in the console.
    pub fn is_problem(self) -> bool {
        matches!(self, Self::Warn | Self::Error)
    }
}

/// One parsed console line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    pub level: LogLevel,
    /// Cleaned text (escapes removed, no control characters).
    pub text: String,
    /// True when the original line exceeded [`MAX_LOG_LINE_CHARS`].
    pub truncated: bool,
}

impl LogLine {
    /// Parses a raw line, returning `None` for an empty line.
    pub fn parse(raw: &str) -> Option<Self> {
        parse_log_line(raw)
    }
}

/// Parses one raw stdout/stderr line.
///
/// Empty/whitespace-only and control-character-only lines are dropped.
pub fn parse_log_line(raw: &str) -> Option<LogLine> {
    let cleaned = clean_log_text(raw);
    let trimmed = cleaned.trim_start();
    if trimmed.is_empty() {
        return None;
    }

    let (level, rest) = split_level(trimmed);
    let text = truncate_chars(rest.trim(), MAX_LOG_LINE_CHARS, "…");
    let truncated = rest.chars().count() > MAX_LOG_LINE_CHARS;
    Some(LogLine {
        level,
        text,
        truncated,
    })
}

/// Parses a block of lines (e.g. a batched event payload).
pub fn parse_log_lines(text: &str) -> Vec<LogLine> {
    text.lines().filter_map(parse_log_line).collect()
}

fn split_level(line: &str) -> (LogLevel, &str) {
    for (prefix, level) in [
        ("ERROR:", LogLevel::Error),
        ("WARN:", LogLevel::Warn),
        ("INFO:", LogLevel::Info),
        ("DEBUG:", LogLevel::Debug),
        ("TRACE:", LogLevel::Debug),
        ("VERBOSE:", LogLevel::Debug),
    ] {
        if let Some(rest) = line.strip_prefix(prefix) {
            return (level, rest);
        }
    }
    (LogLevel::Other, line)
}

/// Removes ANSI, bidi controls and C0/C1 control characters while preserving
/// the line's internal spacing.
fn clean_log_text(raw: &str) -> String {
    strip_ansi(raw)
        .chars()
        .filter(|ch| !ch.is_control() && !is_bidi_control(*ch))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_info_warn_and_error() {
        let info = parse_log_line("INFO: Rendering video stream").unwrap();
        assert_eq!(info.level, LogLevel::Info);
        assert_eq!(info.text, "Rendering video stream");
        assert!(!info.truncated);

        let warn = parse_log_line("WARN: Could not open audio device").unwrap();
        assert_eq!(warn.level, LogLevel::Warn);
        assert!(warn.level.is_problem());

        let error = parse_log_line("ERROR: Could not find scrcpy-server").unwrap();
        assert_eq!(error.level, LogLevel::Error);
        assert!(error.level.is_problem());
    }

    #[test]
    fn strips_ansi_colour_before_classifying() {
        let line = parse_log_line("\u{1b}[31mERROR:\u{1b}[0m device offline").unwrap();
        assert_eq!(line.level, LogLevel::Error);
        assert_eq!(line.text, "device offline");
    }

    #[test]
    fn keeps_unprefixed_and_ffmpeg_lines() {
        let ffmpeg = parse_log_line("[FFmpeg] h264: no frame").unwrap();
        assert_eq!(ffmpeg.level, LogLevel::Other);
        assert_eq!(ffmpeg.text, "[FFmpeg] h264: no frame");

        let system = parse_log_line("[SYSTEM] starting").unwrap();
        assert_eq!(system.level, LogLevel::Other);
    }

    #[test]
    fn debug_and_trace_map_to_debug() {
        assert_eq!(parse_log_line("DEBUG: x").unwrap().level, LogLevel::Debug);
        assert_eq!(parse_log_line("TRACE: x").unwrap().level, LogLevel::Debug);
        assert_eq!(parse_log_line("VERBOSE: x").unwrap().level, LogLevel::Debug);
    }

    #[test]
    fn empty_and_control_only_lines_are_dropped() {
        assert!(parse_log_line("").is_none());
        assert!(parse_log_line("   \r\n").is_none());
        assert!(parse_log_line("\u{1b}[0m").is_none());
        assert!(parse_log_line("\u{202e}").is_none());
    }

    #[test]
    fn crlf_and_trailing_spaces_are_trimmed() {
        let line = parse_log_line("INFO: hello\r\n").unwrap();
        assert_eq!(line.text, "hello");
        let line = parse_log_line("INFO: hello   \r\n").unwrap();
        assert_eq!(line.text, "hello");
    }

    #[test]
    fn tabs_and_nul_are_removed() {
        let line = parse_log_line("INFO: a\tb\0c").unwrap();
        assert_eq!(line.text, "abc");
    }

    #[test]
    fn long_lines_are_truncated_on_character_boundaries() {
        let raw = format!("INFO: {}", "设".repeat(MAX_LOG_LINE_CHARS + 10));
        let line = parse_log_line(&raw).unwrap();
        assert!(line.truncated);
        assert_eq!(line.text.chars().count(), MAX_LOG_LINE_CHARS);
        assert!(line.text.ends_with('…'));
    }

    #[test]
    fn batch_parser_skips_blank_lines_and_keeps_order() {
        let lines = parse_log_lines("INFO: one\n\nWARN: two\nERROR: three\n");
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].text, "one");
        assert_eq!(lines[1].level, LogLevel::Warn);
        assert_eq!(lines[2].level, LogLevel::Error);
    }
}
