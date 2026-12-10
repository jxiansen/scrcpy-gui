//! Domain models shared by the parser, the argument builder and the UI.

pub mod config;
pub mod device;

pub use config::{ConfigWarning, ScrcpyConfig, SessionMode};
pub use device::{
    AdbDevices, Device, DeviceState, Transport, apply_friendly_names, friendly_name_command,
    friendly_name_from_getprop, is_emulator_serial, is_mdns_serial, is_tcp_serial,
    parse_device_line, parse_devices_devices_l,
};
