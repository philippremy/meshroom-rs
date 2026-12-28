//! GStreamer. Its libraries are loaded when a video is opened, so that programs start without
//! them, and nothing of it becomes part of ours. Only the few functions needed are declared,
//! all from its stable interface.

use std::cmp::Ordering;
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use libloading::Library;

use crate::quicktime;
use crate::turn::Turn;
use crate::yuv::{Colors, Converter, Layout, Matrix, Primaries, Transfer};
use crate::{Frame, Info};

/// What to install where; which packages have what differs little between the systems.
#[cfg(windows)]
const PACKAGES: &str = "Download GStreamer again in Meshroom's Downloads window";
#[cfg(not(windows))]
const PACKAGES: &str = "Install GStreamer with its FFmpeg plugin: \
     gstreamer1.0-plugins-{base,good,bad,ugly} and gstreamer1.0-libav on Debian and Ubuntu, \
     gstreamer1-plugins-{base,good,bad-free,ugly-free} and gstreamer1-plugin-libav on Fedora, \
     gst-plugins-{base,good,bad,ugly} and gst-libav on Arch";

/// GStreamer's, GStreamer's for applications, GObject's and GLib's library.
#[cfg(target_os = "linux")]
const LIBRARIES: [&str; 4] = [
    "libgstreamer-1.0.so.0",
    "libgstapp-1.0.so.0",
    "libgobject-2.0.so.0",
    "libglib-2.0.so.0",
];
/// Those of the official package, which only the tests use.
#[cfg(target_os = "macos")]
const LIBRARIES: [&str; 4] = [
    "/Library/Frameworks/GStreamer.framework/Versions/1.0/lib/libgstreamer-1.0.0.dylib",
    "/Library/Frameworks/GStreamer.framework/Versions/1.0/lib/libgstapp-1.0.0.dylib",
    "/Library/Frameworks/GStreamer.framework/Versions/1.0/lib/libgobject-2.0.0.dylib",
    "/Library/Frameworks/GStreamer.framework/Versions/1.0/lib/libglib-2.0.0.dylib",
];

#[cfg(windows)]
const LIBRARIES: [&str; 4] = [
    "gstreamer-1.0-0.dll",
    "gstapp-1.0-0.dll",
    "gobject-2.0-0.dll",
    "glib-2.0-0.dll",
];

/// Names the folder that Meshroom downloaded it to, with `bin` and `lib` in it.
#[cfg(windows)]
const FOLDER: &str = "ALICEVISION_GSTREAMER";

#[cfg(windows)]
fn folder() -> Option<PathBuf> {
    std::env::var_os(FOLDER)
        .map(PathBuf::from)
        .filter(|folder| folder.join("bin").is_dir())
}

/// Whether there is one to load.
#[cfg(windows)]
pub fn is_there() -> bool {
    folder().is_some()
}

/// Loads all libraries of its folder, and has it find its plugins there. The plugins need these
/// libraries, and take those that are loaded: so there is no need to change where Windows looks
/// for libraries, which would concern all of the program.
#[cfg(windows)]
fn load_libraries() -> Result<Vec<Library>, String> {
    use libloading::os::windows::{
        LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, Library as SystemLibrary,
    };
    let folder = folder().ok_or_else(|| format!("{FOLDER} names no folder with GStreamer"))?;
    // Windows only takes whole paths for this.
    let folder = std::path::absolute(folder).map_err(|error| error.to_string())?;
    let load = |path: &Path| {
        let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
        // SAFETY: Loading them runs nothing but their own set-up.
        unsafe { SystemLibrary::load_with_flags(path, flags) }
            .map(Library::from)
            .map_err(|error| format!("cannot load '{}': {error}. {PACKAGES}", path.display()))
    };
    let bin = folder.join("bin");
    let mut libraries = Vec::new();
    for name in LIBRARIES {
        libraries.push(load(&bin.join(name))?);
    }
    let files = std::fs::read_dir(&bin).map_err(|error| error.to_string())?;
    for path in files.flatten().map(|file| file.path()) {
        if path.extension().is_some_and(|extension| extension == "dll") {
            libraries.push(load(&path)?);
        }
    }
    let set = |name: &str, value: &std::ffi::OsStr| {
        // SAFETY: Always safe on Windows.
        unsafe { std::env::set_var(name, value) }
    };
    set(
        "GST_PLUGIN_SYSTEM_PATH_1_0",
        folder.join("lib/gstreamer-1.0").as_os_str(),
    );
    set("GST_REGISTRY_1_0", folder.join("registry.bin").as_os_str());
    // Looking at the plugins in another process needs a program that is left out.
    set("GST_REGISTRY_FORK", "no".as_ref());
    Ok(libraries)
}

