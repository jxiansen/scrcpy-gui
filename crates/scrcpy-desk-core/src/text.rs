//! Small text-cleaning helpers shared by parsers and argument builders.
//!
//! Device output and user-editable configuration can contain ANSI escapes,
//! terminal control characters and Unicode bidirectional overrides. None of
//! them should reach a log view, a window title or a filename verbatim.

/// Removes ANSI escape sequences (CSI, OSC and simple two-byte escapes).
///
/// This is intentionally a small hand-written scanner rather than a regex: the
/// crate keeps its dependency surface minimal, and the parser only needs to be
/// tolerant, not complete.
#[allow(clippy::while_let_on_iterator)] // OSC needs `peek` while consuming.
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\u{1b}' {
            out.push(ch);
            continue;
        }
        match chars.peek() {
            // CSI: ESC '[' parameters... final byte in 0x40..=0x7e.
            Some('[') => {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            // OSC: ESC ']' ... terminated by BEL or ST (ESC '\').
            Some(']') => {
                chars.next();
                while let Some(next) = chars.next() {
                    if next == '\u{7}' {
                        break;
                    }
                    if next == '\u{1b}' && chars.peek() == Some(&'\\') {
                        chars.next();
                        break;
                    }
                }
            }
            // Other escapes such as ESC '=' or ESC '(' charset: drop the pair.
            Some(_) => {
                chars.next();
            }
            None => {}
        }
    }
    out
}

/// Removes Unicode bidi embedding/isolate/override controls.
///
/// The device name is user-controlled data. Bidi controls can make one label
/// render as a different string than it is, so they are stripped everywhere a
/// device label is displayed or written to a log. Normal Arabic/Hebrew text is
/// preserved.
pub fn strip_bidi_controls(input: &str) -> String {
    input.chars().filter(|ch| !is_bidi_control(*ch)).collect()
}

/// Whether `ch` is one of the bidi controls named in the design document
/// (U+202A..U+202E, U+2066..U+2069).
pub fn is_bidi_control(ch: char) -> bool {
    matches!(ch, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Replaces C0/C1 control characters with a space and trims the result.
///
/// Tabs and newlines are folded into single spaces, so a value that came from
/// a multi-line config file can never inject a second line into a log.
pub fn to_single_line(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut pending_space = false;
    for ch in input.chars() {
        if ch.is_control() || ch.is_whitespace() {
            pending_space = !out.is_empty();
            continue;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        out.push(ch);
    }
    out.trim().to_string()
}

/// Truncates to at most `max_chars` characters, appending an ellipsis when
/// something was dropped. Never splits a UTF-8 character.
pub fn truncate_chars(input: &str, max_chars: usize, ellipsis: &str) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    let keep = max_chars.saturating_sub(ellipsis.chars().count());
    let mut out: String = input.chars().take(keep).collect();
    out.push_str(ellipsis);
    out
}

/// Cleans a device-supplied display name: strips bidi controls, folds control
/// characters into spaces, trims and bounds the length.
pub fn sanitize_display_name(input: &str) -> Option<String> {
    let cleaned = to_single_line(&strip_bidi_controls(&strip_ansi(input)));
    if cleaned.is_empty() {
        None
    } else {
        Some(truncate_chars(&cleaned, 128, "…"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_csi_colors() {
        assert_eq!(strip_ansi("\u{1b}[31mERROR:\u{1b}[0m boom"), "ERROR: boom");
    }

    #[test]
    fn strips_osc_window_title_sequences() {
        assert_eq!(
            strip_ansi("before\u{1b}]0;window title\u{7}after"),
            "beforeafter"
        );
        assert_eq!(
            strip_ansi("before\u{1b}]8;;https://x\u{1b}\\link"),
            "beforelink"
        );
    }

    #[test]
    fn strips_bidi_overrides_but_keeps_arabic() {
        let raw = "\u{202e}evil\u{202c} مرحبا";
        assert_eq!(strip_bidi_controls(raw), "evil مرحبا");
    }

    #[test]
    fn folds_multiline_values_to_one_line() {
        assert_eq!(to_single_line("  Pixel\n8\tPro  "), "Pixel 8 Pro");
    }

    #[test]
    fn truncates_on_char_boundaries() {
        assert_eq!(truncate_chars("设备名称", 3, "…"), "设备…");
        assert_eq!(truncate_chars("abcdef", 10, "…"), "abcdef");
    }

    #[test]
    fn sanitizes_display_name_or_none() {
        assert_eq!(
            sanitize_display_name("  Pixel\u{202e} 8  "),
            Some("Pixel 8".to_string())
        );
        assert_eq!(sanitize_display_name("\u{202a} \n "), None);
    }
}
