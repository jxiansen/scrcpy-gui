//! Wireless pairing as a typed request plus a fixture-driven result parser.
//!
//! `adb pair` accepts the pairing code as an optional argv argument, but a
//! command line is readable by every process on the machine (and often lands
//! in shell history). The app therefore runs `adb pair <endpoint>` and writes
//! `<code>\n` to adb's stdin: the code never enters argv, a log line or a
//! settings file. [`PairRequest`] enforces that shape and redacts the code from
//! `Debug`.
//!
//! [`parse_pair_output`] turns adb's stdout/stderr into a status with an
//! actionable next step. It is deliberately conservative: unknown text stays
//! [`PairStatus::Unknown`] with an "open the log" action instead of guessing.

use std::ffi::OsString;
use std::fmt;

use crate::adb::commands::validate_endpoint;
use crate::error::CoreError;
use crate::text::{strip_ansi, to_single_line, truncate_chars};

/// A validated wireless-debugging pairing request.
#[derive(Clone, PartialEq, Eq)]
pub struct PairRequest {
    endpoint: String,
    code: String,
}

impl PairRequest {
    /// Validates the endpoint (`host:port`) and a six-digit pairing code.
    pub fn new(endpoint: &str, code: &str) -> Result<Self, CoreError> {
        let endpoint = validate_endpoint(endpoint)?;
        let code = normalize_code(code)?;
        Ok(Self {
            endpoint: endpoint.to_string(),
            code,
        })
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// `adb pair <endpoint>` — deliberately without the code.
    pub fn args(&self) -> Vec<OsString> {
        vec!["pair".into(), self.endpoint.clone().into()]
    }

    /// What to write to adb's stdin: the code followed by a newline.
    pub fn stdin_payload(&self) -> Vec<u8> {
        let mut payload = self.code.as_bytes().to_vec();
        payload.push(b'\n');
        payload
    }
}

/// Never print the pairing code: logs and panic messages include `Debug`.
impl fmt::Debug for PairRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PairRequest")
            .field("endpoint", &self.endpoint)
            .field("code", &"<redacted>")
            .finish()
    }
}

fn normalize_code(code: &str) -> Result<String, CoreError> {
    let code = code.trim();
    if code.len() != 6 || !code.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(CoreError::InvalidInput(
            "pairing code must be exactly six digits".into(),
        ));
    }
    Ok(code.to_string())
}

/// How a pairing attempt ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PairStatus {
    /// adb reported `Successfully paired to …`.
    Paired,
    /// adb rejected the six-digit code (or the connection dropped mid-pair).
    WrongCode,
    /// The endpoint could not be reached (refused, unreachable, DNS).
    Unreachable,
    /// The connection or handshake timed out.
    TimedOut,
    /// adb asked for the code on stdin; it never received what the app wrote.
    AwaitingCode,
    /// adb itself is missing or its daemon is not usable.
    AdbUnavailable,
    /// A recognised failure without a more specific cause.
    Failed,
    /// Output did not match any known adb message.
    Unknown,
}

impl PairStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Paired => "paired",
            Self::WrongCode => "wrong_code",
            Self::Unreachable => "unreachable",
            Self::TimedOut => "timed_out",
            Self::AwaitingCode => "awaiting_code",
            Self::AdbUnavailable => "adb_unavailable",
            Self::Failed => "failed",
            Self::Unknown => "unknown",
        }
    }

    /// Stable i18n key for the status line.
    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::Paired => "pair.status.paired",
            Self::WrongCode => "pair.status.wrong_code",
            Self::Unreachable => "pair.status.unreachable",
            Self::TimedOut => "pair.status.timed_out",
            Self::AwaitingCode => "pair.status.awaiting_code",
            Self::AdbUnavailable => "pair.status.adb_unavailable",
            Self::Failed => "pair.status.failed",
            Self::Unknown => "pair.status.unknown",
        }
    }

    pub fn is_success(self) -> bool {
        self == Self::Paired
    }

    /// English fallback text for the status.
    pub fn summary(self) -> &'static str {
        match self {
            Self::Paired => "The phone is paired with this computer.",
            Self::WrongCode => "The pairing code was rejected; check the six digits on the phone.",
            Self::Unreachable => "The phone could not be reached at that address.",
            Self::TimedOut => "Pairing timed out before the phone answered.",
            Self::AwaitingCode => "adb is waiting for the pairing code on stdin.",
            Self::AdbUnavailable => "adb could not be started or its server is unusable.",
            Self::Failed => "adb refused the pairing request.",
            Self::Unknown => "adb printed an unrecognised pairing result.",
        }
    }

    pub fn action(self) -> PairAction {
        match self {
            Self::Paired => PairAction::None,
            Self::WrongCode | Self::AwaitingCode => PairAction::EnterCodeAgain,
            Self::Unreachable => PairAction::CheckNetwork,
            Self::TimedOut | Self::Failed => PairAction::Retry,
            Self::AdbUnavailable => PairAction::RestartAdb,
            Self::Unknown => PairAction::OpenLogs,
        }
    }
}

