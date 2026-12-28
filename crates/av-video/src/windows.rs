//! Media Foundation. Its libraries are loaded when a video is opened, as the N editions of
//! Windows do not have them: a program that is linked to them would not start there.

#![allow(
    non_upper_case_globals,
    reason = "the constants are named as in Windows"
)]

use std::cell::OnceCell;
use std::cmp::Ordering;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::OnceLock;

use libloading::Library;
use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library as SystemLibrary};
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{GUID, HRESULT, Interface};

use crate::quicktime::{self, Header};
use crate::turn::Turn;
use crate::yuv::{Colors, Converter, Layout, Matrix, Primaries, Transfer};
use crate::{Frame, Info};

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
/// Times are in 100 ns. Those of a frame may differ by a little between its stored and its
/// decoded form, by less than this.
const NEAR: i64 = 5_000;
const PER_SECOND: f64 = 1e7;

type StartUp = unsafe extern "system" fn(u32, u32) -> HRESULT;
type CreateMediaType = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
type CreateReader = unsafe extern "system" fn(*const u16, *mut c_void, *mut *mut c_void) -> HRESULT;

/// The functions of Media Foundation that make its objects.
struct Foundation {
    create_media_type: CreateMediaType,
    create_reader: CreateReader,
    /// They have to stay loaded.
    _libraries: [Library; 2],
}

impl Foundation {
    fn load() -> Result<Self, String> {
        // Only those of the system, not any that lie beside the program or the video.
        // SAFETY: Windows' own libraries, with functions of the types in its documentation.
        unsafe {
            let load = |name: &str| {
                SystemLibrary::load_with_flags(name, LOAD_LIBRARY_SEARCH_SYSTEM32)
                    .map(Library::from)
                    .map_err(|_| {
                        "Windows has no Media Foundation. On its N editions, install the Media \
                         Feature Pack from the optional features"
                            .to_owned()
                    })
            };
            let libraries = [load("mfplat.dll")?, load("mfreadwrite.dll")?];
            let missing = |error: libloading::Error| error.to_string();
            let start_up = *libraries[0]
                .get::<StartUp>(b"MFStartup\0")
                .map_err(missing)?;
            let create_media_type = *libraries[0]
                .get::<CreateMediaType>(b"MFCreateMediaType\0")
                .map_err(missing)?;
            let create_reader = *libraries[1]
                .get::<CreateReader>(b"MFCreateSourceReaderFromURL\0")
                .map_err(missing)?;
            // It stays started until the program ends.
            start_up(MF_VERSION, MFSTARTUP_LITE)
                .ok()
                .map_err(describe)?;
            Ok(Self {
                create_media_type,
                create_reader,
                _libraries: libraries,
            })
        }
    }

    /// Ready to be used by this thread.
    fn get() -> Result<&'static Self, String> {
        static LOADED: OnceLock<Result<Foundation, String>> = OnceLock::new();
        thread_local! {
            static COM: OnceCell<Result<(), String>> = const { OnceCell::new() };
        }
        COM.with(|com| {
            com.get_or_init(|| {
                // SAFETY: Never undone, so that it lasts as long as the thread.
                let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                // Someone else's choice for this thread does as well.
                if result.is_ok() || result == RPC_E_CHANGED_MODE {
                    Ok(())
                } else {
                    Err(describe(result.into()))
                }
            })
            .clone()
        })?;
        LOADED
            .get_or_init(Self::load)
            .as_ref()
            .map_err(Clone::clone)
    }

    fn media_type(&self) -> Result<IMFMediaType, String> {
        let mut made = std::ptr::null_mut();
        // SAFETY: Gives a new object if it succeeds, which is ours then.
        unsafe {
            (self.create_media_type)(&mut made).ok().map_err(describe)?;
            Ok(IMFMediaType::from_raw(made))
        }
    }

    /// A reader of the first video stream alone, as it is stored.
    fn reader(&self, path: &Path) -> Result<IMFSourceReader, String> {
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut made = std::ptr::null_mut();
        // SAFETY: The name ends with 0, and there need not be attributes. Gives a new object if
        // it succeeds, which is ours then.
        unsafe {
            (self.create_reader)(name.as_ptr(), std::ptr::null_mut(), &mut made)
                .ok()
                .map_err(describe)?;
            let reader = IMFSourceReader::from_raw(made);
            reader
                .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
                .and_then(|()| reader.SetStreamSelection(VIDEO, true))
                .map_err(|_| "Windows finds no video in it".to_owned())?;
            Ok(reader)
        }
    }
}

