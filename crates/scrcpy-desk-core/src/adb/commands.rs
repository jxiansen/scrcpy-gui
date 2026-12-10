//! Pure argument builders for the adb commands the app runs.
//!
//! Keeping these as `Vec<OsString>` (never a joined shell string) means a
//! device serial, endpoint or shell command can never turn into an extra
//! option. Wireless pairing lives in [`crate::adb::pair`] because its secret
//! travels on stdin, not in argv.

use std::ffi::OsString;

use crate::error::CoreError;

/// `adb devices -l`.
pub fn devices_args() -> Vec<OsString> {
    vec!["devices".into(), "-l".into()]
}

/// `adb mdns services`.
pub fn mdns_services_args() -> Vec<OsString> {
    vec!["mdns".into(), "services".into()]
}

/// `adb connect <endpoint>`.
pub fn connect_args(endpoint: &str) -> Result<Vec<OsString>, CoreError> {
    let endpoint = validate_endpoint(endpoint)?;
    Ok(vec!["connect".into(), endpoint.into()])
}

/// `adb disconnect <endpoint>`.
pub fn disconnect_args(endpoint: &str) -> Result<Vec<OsString>, CoreError> {
    let endpoint = validate_endpoint(endpoint)?;
    Ok(vec!["disconnect".into(), endpoint.into()])
}

/// `adb -s <serial> shell <command>`.
pub fn shell_args(serial: &str, command: &str) -> Result<Vec<OsString>, CoreError> {
    let serial = validate_serial(serial)?;
    if command.trim().is_empty() {
        return Err(CoreError::InvalidInput("shell command is empty".into()));
    }
    if command.contains(['\0', '\r', '\n']) {
        return Err(CoreError::InvalidInput(
            "shell command contains a line break or NUL".into(),
        ));
    }
    Ok(vec![
        "-s".into(),
        serial.into(),
        "shell".into(),
        command.into(),
    ])
}

/// `adb -s <serial> exec-out screencap -p`.
///
/// `exec-out` keeps the PNG binary-clean (no pty), so stdout is the image.
/// The serial is validated like every other serial-bearing command.
pub fn screencap_args(serial: &str) -> Result<Vec<OsString>, CoreError> {
    let serial = validate_serial(serial)?;
    Ok(vec![
        "-s".into(),
        serial.into(),
        "exec-out".into(),
        "screencap".into(),
        "-p".into(),
    ])
}

/// [`screencap_args`] under the name used in the CPUI design document.
pub use self::screencap_args as screencap_argv;

/// `adb -s <serial> wait-for-device`.
pub fn wait_for_device_args(serial: &str) -> Result<Vec<OsString>, CoreError> {
    let serial = validate_serial(serial)?;
    Ok(vec!["-s".into(), serial.into(), "wait-for-device".into()])
}

/// `adb kill-server`.
pub fn kill_server_args() -> Vec<OsString> {
    vec!["kill-server".into()]
}

/// `adb start-server`.
pub fn start_server_args() -> Vec<OsString> {
    vec!["start-server".into()]
}

/// `adb start-server` and friends print their own diagnostics; a serial only
/// needs to be a non-option token.
fn validate_serial(serial: &str) -> Result<&str, CoreError> {
    let serial = serial.trim();
    if serial.is_empty() {
        return Err(CoreError::InvalidInput("device serial is empty".into()));
    }
    if serial.len() > 255 {
        return Err(CoreError::InvalidInput("device serial is too long".into()));
    }
    if serial.starts_with('-') {
        return Err(CoreError::InvalidInput(
            "device serial must not start with '-'".into(),
        ));
    }
    if serial.chars().any(|ch| ch.is_control()) {
        return Err(CoreError::InvalidInput(
            "device serial contains control characters".into(),
        ));
    }
    Ok(serial)
}

