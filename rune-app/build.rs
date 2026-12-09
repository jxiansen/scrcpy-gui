fn main() {
    // Windows takes the taskbar/titlebar icon from the executable resource;
    // Rune's AppSpec has no icon field. Embed the same glyph used by the tray
    // (tray-icon.rgba) and README (icon.svg) so all three stay in sync.
    if cfg!(target_os = "windows") {
        match embed_resource::compile("icons/app.rc", embed_resource::NONE) {
            embed_resource::CompilationResult::Ok => {}
            other => panic!("failed to embed the Windows app icon: {other:?}"),
        }
    }
    // The About dialog shows the build date (UTC, YYYY-MM-DD).
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    println!("cargo:rustc-env=SCRCPY_GUI_BUILD_DATE={y:04}-{m:02}-{d:02}");
}

/// Howard Hinnant's days-to-civil conversion.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}
