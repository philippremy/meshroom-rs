use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::{env, fs};

use super::*;

/// Downloads GStreamer (107 MB): set `MESHROOM_DOWNLOAD_CHECK=1`.
#[test]
#[ignore]
fn gstreamer_downloads() {
    assert!(
        env::var_os("MESHROOM_DOWNLOAD_CHECK").is_some(),
        "set MESHROOM_DOWNLOAD_CHECK=1"
    );
    let folder =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/meshroom-test/downloads/gstreamer");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let received = AtomicU64::new(0);
    let path = GSTREAMER
        .fetch(&folder, &received, &AtomicBool::new(false))
        .unwrap();
    assert_eq!(GSTREAMER.find(&folder), Some(path.clone()));
    assert_eq!(received.load(Ordering::Relaxed), GSTREAMER.size());
    // No archive is left.
    assert_eq!(fs::read_dir(&path).unwrap().count(), 2);
    GSTREAMER.remove(&folder).unwrap();
    assert!(!path.exists());
}
