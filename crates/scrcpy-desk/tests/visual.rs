//! Visual golden gate for the CPUI shell.
//!
//! The gate draws the library's own code: `scrcpy_desk` exposes the modules the
//! application runs, so this test imports them instead of including the sources
//! by path. Only the view side is involved — state, backend commands, catalogs,
//! theme and the views. The supervisor, the real backend and the window
//! lifecycle stay out, and so does every process, clipboard or window call.
//!
//! ```text
//! cargo test -p scrcpy-desk --test visual
//! SCRCPY_DESK_BLESS=1 cargo test -p scrcpy-desk --test visual
//! ```
//!
//! Goldens live in `tests/golden/`. A failed comparison writes
//! `target/visual-out/<scene>.actual.png` and `<scene>.diff.png` and names them
//! in the panic message.

use std::path::{Path, PathBuf};
use std::time::Instant;

use cpui::accesskit::Role;
use cpui::{App, Context, Offscreen, Ui};

use scrcpy_desk::backend::Command;
use scrcpy_desk::state::{
    DeskState, DeviceKey, Health, LaunchMode, MAIN_MIN_HEIGHT, Route, WirelessLink,
};
use scrcpy_desk::{i18n, theme, view};

/// Goldens are compared per channel: at most this much difference, on at most
/// this share of the pixels, still passes (antialiasing, font hinting and the
/// odd re-measured glyph).
const CHANNEL_TOLERANCE: u8 = 4;
const PIXEL_SHARE_TOLERANCE: f64 = 0.005;

/// One deterministic frame: the demo state and a clock that never moves, so
/// the session timer reads exactly 14:32.
struct Scene {
    state: DeskState,
    commands: Vec<Command>,
    now: Instant,
    dark: bool,
}

impl App for Scene {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        view::render(
            ui,
            &mut self.state,
            &mut self.commands,
            self.now,
            "Demo backend",
        );
    }
}

impl Scene {
    fn new(route: Route, dark: bool) -> Scene {
        let now = Instant::now();
        let mut scene = Scene {
            state: DeskState::demo(now),
            commands: Vec::new(),
            now,
            dark,
        };
        scene.state.route = route;
        scene
    }
}

/// The scenes the gate pins: both themes of the Device route, the Settings
/// route, and the compact rail at the 900 px width where it takes over.
fn scenes() -> Vec<(&'static str, Scene, f32, f32)> {
    vec![
        (
            "device-dark",
            Scene::new(Route::Device, true),
            1200.0,
            890.0,
        ),
        (
            "device-light",
            Scene::new(Route::Device, false),
            1200.0,
            890.0,
        ),
        (
            "settings-light",
            Scene::new(Route::Settings, false),
            1200.0,
            890.0,
        ),
        (
            "narrow-900-dark",
            Scene::new(Route::Device, true),
            900.0,
            640.0,
        ),
        (
            "small-1080x746",
            Scene::new(Route::Device, false),
            1080.0,
            746.0,
        ),
        (
            "small-960x640",
            Scene::new(Route::Device, false),
            960.0,
            640.0,
        ),
    ]
}

/// Draws two passes: the second settles scroll ranges and measured widths.
fn draw(scene: &mut Scene, target: &mut Offscreen) -> Context {
    let mut context = Context::new(match scene.dark {
        true => theme::dark(),
        false => theme::light(),
    });
    context.frame(target, scene);
    context.frame(target, scene);
    context
}

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
}

fn out_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("visual-out")
}

/// CPUI stores `0xAARRGGBB`; PNG wants non-premultiplied RGBA bytes.
fn encode_png(width: u32, height: u32, pixels: &[u32]) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(std::io::Cursor::new(&mut bytes), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        let mut rgba = Vec::with_capacity(pixels.len() * 4);
        for pixel in pixels {
            rgba.push((pixel >> 16) as u8);
            rgba.push((pixel >> 8) as u8);
            rgba.push(*pixel as u8);
            rgba.push((pixel >> 24) as u8);
        }
        writer.write_image_data(&rgba).expect("png data");
    }
    bytes
}

fn write_png(path: &Path, width: u32, height: u32, pixels: &[u32]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create output folder");
    }
    std::fs::write(path, encode_png(width, height, pixels)).expect("write png");
}

