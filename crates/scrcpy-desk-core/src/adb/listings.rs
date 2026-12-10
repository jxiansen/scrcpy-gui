//! Parsers for the `scrcpy --list-*` machine-readable-ish listings.
//!
//! scrcpy prints these with human indentation and parenthesised details. The
//! parsers accept both stdout and the stderr diagnostics scrcpy sometimes
//! interleaves; lines that do not match are ignored.

use serde::{Deserialize, Serialize};

/// One entry of `scrcpy --list-displays`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub id: u32,
    /// Raw size text such as `1240x2772`; empty when scrcpy printed none.
    pub size: String,
}

/// One video encoder of `scrcpy --list-encoders`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoEncoder {
    pub codec: String,
    /// Device-side MediaCodec name, e.g. `c2.qti.avc.encoder`.
    pub encoder: String,
    pub hardware: bool,
}

/// One camera of `scrcpy --list-cameras`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CameraInfo {
    pub id: u32,
    pub facing: String,
    pub size: String,
}

/// One capture size of `scrcpy --list-camera-sizes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CameraSize {
    /// Owning camera when the listing grouped sizes under one; `None` for
    /// ungrouped legacy output.
    pub camera: Option<u32>,
    pub size: String,
}

/// One installed app of `scrcpy --list-apps`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppEntry {
    pub package: String,
    pub label: String,
}

/// Parses `scrcpy --list-displays`:
/// `    --display-id=0    (1240x2772)`.
pub fn parse_display_list(text: &str) -> Vec<DisplayInfo> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("--display-id=") else {
            continue;
        };
        let (id, rest) = split_first_token(rest);
        let Ok(id) = id.parse::<u32>() else {
            continue;
        };
        let size = rest
            .trim()
            .trim_start_matches('(')
            .trim_end_matches(')')
            .trim()
            .to_string();
        out.push(DisplayInfo { id, size });
    }
    out
}

/// Parses `scrcpy --list-encoders` video lines:
/// `--video-codec=h264 --video-encoder=c2.qti.avc.encoder (hw) [vendor]`.
pub fn parse_video_encoders(text: &str) -> Vec<VideoEncoder> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut codec = None;
        let mut encoder = None;
        let mut hardware = false;
        for token in line.split_whitespace() {
            if let Some(value) = token.strip_prefix("--video-codec=") {
                codec = Some(value);
            } else if let Some(value) = token.strip_prefix("--video-encoder=") {
                encoder = Some(value);
            } else if token == "(hw)" {
                hardware = true;
            }
        }
        if let (Some(codec), Some(encoder)) = (codec, encoder) {
            let encoder = crate::scrcpy::args::sanitize_encoder_name(encoder);
            if let Some(encoder) = encoder {
                out.push(VideoEncoder {
                    codec: codec.to_string(),
                    encoder: encoder.to_string(),
                    hardware,
                });
            }
        }
    }
    out
}

/// Parses `scrcpy --list-cameras`:
/// `--camera-id=0    (back, 4096x3072, fps={...}, zoom-range=[1, 10])`.
pub fn parse_camera_list(text: &str) -> Vec<CameraInfo> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("--camera-id=") else {
            continue;
        };
        let (id, rest) = split_first_token(rest);
        let Ok(id) = id.parse::<u32>() else {
            continue;
        };
        let inner = rest.trim().trim_start_matches('(').trim_end_matches(')');
        let mut parts = inner.split(',').map(str::trim);
        let facing = parts.next().unwrap_or("").to_string();
        let size = parts.next().unwrap_or("").to_string();
        out.push(CameraInfo { id, facing, size });
    }
    out
}

/// Parses `scrcpy --list-camera-sizes`.
///
/// Sizes under a `High speed capture` heading require `--camera-high-speed` and
/// are skipped so the normal dropdown does not offer a mode the session will
/// not use.
pub fn parse_camera_sizes(text: &str) -> Vec<CameraSize> {
    let mut out: Vec<CameraSize> = Vec::new();
    let mut camera: Option<u32> = None;
    let mut high_speed = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("--camera-id=") {
            let (id, _) = split_first_token(rest);
            camera = id.parse::<u32>().ok();
            high_speed = false;
            continue;
        }
        if trimmed.starts_with("High speed capture") {
            high_speed = true;
            continue;
        }
        if high_speed {
            continue;
        }
        let Some(size) = trimmed.strip_prefix("- ") else {
            continue;
        };
        let size = size.trim();
        if !is_capture_size(size) {
            continue;
        }
        if !out
            .iter()
            .any(|entry| entry.camera == camera && entry.size == size)
        {
            out.push(CameraSize {
                camera,
                size: size.to_string(),
            });
        }
    }
    out
}

/// Parses `scrcpy --list-apps` lines: ` - <label>    <package>`.
pub fn parse_app_list(text: &str) -> Vec<AppEntry> {
    let mut out: Vec<AppEntry> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("- ") else {
            continue;
        };
        let mut tokens: Vec<&str> = rest.split_whitespace().collect();
        if tokens.len() < 2 {
            continue;
        }
        let package = tokens.pop().unwrap_or("");
        if !is_package_name(package) {
            continue;
        }
        if out.iter().any(|entry| entry.package == package) {
            continue;
        }
        let label = crate::text::sanitize_display_name(&tokens.join(" "))
            .unwrap_or_else(|| package.to_string());
        out.push(AppEntry {
            package: package.to_string(),
            label,
        });
    }
    out
}