/// The concrete next step offered to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PairAction {
    None,
    EnterCodeAgain,
    CheckNetwork,
    RestartAdb,
    Retry,
    OpenLogs,
}

impl PairAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::EnterCodeAgain => "enter_code_again",
            Self::CheckNetwork => "check_network",
            Self::RestartAdb => "restart_adb",
            Self::Retry => "retry",
            Self::OpenLogs => "open_logs",
        }
    }

    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::None => "pair.action.none",
            Self::EnterCodeAgain => "pair.action.enter_code_again",
            Self::CheckNetwork => "pair.action.check_network",
            Self::RestartAdb => "pair.action.restart_adb",
            Self::Retry => "pair.action.retry",
            Self::OpenLogs => "pair.action.open_logs",
        }
    }

    /// English fallback hint; the UI should prefer the i18n key.
    pub fn hint(self) -> &'static str {
        match self {
            Self::None => "Continue to connect to the device.",
            Self::EnterCodeAgain => {
                "Open Wireless debugging on the phone and enter the current six-digit code."
            }
            Self::CheckNetwork => {
                "Check that the phone and computer are on the same network, then try again."
            }
            Self::RestartAdb => "Restart the adb server, then try pairing again.",
            Self::Retry => "Try pairing again.",
            Self::OpenLogs => "Open the console and check the full adb output.",
        }
    }
}

/// The parsed result of `adb pair`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairOutcome {
    pub status: PairStatus,
    /// Sanitised single-line excerpt of adb's output (max 240 chars).
    pub message: String,
    /// Endpoint reported by a successful pairing.
    pub endpoint: Option<String>,
    /// `guid=adb-…` reported on success: the device's wireless identity.
    pub guid: Option<String>,
}

impl PairOutcome {
    pub fn is_success(&self) -> bool {
        self.status.is_success()
    }

    pub fn action(&self) -> PairAction {
        self.status.action()
    }

    pub fn i18n_key(&self) -> &'static str {
        self.status.i18n_key()
    }
}

