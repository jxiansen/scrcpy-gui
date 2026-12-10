//! Parsers for `scrcpy --version` and `scrcpy --help`.
//!
//! Capability detection reads the help text because old scrcpy releases do not
//! support every flag the UI knows about. A missing flag must hide a control,
//! not fail at launch time.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// A scrcpy release number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ScrcpyVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: Option<u32>,
}

impl ScrcpyVersion {
    pub fn new(major: u32, minor: u32, patch: Option<u32>) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// Lexicographic comparison with an optional patch. `at_least(4, 0, None)`
    /// is true for 4.0 and 4.1.
    pub fn at_least(&self, major: u32, minor: u32, patch: Option<u32>) -> bool {
        let self_patch = self.patch.unwrap_or(0);
        let other_patch = patch.unwrap_or(0);
        (self.major, self.minor, self_patch) >= (major, minor, other_patch)
    }
}

impl std::fmt::Display for ScrcpyVersion {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.patch {
            Some(patch) => write!(formatter, "{}.{}.{}", self.major, self.minor, patch),
            None => write!(formatter, "{}.{}", self.major, self.minor),
        }
    }
}

/// Parses a version from `scrcpy --version` output.
///
/// The first line is normally `scrcpy 5.0.1 <https://github.com/...>`; a bare
/// `v5.0.1` after the executable name is also accepted.
pub fn parse_scrcpy_version(text: &str) -> Option<ScrcpyVersion> {
    for line in text.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        let rest = if lower.starts_with("scrcpy") {
            trimmed[6..].trim()
        } else if lower.starts_with('v')
            && lower.chars().nth(1).is_some_and(|ch| ch.is_ascii_digit())
        {
            trimmed
        } else {
            continue;
        };
        let token = rest.split_whitespace().next()?;
        let token = token.trim_start_matches('v');
        let mut parts = token.split('.');
        let major = parts.next()?.parse::<u32>().ok()?;
        let minor = parts.next()?.parse::<u32>().ok()?;
        let patch = parts.next().and_then(|part| {
            let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u32>().ok()
        });
        return Some(ScrcpyVersion::new(major, minor, patch));
    }
    None
}

/// Parses the dependency block printed by `scrcpy --version`:
/// ` - SDL: 3.2.10`, ` - libavcodec: 61.19.100`.
pub fn parse_dependencies(text: &str) -> BTreeMap<String, String> {
    let mut dependencies = BTreeMap::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let trimmed = trimmed.strip_prefix("- ").unwrap_or(trimmed);
        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if !key.is_empty() && !value.is_empty() && key.chars().all(|ch| !ch.is_whitespace()) {
            dependencies.insert(key.to_string(), value.to_string());
        }
    }
    dependencies
}

/// Extracts every long option mentioned in `scrcpy --help`.
///
/// Handles `--flag`, `--flag=value`, `--flag <arg>` and merged short options
/// such as `-s, --serial=...`. Returned names include the leading `--` and
/// exclude any `=value`.
pub fn parse_help_flags(help: &str) -> BTreeSet<String> {
    let mut flags = BTreeSet::new();
    for token in help.split_whitespace() {
        let token = token.trim_matches(|ch| matches!(ch, '(' | ')' | '[' | ']' | ',' | ';'));
        let Some(name) = token.strip_prefix("--") else {
            continue;
        };
        let name = name.split(['=', ',', '[']).next().unwrap_or("");
        let name = name.trim_end_matches(']');
        if name.is_empty()
            || !name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
        {
            continue;
        }
        flags.insert(format!("--{name}"));
    }
    flags
}

/// Whether `help` advertises `flag` (with or without `--`).
pub fn supports_flag(help: &str, flag: &str) -> bool {
    let normalized = if flag.starts_with("--") {
        flag.to_string()
    } else {
        format!("--{flag}")
    };
    parse_help_flags(help).contains(&normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_modern_version_line() {
        let text = "scrcpy 5.0.1 <https://github.com/Genymobile/scrcpy>\n";
        assert_eq!(
            parse_scrcpy_version(text),
            Some(ScrcpyVersion::new(5, 0, Some(1)))
        );
    }

    #[test]
    fn parses_version_without_patch_or_leading_v() {
        assert_eq!(
            parse_scrcpy_version("scrcpy 3.3 <https://example.invalid>"),
            Some(ScrcpyVersion::new(3, 3, None))
        );
        assert_eq!(
            parse_scrcpy_version("scrcpy v4.1.2\n"),
            Some(ScrcpyVersion::new(4, 1, Some(2)))
        );
    }

    #[test]
    fn rejects_garbage_version_text() {
        assert_eq!(parse_scrcpy_version(""), None);
        assert_eq!(parse_scrcpy_version("not scrcpy\n"), None);
        assert_eq!(parse_scrcpy_version("scrcpy unknown\n"), None);
        assert_eq!(parse_scrcpy_version("scrcpy 5\n"), None);
    }

    #[test]
    fn version_comparison_handles_missing_patch() {
        let version = ScrcpyVersion::new(4, 0, None);
        assert!(version.at_least(4, 0, None));
        assert!(version.at_least(3, 3, Some(1)));
        assert!(!version.at_least(4, 0, Some(1)));
        assert!(!version.at_least(5, 0, None));
        assert_eq!(version.to_string(), "4.0");
    }

    #[test]
    fn parses_dependency_block() {
        let text = "scrcpy 5.0.1 <https://example.invalid>\n\
            \n\
            dependencies:\n\
             - SDL: 3.2.10\n\
             - libavcodec: 61.19.100\n\
             - libavformat: 61.7.100\n\
             - libavutil: 59.39.100\n";
        let deps = parse_dependencies(text);
        assert_eq!(deps.get("SDL").map(String::as_str), Some("3.2.10"));
        assert_eq!(
            deps.get("libavcodec").map(String::as_str),
            Some("61.19.100")
        );
        assert_eq!(deps.len(), 4);
    }

    #[test]
    fn parses_help_flags_with_short_forms_and_values() {
        let help = "\
            Usage: scrcpy [options]\n\
            \n\
            Video:\n\
                --max-size=value        limit the video size\n\
                -b, --video-bit-rate=value\n\
                --new-display=widthxheight/dpi\n\
                --no-audio\n\
                -s, --serial=serial     use device with given serial\n\
                --camera-id=id\n";
        let flags = parse_help_flags(help);
        assert!(flags.contains("--max-size"));
        assert!(flags.contains("--video-bit-rate"));
        assert!(flags.contains("--new-display"));
        assert!(flags.contains("--no-audio"));
        assert!(flags.contains("--serial"));
        assert!(flags.contains("--camera-id"));
        assert!(!flags.contains("--max-size=value"));
        assert!(supports_flag(help, "--new-display"));
        assert!(supports_flag(help, "camera-id"));
        assert!(!supports_flag(help, "--no-control"));
    }

    #[test]
    fn help_parser_ignores_prose_and_punctuation() {
        let help = "  --window-title=text  (see --help for details)\n";
        let flags = parse_help_flags(help);
        assert!(flags.contains("--window-title"));
        assert!(flags.contains("--help"));
        assert_eq!(flags.len(), 2);
    }
}