#[cfg(not(windows))]
fn load_libraries() -> Result<Vec<Library>, String> {
    // SAFETY: Loading them runs nothing but their own set-up.
    (LIBRARIES.iter())
        .map(|name| unsafe { Library::new(*name) })
        .collect::<Result<_, _>>()
        .map_err(missing)
}

fn missing(_: libloading::Error) -> String {
    format!("GStreamer is not installed, or only in part. {PACKAGES}")
}

/// Times are in nanoseconds. Those of a frame may differ by a little between its stored and its
/// decoded form, by less than this.
const NEAR: u64 = 500_000;
const PER_SECOND: f64 = 1e9;

/// How long to wait before looking for errors, and for how long nothing may happen.
const STEP: Duration = Duration::from_millis(100);
const PATIENCE: Duration = Duration::from_secs(60);

/// Video as it is stored, in the forms that GStreamer's readers of files give it.
const STORED: &str = "video/x-h264;video/x-h265;video/x-av1;video/x-vp8;video/x-vp9;video/mpeg;\
     video/x-prores;video/x-dnxhd;video/x-h263;video/x-theora;video/x-wmv;video/x-divx;\
     video/x-xvid;video/x-msmpeg;video/x-flash-video;video/x-vp6-flash;video/x-flash-screen;\
     video/x-dv;video/x-cineform;video/x-huffyuv;video/x-ffv;video/x-svq;image/jpeg;image/x-jpc;\
     image/png;video/x-raw";

const STATE_NULL: c_int = 1;
const STATE_PAUSED: c_int = 3;
const STATE_PLAYING: c_int = 4;
const STATE_CHANGE_FAILURE: c_int = 0;
const STATE_CHANGE_ASYNC: c_int = 2;
const FORMAT_TIME: c_int = 3;
/// To the key frame at or before the time, dropping what is on its way.
const SEEK: c_int = 1 | 1 << 2 | 1 << 5;
const MESSAGE_ERROR: c_int = 1 << 1;
const MAP_READ: c_int = 1;
const NO_TIME: u64 = u64::MAX;

type Object = *mut c_void;

#[repr(C)]
struct GError {
    domain: u32,
    code: c_int,
    message: *const c_char,
}

#[repr(C)]
struct MiniObject {
    kind: usize,
    counts: [c_int; 2],
    flags: c_uint,
    functions: [*mut c_void; 3],
    private: c_uint,
    more: *mut c_void,
}

/// Up to what is used.
#[repr(C)]
struct Buffer {
    object: MiniObject,
    pool: *mut c_void,
    shown_at: u64,
}

#[repr(C)]
struct MapInfo {
    memory: *mut c_void,
    flags: c_int,
    data: *const u8,
    size: usize,
    longest: usize,
    private: [*mut c_void; 4],
    reserved: [*mut c_void; 4],
}

macro_rules! functions {
    ($($library:literal $name:ident: fn($($argument:ty),*) $(-> $result:ty)?;)*) => {
        struct GStreamer {
            $($name: unsafe extern "C" fn($($argument),*) $(-> $result)?,)*
            /// The only one with a variable number of arguments.
            g_object_set: unsafe extern "C" fn(Object, *const c_char, ...),
            /// They have to stay loaded.
            _libraries: Vec<Library>,
        }

        impl GStreamer {
            /// Safety: the first libraries have to be those of [`LIBRARIES`].
            unsafe fn link(libraries: Vec<Library>) -> Result<Self, libloading::Error> {
                // SAFETY: The types are those in the headers of GStreamer 1.
                unsafe {
                    Ok(Self {
                        $($name: *libraries[$library].get(concat!(stringify!($name), "\0").as_bytes())?,)*
                        g_object_set: *libraries[2].get(b"g_object_set\0")?,
                        _libraries: libraries,
                    })
                }
            }
        }
    };
}