fn split_first_token(text: &str) -> (&str, &str) {
    match text.split_once(char::is_whitespace) {
        Some((first, rest)) => (first, rest),
        None => (text, ""),
    }
}

fn is_capture_size(size: &str) -> bool {
    let Some((width, height)) = size.split_once('x') else {
        return false;
    };
    [width, height].iter().all(|part| {
        !part.is_empty() && part.len() <= 5 && part.chars().all(|ch| ch.is_ascii_digit())
    })
}

fn is_package_name(package: &str) -> bool {
    !package.is_empty()
        && package.len() <= 200
        && package
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_displays_including_empty_size() {
        let text = "List of displays:\n\
            \t--display-id=0    (1240x2772)\r\n\
            \t--display-id=2\r\n\
            \tnot a display line\n";
        let displays = parse_display_list(text);
        assert_eq!(
            displays,
            vec![
                DisplayInfo {
                    id: 0,
                    size: "1240x2772".into()
                },
                DisplayInfo {
                    id: 2,
                    size: String::new()
                },
            ]
        );
    }

    #[test]
    fn ignores_malformed_display_ids() {
        let text = "--display-id=abc (1x1)\n--display-id=-1 (1x1)\n--display-id=3 (1x1)\n";
        assert_eq!(parse_display_list(text).len(), 1);
    }

    #[test]
    fn parses_video_encoders_and_hardware_flag() {
        let text = "\
            --video-codec=h264 --video-encoder=OMX.google.h264.encoder (sw) [Google]\r\n\
            --video-codec=h264 --video-encoder=c2.qti.avc.encoder (hw) [Qualcomm]\r\n\
            --video-codec=av1 --video-encoder=c2.qti.av1.decoder\n\
            --audio-codec=opus --audio-encoder=c2.android.opus.encoder (sw)\n";
        let encoders = parse_video_encoders(text);
        assert_eq!(encoders.len(), 3);
        assert_eq!(encoders[0].codec, "h264");
        assert!(!encoders[0].hardware);
        assert!(encoders[1].hardware);
        assert_eq!(encoders[1].encoder, "c2.qti.avc.encoder");
        assert_eq!(encoders[2].codec, "av1");
    }

    #[test]
    fn rejects_encoder_names_that_could_be_flags() {
        let text = "--video-codec=h264 --video-encoder=--no-audio (hw)\n";
        assert!(parse_video_encoders(text).is_empty());
    }

    #[test]
    fn parses_cameras() {
        let text = "\
            --camera-id=0    (back, 4096x3072, fps={...}, zoom-range=[1, 10])\r\n\
            --camera-id=1    (front, 1920x1080)\r\n\
            garbage\n";
        let cameras = parse_camera_list(text);
        assert_eq!(cameras.len(), 2);
        assert_eq!(cameras[0].id, 0);
        assert_eq!(cameras[0].facing, "back");
        assert_eq!(cameras[0].size, "4096x3072");
        assert_eq!(cameras[1].facing, "front");
    }

    #[test]
    fn camera_sizes_skip_high_speed_section_and_duplicates() {
        let text = "\
            --camera-id=0  (back)\n\
            \t- 4096x3072\n\
            \t- 1920x1080\n\
            \t- 1920x1080\n\
            \t- not-a-size\n\
            --camera-id=1  (front)\n\
            \t- 1920x1080\n\
            High speed capture (requires --camera-high-speed):\n\
            \t- 1280x720\n";
        let sizes = parse_camera_sizes(text);
        assert_eq!(
            sizes,
            vec![
                CameraSize {
                    camera: Some(0),
                    size: "4096x3072".into()
                },
                CameraSize {
                    camera: Some(0),
                    size: "1920x1080".into()
                },
                CameraSize {
                    camera: Some(1),
                    size: "1920x1080".into()
                },
            ]
        );
    }

    #[test]
    fn parses_apps_with_spaces_in_labels_and_deduplicates() {
        let text = "List of apps:\n\
             - Camera    com.android.camera2\r\n\
             - Gallery  Go    com.google.android.apps.photos\n\
             - Broken\n\
             - Bad package    com.example.bad-package\n\
             - Camera again    com.android.camera2\n";
        let apps = parse_app_list(text);
        assert_eq!(apps.len(), 2);
        assert_eq!(
            apps[0],
            AppEntry {
                package: "com.android.camera2".into(),
                label: "Camera".into()
            }
        );
        assert_eq!(apps[1].label, "Gallery Go");
    }

    #[test]
    fn empty_listings_are_empty() {
        assert!(parse_display_list("").is_empty());
        assert!(parse_video_encoders("").is_empty());
        assert!(parse_camera_list("").is_empty());
        assert!(parse_camera_sizes("").is_empty());
        assert!(parse_app_list("").is_empty());
    }

    #[test]
    fn crlf_and_windows_trailing_spaces_are_tolerated() {
        let text =
            "--camera-id=0    (back, 1920x1080)   \r\n- Camera    com.android.camera2   \r\n";
        assert_eq!(parse_camera_list(text)[0].size, "1920x1080");
        assert_eq!(parse_app_list(text)[0].package, "com.android.camera2");
    }
}
