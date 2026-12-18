//! `gray <image> <out.f32>`: the gray values the port reads, as little endian floats.
//! `baseline/compare_decode.py` compares them with upstream's.

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let (Some(input), Some(output)) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: gray <image> <out.f32>");
        return ExitCode::from(2);
    };
    let image = match av_image::ColorConfig::from_environment()
        .and_then(|colors| av_image::read_gray(Path::new(&input), &colors))
    {
        Ok(image) => image,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|v| v.to_le_bytes()).collect();
    if let Err(error) = std::fs::write(&output, bytes) {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    println!("{} {}", image.width, image.height);
    ExitCode::SUCCESS
}