fn read_png(path: &Path) -> (u32, u32, Vec<u8>) {
    let file = std::fs::File::open(path)
        .unwrap_or_else(|error| panic!("cannot open {}: {error}", path.display()));
    let decoder = png::Decoder::new(std::io::BufReader::new(file));
    let mut reader = decoder
        .read_info()
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    let mut buffer = vec![0; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buffer)
        .unwrap_or_else(|error| panic!("cannot decode {}: {error}", path.display()));
    assert_eq!(
        info.color_type,
        png::ColorType::Rgba,
        "{} must be RGBA",
        path.display()
    );
    assert_eq!(
        info.bit_depth,
        png::BitDepth::Eight,
        "{} must be 8-bit",
        path.display()
    );
    buffer.truncate(info.buffer_size());
    (info.width, info.height, buffer)
}

/// How far an actual frame is from its golden.
struct Difference {
    pixels: usize,
    max_channel: u8,
}

fn compare(actual: &[u32], golden: &[u8], width: u32, height: u32) -> Difference {
    debug_assert_eq!(golden.len(), (width as usize) * (height as usize) * 4);
    let mut difference = Difference {
        pixels: 0,
        max_channel: 0,
    };
    for (index, pixel) in actual.iter().enumerate() {
        let channels = [
            (pixel >> 16) as u8,
            (pixel >> 8) as u8,
            *pixel as u8,
            (pixel >> 24) as u8,
        ];
        let mut off = false;
        for (channel, value) in channels.iter().enumerate() {
            let expected = golden[index * 4 + channel];
            let delta = expected.abs_diff(*value);
            difference.max_channel = difference.max_channel.max(delta);
            off |= delta > CHANNEL_TOLERANCE;
        }
        if off {
            difference.pixels += 1;
        }
    }
    difference
}

/// A PNG showing where the frame left the tolerance: red where it did, the
/// rest of the frame dimmed.
fn diff_image(actual: &[u32], golden: &[u8]) -> Vec<u32> {
    actual
        .iter()
        .enumerate()
        .map(|(index, pixel)| {
            let channels = [
                (pixel >> 16) as u8,
                (pixel >> 8) as u8,
                *pixel as u8,
                (pixel >> 24) as u8,
            ];
            let off = channels.iter().enumerate().any(|(channel, value)| {
                golden[index * 4 + channel].abs_diff(*value) > CHANNEL_TOLERANCE
            });
            if off {
                0xFFFF_0000
            } else {
                let dim = |value: u8| u32::from(value / 2);
                0xFF00_0000 | (dim(channels[0]) << 16) | (dim(channels[1]) << 8) | dim(channels[2])
            }
        })
        .collect()
}

/// The rail collapses below 1000 logical pixels: the device heading moves from
/// the right of a 252 px rail to the right of a 64 px one. This pins the
/// breakpoint itself, not just the resulting pixels.
#[test]
fn rail_collapses_below_the_breakpoint() {
    for (width, compact, heading_left) in [(1200.0, false, 250.0), (999.0, true, 120.0)] {
        let mut scene = Scene::new(Route::Device, true);
        let mut target = Offscreen::new(width, 760.0, 1.0).expect("offscreen target");
        let context = draw(&mut scene, &mut target);
        let tree = context.accessibility();
        let heading = tree
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == Role::Heading)
            .filter_map(|(_, node)| node.bounds())
            .min_by(|a, b| a.x0.total_cmp(&b.x0))
            .expect("the device heading");
        if compact {
            assert!(
                heading.x0 < heading_left,
                "at {width} px the rail should be compact, but the main column starts at {:.1}",
                heading.x0
            );
        } else {
            assert!(
                heading.x0 >= heading_left,
                "at {width} px the rail should be full width, but the main column starts at {:.1}",
                heading.x0
            );
        }
    }
}

/// The tolerance is per channel, not per pixel: a delta of 4 passes, 5 does
/// not, and one over-limit channel marks the whole pixel.
#[test]
fn comparison_tolerance_counts_what_it_should() {
    let actual = [0xFF00_0000u32, 0xFF10_1010, 0xFFFF_FFFF, 0xFFFF_FF00];
    let golden = [
        0x00, 0x00, 0x00, 0xFF, // equal
        0x14, 0x10, 0x10, 0xFF, // red +4: inside the tolerance
        0xFF, 0xFF, 0xFE, 0xFF, // blue +1: inside the tolerance
        0x00, 0x00, 0x00, 0xFF, // green and blue far off
    ];
    let difference = compare(&actual, &golden, 4, 1);
    assert_eq!(difference.pixels, 1);
    assert_eq!(difference.max_channel, 255);
    let diff = diff_image(&actual, &golden);
    assert_ne!(diff[0], 0xFFFF_0000);
    assert_eq!(diff[3], 0xFFFF_0000);
}

