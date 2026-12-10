//! App update checks: parse a GitHub "latest release" response and compare
//! versions. Pure logic over injected text/bytes — the app layer owns the
//! network call scheduling and the repository slug (environment variable),
//! this module owns the wire shape and the ordering rule.

use std::io::Read;

use crate::error::CoreError;
use crate::tools::download::ReleaseSource;

/// The newest release published on the update channel.
#[derive(Clone, Debug, PartialEq)]
pub struct LatestRelease {
    /// Tag without a leading `v` (e.g. `0.2.0`).
    pub version: String,
    /// Release page URL (may be empty when the payload omits it).
    pub url: String,
    /// Human-readable release name (falls back to the tag).
    pub name: String,
}

/// Parses the JSON body of `GET /repos/{owner}/{repo}/releases/latest`.
pub fn parse_latest_release(json: &str) -> Result<LatestRelease, CoreError> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|error| CoreError::Download(format!("update response: {error}")))?;
    let tag = value
        .get("tag_name")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| CoreError::Download("update response missing tag_name".into()))?;
    let version = tag
        .strip_prefix(['v', 'V'])
        .unwrap_or(tag)
        .trim()
        .to_string();
    if version.is_empty() {
        return Err(CoreError::Download(
            "update response has an empty tag_name".into(),
        ));
    }
    let url = value
        .get("html_url")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    let name = value
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or(tag)
        .to_string();
    Ok(LatestRelease { version, url, name })
}

/// Numeric dotted-version comparison: `0.2.0` > `0.1.9`, equal is not newer.
/// Non-numeric suffixes on a segment contribute their numeric prefix.
pub fn is_newer(latest: &str, current: &str) -> bool {
    let segments = |version: &str| -> Vec<u64> {
        version
            .trim()
            .strip_prefix(['v', 'V'])
            .unwrap_or_else(|| version.trim())
            .split('.')
            .map(|segment| {
                let digits: String = segment.chars().take_while(char::is_ascii_digit).collect();
                digits.parse().unwrap_or(0)
            })
            .collect()
    };
    let mut latest_parts = segments(latest).into_iter();
    let mut current_parts = segments(current).into_iter();
    loop {
        match (latest_parts.next(), current_parts.next()) {
            (Some(a), Some(b)) if a != b => return a > b,
            (Some(_), None) => return true,
            (None, _) => return false,
            _ => {}
        }
    }
}

/// Fetches and parses the latest release for `owner/repo` through the same
/// injected [`ReleaseSource`] the pinned-tool download uses (no new I/O
/// surface: tests feed it in-memory bytes).
pub fn fetch_latest_release(
    source: &dyn ReleaseSource,
    repo: &str,
) -> Result<LatestRelease, CoreError> {
    let repo = repo.trim();
    let valid = {
        let mut parts = repo.split('/');
        match (parts.next(), parts.next(), parts.next()) {
            (Some(owner), Some(name), None) => {
                !owner.is_empty()
                    && !name.is_empty()
                    && repo
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
                    && !repo.contains("..")
            }
            _ => false,
        }
    };
    if !valid {
        return Err(CoreError::Download(format!(
            "invalid update repository {repo:?}"
        )));
    }
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let mut body = String::new();
    source
        .open(&url)?
        .take(1_000_000)
        .read_to_string(&mut body)
        .map_err(|error| CoreError::Download(format!("update response: {error}")))?;
    parse_latest_release(&body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct FakeSource(String);

    impl ReleaseSource for FakeSource {
        fn open(&self, _url: &str) -> Result<Box<dyn Read + Send>, CoreError> {
            Ok(Box::new(Cursor::new(self.0.clone())))
        }
    }

    #[test]
    fn parses_tag_url_and_name() {
        let release = parse_latest_release(
            r#"{"tag_name":"v0.2.0","name":"Desk 0.2","html_url":"https://example.test/r"}"#,
        )
        .expect("valid payload");
        assert_eq!(release.version, "0.2.0");
        assert_eq!(release.url, "https://example.test/r");
        assert_eq!(release.name, "Desk 0.2");
    }

    #[test]
    fn missing_or_empty_tag_is_a_download_error() {
        assert!(parse_latest_release(r#"{"name":"x"}"#).is_err());
        assert!(parse_latest_release(r#"{"tag_name":"v"}"#).is_err());
        assert!(parse_latest_release("not json").is_err());
    }

    #[test]
    fn version_ordering_is_numeric_and_strict() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v1.0.0", "0.99.9"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        assert!(!is_newer("1.0", "1.0.0"));
    }

    #[test]
    fn fetch_validates_the_repository_slug() {
        let source = FakeSource(r#"{"tag_name":"v9.9.9"}"#.into());
        assert!(fetch_latest_release(&source, "owner/repo").is_ok());
        for bad in ["", "noslash", "a/b/c", "../evil", "own er/repo", "/repo"] {
            assert!(
                fetch_latest_release(&source, bad).is_err(),
                "must reject {bad:?}"
            );
        }
    }
}