fn describe(error: windows::core::Error) -> String {
    let code = error.code().0;
    match error.message().trim() {
        "" => format!("Windows gives the error {code:#010x}"),
        message => format!("{message} ({code:#010x})"),
    }
}

/// The next sample with its time; none at the end.
fn next(reader: &IMFSourceReader) -> Result<Option<(IMFSample, i64, bool)>, String> {
    let mut changed = false;
    loop {
        let (mut flags, mut time, mut sample) = (0, 0, None);
        // SAFETY: All of them live until it returns.
        unsafe {
            reader.ReadSample(
                VIDEO,
                0,
                None,
                Some(&mut flags),
                Some(&mut time),
                Some(&mut sample),
            )
        }
        .map_err(describe)?;
        let has = |flag: MF_SOURCE_READER_FLAG| flags & flag.0 as u32 != 0;
        if has(MF_SOURCE_READERF_ERROR) {
            return Err("Windows cannot read on".into());
        }
        changed |= has(MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED);
        if let Some(sample) = sample {
            return Ok(Some((sample, time, changed)));
        }
        if has(MF_SOURCE_READERF_ENDOFSTREAM) {
            return Ok(None);
        }
    }
}

/// What is needed to decode the frames.
#[derive(Clone, Debug)]
pub struct Source {
    /// When each frame is shown.
    times: Vec<i64>,
    turn: Turn,
    /// What the file says of them itself.
    colors: Option<Colors>,
}

impl Source {
    pub fn open(path: &Path) -> Result<(Self, Info), String> {
        let reader = Foundation::get()?.reader(path)?;
        // They come as they are stored, so nothing is decoded.
        let mut times = Vec::new();
        while let Some((_, time, _)) = next(&reader)? {
            times.push(time);
        }
        times.sort_unstable();
        times.dedup();
        let header: Header = quicktime::read(path);
        let turn = match header.transform {
            Some(transform) => Turn::new(transform).unwrap_or_else(|| {
                tracing::warn!("the video is to be shown at an angle, which is left out");
                Turn::NONE
            }),
            None => Turn::NONE,
        };
        let seconds = match (times.first(), times.last()) {
            (Some(first), Some(last)) => (last - first) as f64 / PER_SECOND,
            _ => 0.0,
        };
        let info = Info {
            frames: times.len(),
            rate: if seconds > 0.0 {
                (times.len() - 1) as f64 / seconds
            } else {
                0.0
            },
            make: header.make(),
            model: header.model(),
            focal_length: header.focal_length(),
            focal_length_in_35mm: header.focal_length_in_35mm(),
        };
        let source = Self {
            times,
            turn,
            colors: header.colors,
        };
        Ok((source, info))
    }

    pub fn decode(&self, path: &Path, first: usize) -> Result<Decoder, String> {
        let from = *self.times.get(first).ok_or("there are fewer frames")?;
        let foundation = Foundation::get()?;
        let reader = foundation.reader(path)?;
        // SAFETY: The reader has this stream.
        let stored = unsafe { reader.GetNativeMediaType(VIDEO, 0) }.map_err(describe)?;
        decode_to(foundation, &reader, &stored)?;
        let mut decoder = Decoder {
            format: Format::new(&reader, &stored, self.colors)?,
            stored,
            reader,
            early: None,
            jumped: false,
        };
        if first > 0 {
            decoder.jump(from)?;
            decoder.jumped = true;
        }
        Ok(decoder)
    }
}

