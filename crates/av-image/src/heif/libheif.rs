//! libheif, loaded when it is needed. Most distributions have it, often without the part that
//! decodes HEVC.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ops::Range;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::LazyLock;

use image::DynamicImage;
use libloading::Library;

use super::{Header, as_stored};

const PACKAGES: &str = "Install libheif and what decodes HEVC for it: libheif1 and \
     libheif-plugin-libde265 on Debian and Ubuntu, libheif-freeworld from RPM Fusion on Fedora, \
     libheif on Arch";

/// Before 1.18, it refuses photos with an extra image, or metadata, that belongs to two others,
/// which iPhones have since iOS 18. Ubuntu 24.04 and Debian 12 have such versions.
const OLD: u32 = 0x0112_0000;

/// Before 1.13, it turns images even if told not to. Ubuntu 22.04 has 1.12.
const TURNING: u32 = 0x010d_0000;

const HEVC: c_int = 1;
const RGB: c_int = 1;
const INTERLEAVED: c_int = 10;
/// Forms of interleaved pixels: of 8 bits, and of 16 with the lower byte first.
const RGB8: c_int = 10;
const RGBA8: c_int = 11;
const RGB16: c_int = 14;
const RGBA16: c_int = 15;

/// libheif's own objects, which are only passed on.
type Object = *mut c_void;

#[repr(C)]
struct Status {
    code: c_int,
    detail: c_int,
    message: *const c_char,
}

macro_rules! functions {
    ($($name:ident: fn($($argument:ty),*) $(-> $result:ty)?;)*) => {
        struct LibHeif {
            $($name: unsafe extern "C" fn($($argument),*) $(-> $result)?,)*
            /// It has to stay loaded.
            _library: Library,
        }

        impl LibHeif {
            fn link(library: Library) -> Result<Self, libloading::Error> {
                // SAFETY: The types are those in the header of libheif 1.
                unsafe {
                    Ok(Self {
                        $($name: *library.get(concat!(stringify!($name), "\0").as_bytes())?,)*
                        _library: library,
                    })
                }
            }
        }
    };
}

functions! {
    heif_get_version_number: fn() -> u32;
    heif_have_decoder_for_format: fn(c_int) -> c_int;
    heif_context_alloc: fn() -> Object;
    heif_context_free: fn(Object);
    heif_context_read_from_file: fn(Object, *const c_char, *const c_void) -> Status;
    heif_context_read_from_memory: fn(Object, *const u8, usize, *const c_void) -> Status;
    heif_context_get_primary_image_handle: fn(Object, *mut Object) -> Status;
    heif_image_handle_release: fn(Object);
    heif_image_handle_has_alpha_channel: fn(Object) -> c_int;
    heif_image_handle_is_premultiplied_alpha: fn(Object) -> c_int;
    heif_image_handle_get_luma_bits_per_pixel: fn(Object) -> c_int;
    heif_decoding_options_alloc: fn() -> *mut u8;
    heif_decoding_options_free: fn(*mut u8);
    heif_decode_image: fn(Object, *mut Object, c_int, c_int, *const u8) -> Status;
    heif_image_release: fn(Object);
    heif_image_get_width: fn(Object, c_int) -> c_int;
    heif_image_get_height: fn(Object, c_int) -> c_int;
    heif_image_get_bits_per_pixel_range: fn(Object, c_int) -> c_int;
    heif_image_get_plane_readonly: fn(Object, c_int, *mut c_int) -> *const u8;
}

impl LibHeif {
    fn load() -> Result<Self, String> {
        let missing =
            |error: libloading::Error| format!("libheif cannot be used: {error}. {PACKAGES}");
        // SAFETY: Loading it runs nothing but its own set-up.
        let library = unsafe { Library::new("libheif.so.1") }.map_err(missing)?;
        // Since 1.13 this loads its plugins; before, it has none.
        // SAFETY: The type is that in its header. It may be given no parameters.
        if let Ok(start) =
            unsafe { library.get::<unsafe extern "C" fn(*const c_void) -> Status>(b"heif_init\0") }
        {
            // SAFETY: As above.
            check(unsafe { start(null()) })?;
        }
        Self::link(library).map_err(missing)
    }
}

