//! Develops camera RAW files for `baseline/compare_raw.py`: writes each one's linear RGB as
//! 32-bit floats to `<folder>/<name>.rgb`, and prints its size, time and metadata as JSON-like
//! lines. `raw <folder> <file>...`

use std::path::Path;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().ok_or("raw <folder> <file>...")?;
    let colors = av_image::ColorConfig::from_environment()?;
    for file in arguments {
        let path = Path::new(&file);
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let start = Instant::now();
        let spec = match av_image::read_spec(path) {
            Ok(spec) => spec,
            Err(error) => {
                println!("{name}\terror\t{error}");
                continue;
            }
        };
        let read = start.elapsed();
        let start = Instant::now();
        let image = match av_image::read_linear_rgba(path, &colors) {
            Ok(image) => image,
            Err(error) => {
                println!("{name}\terror\t{error}");
                continue;
            }
        };
        let developed = start.elapsed();
        assert_eq!(
            (spec.width, spec.height),
            (image.width as u64, image.height as u64),
            "{name}: the header and the pixels have different sizes"
        );
        let bytes: Vec<u8> = (image.pixels.iter())
            .flat_map(|p| p[..3].iter().flat_map(|v| v.to_le_bytes()))
            .collect();
        std::fs::write(Path::new(&folder).join(format!("{name}.rgb")), bytes)?;
        let preview = av_image::read_raw_preview(path)?.map(|p| (p.width, p.height));
        println!(
            "{name}\t{}\t{}\t{:.3}\t{:.3}\t{preview:?}\t{:?}",
            image.width,
            image.height,
            read.as_secs_f64(),
            developed.as_secs_f64(),
            spec.metadata
        );
    }
    Ok(())
}