functions! {
    0 gst_init_check: fn(*mut c_int, *mut *mut *mut c_char, *mut *mut GError) -> c_int;
    0 gst_parse_launch: fn(*const c_char, *mut *mut GError) -> Object;
    0 gst_bin_get_by_name: fn(Object, *const c_char) -> Object;
    0 gst_element_set_state: fn(Object, c_int) -> c_int;
    0 gst_element_get_state: fn(Object, *mut c_int, *mut c_int, u64) -> c_int;
    0 gst_element_seek_simple: fn(Object, c_int, c_int, i64) -> c_int;
    0 gst_element_get_bus: fn(Object) -> Object;
    0 gst_bus_pop_filtered: fn(Object, c_int) -> *mut MiniObject;
    0 gst_message_parse_error: fn(*mut MiniObject, *mut *mut GError, *mut *mut c_char);
    0 gst_object_unref: fn(Object);
    0 gst_mini_object_unref: fn(*mut MiniObject);
    0 gst_sample_get_buffer: fn(*mut MiniObject) -> *mut Buffer;
    0 gst_sample_get_caps: fn(*mut MiniObject) -> *mut MiniObject;
    0 gst_sample_get_segment: fn(*mut MiniObject) -> *mut c_void;
    0 gst_segment_to_stream_time: fn(*mut c_void, c_int, u64) -> u64;
    0 gst_buffer_map: fn(*mut Buffer, *mut MapInfo, c_int) -> c_int;
    0 gst_buffer_unmap: fn(*mut Buffer, *mut MapInfo);
    0 gst_caps_get_structure: fn(*mut MiniObject, c_uint) -> *mut c_void;
    0 gst_structure_get_name: fn(*mut c_void) -> *const c_char;
    0 gst_structure_get_string: fn(*mut c_void, *const c_char) -> *const c_char;
    0 gst_structure_get_int: fn(*mut c_void, *const c_char, *mut c_int) -> c_int;
    0 gst_structure_get_fraction: fn(*mut c_void, *const c_char, *mut c_int, *mut c_int) -> c_int;
    0 gst_structure_get_uint: fn(*mut c_void, *const c_char, *mut c_uint) -> c_int;
    1 gst_app_sink_try_pull_sample: fn(Object, u64) -> *mut MiniObject;
    1 gst_app_sink_is_eos: fn(Object) -> c_int;
    3 g_error_free: fn(*mut GError);
    3 g_free: fn(*mut c_void);
}

impl GStreamer {
    fn load() -> Result<Self, String> {
        // SAFETY: They are the ones asked for, in this order.
        let this = unsafe { Self::link(load_libraries()?) }.map_err(missing)?;
        let mut error = null_mut();
        // SAFETY: It need not be given the program's arguments.
        let ready = unsafe { (this.gst_init_check)(null_mut(), null_mut(), &mut error) };
        match (ready, this.take(error)) {
            (0, error) => Err(format!(
                "GStreamer does not start: {}",
                error.unwrap_or_default()
            )),
            _ => Ok(this),
        }
    }

    fn get() -> Result<&'static Self, String> {
        static LOADED: OnceLock<Result<GStreamer, String>> = OnceLock::new();
        LOADED
            .get_or_init(Self::load)
            .as_ref()
            .map_err(Clone::clone)
    }

    /// An error's message, if there is one.
    fn take(&self, error: *mut GError) -> Option<String> {
        // SAFETY: Null or an error that is ours, with a text.
        unsafe {
            let message = text((!error.is_null()).then(|| (*error).message)?);
            (self.g_error_free)(error);
            message
        }
    }
}