/// Asks for decoded frames, with 10 bits if the video has them: only then there is a decoder
/// that gives them.
fn decode_to(
    foundation: &Foundation,
    reader: &IMFSourceReader,
    stored: &IMFMediaType,
) -> Result<(), String> {
    let mut last = None;
    for format in [MFVideoFormat_P010, MFVideoFormat_NV12] {
        let wanted = foundation.media_type()?;
        // SAFETY: The attributes have these types.
        let result = unsafe {
            wanted
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .and_then(|()| wanted.SetGUID(&MF_MT_SUBTYPE, &format))
                .and_then(|()| reader.SetCurrentMediaType(VIDEO, None, &wanted))
        };
        match result {
            Ok(()) => return Ok(()),
            Err(error) => last = Some(error),
        }
    }
    // SAFETY: Only reads.
    let codec = unsafe { stored.GetGUID(&MF_MT_SUBTYPE) }.map_or(String::new(), name);
    let reason = last.map(describe).unwrap_or_default();
    Err(match &*codec {
        "HEVC" | "HVC1" | "HEV1" | "hvc1" | "hev1" => "Windows has no decoder for HEVC. Install \
             the \"HEVC Video Extensions\" from the Microsoft Store"
            .to_owned(),
        codec => format!("Windows cannot decode it (format {codec}): {reason}"),
    })
}

/// A format's name: the first four bytes of most are letters.
fn name(format: GUID) -> String {
    let letters = format.data1.to_le_bytes();
    if letters.iter().all(u8::is_ascii_graphic) {
        letters.map(char::from).iter().collect()
    } else {
        format!("{format:?}")
    }
}

/// How the decoded frames lie in memory and what their colors are.
struct Format {
    layout: Layout,
    converter: Converter,
}

impl Format {
    fn new(
        reader: &IMFSourceReader,
        stored: &IMFMediaType,
        known: Option<Colors>,
    ) -> Result<Self, String> {
        // SAFETY: Only reads. The aperture is plain numbers, and fills no more than its size.
        unsafe {
            let current = reader.GetCurrentMediaType(VIDEO).map_err(describe)?;
            let format = current.GetGUID(&MF_MT_SUBTYPE).map_err(describe)?;
            let deep = format == MFVideoFormat_P010;
            if !deep && format != MFVideoFormat_NV12 {
                return Err(format!("Windows gives its frames as {}", name(format)));
            }
            let size = current.GetUINT64(&MF_MT_FRAME_SIZE).map_err(describe)?;
            let (width, rows) = ((size >> 32) as usize, (size & 0xffff_ffff) as usize);
            // Decoders work in blocks, and say which part of them is the image.
            let mut area = [0u8; size_of::<MFVideoArea>()];
            let mut length = 0;
            let shown = (current
                .GetBlob(
                    &MF_MT_MINIMUM_DISPLAY_APERTURE,
                    &mut area,
                    Some(&mut length),
                )
                .is_ok()
                && length as usize == area.len())
            .then(|| std::ptr::read_unaligned(area.as_ptr().cast::<MFVideoArea>()));
            let (start, size) = match shown {
                Some(MFVideoArea {
                    OffsetX: x,
                    OffsetY: y,
                    Area: size,
                }) if x.value >= 0 && y.value >= 0 && size.cx > 0 && size.cy > 0 => (
                    (x.value as usize & !1, y.value as usize & !1),
                    (size.cx as usize, size.cy as usize),
                ),
                _ => ((0, 0), (width, rows)),
            };
            let tight = width * if deep { 2 } else { 1 };
            let stride = (current.GetUINT32(&MF_MT_DEFAULT_STRIDE))
                .map_or(tight, |stride| (stride as i32).max(0) as usize)
                .max(tight);
            let layout = Layout {
                deep,
                stride,
                rows,
                start,
                size,
            };
            // For files that do not say it.
            let says = |key: &GUID| {
                [&current, stored]
                    .iter()
                    .find_map(|kind| kind.GetUINT32(key).ok().filter(|&value| value != 0))
                    .unwrap_or(0) as i32
            };
            let colors = Colors {
                matrix: match MFVideoTransferMatrix(says(&MF_MT_YUV_MATRIX)) {
                    MFVideoTransferMatrix_BT601 => Matrix::Bt601,
                    MFVideoTransferMatrix_BT709 => Matrix::Bt709,
                    MFVideoTransferMatrix_BT2020_10 | MFVideoTransferMatrix_BT2020_12 => {
                        Matrix::Bt2020
                    }
                    _ => Matrix::usual(size.1),
                },
                full_range: says(&MF_MT_VIDEO_NOMINAL_RANGE) == MFNominalRange_0_255.0,
                transfer: match MFVideoTransferFunction(says(&MF_MT_TRANSFER_FUNCTION)) {
                    MFVideoTransFunc_HLG => Transfer::Hlg,
                    MFVideoTransFunc_2084 => Transfer::Pq,
                    _ => Transfer::Ordinary,
                },
                primaries: match MFVideoPrimaries(says(&MF_MT_VIDEO_PRIMARIES)) {
                    MFVideoPrimaries_BT2020 => Primaries::Bt2020,
                    MFVideoPrimaries_DCI_P3 => Primaries::P3,
                    _ => Primaries::Bt709,
                },
            };
            Ok(Self {
                layout,
                converter: Converter::new(known.unwrap_or(colors)),
            })
        }
    }
}

