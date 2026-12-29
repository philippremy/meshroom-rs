//! Images for the gallery and the 2D viewer, decoded on threads of their own so
//! that drawing never waits for a file.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use image::{DynamicImage, ImageDecoder, ImageReader, metadata::Orientation};

/// The largest side of an image in the 2D viewer: the GPU may allow more, for the textures of
/// meshes.
const LARGEST: u32 = 8192;
/// Side of the thumbnails, in pixels.
pub const THUMBNAIL: u32 = 256;
/// Thumbnails kept, the least recently shown dropped first: a few hundred MB.
const THUMBNAILS: usize = 1500;
/// Full images kept, for going back and forth between a few.
const FULL: usize = 4;

#[derive(Clone)]
pub enum Entry {
    /// Asked for and not read yet.
    Pending,
    /// The picture and the size of the image it shows, which may be larger.
    Ready(TextureHandle, [usize; 2]),
    Failed(String),
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    path: PathBuf,
    /// `THUMBNAIL`, or 0 for the image as large as the GPU takes.
    side: u32,
    /// Grey and darker, as the home page shows a project not computed.
    dimmed: bool,
}

#[derive(Default)]
struct Store {
    /// Most urgent last.
    jobs: Vec<Key>,
    entries: HashMap<Key, (Entry, u64)>,
    /// Counts the requests, to know which entry was used least recently.
    clock: u64,
}

pub struct Images {
    shared: Arc<(Mutex<Store>, Condvar)>,
    ctx: egui::Context,
}

impl Images {
    pub fn new(ctx: &egui::Context) -> Self {
        let shared = Arc::new((Mutex::new(Store::default()), Condvar::new()));
        // Each thread holds a whole decoded image: about 110 MB for 12 megapixels.
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 3));
        for i in 0..threads {
            let (shared, ctx) = (shared.clone(), ctx.clone());
            std::thread::Builder::new()
                .name(format!("images {i}"))
                .spawn(move || work(&shared, &ctx))
                .expect("starting a thread");
        }
        Self {
            shared,
            ctx: ctx.clone(),
        }
    }

    pub fn thumbnail(&self, path: &Path) -> Entry {
        self.get(path, THUMBNAIL, false)
    }

    /// The thumbnail grey and darker: upstream's saturation of -0.85, and
    /// black at half opacity over it.
    pub fn thumbnail_dimmed(&self, path: &Path) -> Entry {
        self.get(path, THUMBNAIL, true)
    }

    pub fn full(&self, path: &Path) -> Entry {
        self.get(path, 0, false)
    }

    /// What there is of the image; asks for it if there is nothing yet.
    fn get(&self, path: &Path, side: u32, dimmed: bool) -> Entry {
        let key = Key {
            path: path.to_owned(),
            side,
            dimmed,
        };
        let (lock, wake) = &*self.shared;
        let mut store = lock.lock().expect("images");
        store.clock += 1;
        let clock = store.clock;
        if let Some((entry, used)) = store.entries.get_mut(&key) {
            *used = clock;
            let entry = entry.clone();
            // Still waiting: what was asked last is read first.
            if matches!(entry, Entry::Pending)
                && let Some(at) = store.jobs.iter().position(|k| *k == key)
            {
                let job = store.jobs.remove(at);
                store.jobs.push(job);
            }
            return entry;
        }
        store.entries.insert(key.clone(), (Entry::Pending, clock));
        store.jobs.push(key);
        forget(&mut store, side);
        wake.notify_one();
        Entry::Pending
    }

    /// Reads every image again when next asked, for files that changed.
    pub fn clear(&self) {
        let mut store = self.shared.0.lock().expect("images");
        store.jobs.clear();
        store.entries.clear();
        self.ctx.request_repaint();
    }
}