/// Classifies the stdout/stderr of one `adb pair` run.
///
/// adb writes success to stdout and failures to stderr, sometimes both in one
/// run (daemon startup lines plus the result), so the two streams are cleaned
/// and searched together.
pub fn parse_pair_output(stdout: &str, stderr: &str) -> PairOutcome {
    let combined = if stdout.is_empty() {
        stderr.to_string()
    } else if stderr.is_empty() {
        stdout.to_string()
    } else {
        format!("{stdout}\n{stderr}")
    };
    let cleaned = to_single_line(&strip_ansi(&combined));
    let lower = cleaned.to_ascii_lowercase();
    let message = truncate_chars(&cleaned, 240, "…");

    if lower.contains("successfully paired") {
        return PairOutcome {
            status: PairStatus::Paired,
            endpoint: extract_paired_endpoint(&cleaned),
            guid: extract_guid(&cleaned),
            message,
        };
    }

    let status = if lower.contains("enter pairing code") {
        PairStatus::AwaitingCode
    } else if contains_any(
        &lower,
        &[
            "wrong password",
            "wrong pairing code",
            "incorrect pairing code",
            "wrong code",
        ],
    ) {
        PairStatus::WrongCode
    } else if contains_any(&lower, &["timed out", "timeout", "time out"]) {
        PairStatus::TimedOut
    } else if contains_any(
        &lower,
        &[
            "adb: not found",
            "adb executable not found",
            "cannot connect to daemon",
            "could not start adb server",
            "failed to start adb server",
            "daemon not running",
            "adb server version",
        ],
    ) {
        // Before the generic connection messages: "cannot connect to daemon"
        // is an adb problem, not a phone problem.
        PairStatus::AdbUnavailable
    } else if contains_any(
        &lower,
        &[
            "connection refused",
            "cannot connect",
            "could not connect",
            "failed to connect",
            "unable to connect",
            "no route to host",
            "network is unreachable",
            "host is unreachable",
            "failed to resolve",
            "unable to resolve",
            "couldn't resolve",
            "device offline",
        ],
    ) {
        PairStatus::Unreachable
    } else if lower.contains("failed:") || lower.contains("error:") {
        PairStatus::Failed
    } else {
        PairStatus::Unknown
    };

    PairOutcome {
        status,
        message,
        endpoint: None,
        guid: None,
    }
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

/// `Successfully paired to 192.168.1.42:37123 [guid=adb-…]`.
fn extract_paired_endpoint(cleaned: &str) -> Option<String> {
    let rest = cleaned.split_once("paired to ")?.1;
    let token: String = rest
        .chars()
        .take_while(|ch| !ch.is_whitespace() && *ch != '[')
        .collect();
    validate_endpoint(&token).ok().map(str::to_string)
}

fn extract_guid(cleaned: &str) -> Option<String> {
    let rest = cleaned.split_once("[guid=")?.1;
    let guid: String = rest.chars().take_while(|ch| *ch != ']').collect();
    let guid = guid.trim();
    (!guid.is_empty() && guid.chars().all(|ch| !ch.is_control())).then(|| guid.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> PairRequest {
        PairRequest::new("192.168.1.42:37123", "123456").unwrap()
    }

    #[test]
    fn request_keeps_the_code_out_of_argv_and_debug() {
        let request = request();
        let args: Vec<String> = request
            .args()
            .into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args, ["pair", "192.168.1.42:37123"]);
        assert_eq!(request.stdin_payload(), b"123456\n");

        let debug = format!("{request:?}");
        assert!(debug.contains("192.168.1.42:37123"));
        assert!(!debug.contains("123456"));
        assert!(debug.contains("redacted"));
    }

    #[test]
    fn request_validates_endpoint_and_six_digit_code() {
        assert!(PairRequest::new("10.0.0.2:37123", " 123456 ").is_ok());
        for code in ["", "12345", "1234567", "12345a", "12 456", "１２３４５６"] {
            assert!(
                PairRequest::new("10.0.0.2:37123", code).is_err(),
                "code should be rejected: {code:?}"
            );
        }
        for endpoint in ["", "10.0.0.2", "-s", "10.0.0.2:0", "host name:5555"] {
            assert!(
                PairRequest::new(endpoint, "123456").is_err(),
                "endpoint should be rejected: {endpoint:?}"
            );
        }
    }

    #[test]
    fn parses_a_successful_pairing_with_endpoint_and_guid() {
        let outcome = parse_pair_output(
            "Successfully paired to 192.168.1.42:37123 [guid=adb-R5CT30ABC-XyZ]\n",
            "",
        );
        assert_eq!(outcome.status, PairStatus::Paired);
        assert!(outcome.is_success());
        assert_eq!(outcome.endpoint.as_deref(), Some("192.168.1.42:37123"));
        assert_eq!(outcome.guid.as_deref(), Some("adb-R5CT30ABC-XyZ"));
        assert_eq!(outcome.action(), PairAction::None);
        assert!(outcome.message.contains("Successfully paired"));
    }

    #[test]
    fn daemon_startup_lines_do_not_hide_a_success() {
        let outcome = parse_pair_output(
            "* daemon not running; starting now at tcp:5037\n\
             * daemon started successfully\n\
             Successfully paired to 10.0.0.2:37123 [guid=adb-x]\n",
            "",
        );
        assert_eq!(outcome.status, PairStatus::Paired);
    }

    #[test]
    fn classifies_a_wrong_pairing_code() {
        let outcome = parse_pair_output("", "Failed: Wrong password or connection was dropped.\n");
        assert_eq!(outcome.status, PairStatus::WrongCode);
        assert_eq!(outcome.action(), PairAction::EnterCodeAgain);
        assert!(!outcome.is_success());
    }

    #[test]
    fn classifies_an_unreachable_phone() {
        for text in [
            "error: cannot connect to 192.168.1.42:37123: Connection refused",
            "failed to connect to /192.168.1.42:37123",
            "adb: unable to connect for pairing: Connection timed out",
        ] {
            let outcome = parse_pair_output("", text);
            assert!(
                matches!(
                    outcome.status,
                    PairStatus::TimedOut | PairStatus::Unreachable
                ),
                "{text:?} classified as {:?}",
                outcome.status
            );
        }
    }

    #[test]
    fn a_timeout_is_distinct_from_a_refusal() {
        let timeout = parse_pair_output("", "error: pairing timed out");
        assert_eq!(timeout.status, PairStatus::TimedOut);
        assert_eq!(timeout.action(), PairAction::Retry);

        let refused = parse_pair_output("", "error: cannot connect: Connection refused");
        assert_eq!(refused.status, PairStatus::Unreachable);
        assert_eq!(refused.action(), PairAction::CheckNetwork);
    }

    #[test]
    fn an_stdin_prompt_is_awaiting_the_code() {
        let outcome = parse_pair_output("Enter pairing code: ", "");
        assert_eq!(outcome.status, PairStatus::AwaitingCode);
        assert_eq!(outcome.action(), PairAction::EnterCodeAgain);
    }

    #[test]
    fn an_unusable_adb_is_reported_as_such() {
        let outcome = parse_pair_output(
            "",
            "adb server version (41) doesn't match this client (36); killing...\n\
             cannot connect to daemon",
        );
        assert_eq!(outcome.status, PairStatus::AdbUnavailable);
        assert_eq!(outcome.action(), PairAction::RestartAdb);
    }

    #[test]
    fn generic_failures_and_unknown_text_fall_back_safely() {
        let failed = parse_pair_output("", "Failed: Unable to start pairing client.");
        assert_eq!(failed.status, PairStatus::Failed);
        assert_eq!(failed.action(), PairAction::Retry);

        let unknown = parse_pair_output("", "something new happened");
        assert_eq!(unknown.status, PairStatus::Unknown);
        assert_eq!(unknown.action(), PairAction::OpenLogs);
        assert_eq!(unknown.message, "something new happened");

        let empty = parse_pair_output("", "");
        assert_eq!(empty.status, PairStatus::Unknown);
        assert!(empty.message.is_empty());
    }

    #[test]
    fn output_is_sanitised_and_bounded() {
        let outcome =
            parse_pair_output("\u{1b}[31mFailed:\u{1b}[0m wrong password\nsecond line", "");
        assert_eq!(outcome.status, PairStatus::WrongCode);
        assert!(!outcome.message.contains('\n'));
        assert!(!outcome.message.contains('\u{1b}'));

        let long = parse_pair_output("", &"x".repeat(1000));
        assert!(long.message.chars().count() <= 240);
    }

    #[test]
    fn every_status_has_a_key_and_action() {
        for status in [
            PairStatus::Paired,
            PairStatus::WrongCode,
            PairStatus::Unreachable,
            PairStatus::TimedOut,
            PairStatus::AwaitingCode,
            PairStatus::AdbUnavailable,
            PairStatus::Failed,
            PairStatus::Unknown,
        ] {
            assert!(!status.as_str().is_empty());
            assert!(status.i18n_key().starts_with("pair.status."));
            assert!(!status.summary().is_empty());
            assert!(!status.action().as_str().is_empty());
            assert!(status.action().i18n_key().starts_with("pair.action."));
            assert!(!status.action().hint().is_empty());
        }
    }
}