#[test]
fn golden_scenes_match() {
    let bless = std::env::var("SCRCPY_DESK_BLESS").is_ok_and(|value| value.trim() == "1");
    let mut checked = 0;
    for (name, mut scene, width, height) in scenes() {
        let mut target = Offscreen::new(width, height, 1.0).expect("offscreen target");
        draw(&mut scene, &mut target);
        let snapshot = target.snapshot();
        assert_eq!(
            (snapshot.width, snapshot.height),
            (width as u32, height as u32),
            "{name} rendered at the wrong size"
        );
        let actual = snapshot.pixels.clone();
        let golden_path = golden_dir().join(format!("{name}.png"));

        if bless {
            write_png(&golden_path, snapshot.width, snapshot.height, &actual);
            println!("blessed {}", golden_path.display());
            checked += 1;
            continue;
        }

        assert!(
            golden_path.exists(),
            "missing golden {}: run with SCRCPY_DESK_BLESS=1",
            golden_path.display()
        );
        let (golden_width, golden_height, golden) = read_png(&golden_path);
        assert_eq!(
            (golden_width, golden_height),
            (snapshot.width, snapshot.height),
            "{} was rendered at {}x{}, but {} is {}x{}",
            name,
            snapshot.width,
            snapshot.height,
            golden_path.display(),
            golden_width,
            golden_height
        );

        let difference = compare(&actual, &golden, snapshot.width, snapshot.height);
        let share = difference.pixels as f64 / actual.len() as f64;
        if difference.pixels == 0 {
            checked += 1;
            continue;
        }
        let out = out_dir();
        let actual_path = out.join(format!("{name}.actual.png"));
        let diff_path = out.join(format!("{name}.diff.png"));
        write_png(&actual_path, snapshot.width, snapshot.height, &actual);
        write_png(
            &diff_path,
            snapshot.width,
            snapshot.height,
            &diff_image(&actual, &golden),
        );
        assert!(
            share <= PIXEL_SHARE_TOLERANCE,
            "{name}: {} of {} pixels ({:.2}%) differ by more than {CHANNEL_TOLERANCE} \
             per channel (largest channel delta {}); wrote {} and {}",
            difference.pixels,
            actual.len(),
            share * 100.0,
            difference.max_channel,
            actual_path.display(),
            diff_path.display()
        );
        checked += 1;
    }
    assert_eq!(checked, scenes().len(), "every scene is checked");
}

/// The Device route always offers a session action, whatever the demo device
/// is doing: the accessible name is the catalog's Start or Stop label.
#[test]
fn device_scene_exposes_a_session_action() {
    let mut scene = Scene::new(Route::Device, true);
    let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
    let context = draw(&mut scene, &mut target);
    let tree = context.accessibility();
    let labels: Vec<&str> = tree
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == Role::Button)
        .filter_map(|(_, node)| node.label())
        .collect();
    let start = i18n::t(i18n::Locale::ZhCn, i18n::Msg::Start);
    let stop = i18n::t(i18n::Locale::ZhCn, i18n::Msg::Stop);
    assert!(
        labels.iter().any(|label| *label == start || *label == stop),
        "the device scene has no session button: {labels:?}"
    );
}