/// Drops the least recently used images of this size beyond what is kept.
fn forget(store: &mut Store, side: u32) {
    let limit = if side == 0 { FULL } else { THUMBNAILS };
    let mut kept: Vec<(u64, Key)> = store
        .entries
        .iter()
        .filter(|(key, (entry, _))| key.side == side && !matches!(entry, Entry::Pending))
        .map(|(key, (_, used))| (*used, key.clone()))
        .collect();
    if kept.len() <= limit {
        return;
    }
    kept.sort_unstable_by_key(|(used, _)| *used);
    for (_, key) in &kept[..kept.len() - limit] {
        store.entries.remove(key);
    }
}

fn work(shared: &(Mutex<Store>, Condvar), ctx: &egui::Context) {
    let (lock, wake) = shared;
    loop {
        let key = {
            let mut store = lock.lock().expect("images");
            loop {
                if let Some(key) = store.jobs.pop() {
                    break key;
                }
                store = wake.wait(store).expect("images");
            }
        };
        let side = match key.side {
            0 => (ctx.input(|i| i.max_texture_side) as u32).min(LARGEST),
            side => side,
        };
        let entry = match decode(&key.path, side) {
            Ok((mut picture, size)) => {
                if key.dimmed {
                    dim(&mut picture);
                }
                let name = key.path.display().to_string();
                Entry::Ready(
                    ctx.load_texture(name, picture, TextureOptions::LINEAR),
                    size,
                )
            }
            Err(error) => Entry::Failed(error),
        };
        let mut store = lock.lock().expect("images");
        // Dropped meanwhile by `clear`: no one waits for it.
        if let Some((slot, _)) = store.entries.get_mut(&key) {
            *slot = entry;
            ctx.request_repaint();
        }
    }
}

/// Grey and darker: each colour 15% of itself and 85% of its luma, halved.
fn dim(picture: &mut ColorImage) {
    for pixel in picture.pixels_mut() {
        let [r, g, b, a] = pixel.to_srgba_unmultiplied().map(f32::from);
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        let dimmed = |c: f32| ((0.15 * c + 0.85 * luma) * 0.5).round() as u8;
        *pixel = egui::Color32::from_rgba_unmultiplied(dimmed(r), dimmed(g), dimmed(b), a as u8);
    }
}

/// The image turned as its metadata says, at most `side` pixels wide and high,
/// and the size of the whole image.
pub fn decode(path: &Path, side: u32) -> Result<(ColorImage, [usize; 2]), String> {
    if av_image::is_raw(path) {
        return raw(path, side);
    }
    let (pixels, size) = pixels(path, side)?;
    let shown = [pixels.width() as usize, pixels.height() as usize];
    Ok((ColorImage::from_rgba_unmultiplied(shown, &pixels), size))
}

/// As `decode`, for all but RAW images: the pixels as they are in the file.
pub fn pixels(path: &Path, side: u32) -> Result<(image::RgbaImage, [usize; 2]), String> {
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    let image = if extension.eq_ignore_ascii_case("exr") {
        exr(path)?
    } else if av_image::is_heif(path) {
        let image = av_image::read_stored_rgb(path).map_err(|e| e.to_string())?;
        let spec = av_image::read_spec(path).map_err(|e| e.to_string())?;
        let mut image = picture(image)?;
        if let Some(orientation) = orientation(&spec) {
            image.apply_orientation(orientation);
        }
        image
    } else {
        let reader = ImageReader::open(path)
            .and_then(ImageReader::with_guessed_format)
            .map_err(|e| e.to_string())?;
        let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
        let orientation = decoder.orientation().map_err(|e| e.to_string())?;
        let mut image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
        image.apply_orientation(orientation);
        image
    };
    let size = [image.width() as usize, image.height() as usize];
    Ok((at_most(image, side), size))
}

/// An image file in memory, at most `side` pixels wide and high.
pub fn pixels_of(bytes: &[u8], side: u32) -> Result<image::RgbaImage, String> {
    let image = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    Ok(at_most(image, side))
}

fn at_most(mut image: DynamicImage, side: u32) -> image::RgbaImage {
    if image.width().max(image.height()) > side {
        image = image.thumbnail(side, side);
    }
    image.into_rgba8()
}