/// Safety: null, or a text that ends with 0.
unsafe fn text(start: *const c_char) -> Option<String> {
    // SAFETY: See above.
    (!start.is_null()).then(|| {
        unsafe { CStr::from_ptr(start) }
            .to_string_lossy()
            .into_owned()
    })
}

/// Something GStreamer does with a file, whose results come out at a sink.
struct Pipeline {
    gstreamer: &'static GStreamer,
    pipeline: Object,
    sink: Object,
    bus: Object,
}

impl Pipeline {
    /// Starts one that begins with the file and whose sink is the last. Returns when the first
    /// result is there.
    fn start(path: &Path, steps: &str) -> Result<Self, String> {
        let gstreamer = GStreamer::get()?;
        let whole = format!(
            "filesrc name=file ! {steps} ! appsink name=sink sync=false max-buffers=4 \
             enable-last-sample=false"
        );
        let whole = CString::new(whole).map_err(|error| error.to_string())?;
        let location = CString::new(path.as_os_str().as_encoded_bytes())
            .map_err(|_| "its name has a character that GStreamer does not take".to_owned())?;
        let mut error = null_mut();
        // SAFETY: The texts end with 0. What is returned is ours, and none of it is used if it
        // is null. The property is a text, and null ends the list.
        let this = unsafe {
            let pipeline = (gstreamer.gst_parse_launch)(whole.as_ptr(), &mut error);
            let of = |name: &CStr| match pipeline.is_null() {
                true => null_mut(),
                false => (gstreamer.gst_bin_get_by_name)(pipeline, name.as_ptr()),
            };
            let (file, sink) = (of(c"file"), of(c"sink"));
            if !file.is_null() {
                let end: *const c_char = std::ptr::null();
                (gstreamer.g_object_set)(file, c"location".as_ptr(), location.as_ptr(), end);
                (gstreamer.gst_object_unref)(file);
            }
            let bus = match pipeline.is_null() {
                true => null_mut(),
                false => (gstreamer.gst_element_get_bus)(pipeline),
            };
            Self {
                gstreamer,
                pipeline,
                sink,
                bus,
            }
        };
        // It may give a part of what was asked for along with an error.
        if let Some(error) = gstreamer.take(error) {
            return Err(error);
        }
        if this.pipeline.is_null() || this.sink.is_null() || this.bus.is_null() {
            return Err("GStreamer does not say why.".into());
        }
        this.set(STATE_PAUSED)?;
        let start = Instant::now();
        loop {
            let wait = STEP.as_nanos() as u64;
            // SAFETY: The states themselves need not be told.
            let state = unsafe {
                (gstreamer.gst_element_get_state)(this.pipeline, null_mut(), null_mut(), wait)
            };
            if let Some(error) = this.error() {
                return Err(error);
            }
            match state {
                STATE_CHANGE_FAILURE => return Err("GStreamer cannot start.".into()),
                STATE_CHANGE_ASYNC if start.elapsed() > PATIENCE => {
                    return Err("GStreamer does not start.".into());
                }
                STATE_CHANGE_ASYNC => {}
                _ => return Ok(this),
            }
        }
    }

    fn set(&self, state: c_int) -> Result<(), String> {
        // SAFETY: The pipeline is there.
        match unsafe { (self.gstreamer.gst_element_set_state)(self.pipeline, state) } {
            STATE_CHANGE_FAILURE => Err(self
                .error()
                .unwrap_or_else(|| "GStreamer cannot start.".into())),
            _ => Ok(()),
        }
    }

    /// The first error since the last call.
    fn error(&self) -> Option<String> {
        let gstreamer = self.gstreamer;
        // SAFETY: The message, the error and the details are ours; the latter may be null.
        unsafe {
            let message = (gstreamer.gst_bus_pop_filtered)(self.bus, MESSAGE_ERROR);
            if message.is_null() {
                return None;
            }
            let (mut error, mut details) = (null_mut(), null_mut());
            (gstreamer.gst_message_parse_error)(message, &mut error, &mut details);
            (gstreamer.gst_mini_object_unref)(message);
            if let Some(details) = text(details) {
                tracing::debug!("GStreamer: {details}");
            }
            (gstreamer.g_free)(details.cast());
            Some((gstreamer.take(error)).unwrap_or_else(|| "GStreamer does not say why.".into()))
        }
    }