/// The bug this gate exists for: a row that keeps its content width pushes
/// right-aligned items (the session clock, the restart button, the backend
/// badge) past the window edge. Nothing visible may be laid out outside the
/// window horizontally, down to the narrowest scene.
#[test]
fn no_scene_overflows_the_window() {
    let mut cases = scenes();
    cases.push((
        "narrow-600-dark",
        Scene::new(Route::Device, true),
        600.0,
        740.0,
    ));
    // The other routes keep no narrow golden, but their rows must shrink too.
    for (name, route) in [
        ("narrow-settings-900-dark", Route::Settings),
        ("narrow-diagnostics-900-dark", Route::Diagnostics),
    ] {
        cases.push((name, Scene::new(route, true), 900.0, 760.0));
    }
    // Real phones have long marketing names and serials with no space to wrap
    // at: the header must still keep its clock inside the window.
    let mut long = Scene::new(Route::Device, true);
    if let Some(device) = long.state.devices.first_mut() {
        device.name = String::from("Samsung Galaxy S23 Ultra 5G (SM-S918B)");
        device.manufacturer = String::from("Samsung Electronics Co., Ltd.");
        device.serial = String::from("R5CT30ABCDE-192.168.100.204:5555");
        device.android = String::from("Android 15 (One UI 7, 2025-11 build)");
    }
    cases.push(("long-identifiers-973-dark", long, 973.0, 740.0));
    for (name, mut scene, width, height) in cases {
        let mut target = Offscreen::new(width, height, 1.0).expect("offscreen target");
        let context = draw(&mut scene, &mut target);
        let tree = context.accessibility();
        let outside: Vec<String> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.bounds().map(|bounds| (node, bounds)))
            .filter(|(_, bounds)| bounds.x0 < -0.5 || bounds.x1 > f64::from(width) + 0.5)
            .map(|(node, bounds)| {
                format!(
                    "{:?} [{:.1}..{:.1}]",
                    node.label().unwrap_or("?"),
                    bounds.x0,
                    bounds.x1
                )
            })
            .collect();
        assert!(
            outside.is_empty(),
            "{name} lays out {} node(s) outside the {width} px window: {outside:?}",
            outside.len()
        );
    }
}

/// One accessible node of a drawn scene: role, label, value, disabled, and the
/// vertical extent. Plain text shows up as `value`, buttons and headings as
/// `label`.
type Node = (Role, Option<String>, Option<String>, bool, (f64, f64));

fn nodes_of(context: &Context) -> Vec<Node> {
    let tree = context.accessibility();
    tree.nodes
        .iter()
        .map(|(_, node)| {
            let bounds = node.bounds().map_or((0.0, 0.0), |b| (b.y0, b.y1));
            (
                node.role(),
                node.label().map(str::to_owned),
                node.value().map(str::to_owned),
                node.is_disabled(),
                bounds,
            )
        })
        .collect()
}

fn says(nodes: &[Node], text: &str) -> bool {
    nodes.iter().any(|(_, label, value, ..)| {
        label.as_deref() == Some(text) || value.as_deref() == Some(text)
    })
}

fn extent_of(nodes: &[Node], text: &str) -> (f64, f64) {
    // The last match: the status bar repeats the tool state the side panel
    // also shows, and the bar is the one pinned to the bottom.
    nodes
        .iter()
        .rev()
        .find(|(_, label, value, ..)| {
            label.as_deref() == Some(text) || value.as_deref() == Some(text)
        })
        .map(|(_, _, _, _, bounds)| *bounds)
        .unwrap_or_else(|| panic!("nothing says {text:?}"))
}

fn button<'a>(nodes: &'a [Node], label: &str) -> Option<&'a Node> {
    nodes
        .iter()
        .find(|(role, text, ..)| *role == Role::Button && text.as_deref() == Some(label))
}

fn count(nodes: &[Node], role: Role) -> usize {
    nodes
        .iter()
        .filter(|(node_role, ..)| *node_role == role)
        .count()
}

/// An idle, ready device selected: the demo's first one is already running.
fn idle_scene(dark: bool) -> Scene {
    let mut scene = Scene::new(Route::Device, dark);
    scene.state.selected = Some(DeviceKey(String::from("PX7DEMO01")));
    scene
}

