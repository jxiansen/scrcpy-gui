//! Integration checks against realistic adb/scrcpy output files.
//!
//! These fixtures live under `tests/fixtures/` so they can be updated from a
//! real capture without touching parser code. The unit tests beside each parser
//! cover malformed/edge inputs; this file proves the public API on whole
//! captures.

use scrcpy_desk_core::adb::{
    MdnsServiceKind, PairAction, PairRequest, PairStatus, parse_devices_devices_l,
    parse_mdns_services, parse_pair_output,
};
use scrcpy_desk_core::diagnostics::{ErrorCode, classify_error};
use scrcpy_desk_core::model::{DeviceState, Transport};
use scrcpy_desk_core::scrcpy::{
    LogLevel, ScrcpyVersion, parse_dependencies, parse_help_flags, parse_log_lines,
    parse_scrcpy_version, supports_flag,
};

#[test]
fn adb_devices_fixture_is_parsed_into_the_expected_groups() {
    let parsed = parse_devices_devices_l(include_str!("fixtures/adb_devices_l.txt"));
    assert_eq!(parsed.devices.len(), 6);

    let ready: Vec<_> = parsed.ready().collect();
    assert_eq!(ready.len(), 3);
    assert_eq!(parsed.unauthorized().count(), 1);
    assert_eq!(parsed.unavailable().count(), 3);

    let usb = parsed.find("ZY22MGW35T").unwrap();
    assert_eq!(usb.state, DeviceState::Device);
    assert_eq!(usb.transport, Transport::Usb);
    assert_eq!(usb.label(), "SM S911B");

    assert_eq!(
        parsed.find("192.168.1.50:5555").unwrap().transport,
        Transport::Tcp
    );
    assert_eq!(
        parsed
            .find("adb-ZY22MGW35T-Z3uXXq._adb-tls-connect._tcp")
            .unwrap()
            .transport,
        Transport::Mdns
    );
    assert_eq!(
        parsed.find("emulator-5554").unwrap().state,
        DeviceState::Unauthorized
    );
    assert_eq!(
        parsed.find("0123456789ABCDEF").unwrap().state,
        DeviceState::Offline
    );
    assert_eq!(
        parsed.find("????????????").unwrap().state,
        DeviceState::NoPermissions
    );
}

#[test]
fn mdns_fixture_separates_pairing_from_connect() {
    let services = parse_mdns_services(include_str!("fixtures/adb_mdns_services.txt"));
    assert_eq!(services.len(), 3);
    assert_eq!(services[0].kind, MdnsServiceKind::Pairing);
    assert!(services[0].is_pairing());
    assert_eq!(services[1].kind, MdnsServiceKind::Connect);
    assert!(services[1].is_connect());
    assert_eq!(services[2].kind, MdnsServiceKind::Legacy);
    assert_eq!(services[0].endpoint(), "192.168.1.42:37123");
}

#[test]
fn pairing_fixtures_classify_each_adb_result() {
    let success = parse_pair_output(include_str!("fixtures/adb_pair_success.txt"), "");
    assert_eq!(success.status, PairStatus::Paired);
    assert_eq!(success.endpoint.as_deref(), Some("192.168.1.42:37123"));
    assert_eq!(success.guid.as_deref(), Some("adb-R5CT30ABC-XyZ"));
    assert_eq!(success.action(), PairAction::None);

    let wrong_code = parse_pair_output(include_str!("fixtures/adb_pair_wrong_code.txt"), "");
    assert_eq!(wrong_code.status, PairStatus::WrongCode);
    assert_eq!(wrong_code.action(), PairAction::EnterCodeAgain);

    let refused = parse_pair_output(include_str!("fixtures/adb_pair_refused.txt"), "");
    assert_eq!(refused.status, PairStatus::Unreachable);
    assert_eq!(refused.action(), PairAction::CheckNetwork);

    let timeout = parse_pair_output(include_str!("fixtures/adb_pair_timeout.txt"), "");
    assert_eq!(timeout.status, PairStatus::TimedOut);
    assert_eq!(timeout.action(), PairAction::Retry);

    let prompt = parse_pair_output(include_str!("fixtures/adb_pair_prompt.txt"), "");
    assert_eq!(prompt.status, PairStatus::AwaitingCode);
    assert_eq!(prompt.action(), PairAction::EnterCodeAgain);

    let unavailable = parse_pair_output(include_str!("fixtures/adb_pair_adb_unavailable.txt"), "");
    assert_eq!(unavailable.status, PairStatus::AdbUnavailable);
    assert_eq!(unavailable.action(), PairAction::RestartAdb);
}

#[test]
fn a_pairing_request_keeps_the_code_on_stdin() {
    let request = PairRequest::new("192.168.1.42:37123", "123456").unwrap();
    let args: Vec<String> = request
        .args()
        .into_iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert_eq!(args, ["pair", "192.168.1.42:37123"]);
    assert_eq!(request.stdin_payload(), b"123456\n");
    assert!(!format!("{request:?}").contains("123456"));
}

#[test]
fn version_and_help_fixtures_probe_capabilities() {
    let version_text = include_str!("fixtures/scrcpy_version.txt");
    assert_eq!(
        parse_scrcpy_version(version_text),
        Some(ScrcpyVersion::new(5, 0, Some(1)))
    );
    let dependencies = parse_dependencies(version_text);
    assert_eq!(dependencies.get("SDL").map(String::as_str), Some("3.2.10"));
    assert_eq!(
        dependencies.get("libavcodec").map(String::as_str),
        Some("61.19.100")
    );

    let help = include_str!("fixtures/scrcpy_help.txt");
    let flags = parse_help_flags(help);
    assert!(flags.contains("--record"));
    assert!(flags.contains("--record-format"));
    assert!(flags.contains("--new-display"));
    assert!(supports_flag(help, "--no-control"));
    assert!(!supports_flag(help, "--gamepad"));
}

#[test]
fn error_log_fixture_classifies_each_error_line() {
    let lines = parse_log_lines(include_str!("fixtures/scrcpy_error.log"));
    let errors: Vec<_> = lines
        .iter()
        .filter(|line| line.level == LogLevel::Error)
        .map(|line| classify_error(&line.text).code)
        .collect();
    assert_eq!(
        errors,
        vec![ErrorCode::VideoEncoderFailed, ErrorCode::VideoStreamFailed]
    );

    let warning = lines
        .iter()
        .find(|line| line.level == LogLevel::Warn)
        .unwrap();
    assert_eq!(
        classify_error(&warning.text).code,
        ErrorCode::AudioCodecFailed
    );
    assert_eq!(
        classify_error("adb: more than one device/emulator").code,
        ErrorCode::MultipleDevices
    );
}
