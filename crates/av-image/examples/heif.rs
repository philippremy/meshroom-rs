//! Prints what is read of photos, and how long it takes: `heif <photo>...`. With `--png <folder>`
//! first, also writes them there.

use std::path::{Path, PathBuf};
use std::time::Instant;

fn main() {
    let mut paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let folder = (paths.first().is_some_and(|p| p == Path::new("--png"))).then(|| {
        paths.remove(0);
        paths.remove(0)
    });
    for path in paths {
        let spec = av_image::read_spec(&path);
        let start = Instant::now();
        match (spec, av_image::read_stored_rgb(&path)) {
            (Ok(spec), Ok(image)) => {
                println!(
                    "{}: {}x{}, orientation {:?}, {:?} {:?} mm, {} ms",
                    path.display(),
                    image.width,
                    image.height,
                    spec.metadata.get("Orientation"),
                    spec.metadata.get("Model"),
                    spec.metadata.get("Exif:FocalLength"),
                    start.elapsed().as_millis()
                );
                if let Some(folder) = &folder {
                    let name = path.with_extension("png");
                    let bytes = image.pixels.as_flattened();
                    let size = (image.width as u32, image.height as u32);
                    let kind = image::ExtendedColorType::Rgb8;
                    let to = folder.join(name.file_name().unwrap());
                    image::save_buffer(to, bytes, size.0, size.1, kind).unwrap();
                }
            }
            (Err(error), _) | (_, Err(error)) => println!("{error}"),
        }
    }
}