/// The vertical counterpart of the overflow gate: a short window keeps the
/// console header, its log rows and the status bar whole, and leaves the main
/// column the height the split promises. Before the split, a fixed 168 px log
/// starved the form at 640 px and a tall form squeezed the log at 746 px.
#[test]
fn short_windows_keep_the_shell_intact() {
    for (width, height) in [
        (1200.0, 890.0),
        (1080.0, 746.0),
        (960.0, 640.0),
        (900.0, 640.0),
    ] {
        let mut scene = Scene::new(Route::Device, false);
        // The console starts folded away; this test is about the open pane.
        scene.state.console_open = true;
        let locale = scene.state.settings.locale;
        let mut target = Offscreen::new(width, height, 1.0).expect("offscreen target");
        let context = draw(&mut scene, &mut target);
        let nodes = nodes_of(&context);
        let console = extent_of(&nodes, i18n::t(locale, i18n::Msg::Console));
        let tools = extent_of(&nodes, i18n::t(locale, i18n::Msg::ToolsReady));
        let log = extent_of(&nodes, "Device: Pixel 8 Pro (Android 15)");

        assert!(
            tools.1 <= f64::from(height) + 0.5,
            "the status bar leaves the window at {width}x{height}: {tools:?}"
        );
        assert!(
            console.1 <= tools.0 + 0.5,
            "the console header runs into the status bar at {width}x{height}: {console:?} vs {tools:?}"
        );
        assert!(
            log.0 >= console.1 - 0.5,
            "the first log row is above the console header at {width}x{height}: {log:?} vs {console:?}"
        );
        assert!(
            log.1 <= tools.0 + 0.5,
            "the first log row is cut off at {width}x{height}: {log:?} vs {tools:?}"
        );
        // The divider is 5 px; the main column is everything above it.
        assert!(
            console.0 - 5.0 >= f64::from(MAIN_MIN_HEIGHT) - 0.5,
            "the main column is starved at {width}x{height}: {:.1} px",
            console.0 - 5.0
        );
    }
}

/// Every mode names what its start button launches (scheme §6 Phase 3); the
/// label used to say "Start mirroring" in all four.
#[test]
fn each_mode_offers_its_own_start_action() {
    for (mode, msg) in [
        (LaunchMode::Mirror, i18n::Msg::Start),
        (LaunchMode::Camera, i18n::Msg::StartCamera),
        (LaunchMode::VirtualDisplay, i18n::Msg::StartVirtualDisplay),
        (LaunchMode::Otg, i18n::Msg::StartOtg),
    ] {
        let mut scene = idle_scene(true);
        let locale = scene.state.settings.locale;
        scene.state.draft.mode = mode;
        let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
        let context = draw(&mut scene, &mut target);
        let nodes = nodes_of(&context);
        let label = i18n::t(locale, msg);
        assert!(
            button(&nodes, label).is_some(),
            "{mode:?} has no {label:?} button"
        );
    }
}

/// OTG is keyboard/mouse injection: scrcpy returns before any video, audio,
/// behaviour or recording argument, so the form must not offer them. Camera
/// mode drops the max size the core ignores and adds its own controls.
#[test]
fn the_form_follows_the_mode() {
    let controls = |mode: LaunchMode| -> (usize, usize) {
        let mut scene = idle_scene(false);
        scene.state.draft.mode = mode;
        // Behaviour and recording are collapsed by default (progressive
        // disclosure); open them so the inventory below counts the form.
        scene.state.behavior_open = true;
        scene.state.recording_open = true;
        // The console's filter and follow switch are part of the inventory.
        scene.state.console_open = true;
        let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
        let context = draw(&mut scene, &mut target);
        let nodes = nodes_of(&context);
        (count(&nodes, Role::ComboBox), count(&nodes, Role::CheckBox))
    };
    // Six form selects plus the console's level filter and the header's
    // appearance/language selects; five behaviour switches, "Record to"
    // and the console's follow.
    assert_eq!(
        controls(LaunchMode::Mirror),
        (9, 7),
        "the mirror form changed"
    );
    // Two camera selects (the ID and zoom wait under Advanced options), the
    // four picture selects, the audio quality, the header's two and the
    // console's filter; the capture switches are folded away with them.
    assert_eq!(
        controls(LaunchMode::Camera),
        (10, 7),
        "the camera form changed"
    );
    // Only the console's filter, the header selects and the follow switch.
    assert_eq!(
        controls(LaunchMode::Otg),
        (3, 1),
        "OTG offers what it cannot use"
    );
}

