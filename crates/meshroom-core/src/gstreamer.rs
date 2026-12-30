//! GStreamer for Windows, where Media Foundation cannot read a video: the GStreamer project's own
//! packages for Python, which are ZIP archives, far smaller than its installer. Only what
//! reading videos needs is taken from them: the plugins that `av-video` uses and the libraries
//! those are linked to. The packages also have parts under the GPL; the plugins taken are under
//! the LGPL or freer licenses, and so is this build of FFmpeg, by what they say themselves.
//! `vcruntime140*.dll` is Microsoft's runtime for C++.

use std::borrow::Cow::Borrowed;
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

use crate::downloads::{Download, DownloadFile, Unpack};

pub const GSTREAMER: Download = Download {
    name: Borrowed("GStreamer"),
    purpose: Borrowed(
        "Reads videos that Windows cannot, such as HEVC without Microsoft's extension.",
    ),
    variable: Borrowed("ALICEVISION_GSTREAMER"),
    folder: Some(Borrowed("GStreamer")),
    files: Borrowed(&[
        DownloadFile {
            file: Borrowed("gstreamer_ext_runtime.zip"),
            url: Borrowed(
                "https://files.pythonhosted.org/packages/0a/95/836fe98e89e7097c116e6865ac70bfcce09cf274e1dff542375d4c1e3cbc/\
                 gstreamer_ext_runtime-1.28.10-cp39-abi3-win_amd64.whl",
            ),
            sha256: Borrowed("6cc9c3502580d7029f1e9ebaffab189e18beda9a8017abaf1d21837921cd6a4a"),
            size: 1_004_120,
            unpack: Some(Unpack {
                root: "gstreamer_ext_runtime-1.28.10.data/purelib/gstreamer_ext_runtime",
                files: &[
                    ("bin/vcruntime140.dll", 124_544),
                    ("bin/vcruntime140_1.dll", 49_792),
                ],
            }),
        },
        DownloadFile {
            file: Borrowed("gstreamer_libs.zip"),
            url: Borrowed(
                "https://files.pythonhosted.org/packages/2d/11/b98aa68cfb22cb326450560c18a2c1f6883f52daac71b32f26631ae57576/\
                 gstreamer_libs-1.28.10-cp39-abi3-win_amd64.whl",
            ),
            sha256: Borrowed("b2de088f190f7515e5eb5e28a2575b506584dd6847b5f682673de9d1f8d318b1"),
            size: 33_068_389,
            unpack: Some(Unpack {
                root: "gstreamer_libs-1.28.10.data/purelib/gstreamer_libs",
                files: &[
                    ("bin/bz2.dll", 80_384),
                    ("bin/dav1d.dll", 1_832_960),
                    ("bin/ffi-7.dll", 31_744),
                    ("bin/gio-2.0-0.dll", 1_910_272),
                    ("bin/glib-2.0-0.dll", 1_438_720),
                    ("bin/gmodule-2.0-0.dll", 26_112),
                    ("bin/gobject-2.0-0.dll", 361_472),
                    ("bin/gstapp-1.0-0.dll", 91_648),
                    ("bin/gstaudio-1.0-0.dll", 578_560),
                    ("bin/gstbase-1.0-0.dll", 520_192),
                    ("bin/gstcodecparsers-1.0-0.dll", 979_968),
                    ("bin/gstmpegts-1.0-0.dll", 190_976),
                    ("bin/gstpbutils-1.0-0.dll", 278_528),
                    ("bin/gstreamer-1.0-0.dll", 1_432_064),
                    ("bin/gstriff-1.0-0.dll", 60_416),
                    ("bin/gstrtp-1.0-0.dll", 160_768),
                    ("bin/gstrtsp-1.0-0.dll", 139_776),
                    ("bin/gstsdp-1.0-0.dll", 120_320),
                    ("bin/gsttag-1.0-0.dll", 268_800),
                    ("bin/gstvideo-1.0-0.dll", 910_336),
                    ("bin/intl-8.dll", 13_824),
                    ("bin/jpeg8.dll", 1_010_176),
                    ("bin/orc-0.4-0.dll", 492_544),
                    ("bin/pcre2-8-0.dll", 348_672),
                    ("bin/z-1.dll", 93_696),
                    ("lib/gstreamer-1.0/gstapp.dll", 13_824),
                    ("lib/gstreamer-1.0/gstcoreelements.dll", 434_688),
                    ("lib/gstreamer-1.0/gsttypefindfunctions.dll", 138_240),
                    ("lib/gstreamer-1.0/gstvideoconvertscale.dll", 55_296),
                ],
            }),
        },
        DownloadFile {
            file: Borrowed("gstreamer_plugins.zip"),
            url: Borrowed(
                "https://files.pythonhosted.org/packages/b9/0f/8d5ad853a26f45fd585692df01a64c5e88176a6cf5980753010cf04cbb03/\
                 gstreamer_plugins-1.28.10-cp39-abi3-win_amd64.whl",
            ),
            sha256: Borrowed("d34bd48bbe5f944ce91cb7b228bfa500a1bb758240c45ff674a9fe0af2a4a537"),
            size: 49_909_508,
            unpack: Some(Unpack {
                root: "gstreamer_plugins-1.28.10.data/purelib/gstreamer_plugins",
                files: &[
                    ("lib/gstreamer-1.0/gstavi.dll", 177_664),
                    ("lib/gstreamer-1.0/gstdav1d.dll", 302_592),
                    ("lib/gstreamer-1.0/gstflv.dll", 167_424),
                    ("lib/gstreamer-1.0/gstisomp4.dll", 681_984),
                    ("lib/gstreamer-1.0/gstjpeg.dll", 53_760),
                    ("lib/gstreamer-1.0/gstlibav.dll", 252_928),
                    ("lib/gstreamer-1.0/gstmatroska.dll", 344_064),
                    ("lib/gstreamer-1.0/gstmultipart.dll", 37_376),
                    ("lib/gstreamer-1.0/gstmxf.dll", 358_912),
                    ("lib/gstreamer-1.0/gstogg.dll", 229_888),
                    ("lib/gstreamer-1.0/gstopenh264.dll", 40_448),
                    ("lib/gstreamer-1.0/gstplayback.dll", 635_904),
                    ("lib/gstreamer-1.0/gsttheora.dll", 62_976),
                    ("lib/gstreamer-1.0/gstvideoparsersbad.dll", 361_472),
                    ("lib/gstreamer-1.0/gstvpx.dll", 3_037_184),
                ],
            }),
        },
        DownloadFile {
            file: Borrowed("gstreamer_plugins_libs.zip"),
            url: Borrowed(
                "https://files.pythonhosted.org/packages/65/02/d32af9229c39ce48a0cf0ad43bae3c68e50cb6a09775d0a43909db7a3f1f/\
                 gstreamer_plugins_libs-1.28.10-cp39-abi3-win_amd64.whl",
            ),
            sha256: Borrowed("31bc6d9dfac88dcedb01c2de147eb26f5fd1397076b5957e1b72135e09af4791"),
            size: 21_173_163,
            unpack: Some(Unpack {
                root: "gstreamer_plugins_libs-1.28.10.data/purelib/gstreamer_plugins_libs",
                files: &[
                    ("bin/avcodec-61.dll", 15_497_216),
                    ("bin/avfilter-10.dll", 225_280),
                    ("bin/avformat-61.dll", 2_302_464),
                    ("bin/avutil-59.dll", 941_056),
                    ("bin/ogg-0.dll", 34_304),
                    ("bin/openh264-7.dll", 920_064),
                    ("bin/swresample-5.dll", 133_632),
                    ("bin/swscale-8.dll", 705_536),
                    ("bin/theoradec-1.dll", 74_752),
                    ("bin/theoraenc-1.dll", 195_584),
                ],
            }),
        },
        DownloadFile {
            file: Borrowed("gstreamer_plugins_restricted.zip"),
            url: Borrowed(
                "https://files.pythonhosted.org/packages/5d/c5/775f03b322b5941a718aa904953ce957118b0b5250fa2a70aa07c4dfc96b/\
                 gstreamer_plugins_restricted-1.28.10-cp39-abi3-win_amd64.whl",
            ),
            sha256: Borrowed("8f8d68eb2f326a8a9bef429f38055750b0be4353032d3a35fda2bb37ae94c967"),
            size: 1_515_589,
            unpack: Some(Unpack {
                root: "gstreamer_plugins_restricted-1.28.10.data/purelib/gstreamer_plugins_restricted",
                files: &[
                    ("lib/gstreamer-1.0/gstasf.dll", 139_776),
                    ("lib/gstreamer-1.0/gstmpegpsdemux.dll", 84_992),
                    ("lib/gstreamer-1.0/gstmpegtsdemux.dll", 189_952),
                ],
            }),
        },
    ]),
    license: None,
};

/// Whether it can be downloaded here. The packages are for Windows on x86-64,
/// whose programs Windows on ARM runs as well.
pub fn is_offered() -> bool {
    cfg!(all(windows, target_arch = "x86_64"))
}

/// Whether a command reads a video that the system cannot.
pub fn is_needed_by(command: &str) -> bool {
    let words = crate::compute::split_command(command).unwrap_or_default();
    let mut paths = words.iter().map(Path::new);
    is_offered() && paths.any(|path| av_video::is_video(path) && !av_video::system_reads(path))
}

/// Gives a program started for a node the variable that `av-video` reads.
pub fn pass_on(environment: &HashMap<String, String>, command: &mut Command) {
    let name = &*GSTREAMER.variable;
    if let Some(value) = environment.get(name) {
        command.env(name, value);
    }
}

#[cfg(test)]
mod tests {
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
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/meshroom-test/downloads/gstreamer");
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
}
