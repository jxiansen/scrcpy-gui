fn main() {
    // Embed the Windows executable icon (same brand glyph as the tray icon
    // in assets/tray-icon.rgba), so taskbar/Alt+Tab show it instead of the
    // default Rust icon.
    if cfg!(target_os = "windows") {
        match embed_resource::compile("icons/app.rc", embed_resource::NONE) {
            embed_resource::CompilationResult::Ok => {}
            other => panic!("failed to embed the Windows app icon: {other:?}"),
        }
    }
    println!("cargo:rerun-if-changed=icons/app.rc");
    println!("cargo:rerun-if-changed=icons/app.ico");
}
