//! The Windows Imaging Component. It reads HEIF with extensions from the Microsoft Store:
//! one for the files and one for HEVC, which some computers come with.

use std::path::Path;

use image::DynamicImage;
use windows::Win32::Foundation::{GENERIC_READ, RPC_E_CHANGED_MODE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::core::{GUID, HSTRING};

use super::{Header, as_stored, from_rgba};

const EXTENSIONS: &str = "Windows needs the \"HEIF Image Extensions\" and the \"HEVC Video \
     Extensions\" from the Microsoft Store to read such photos";

/// Forms of pixels with 8 bits for each color. Others have more.
const SHALLOW: [GUID; 9] = [
    GUID_WICPixelFormat8bppGray,
    GUID_WICPixelFormat24bppBGR,
    GUID_WICPixelFormat24bppRGB,
    GUID_WICPixelFormat32bppBGR,
    GUID_WICPixelFormat32bppRGB,
    GUID_WICPixelFormat32bppBGRA,
    GUID_WICPixelFormat32bppRGBA,
    GUID_WICPixelFormat32bppPBGRA,
    GUID_WICPixelFormat32bppPRGBA,
];

pub fn decode(path: &Path, header: &Header) -> Result<DynamicImage, String> {
    // SAFETY: Never undone, so that it lasts as long as the thread. It may be called again.
    let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // Someone else's choice for this thread does as well.
    if started.is_err() && started != RPC_E_CHANGED_MODE {
        return Err(started.message());
    }
    let (size, pixels) = read(path)
        .map_err(|error| format!("{}. {EXTENSIONS}", error.message().trim_end_matches('.')))?;
    let image = match pixels {
        Pixels::Shallow(samples) => from_rgba(size, samples, u8::MAX),
        Pixels::Deep(samples) => from_rgba(size, samples, u16::MAX),
    }
    .ok_or("Windows gives too few pixels")?;
    Ok(as_stored(image, header))
}

/// Red, green, blue and alpha, which the colors are multiplied by.
enum Pixels {
    Shallow(Vec<u8>),
    Deep(Vec<u16>),
}

fn read(path: &Path) -> windows::core::Result<((u32, u32), Pixels)> {
    // SAFETY: COM runs in this thread, and the buffers are as large as is said.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = factory.CreateDecoderFromFilename(
            &HSTRING::from(path),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let is_shallow = SHALLOW.contains(&frame.GetPixelFormat()?);
        let form = if is_shallow {
            &GUID_WICPixelFormat32bppPRGBA
        } else {
            &GUID_WICPixelFormat64bppPRGBA
        };
        let image = WICConvertBitmapSource(form, &frame)?;
        let (mut width, mut height) = (0, 0);
        image.GetSize(&mut width, &mut height)?;
        let stride = width * if is_shallow { 4 } else { 8 };
        let mut bytes = vec![0; stride as usize * height as usize];
        image.CopyPixels(std::ptr::null(), stride, &mut bytes)?;
        let pixels = if is_shallow {
            Pixels::Shallow(bytes)
        } else {
            let pairs = bytes.as_chunks::<2>().0;
            Pixels::Deep(pairs.iter().map(|&b| u16::from_ne_bytes(b)).collect())
        };
        Ok(((width, height), pixels))
    }
}
