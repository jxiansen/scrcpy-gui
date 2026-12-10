//! Device model plus the friendly-name rules ported from the old backend.
//!
//! The parser is tolerant by design: `adb` output is not a stable protocol, and
//! a single malformed line must never discard the other devices.

use serde::{Deserialize, Serialize};

/// The `adb devices` state token for a device.
///
/// `NoPermissions` is not reported as the state column by modern adb on Linux;
/// it appears as the whole reason after the serial (`????????????  no
/// permissions (...)`), but the UI needs to distinguish it from `offline`, so
/// the parser normalises it into a dedicated variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceState {
    Device,
    Offline,
    Unauthorized,
    NoPermissions,
    Authorizing,
    Unknown,
    Bootloader,
    Recovery,
    Sideload,
    Host,
    Connecting,
}

impl DeviceState {
    /// Parses a state token exactly as adb prints it.
    pub fn parse(token: &str) -> Option<Self> {
        let token = token.trim();
        // Order does not matter: exact match only.
        Some(match token {
            "device" => Self::Device,
            "offline" => Self::Offline,
            "unauthorized" => Self::Unauthorized,
            "authorizing" => Self::Authorizing,
            "unknown" => Self::Unknown,
            "bootloader" => Self::Bootloader,
            "recovery" => Self::Recovery,
            "sideload" => Self::Sideload,
            "host" => Self::Host,
            "connecting" => Self::Connecting,
            _ => return None,
        })
    }

    /// The token adb prints (except for the synthetic `no_permissions` state).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Device => "device",
            Self::Offline => "offline",
            Self::Unauthorized => "unauthorized",
            Self::NoPermissions => "no permissions",
            Self::Authorizing => "authorizing",
            Self::Unknown => "unknown",
            Self::Bootloader => "bootloader",
            Self::Recovery => "recovery",
            Self::Sideload => "sideload",
            Self::Host => "host",
            Self::Connecting => "connecting",
        }
    }

    /// Only the exact `device` state is usable for a scrcpy session.
    pub fn is_ready(self) -> bool {
        matches!(self, Self::Device)
    }

    /// Stable i18n key suffix for the state badge.
    pub fn message_key(self) -> &'static str {
        match self {
            Self::Device => "device.state.ready",
            Self::Offline => "device.state.offline",
            Self::Unauthorized => "device.state.unauthorized",
            Self::NoPermissions => "device.state.no_permissions",
            Self::Authorizing => "device.state.authorizing",
            Self::Unknown => "device.state.unknown",
            Self::Bootloader => "device.state.bootloader",
            Self::Recovery => "device.state.recovery",
            Self::Sideload => "device.state.sideload",
            Self::Host => "device.state.host",
            Self::Connecting => "device.state.connecting",
        }
    }
}

/// How the device is attached, inferred from its serial.
///
/// This is a heuristic (adb has no machine-readable transport column for all
/// versions), but it is stable across USB, emulator, `ip:port` and mDNS serials.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    Usb,
    Tcp,
    Emulator,
    Mdns,
}

impl Transport {
    /// Infers the transport from an adb serial.
    pub fn from_serial(serial: &str) -> Self {
        if is_emulator_serial(serial) {
            return Self::Emulator;
        }
        if is_mdns_serial(serial) {
            return Self::Mdns;
        }
        if is_tcp_serial(serial) {
            return Self::Tcp;
        }
        Self::Usb
    }
}

/// A device as reported by `adb devices -l`, eventually enriched with a
/// `getprop`-derived display name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub serial: String,
    pub state: DeviceState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub transport: Transport,
    /// Friendly name from `getprop` (market name / AVD name), if already known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

impl Device {
    /// Creates a device with no model/display name.
    pub fn new(serial: impl Into<String>, state: DeviceState) -> Self {
        let serial = serial.into();
        let transport = Transport::from_serial(&serial);
        Self {
            serial,
            state,
            model: None,
            transport,
            display_name: None,
        }
    }

    /// The best label for the UI: friendly name, then `model:` field, then the
    /// raw serial.
    pub fn label(&self) -> &str {
        self.display_name
            .as_deref()
            .or(self.model.as_deref())
            .unwrap_or(&self.serial)
    }

    /// Attaches a `getprop` result, sanitising it for display.
    pub fn set_display_name(&mut self, name: Option<String>) {
        self.display_name = name.as_deref().and_then(crate::text::sanitize_display_name);
    }
}

/// Result of parsing the whole `adb devices -l` stdout.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdbDevices {
    pub devices: Vec<Device>,
    /// `* daemon ...` / `adb server ...` informational lines (stdout or stderr
    /// combined); they are never devices.
    pub daemon_lines: Vec<String>,
    /// Lines that looked like device rows but had no recognised state token.
    pub unparsed: Vec<String>,
    pub header_seen: bool,
}