fn picture(image: av_image::RgbImage) -> Result<DynamicImage, String> {
    let (width, height) = (image.width as u32, image.height as u32);
    image::RgbImage::from_raw(width, height, image.pixels.into_flattened())
        .map(DynamicImage::ImageRgb8)
        .ok_or_else(|| "an image of another size than it says".into())
}

fn orientation(spec: &av_image::ImageSpec) -> Option<Orientation> {
    let number = spec.metadata.get("Orientation")?.parse().ok()?;
    Orientation::from_exif(number)
}

/// A camera RAW image; a thumbnail is of the picture the camera stored in it, which is
/// quicker to read.
fn raw(path: &Path, side: u32) -> Result<(ColorImage, [usize; 2]), String> {
    let spec = av_image::read_spec(path).map_err(|e| e.to_string())?;
    let stored = match side <= THUMBNAIL {
        true => av_image::read_raw_preview(path).map_err(|e| e.to_string())?,
        false => None,
    };
    let image = match stored {
        Some(image) => image,
        None => {
            let colors = av_image::ColorConfig::from_environment().map_err(|e| e.to_string())?;
            av_image::read_rgb(path, &colors).map_err(|e| e.to_string())?
        }
    };
    let mut image = picture(image)?;
    if image.width().max(image.height()) > side {
        image = image.thumbnail(side, side);
    }
    let mut size = [spec.width as usize, spec.height as usize];
    if let Some(orientation) = orientation(&spec) {
        image.apply_orientation(orientation);
        if orientation.to_exif() >= 5 {
            size.reverse();
        }
    }
    let pixels = image.into_rgba8();
    let shown = [pixels.width() as usize, pixels.height() as usize];
    Ok((ColorImage::from_rgba_unmultiplied(shown, &pixels), size))
}

/// An EXR image, its linear colors shown as sRGB.
fn exr(path: &Path) -> Result<DynamicImage, String> {
    use exr::prelude::*;
    let image = read_first_rgba_layer_from_file(
        path,
        |size, _| image::RgbaImage::new(size.width() as u32, size.height() as u32),
        |pixels, at, (r, g, b, a): (f32, f32, f32, f32)| {
            let srgb = |v: f32| {
                let v = v.clamp(0.0, 1.0);
                let v = if v <= 0.003_130_8 {
                    v * 12.92
                } else {
                    1.055 * v.powf(1.0 / 2.4) - 0.055
                };
                (v * 255.0).round() as u8
            };
            let alpha = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
            pixels.put_pixel(
                at.x() as u32,
                at.y() as u32,
                image::Rgba([srgb(r), srgb(g), srgb(b), alpha]),
            );
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(DynamicImage::ImageRgba8(
        image.layer_data.channel_data.pixels,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turned_and_made_small() {
        // Its own folder: the others' tests run at the same time.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/meshroom-test/images");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wide.png");
        image::RgbaImage::from_pixel(400, 100, image::Rgba([10, 20, 30, 255]))
            .save(&path)
            .unwrap();
        let (picture, size) = decode(&path, 64).unwrap();
        assert_eq!(size, [400, 100]);
        assert_eq!(picture.resolution(), [64, 16]);
        assert!(decode(&dir.join("missing.jpg"), 64).is_err());
        assert!(decode(&dir.join("missing.CR2"), 64).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Turned as the file says. Only macOS is sure to read such photos.
    #[cfg(target_os = "macos")]
    #[test]
    fn heic_photos_are_shown_upright() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../av-image/tests/data/turned.heic");
        let (picture, size) = decode(&path, 48).unwrap();
        assert_eq!((picture.resolution(), size), ([32, 48], [64, 96]));
        // What is stored at the lower left, blue, is at the upper left.
        let [r, g, b, _] = picture.pixels()[32 * 12 + 8].to_array();
        assert!(b > 200 && r < 60 && g < 60, "{r} {g} {b}");
    }
}