pub struct Decoder {
    reader: IMFSourceReader,
    stored: IMFMediaType,
    format: Format,
    /// A frame that came where an earlier one was expected.
    early: Option<(IMFSample, i64)>,
    /// Whether nothing was read yet since a jump.
    jumped: bool,
}

impl Decoder {
    /// To the last frame before a time from which the others can be decoded.
    fn jump(&mut self, time: i64) -> Result<(), String> {
        // SAFETY: The null format is that of times.
        unsafe { (self.reader).SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(time)) }
            .map_err(describe)
    }

    /// The frame with a number, not smaller than those before; the image only if it is wanted.
    pub fn read(
        &mut self,
        source: &Source,
        frame: usize,
        wanted: bool,
    ) -> Result<Option<Frame>, String> {
        let time = source.times[frame];
        loop {
            let (sample, at) = match self.early.take() {
                Some(early) => early,
                None => {
                    let (sample, at, changed) =
                        next(&self.reader)?.ok_or("the video ends before it")?;
                    if changed {
                        self.format = Format::new(&self.reader, &self.stored, source.colors)?;
                    }
                    (sample, at)
                }
            };
            let jumped = std::mem::take(&mut self.jumped);
            let order = if at.abs_diff(time) <= NEAR as u64 {
                Ordering::Equal
            } else {
                at.cmp(&time)
            };
            match order {
                Ordering::Less => {}
                Ordering::Equal if wanted => return self.copy(&sample, source.turn).map(Some),
                Ordering::Equal => return Ok(None),
                // Not all kinds of files can be jumped in exactly.
                Ordering::Greater if jumped => self.jump(0)?,
                Ordering::Greater => {
                    self.early = Some((sample, at));
                    return Err("Windows left it out".into());
                }
            }
        }
    }

    fn copy(&self, sample: &IMFSample, turn: Turn) -> Result<Frame, String> {
        // SAFETY: The bytes are only read while the buffer is locked.
        unsafe {
            let buffer = sample.ConvertToContiguousBuffer().map_err(describe)?;
            let (mut start, mut length) = (std::ptr::null_mut(), 0);
            buffer
                .Lock(&mut start, None, Some(&mut length))
                .map_err(describe)?;
            let image = (!start.is_null()).then(|| {
                let bytes = std::slice::from_raw_parts(start, length as usize);
                (self.format.converter).convert(bytes, &self.format.layout, turn)
            });
            let unlocked = buffer.Unlock();
            let image = image.flatten().ok_or("it has fewer pixels than it says")?;
            unlocked.map_err(describe)?;
            Ok(image)
        }
    }
}
