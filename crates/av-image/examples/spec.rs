//! Prints the size and metadata of images: cargo run -p av-image --example spec -- <files>
fn main() {
    for path in std::env::args().skip(1) {
        match av_image::read_spec(std::path::Path::new(&path)) {
            Ok(spec) => {
                println!("{path}: {}x{}", spec.width, spec.height);
                for (k, v) in spec.metadata {
                    println!("    {k} = {v}");
                }
            }
            Err(e) => println!("{path}: {e}"),
        }
    }
}