/// A device that cannot start says why and offers the next step; only a
/// session in flight may call itself starting. Missing tools keep the button
/// but disable it next to the reason.
#[test]
fn a_device_that_cannot_start_says_why() {
    let locale = {
        let scene = Scene::new(Route::Device, false);
        scene.state.settings.locale
    };

    let mut scene = idle_scene(false);
    if let Some(device) = scene
        .state
        .devices
        .iter_mut()
        .find(|device| device.key.0 == "PX7DEMO01")
    {
        device.health = Health::Unauthorized;
    }
    let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
    let context = draw(&mut scene, &mut target);
    let nodes = nodes_of(&context);
    assert!(
        button(&nodes, i18n::t(locale, i18n::Msg::Retry)).is_some(),
        "an unauthorized phone gets no retry"
    );
    assert!(
        button(&nodes, i18n::t(locale, i18n::Msg::Start)).is_none(),
        "an unauthorized phone must not be startable"
    );
    assert!(
        !says(&nodes, i18n::t(locale, i18n::Msg::StatusStarting)),
        "an unauthorized phone must not read as starting"
    );

    let mut scene = idle_scene(false);
    scene.state.tools.ready = false;
    let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
    let context = draw(&mut scene, &mut target);
    let nodes = nodes_of(&context);
    let start = button(&nodes, i18n::t(locale, i18n::Msg::Start)).expect("the start button stays");
    assert!(start.3, "start must be disabled without scrcpy or adb");
    assert!(
        button(&nodes, i18n::t(locale, i18n::Msg::OpenSettings)).is_some(),
        "no way to the tool paths from the blocked start"
    );
    assert!(
        says(&nodes, i18n::t(locale, i18n::Msg::ToolsMissingHint)),
        "the reason is missing"
    );
}

/// Collapsing the console hands the whole window to the form: the header stays
/// pinned above the status bar and no log row is laid out.
#[test]
fn a_collapsed_console_gives_the_form_the_window() {
    let (width, height) = (900.0, 640.0);
    let mut scene = Scene::new(Route::Device, false);
    let locale = scene.state.settings.locale;
    scene.state.console_open = false;
    let mut target = Offscreen::new(width, height, 1.0).expect("offscreen target");
    let context = draw(&mut scene, &mut target);
    let nodes = nodes_of(&context);
    let console = extent_of(&nodes, i18n::t(locale, i18n::Msg::Console));
    let tools = extent_of(&nodes, i18n::t(locale, i18n::Msg::ToolsReady));

    assert!(
        console.1 <= tools.0 + 0.5,
        "the collapsed header runs into the status bar: {console:?} vs {tools:?}"
    );
    assert!(
        console.0 + 0.5 >= f64::from(height) - 26.0 - 36.0 - 1.0,
        "the collapsed header is not pinned above the status bar: {console:?}"
    );
    assert!(
        !says(&nodes, "Device: Pixel 8 Pro (Android 15)"),
        "a collapsed console must not lay out log rows"
    );
}

/// The top bar is the one add entry: no second pairing button in the rail,
/// at either rail width.
#[test]
fn the_top_bar_is_the_only_add_entry() {
    for (width, height, dark) in [(1200.0, 890.0, false), (900.0, 640.0, true)] {
        let mut scene = Scene::new(Route::Device, dark);
        let locale = scene.state.settings.locale;
        let mut target = Offscreen::new(width, height, 1.0).expect("offscreen target");
        let context = draw(&mut scene, &mut target);
        let nodes = nodes_of(&context);
        assert!(
            button(&nodes, i18n::t(locale, i18n::Msg::AddDevice)).is_some(),
            "no add entry at {width}x{height}"
        );
        assert!(
            button(&nodes, i18n::t(locale, i18n::Msg::PairDevice)).is_none(),
            "the rail duplicates the add entry at {width}x{height}"
        );
    }
}

/// A saved endpoint offers the action its link state allows, by name.
#[test]
fn a_wireless_row_offers_its_action_by_name() {
    let mut scene = Scene::new(Route::Device, false);
    let locale = scene.state.settings.locale;
    let endpoint = scene.state.wireless[0].endpoint.clone();
    let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
    let context = draw(&mut scene, &mut target);
    let nodes = nodes_of(&context);
    assert!(
        button(&nodes, i18n::t(locale, i18n::Msg::Connect)).is_some(),
        "an unconnected endpoint offers no connect"
    );
    assert!(
        button(&nodes, i18n::t(locale, i18n::Msg::Disconnect)).is_none(),
        "an unconnected endpoint offers disconnect"
    );

    scene
        .state
        .wireless_links
        .insert(endpoint.clone(), WirelessLink::Connected);
    let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
    let context = draw(&mut scene, &mut target);
    let nodes = nodes_of(&context);
    assert!(
        button(&nodes, i18n::t(locale, i18n::Msg::Disconnect)).is_some(),
        "a connected endpoint offers no disconnect"
    );
    assert!(
        button(&nodes, i18n::t(locale, i18n::Msg::Connect)).is_none(),
        "a connected endpoint still offers connect"
    );
}

