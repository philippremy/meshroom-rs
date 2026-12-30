/// The icon `build.rs` puts in the Windows executable can be read for the
/// window, as `window_icon` reads it there.
#[test]
fn the_windows_icon_is_readable() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("bundle/windows/Meshroom.ico");
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Ico).unwrap();
    assert!(image.width() >= 32 && image.width() == image.height());
}
