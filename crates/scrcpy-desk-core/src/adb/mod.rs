//! adb-facing pure logic: output parsers and argument builders.
//!
//! Nothing in this module spawns `adb`; the app's supervisor does that and
//! hands the stdout/stderr text to these functions.

pub mod commands;
pub mod listings;
pub mod mdns;
pub mod pair;
pub mod devices {
    //! Re-export of the device-row parser, kept as a submodule for symmetry
    //! with `src/adb/devices/` in the design document.
    pub use crate::model::device::{
        AdbDevices, Device, DeviceState, Transport, apply_friendly_names, extract_device_model,
        friendly_name_command, friendly_name_from_getprop, is_emulator_serial, is_mdns_serial,
        is_tcp_serial, parse_device_line, parse_devices_devices_l,
    };
}

pub use commands::{
    connect_args, devices_args, disconnect_args, kill_server_args, mdns_services_args,
    screencap_args, screencap_argv, shell_args, start_server_args, validate_endpoint,
    wait_for_device_args,
};
pub use devices::{
    AdbDevices, Device, DeviceState, Transport, apply_friendly_names, extract_device_model,
    friendly_name_command, friendly_name_from_getprop, is_emulator_serial, is_mdns_serial,
    is_tcp_serial, parse_device_line, parse_devices_devices_l,
};
pub use listings::{
    AppEntry, CameraInfo, CameraSize, DisplayInfo, VideoEncoder, parse_app_list, parse_camera_list,
    parse_camera_sizes, parse_display_list, parse_video_encoders,
};
pub use mdns::{MdnsService, MdnsServiceKind, parse_mdns_line, parse_mdns_services};
pub use pair::{PairAction, PairOutcome, PairRequest, PairStatus, parse_pair_output};