impl AdbDevices {
    /// Devices usable for a session.
    pub fn ready(&self) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(|device| device.state.is_ready())
    }

    /// Devices waiting for the RSA debugging prompt.
    pub fn unauthorized(&self) -> impl Iterator<Item = &Device> {
        self.devices
            .iter()
            .filter(|device| device.state == DeviceState::Unauthorized)
    }

    /// Devices that adb knows but cannot use right now.
    pub fn unavailable(&self) -> impl Iterator<Item = &Device> {
        self.devices
            .iter()
            .filter(|device| !device.state.is_ready())
    }

    /// Looks a device up by exact serial.
    pub fn find(&self, serial: &str) -> Option<&Device> {
        self.devices.iter().find(|device| device.serial == serial)
    }
}

/// Parses `adb devices -l` output.
///
/// Handles the header, daemon/diagnostic lines, CRLF, Windows trailing spaces,
/// mDNS serials containing spaces (conflict resolution appends ` (2)`), the
/// `no permissions` Linux case and empty output.
pub fn parse_devices_devices_l(output: &str) -> AdbDevices {
    let mut result = AdbDevices::default();
    for raw_line in output.lines() {
        let line = raw_line.trim_end_matches('\r').trim();
        if line.is_empty() {
            continue;
        }
        if is_header(line) {
            result.header_seen = true;
            continue;
        }
        if is_daemon_line(line) {
            result.daemon_lines.push(line.to_string());
            continue;
        }
        match parse_device_line(line) {
            Some(device) => result.devices.push(device),
            None => result.unparsed.push(line.to_string()),
        }
    }
    result
}

/// Parses one device row (without the header).
///
/// The serial can contain spaces when adb disambiguates two mDNS names, so the
/// state is found as the first token that is a known ADB state rather than by
/// splitting at the first whitespace. Anything after the state is `-l` metadata.
pub fn parse_device_line(line: &str) -> Option<Device> {
    let line = line.trim_end_matches('\r').trim();
    if line.is_empty() || is_header(line) || is_daemon_line(line) {
        return None;
    }

    if let Some(reason_start) = line.find("no permissions") {
        let serial = line[..reason_start].trim();
        if serial.is_empty() {
            return None;
        }
        let mut device = Device::new(serial, DeviceState::NoPermissions);
        // A `model:` field is normally absent on this row, but tolerate one.
        device.model = extract_device_model(line);
        return Some(device);
    }

    let tokens: Vec<&str> = line.split_whitespace().collect();
    let state_index = tokens
        .iter()
        .position(|token| DeviceState::parse(token).is_some())?;
    if state_index == 0 {
        return None;
    }
    let serial = tokens[..state_index].join(" ");
    let state = DeviceState::parse(tokens[state_index])?;
    let mut device = Device::new(serial, state);
    device.model = extract_device_model(line);
    Some(device)
}

/// Extracts the `model:` field from an `adb devices -l` row.
///
/// adb replaces spaces in the model with underscores; they are turned back into
/// spaces. This is a display fallback, not a substitute for `getprop`.
pub fn extract_device_model(line: &str) -> Option<String> {
    let model = line
        .split_whitespace()
        .find_map(|token| token.strip_prefix("model:"))?;
    let model = model.replace('_', " ");
    crate::text::sanitize_display_name(&model)
}

fn is_header(line: &str) -> bool {
    line.starts_with("List of devices attached")
}

fn is_daemon_line(line: &str) -> bool {
    line.starts_with('*')
        || line.starts_with("adb server")
        || line.to_ascii_lowercase().starts_with("daemon ")
}

/// Whether a serial is an Android emulator (`emulator-5554`).
pub fn is_emulator_serial(serial: &str) -> bool {
    serial
        .strip_prefix("emulator-")
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit()))
}

/// Whether a serial is an mDNS wireless-debugging name (with or without the
/// conflict-resolution suffix).
pub fn is_mdns_serial(serial: &str) -> bool {
    serial.contains("._adb-tls-") || serial.ends_with("._adb._tcp")
}

/// Whether a serial is `host:port` (IPv4 or bracketed IPv6).
pub fn is_tcp_serial(serial: &str) -> bool {
    let Some((host, port)) = serial.rsplit_once(':') else {
        return false;
    };
    !host.is_empty()
        && !port.is_empty()
        && port.chars().all(|ch| ch.is_ascii_digit())
        && port.len() <= 5
}

/// The `adb shell` snippet that produces the friendly-name input lines.
pub fn friendly_name_command(serial: &str) -> &'static str {
    if is_emulator_serial(serial) {
        "getprop ro.boot.qemu.avd_name; getprop ro.kernel.qemu.avd_name"
    } else {
        "m=$(getprop ro.product.marketname); \
         m=${m:-$(getprop ro.vendor.oplus.market.name)}; \
         m=${m:-$(getprop ro.config.marketing_name)}; \
         m=${m:-$(getprop ro.product.vendor.marketname)}; \
         echo $m; getprop ro.product.manufacturer; getprop ro.product.model"
    }
}

