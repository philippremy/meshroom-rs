//! Prints the tree of an archive: `cargo run -p av-alembic --example dump -- file.abc`.
fn main() {
    let path = std::env::args().nth(1).expect("usage: dump <file.abc>");
    match av_alembic::read(std::path::Path::new(&path)) {
        Ok(archive) => print!("{}", archive.describe()),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