fn check(status: Status) -> Result<(), String> {
    if status.code == 0 {
        return Ok(());
    }
    if status.message.is_null() {
        return Err(format!("libheif's error {}", status.code));
    }
    // SAFETY: Its messages are constant, or last as long as what they are about.
    let message = unsafe { CStr::from_ptr(status.message) };
    Err(message.to_string_lossy().into_owned())
}

/// Frees one of libheif's objects in the end.
struct Owned<T: Copy>(T, unsafe extern "C" fn(T));

impl<T: Copy> Drop for Owned<T> {
    fn drop(&mut self) {
        // SAFETY: It is this object's own function, called once.
        unsafe { (self.1)(self.0) }
    }
}

/// Where the content of the first box of this kind is, among those in `within`.
fn find(file: &[u8], within: Range<usize>, wanted: &[u8; 4]) -> Option<Range<usize>> {
    let mut at = within.start;
    loop {
        let head: [u8; 8] = file.get(at..at + 8)?.try_into().ok()?;
        let [a, b, c, d, kind @ ..] = head;
        let size = u32::from_be_bytes([a, b, c, d]) as usize;
        let end = at.checked_add(size)?;
        if size < 8 || end > within.end {
            return None;
        }
        if kind == *wanted {
            return Some(at + 8..end);
        }
        at = end;
    }
}

/// Makes libheif pass over the references of metadata and extra images that belong to more than
/// one image, such as the map that brightens a photo on some screens. Only an alpha channel,
/// which has one reference, is of use here.
fn hide_shared_extras(file: &mut [u8]) {
    let whole = 0..file.len();
    let Some(references) = find(file, whole, b"meta")
        // Both start with their version and flags.
        .and_then(|meta| find(file, meta.start + 4..meta.end, b"iref"))
        .filter(|references| references.len() >= 4)
    else {
        return;
    };
    let id_bytes = if file[references.start] == 0 { 2 } else { 4 };
    for kind in [b"auxl", b"cdsc"] {
        let mut rest = references.start + 4..references.end;
        while let Some(extra) = find(file, rest.clone(), kind) {
            // After the number of the item itself.
            let count = extra.start + id_bytes;
            if extra.len() >= id_bytes + 2 && file[count..count + 2] != [0, 1] {
                file[extra.start - 4..extra.start].copy_from_slice(b"free");
            }
            rest.start = extra.end;
        }
    }
}

