//! `--snap <out.png>`: one offscreen frame of the demo state, no window
//! (scheme §5.2).
//!
//! This is the cheap visual evidence path: CPUI's `Offscreen` renders the real
//! `view::render` at 1200×810 with the demo backend's state, and the RGBA
//! pixels are encoded with the `png` crate. It touches no process and no
//! clipboard, so it is safe in CI.

use std::path::Path;
use std::time::Instant;

use cpui::{App, Context, Offscreen, Ui};

use crate::app::{MAIN_HEIGHT, MAIN_WIDTH};
use crate::backend::Command;
use crate::state::DeskState;
use crate::view;

/// The demo state rendered once, exactly like `DeskApp::ui` would.
struct Frame {
    state: DeskState,
    commands: Vec<Command>,
    now: Instant,
}

impl App for Frame {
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

/// Renders one frame and writes it to `path`. Returns the file size.
pub fn run(path: &Path) -> Result<u64, String> {
    let now = Instant::now();
    let mut frame = Frame {
        state: DeskState::demo(now),
        commands: Vec::new(),
        now,
    };
    let mut target = Offscreen::new(MAIN_WIDTH as f32, MAIN_HEIGHT as f32, 1.0)
        .map_err(|error| error.to_string())?;
    let mut context = Context::new(crate::theme::light());
    context.frame(&mut target, &mut frame);
    let snapshot = target.snapshot();
    if snapshot.pixels.len() != (snapshot.width as usize) * (snapshot.height as usize) {
        return Err(String::from("the offscreen frame has no pixels"));
    }
    let bytes = encode_png(snapshot.width, snapshot.height, &snapshot.pixels)?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(path, &bytes).map_err(|error| error.to_string())?;
    Ok(bytes.len() as u64)
}

/// CPUI stores `0xAARRGGBB`; PNG wants non-premultiplied RGBA bytes.
fn encode_png(width: u32, height: u32, pixels: &[u32]) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(std::io::Cursor::new(&mut bytes), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
        let mut rgba = Vec::with_capacity(pixels.len() * 4);
        for pixel in pixels {
            rgba.push((pixel >> 16) as u8);
            rgba.push((pixel >> 8) as u8);
            rgba.push(*pixel as u8);
            rgba.push((pixel >> 24) as u8);
        }
        writer
            .write_image_data(&rgba)
            .map_err(|error| error.to_string())?;
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_round_trip_through_the_png_decoder() {
        let bytes = encode_png(1, 1, &[0x8012_3456]).expect("encode");
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        let mut reader = decoder.read_info().expect("png header");
        let mut buffer = vec![0; reader.output_buffer_size().expect("png buffer size")];
        let info = reader.next_frame(&mut buffer).expect("png frame");
        assert_eq!((info.width, info.height), (1, 1));
        assert_eq!(&buffer[..4], &[0x12, 0x34, 0x56, 0x80]);
    }
}