    /// To the last key frame at or before a time.
    fn jump(&self, time: u64) -> Result<(), String> {
        // SAFETY: The pipeline is there.
        let jumped = unsafe {
            (self.gstreamer.gst_element_seek_simple)(self.pipeline, FORMAT_TIME, SEEK, time as i64)
        };
        match jumped {
            0 => Err("GStreamer cannot jump in it".into()),
            _ => Ok(()),
        }
    }

    /// The next result; none at the end.
    fn next(&self) -> Result<Option<Sample>, String> {
        let start = Instant::now();
        loop {
            // SAFETY: The sink is there, and the sample is ours.
            let (sample, ended) = unsafe {
                let wait = STEP.as_nanos() as u64;
                let sample = (self.gstreamer.gst_app_sink_try_pull_sample)(self.sink, wait);
                let ended =
                    sample.is_null() && (self.gstreamer.gst_app_sink_is_eos)(self.sink) != 0;
                (sample, ended)
            };
            if !sample.is_null() {
                return Ok(Some(Sample {
                    gstreamer: self.gstreamer,
                    sample,
                }));
            }
            if let Some(error) = self.error() {
                return Err(error);
            }
            if ended {
                return Ok(None);
            }
            if start.elapsed() > PATIENCE {
                return Err("GStreamer does not go on".into());
            }
        }
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        // SAFETY: They are ours, and not used any more. It has to be stopped before.
        unsafe {
            if !self.pipeline.is_null() {
                (self.gstreamer.gst_element_set_state)(self.pipeline, STATE_NULL);
            }
            for object in [self.sink, self.bus, self.pipeline] {
                if !object.is_null() {
                    (self.gstreamer.gst_object_unref)(object);
                }
            }
        }
    }
}

struct Sample {
    gstreamer: &'static GStreamer,
    sample: *mut MiniObject,
}

impl Sample {
    /// When it is shown, counted from the video's start. None if it does not say it, or is
    /// outside of the part to be shown.
    fn time(&self) -> Option<u64> {
        let gstreamer = self.gstreamer;
        // SAFETY: The sample is there, and what belongs to it is only read.
        unsafe {
            let buffer = (gstreamer.gst_sample_get_buffer)(self.sample);
            let segment = (gstreamer.gst_sample_get_segment)(self.sample);
            if buffer.is_null() || segment.is_null() || (*buffer).shown_at == NO_TIME {
                return None;
            }
            let time =
                (gstreamer.gst_segment_to_stream_time)(segment, FORMAT_TIME, (*buffer).shown_at);
            (time != NO_TIME).then_some(time)
        }
    }

    /// Whether it says when it is shown at all.
    fn is_timed(&self) -> bool {
        // SAFETY: As above.
        unsafe {
            let buffer = (self.gstreamer.gst_sample_get_buffer)(self.sample);
            !buffer.is_null() && (*buffer).shown_at != NO_TIME
        }
    }

    /// What it is a sample of.
    fn format(&self) -> Option<Format<'_>> {
        // SAFETY: It belongs to the sample.
        unsafe {
            let caps = (self.gstreamer.gst_sample_get_caps)(self.sample);
            if caps.is_null() {
                return None;
            }
            let structure = (self.gstreamer.gst_caps_get_structure)(caps, 0);
            (!structure.is_null()).then_some(Format {
                sample: self,
                structure,
            })
        }
    }

    fn image(&self, converter: &Converter, layout: &Layout, turn: Turn) -> Result<Frame, String> {
        let gstreamer = self.gstreamer;
        // SAFETY: The bytes are only read while the buffer is mapped.
        unsafe {
            let buffer = (gstreamer.gst_sample_get_buffer)(self.sample);
            let mut map: MapInfo = std::mem::zeroed();
            if buffer.is_null() || (gstreamer.gst_buffer_map)(buffer, &mut map, MAP_READ) == 0 {
                return Err("GStreamer does not give its pixels".into());
            }
            let image = (!map.data.is_null())
                .then(|| std::slice::from_raw_parts(map.data, map.size))
                .and_then(|bytes| converter.convert(bytes, layout, turn));
            (gstreamer.gst_buffer_unmap)(buffer, &mut map);
            image.ok_or_else(|| "it has fewer pixels than it says".into())
        }
    }
}