pub fn decode(path: &Path, header: &Header) -> Result<DynamicImage, String> {
    static LIBRARY: LazyLock<Result<LibHeif, String>> = LazyLock::new(LibHeif::load);
    let heif = LIBRARY.as_ref().map_err(String::clone)?;
    // SAFETY: Only asks.
    if unsafe { (heif.heif_have_decoder_for_format)(HEVC) } == 0 {
        return Err(format!("libheif has no decoder for HEVC. {PACKAGES}"));
    }
    let name = CString::new(path.as_os_str().as_bytes()).map_err(|error| error.to_string())?;

    // SAFETY: Every object is used as libheif's header says, by this thread only, and freed after
    // those made from it. The options start with their version, a byte, and the byte that turns
    // off what changes the stored pixels.
    unsafe {
        let context = Owned((heif.heif_context_alloc)(), heif.heif_context_free);
        let options = Owned(
            (heif.heif_decoding_options_alloc)(),
            heif.heif_decoding_options_free,
        );
        if context.0.is_null() || options.0.is_null() {
            return Err("libheif has no memory".into());
        }
        *options.0.add(1) = 1;
        if (heif.heif_get_version_number)() < OLD {
            let mut file = std::fs::read(path).map_err(|error| error.to_string())?;
            hide_shared_extras(&mut file);
            check((heif.heif_context_read_from_memory)(
                context.0,
                file.as_ptr(),
                file.len(),
                null(),
            ))?;
        } else {
            check((heif.heif_context_read_from_file)(
                context.0,
                name.as_ptr(),
                null(),
            ))?;
        }
        let mut handle = null_mut();
        check((heif.heif_context_get_primary_image_handle)(
            context.0,
            &mut handle,
        ))?;
        let handle = Owned(handle, heif.heif_image_handle_release);
        let has_alpha = (heif.heif_image_handle_has_alpha_channel)(handle.0) != 0;
        let is_deep = (heif.heif_image_handle_get_luma_bits_per_pixel)(handle.0) > 8;
        let form = match (is_deep, has_alpha) {
            (false, false) => RGB8,
            (false, true) => RGBA8,
            (true, false) => RGB16,
            (true, true) => RGBA16,
        };
        let mut image = null_mut();
        check((heif.heif_decode_image)(
            handle.0, &mut image, RGB, form, options.0,
        ))?;
        let image = Owned(image, heif.heif_image_release);

        let side = |length: c_int| u32::try_from(length).unwrap_or(0);
        let width = side((heif.heif_image_get_width)(image.0, INTERLEAVED));
        let height = side((heif.heif_image_get_height)(image.0, INTERLEAVED));
        let mut stride = 0;
        let plane = (heif.heif_image_get_plane_readonly)(image.0, INTERLEAVED, &mut stride);
        let channels = if has_alpha { 4 } else { 3 };
        let row = width as usize * channels * if is_deep { 2 } else { 1 };
        let stride = usize::try_from(stride).unwrap_or(0);
        if plane.is_null() || stride < row {
            return Err("libheif gives no pixels".into());
        }
        // The last row may end without what fills up the others.
        let rows =
            (0..height as usize).map(|y| std::slice::from_raw_parts(plane.add(y * stride), row));
        // Alpha that is still to be multiplied by.
        let multiply = has_alpha && (heif.heif_image_handle_is_premultiplied_alpha)(handle.0) == 0;

        let made = if is_deep {
            let bits = (heif.heif_image_get_bits_per_pixel_range)(image.0, INTERLEAVED);
            let most = (1u32 << bits.clamp(1, 16)) - 1;
            let full = u32::from(u16::MAX);
            let mut samples: Vec<u16> = rows
                .flat_map(|row| row.as_chunks::<2>().0)
                .map(|&pair| {
                    let value = u32::from(u16::from_le_bytes(pair)).min(most);
                    ((value * full + most / 2) / most) as u16
                })
                .collect();
            if multiply {
                for pixel in samples.as_chunks_mut::<4>().0 {
                    let alpha = u32::from(pixel[3]);
                    for value in &mut pixel[..3] {
                        *value = ((u32::from(*value) * alpha + full / 2) / full) as u16;
                    }
                }
            }
            if has_alpha {
                image::ImageBuffer::from_raw(width, height, samples).map(DynamicImage::ImageRgba16)
            } else {
                image::ImageBuffer::from_raw(width, height, samples).map(DynamicImage::ImageRgb16)
            }
        } else {
            let mut samples: Vec<u8> = rows.flatten().copied().collect();
            if multiply {
                for pixel in samples.as_chunks_mut::<4>().0 {
                    let alpha = u16::from(pixel[3]);
                    for value in &mut pixel[..3] {
                        *value = ((u16::from(*value) * alpha + 127) / 255) as u8;
                    }
                }
            }
            if has_alpha {
                image::RgbaImage::from_raw(width, height, samples).map(DynamicImage::ImageRgba8)
            } else {
                image::RgbImage::from_raw(width, height, samples).map(DynamicImage::ImageRgb8)
            }
        };
        let made = made.ok_or("libheif gives too few pixels")?;
        if (heif.heif_get_version_number)() < TURNING {
            return Ok(as_stored(made, header));
        }
        Ok(made)
    }
}