/// Turns the output of [`friendly_name_command`] into a display label.
///
/// Emulators show the first non-empty line (the AVD name) plus the serial;
/// physical devices prefer the market name, then `manufacturer model`, then the
/// model alone. Underscores in AVD names become spaces.
pub fn friendly_name_from_getprop(serial: &str, output: &str) -> Option<String> {
    let parts: Vec<&str> = output.lines().map(str::trim).collect();
    if is_emulator_serial(serial) {
        return parts.iter().find(|part| !part.is_empty()).and_then(|part| {
            crate::text::sanitize_display_name(&format!("{} ({serial})", part.replace('_', " ")))
        });
    }

    let market = parts.first().copied().unwrap_or("");
    let manufacturer = parts.get(1).copied().unwrap_or("");
    let model = parts.get(2).copied().unwrap_or("");
    let name = if !market.is_empty() {
        market.to_string()
    } else if !manufacturer.is_empty()
        && !model.is_empty()
        && !model
            .to_lowercase()
            .starts_with(&manufacturer.to_lowercase())
    {
        format!("{manufacturer} {model}")
    } else if !model.is_empty() {
        model.to_string()
    } else {
        return None;
    };
    crate::text::sanitize_display_name(&name)
}

/// Applies a `serial -> display name` map to a slice of devices in place.
pub fn apply_friendly_names(
    devices: &mut [Device],
    names: &std::collections::HashMap<String, String>,
) {
    for device in devices {
        if let Some(name) = names.get(&device.serial) {
            device.set_display_name(Some(name.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIXED_DEVICES: &str = "List of devices attached\r\n\
        ZY22MGW35T            device usb:1-1 product:foo model:SM_S911B device:baz transport_id:1   \r\n\
        192.168.1.50:5555     device product:foo model:Pixel_8 transport_id:2\r\n\
        adb-ZY22MGW35T-Z3uXXq._adb-tls-connect._tcp device product:foo transport_id:3\r\n\
        adb-ZY22MGW35T-Z3uXXq (2)._adb-tls-connect._tcp device product:foo transport_id:4\r\n\
        emulator-5554         unauthorized usb:2-1 transport_id:5\r\n\
        0123456789ABCDEF      offline usb:3-1 transport_id:6\r\n\
        ????????????          no permissions (user in plugdev group; are your udev rules wrong?); see [http://developer.android.com/tools/device.html]\r\n";

    #[test]
    fn parses_mixed_devices_and_metadata() {
        let parsed = parse_devices_devices_l(MIXED_DEVICES);
        assert!(parsed.header_seen);
        assert_eq!(parsed.devices.len(), 7);
        assert!(parsed.unparsed.is_empty());

        let usb = parsed.find("ZY22MGW35T").unwrap();
        assert_eq!(usb.state, DeviceState::Device);
        assert_eq!(usb.transport, Transport::Usb);
        assert_eq!(usb.model.as_deref(), Some("SM S911B"));

        let tcp = parsed.find("192.168.1.50:5555").unwrap();
        assert_eq!(tcp.transport, Transport::Tcp);
        assert_eq!(tcp.model.as_deref(), Some("Pixel 8"));

        let mdns = parsed
            .find("adb-ZY22MGW35T-Z3uXXq (2)._adb-tls-connect._tcp")
            .unwrap();
        assert_eq!(mdns.transport, Transport::Mdns);

        let emulator = parsed.find("emulator-5554").unwrap();
        assert_eq!(emulator.state, DeviceState::Unauthorized);
        assert_eq!(emulator.transport, Transport::Emulator);

        let offline = parsed.find("0123456789ABCDEF").unwrap();
        assert_eq!(offline.state, DeviceState::Offline);

        let denied = parsed.find("????????????").unwrap();
        assert_eq!(denied.state, DeviceState::NoPermissions);
        assert_eq!(denied.transport, Transport::Usb);
    }

    #[test]
    fn exposes_ready_unauthorized_and_unavailable_groups() {
        let parsed = parse_devices_devices_l(MIXED_DEVICES);
        assert_eq!(parsed.ready().count(), 4);
        assert_eq!(parsed.unauthorized().count(), 1);
        assert_eq!(parsed.unavailable().count(), 3);
    }

    #[test]
    fn empty_output_is_an_empty_list() {
        assert_eq!(parse_devices_devices_l(""), AdbDevices::default());
        let header_only = parse_devices_devices_l("List of devices attached\r\n\r\n");
        assert!(header_only.header_seen);
        assert!(header_only.devices.is_empty());
        assert!(header_only.unparsed.is_empty());
    }

    #[test]
    fn daemon_lines_are_not_devices() {
        let output = "List of devices attached\n\
            * daemon not running; starting now at tcp:5037\n\
            * daemon started successfully\n\
            adb server version (41) doesn't match this client (36); killing...\n\
            ZY22MGW35T\tdevice\n";
        let parsed = parse_devices_devices_l(output);
        assert_eq!(parsed.devices.len(), 1);
        assert_eq!(parsed.daemon_lines.len(), 3);
        assert!(parsed.unparsed.is_empty());
    }

    #[test]
    fn malformed_rows_are_reported_without_losing_good_rows() {
        let output = "List of devices attached\n\
            this row has no state\n\
            ZY22MGW35T device\n\
            device\n";
        let parsed = parse_devices_devices_l(output);
        assert_eq!(parsed.devices.len(), 1);
        assert_eq!(parsed.unparsed, vec!["this row has no state", "device"]);
    }

    #[test]
    fn windows_trailing_spaces_and_crlf_are_tolerated() {
        let parsed =
            parse_devices_devices_l("List of devices attached\r\nZY22MGW35T   device   \r\n");
        assert_eq!(parsed.ready().count(), 1);
        assert_eq!(parsed.devices[0].serial, "ZY22MGW35T");
    }

    #[test]
    fn serial_shapes_are_classified() {
        assert_eq!(Transport::from_serial("emulator-5554"), Transport::Emulator);
        assert_eq!(Transport::from_serial("192.168.0.2:5555"), Transport::Tcp);
        assert_eq!(
            Transport::from_serial("adb-ABC-DEF._adb-tls-connect._tcp"),
            Transport::Mdns
        );
        assert_eq!(Transport::from_serial("ZY22MGW35T"), Transport::Usb);
        assert_eq!(Transport::from_serial("[fe80::1]:5555"), Transport::Tcp);
    }

    #[test]
    fn friendly_name_prefers_market_name() {
        assert_eq!(
            friendly_name_from_getprop("ZY22MGW35T", "Pixel 8 Pro\nGoogle\nPixel 8 Pro\n"),
            Some("Pixel 8 Pro".to_string())
        );
    }

    #[test]
    fn friendly_name_combines_manufacturer_and_model() {
        assert_eq!(
            friendly_name_from_getprop("ZY22MGW35T", "\nSamsung\nSM-S911B\n"),
            Some("Samsung SM-S911B".to_string())
        );
        assert_eq!(
            friendly_name_from_getprop("ZY22MGW35T", "\nSamsung\nSamsung SM-S911B\n"),
            Some("Samsung SM-S911B".to_string())
        );
    }

    #[test]
    fn friendly_name_uses_model_alone_and_rejects_empty_output() {
        assert_eq!(
            friendly_name_from_getprop("ZY22MGW35T", "\n\nSM-S911B\n"),
            Some("SM-S911B".to_string())
        );
        assert_eq!(friendly_name_from_getprop("ZY22MGW35T", "\n\n\n"), None);
    }

    #[test]
    fn friendly_name_for_emulator_uses_avd_and_serial() {
        assert_eq!(
            friendly_name_from_getprop("emulator-5554", "Pixel_7_API_34\n"),
            Some("Pixel 7 API 34 (emulator-5554)".to_string())
        );
    }

    #[test]
    fn friendly_name_strips_bidi_controls() {
        assert_eq!(
            friendly_name_from_getprop("ZY22MGW35T", "Pixel\u{202e} 8\n\n"),
            Some("Pixel 8".to_string())
        );
    }

    #[test]
    fn device_label_falls_back_from_name_to_model_to_serial() {
        let mut device = Device::new("SERIAL", DeviceState::Device);
        assert_eq!(device.label(), "SERIAL");
        device.model = Some("Pixel 8".to_string());
        assert_eq!(device.label(), "Pixel 8");
        device.set_display_name(Some("My phone".to_string()));
        assert_eq!(device.label(), "My phone");
    }

    #[test]
    fn model_underscores_become_spaces() {
        assert_eq!(
            extract_device_model("ZY22MGW35T device product:foo model:SM_S911B transport_id:1"),
            Some("SM S911B".to_string())
        );
        assert_eq!(extract_device_model("ZY22MGW35T device"), None);
    }

    #[test]
    fn emulator_detection_is_strict() {
        assert!(is_emulator_serial("emulator-5554"));
        assert!(!is_emulator_serial("emulator-"));
        assert!(!is_emulator_serial("emulator-abc"));
        assert!(!is_emulator_serial("EMULATOR-5554"));
    }

    #[test]
    fn serial_state_token_boundaries_do_not_confuse_fields() {
        let device = parse_device_line("SERIAL device usb:1-1 model:device").unwrap();
        assert_eq!(device.serial, "SERIAL");
        assert_eq!(device.state, DeviceState::Device);
    }
}