impl Drop for Sample {
    fn drop(&mut self) {
        // SAFETY: It is ours.
        unsafe { (self.gstreamer.gst_mini_object_unref)(self.sample) }
    }
}

struct Format<'a> {
    sample: &'a Sample,
    structure: *mut c_void,
}

impl Format<'_> {
    fn name(&self) -> String {
        // SAFETY: It has a name.
        unsafe {
            text((self.sample.gstreamer.gst_structure_get_name)(
                self.structure,
            ))
        }
        .unwrap_or_default()
    }

    fn text(&self, key: &CStr) -> Option<String> {
        // SAFETY: Null if there is none.
        unsafe {
            text((self.sample.gstreamer.gst_structure_get_string)(
                self.structure,
                key.as_ptr(),
            ))
        }
    }

    fn number(&self, key: &CStr) -> Option<usize> {
        let gstreamer = self.sample.gstreamer;
        let (mut signed, mut unsigned) = (0, 0);
        // SAFETY: It is written if it is a number of that type, and nothing else is.
        unsafe {
            if (gstreamer.gst_structure_get_int)(self.structure, key.as_ptr(), &mut signed) != 0 {
                usize::try_from(signed).ok()
            } else if (gstreamer.gst_structure_get_uint)(
                self.structure,
                key.as_ptr(),
                &mut unsigned,
            ) != 0
            {
                Some(unsigned as usize)
            } else {
                None
            }
        }
    }
}

impl Format<'_> {
    /// Frames per second.
    fn rate(&self) -> Option<f64> {
        let (mut above, mut below) = (0, 0);
        // SAFETY: They are written if there is a fraction.
        let known = unsafe {
            (self.sample.gstreamer.gst_structure_get_fraction)(
                self.structure,
                c"framerate".as_ptr(),
                &mut above,
                &mut below,
            )
        };
        (known != 0 && above > 0 && below > 0).then(|| f64::from(above) / f64::from(below))
    }
}

/// What GStreamer says of colors: a name, or the numbers of its lists for the range, the
/// matrix, the transfer and the primaries.
fn colors(says: &str, height: usize) -> Colors {
    let numbers = match says {
        "bt601" => [2, 4, 16, 4],
        "bt709" => [2, 3, 5, 1],
        "smpte240m" => [2, 5, 6, 5],
        "sRGB" => [1, 1, 7, 1],
        "bt2020" => [2, 6, 11, 7],
        "bt2020-10" => [2, 6, 13, 7],
        "bt2100-pq" => [2, 6, 14, 7],
        "bt2100-hlg" => [2, 6, 15, 7],
        _ => {
            let mut parts = says.split(':').map(|part| part.parse().unwrap_or(0));
            std::array::from_fn(|_| parts.next().unwrap_or(0u32))
        }
    };
    Colors {
        full_range: numbers[0] == 1,
        matrix: match numbers[1] {
            3 => Matrix::Bt709,
            4 => Matrix::Bt601,
            6 => Matrix::Bt2020,
            _ => Matrix::usual(height),
        },
        transfer: match numbers[2] {
            14 => Transfer::Pq,
            15 => Transfer::Hlg,
            _ => Transfer::Ordinary,
        },
        primaries: match numbers[3] {
            7 => Primaries::Bt2020,
            10 | 11 => Primaries::P3,
            _ => Primaries::Bt709,
        },
    }
}

/// The steps that decode. Any other way that the pixels are stored in becomes one of the two
/// that we read; the one with 10 bits only for videos that have them.
fn decoding(deep: bool, software: bool) -> String {
    let format = if deep { "P010_10LE" } else { "NV12" };
    format!(
        "decodebin name=all force-sw-decoders={software} all. ! video/x-raw ! \
         videoconvert dither=none ! video/x-raw,format={format}"
    )
}