/// Forgetting asks first: the confirmation copy only appears while pending.
#[test]
fn forgetting_an_endpoint_asks_first() {
    let mut scene = Scene::new(Route::Device, false);
    let locale = scene.state.settings.locale;
    let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
    let context = draw(&mut scene, &mut target);
    let nodes = nodes_of(&context);
    assert!(
        !says(&nodes, i18n::t(locale, i18n::Msg::ForgetConfirm)),
        "forget asks before anyone clicked trash"
    );

    scene.state.forget_confirm = Some(scene.state.wireless[0].endpoint.clone());
    let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
    let context = draw(&mut scene, &mut target);
    let nodes = nodes_of(&context);
    assert!(
        says(&nodes, i18n::t(locale, i18n::Msg::ForgetConfirm)),
        "the pending forget shows no confirmation"
    );
    assert!(
        button(&nodes, i18n::t(locale, i18n::Msg::WirelessForget)).is_some(),
        "the pending forget has no confirm button"
    );
}

/// With nothing connected, the main area is the first-run checklist, not two
/// lines of text.
#[test]
fn the_empty_state_guides_the_first_run() {
    let mut scene = Scene::new(Route::Device, false);
    let locale = scene.state.settings.locale;
    scene.state.devices.clear();
    scene.state.selected = None;
    scene.state.tools.ready = false;
    let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
    let context = draw(&mut scene, &mut target);
    let nodes = nodes_of(&context);
    for msg in [
        i18n::Msg::EmptyStepUsbDebug,
        i18n::Msg::EmptyStepAuthorize,
        i18n::Msg::EmptyStepStart,
        i18n::Msg::ToolsMissingHint,
    ] {
        assert!(
            says(&nodes, i18n::t(locale, msg)),
            "the checklist misses {msg:?}"
        );
    }
    assert!(
        button(&nodes, i18n::t(locale, i18n::Msg::RefreshDevices)).is_some(),
        "the checklist has no refresh"
    );
    assert!(
        button(&nodes, i18n::t(locale, i18n::Msg::OpenSettings)).is_some(),
        "missing tools have no way to Settings"
    );
}

/// With sessions running, closing the window asks first: a modal with a
/// "Stop and quit" button, not a toast that expires before it is read.
#[test]
fn the_close_confirmation_draws_offscreen() {
    let mut scene = Scene::new(Route::Device, false);
    scene.state.quit_confirm_open = true;
    let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
    let context = draw(&mut scene, &mut target);
    let nodes = nodes_of(&context);
    assert!(
        context
            .accessibility()
            .nodes
            .iter()
            .any(|(_, node)| node.role() == Role::Dialog),
        "the close confirmation is not in the accessibility tree"
    );
    let locale = scene.state.settings.locale;
    assert!(
        button(&nodes, i18n::t(locale, i18n::Msg::QuitConfirmStop)).is_some(),
        "the confirmation has no way to stop and quit"
    );
    assert!(scene.state.quit_confirm_open, "the dialog closed itself");
}

/// A recording toggle restarts the session, so while it waits the button
/// says so and cannot be clicked again.
#[test]
fn a_pending_recording_toggle_says_it_restarts() {
    let mut scene = Scene::new(Route::Device, false);
    let key = DeviceKey(String::from("PIXEL8PRO"));
    assert!(
        scene
            .state
            .request_recording(&key, Instant::now())
            .is_some(),
        "the running demo device refuses a recording toggle"
    );
    let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
    let context = draw(&mut scene, &mut target);
    let nodes = nodes_of(&context);
    let locale = scene.state.settings.locale;
    let pending = button(&nodes, i18n::t(locale, i18n::Msg::RecordingRestarting))
        .expect("the pending toggle keeps its button");
    assert!(pending.3, "the pending toggle can be clicked again");
}

/// A running session says plainly that form edits wait for the next start.
#[test]
fn a_running_device_warns_that_edits_wait() {
    let mut scene = Scene::new(Route::Device, false);
    let locale = scene.state.settings.locale;
    let mut target = Offscreen::new(1200.0, 890.0, 1.0).expect("offscreen target");
    let context = draw(&mut scene, &mut target);
    let nodes = nodes_of(&context);
    assert!(
        says(&nodes, i18n::t(locale, i18n::Msg::NextStartHint)),
        "edits during a session are not flagged"
    );
}