/// Validates `host:port` (IPv4, hostname or bracketed IPv6).
///
/// Rejects whitespace, control characters, a leading `-` (option injection),
/// missing/zero/out-of-range ports and unbracketed IPv6 (ambiguous).
pub fn validate_endpoint(endpoint: &str) -> Result<&str, CoreError> {
    let endpoint = endpoint.trim();
    if endpoint.is_empty() {
        return Err(CoreError::InvalidInput("endpoint is empty".into()));
    }
    if endpoint.len() > 255 {
        return Err(CoreError::InvalidInput("endpoint is too long".into()));
    }
    if endpoint.starts_with('-') {
        return Err(CoreError::InvalidInput(
            "endpoint must not start with '-'".into(),
        ));
    }
    if endpoint
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err(CoreError::InvalidInput(
            "endpoint contains whitespace or control characters".into(),
        ));
    }

    let (host, port) = if let Some(rest) = endpoint.strip_prefix('[') {
        let Some((host, rest)) = rest.split_once(']') else {
            return Err(CoreError::InvalidInput(
                "bracketed IPv6 endpoint is missing ']'".into(),
            ));
        };
        let Some(port) = rest.strip_prefix(':') else {
            return Err(CoreError::InvalidInput(
                "bracketed IPv6 endpoint is missing ':port'".into(),
            ));
        };
        (host, port)
    } else {
        // Unbracketed IPv6 (more than one colon) is ambiguous and rejected.
        let mut parts = endpoint.rsplitn(2, ':');
        let port = parts.next().unwrap_or("");
        let Some(host) = parts.next() else {
            return Err(CoreError::InvalidInput("endpoint must be host:port".into()));
        };
        if host.contains(':') {
            return Err(CoreError::InvalidInput(
                "IPv6 endpoints must use [address]:port".into(),
            ));
        }
        (host, port)
    };

    if host.is_empty() {
        return Err(CoreError::InvalidInput("endpoint host is empty".into()));
    }
    if port.is_empty() || !port.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(CoreError::InvalidInput(
            "endpoint port is not numeric".into(),
        ));
    }
    let port: u16 = port
        .parse()
        .map_err(|_| CoreError::InvalidInput("endpoint port is out of range".into()))?;
    if port == 0 {
        return Err(CoreError::InvalidInput(
            "endpoint port must be non-zero".into(),
        ));
    }
    Ok(endpoint)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(args: Vec<OsString>) -> Vec<String> {
        args.into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn list_commands_are_exact() {
        assert_eq!(strings(devices_args()), ["devices", "-l"]);
        assert_eq!(strings(mdns_services_args()), ["mdns", "services"]);
        assert_eq!(strings(kill_server_args()), ["kill-server"]);
        assert_eq!(strings(start_server_args()), ["start-server"]);
    }

    #[test]
    fn connect_builds_argv_not_shell() {
        assert_eq!(
            strings(connect_args("192.168.1.42:39555").unwrap()),
            ["connect", "192.168.1.42:39555"]
        );
        assert_eq!(
            strings(shell_args("ZY22MGW35T", "getprop ro.product.model").unwrap()),
            ["-s", "ZY22MGW35T", "shell", "getprop ro.product.model"]
        );
        assert_eq!(
            strings(wait_for_device_args("emulator-5554").unwrap()),
            ["-s", "emulator-5554", "wait-for-device"]
        );
    }

    #[test]
    fn accepts_bracketed_ipv6_endpoints() {
        assert!(connect_args("[fe80::1]:5555").is_ok());
        assert!(connect_args("adb-X._adb-tls-connect._tcp:5555").is_ok());
        assert!(connect_args("localhost:5037").is_ok());
    }

    #[test]
    fn rejects_endpoints_that_could_inject_options() {
        for endpoint in [
            "",
            "-s",
            "1.2.3.4:5555 --help",
            "1.2.3.4",
            "1.2.3.4:",
            "1.2.3.4:0",
            "1.2.3.4:99999",
            "1.2.3.4:abc",
            "::1:5555",
            "[::1]",
            "[::1]:",
            "host\t:5555",
        ] {
            assert!(
                connect_args(endpoint).is_err(),
                "endpoint should be rejected: {endpoint:?}"
            );
        }
    }

    #[test]
    fn screencap_uses_exec_out_and_the_validated_serial() {
        assert_eq!(
            strings(screencap_args("emulator-5554").unwrap()),
            ["-s", "emulator-5554", "exec-out", "screencap", "-p"]
        );
        assert_eq!(
            strings(screencap_argv("emulator-5554").unwrap()),
            ["-s", "emulator-5554", "exec-out", "screencap", "-p"]
        );
        for serial in ["", "--help", "bad\nserial", "x".repeat(256).as_str()] {
            assert!(
                screencap_args(serial).is_err(),
                "serial should be rejected: {serial:?}"
            );
        }
    }

    #[test]
    fn serial_validation_rejects_empty_and_options() {
        assert!(shell_args("", "true").is_err());
        assert!(shell_args("--help", "true").is_err());
        assert!(shell_args("bad\nserial", "true").is_err());
        assert!(wait_for_device_args(" ").is_err());
    }

    #[test]
    fn shell_commands_must_be_single_line() {
        assert!(shell_args("SERIAL", "").is_err());
        assert!(shell_args("SERIAL", "getprop\nrm -rf /").is_err());
        assert!(shell_args("SERIAL", "getprop\0").is_err());
    }
}