/// What is needed to decode the frames.
#[derive(Clone, Debug)]
pub struct Source {
    /// When each frame is shown. Empty if the file does not say it of all, as AVI files: then
    /// they are counted, which has to begin with the first one each time.
    times: Vec<u64>,
    turn: Turn,
    /// What the file says of them itself.
    colors: Option<Colors>,
    /// Whether they have more than 8 bits.
    deep: bool,
    /// GStreamer's name for how they are stored.
    codec: String,
}

impl Source {
    pub fn open(path: &Path) -> Result<(Self, Info), String> {
        GStreamer::get()?;
        let header = quicktime::read(path);
        let mut source = Self {
            times: Vec::new(),
            turn: header.turn(),
            colors: header.colors,
            deep: false,
            codec: String::new(),
        };
        // They come as they are stored, so nothing is decoded.
        let steps = format!("parsebin name=all all. ! {STORED}");
        let pipeline = Pipeline::start(path, &steps).map_err(|error| {
            format!("GStreamer finds no video that it knows in it: {error} {PACKAGES}")
        })?;
        pipeline.set(STATE_PLAYING)?;
        let mut timed = true;
        while let Some(sample) = pipeline.next()? {
            if source.codec.is_empty()
                && let Some(format) = sample.format()
            {
                source.codec = format.name();
                let bits = format.number(c"bit-depth-luma");
                source.deep = bits.is_some_and(|bits| bits > 8);
            }
            timed &= sample.is_timed();
            source.times.extend(sample.time());
        }
        drop(pipeline);
        let seconds = |time: &u64| *time as f64 / PER_SECOND;
        source.times.sort_unstable();
        source.times.dedup();
        let times: Vec<f64> = source.times.iter().map(seconds).collect();
        let mut info = header.info(&times);
        if !timed {
            source.times.clear();
            let pipeline = source.start(path)?;
            pipeline.set(STATE_PLAYING)?;
            info.frames = 0;
            while let Some(sample) = pipeline.next()? {
                info.frames += 1;
                if let Some(rate) = sample.format().and_then(|format| format.rate()) {
                    info.rate = rate;
                }
            }
        }
        Ok((source, info))
    }

    /// Decodes in software where possible, which gives the same on all computers.
    fn start(&self, path: &Path) -> Result<Pipeline, String> {
        let start = |software| Pipeline::start(path, &decoding(self.deep, software));
        start(true).or_else(|error| {
            start(false).map_err(|_| {
                let codec = &self.codec;
                format!("GStreamer cannot decode it ({codec}): {error} {PACKAGES}")
            })
        })
    }

    pub fn decode(&self, path: &Path, first: usize) -> Result<Decoder, String> {
        let from = match self.times.get(first) {
            Some(&time) => time,
            None if self.times.is_empty() => 0,
            None => return Err("there are fewer frames".into()),
        };
        let pipeline = self.start(path)?;
        let jumped = first > 0 && from > 0;
        if jumped {
            pipeline.jump(from)?;
        }
        pipeline.set(STATE_PLAYING)?;
        Ok(Decoder {
            pipeline,
            converter: None,
            early: None,
            jumped,
            count: 0,
        })
    }
}

pub struct Decoder {
    /// A frame that came where an earlier one was expected. It goes before the pipeline.
    early: Option<Sample>,
    pipeline: Pipeline,
    converter: Option<(Colors, Converter)>,
    /// Whether nothing was read yet since a jump.
    jumped: bool,
    /// How many frames came so far, if they have to be counted.
    count: usize,
}

impl Decoder {
    /// The frame with a number, not smaller than those before; the image only if it is wanted.
    pub fn read(
        &mut self,
        source: &Source,
        frame: usize,
        wanted: bool,
    ) -> Result<Option<Frame>, String> {
        if source.times.is_empty() {
            loop {
                let sample = (self.pipeline.next()?).ok_or("the video ends before it")?;
                self.count += 1;
                if self.count > frame {
                    return (wanted.then(|| self.copy(&sample, source))).transpose();
                }
            }
        }
        let time = source.times[frame];
        loop {
            let sample = match self.early.take() {
                Some(early) => early,
                None => (self.pipeline.next()?).ok_or("the video ends before it")?,
            };
            let Some(at) = sample.time() else { continue };
            let jumped = std::mem::take(&mut self.jumped);
            let order = if at.abs_diff(time) <= NEAR {
                Ordering::Equal
            } else {
                at.cmp(&time)
            };
            match order {
                Ordering::Less => {}
                Ordering::Equal if wanted => return self.copy(&sample, source).map(Some),
                Ordering::Equal => return Ok(None),
                // Not all kinds of files can be jumped in exactly.
                Ordering::Greater if jumped => self.pipeline.jump(0)?,
                Ordering::Greater => {
                    self.early = Some(sample);
                    return Err("GStreamer left it out".into());
                }
            }
        }
    }

    fn copy(&mut self, sample: &Sample, source: &Source) -> Result<Frame, String> {
        let format = sample.format().ok_or("GStreamer does not say its format")?;
        let size = (format.number(c"width"))
            .zip(format.number(c"height"))
            .ok_or("GStreamer does not say its size")?;
        // As we do not say that we could read others, this is how the pixels lie.
        let layout = Layout {
            deep: source.deep,
            stride: (size.0 * if source.deep { 2 } else { 1 }).next_multiple_of(4),
            rows: size.1.next_multiple_of(2),
            start: (0, 0),
            size,
        };
        let colors = source
            .colors
            .unwrap_or_else(|| colors(&format.text(c"colorimetry").unwrap_or_default(), size.1));
        let converter = match &mut self.converter {
            Some((of, converter)) if *of == colors => converter,
            other => &mut other.insert((colors, Converter::new(colors))).1,
        };
        sample.image(converter, &layout, source.turn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_known_by_name_or_number() {
        let hlg = Colors {
            matrix: Matrix::Bt2020,
            full_range: false,
            transfer: Transfer::Hlg,
            primaries: Primaries::Bt2020,
        };
        assert_eq!(colors("bt2100-hlg", 1080), hlg);
        assert_eq!(colors("2:6:15:7", 1080), hlg);
        let phone = colors("1:4:5:11", 1080);
        assert!(phone.full_range);
        assert_eq!(phone.matrix, Matrix::Bt601);
        assert_eq!(phone.primaries, Primaries::P3);
        assert_eq!(colors("", 480).matrix, Matrix::Bt601);
        assert_eq!(colors("", 1080).matrix, Matrix::Bt709);
    }

    /// Needs GStreamer's official package. `AV_VIDEO_SAMPLE` may name another video.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "needs GStreamer"]
    fn frames_are_those_of_macos() {
        let ours = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/turned.mov");
        let path = std::env::var_os("AV_VIDEO_SAMPLE").map_or(ours, Into::into);
        let (source, info) = Source::open(&path).unwrap();
        let video = crate::Video::open(&path).unwrap();
        println!("{info:?} {} deep: {}", source.codec, source.deep);
        assert_eq!(info.frames, video.info().frames);
        assert_eq!(info.model, video.info().model);
        for first in [0, 1, 9, 13, 25, 72, 400, info.frames - 1] {
            if first >= info.frames {
                continue;
            }
            let mut decoder = source.decode(&path, first).unwrap();
            let mut frames = video.frames(first).unwrap();
            for frame in first..(first + 3).min(info.frames) {
                let image = decoder.read(&source, frame, true).unwrap().unwrap();
                let wanted = frames.next().unwrap().unwrap();
                assert_eq!((image.width, image.height), (wanted.width, wanted.height));
                let off = (image.pixels.iter().flatten()).zip(wanted.pixels.iter().flatten());
                let off: Vec<u8> = off.map(|(a, b)| a.abs_diff(*b)).collect();
                let mean = off.iter().map(|&v| f64::from(v)).sum::<f64>() / off.len() as f64;
                let most = off.iter().max().unwrap();
                println!("{frame}: {mean:.2} off on average, {most} at most");
                assert!(mean < 2.0);
            }
        }
        assert!(source.decode(&path, info.frames).is_err());
    }
}
