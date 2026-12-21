//! Reads an archive and writes it again: `rewrite in.abc out.abc`.
fn main() {
    let mut args = std::env::args().skip(1);
    let (input, output) = (args.next().expect("input"), args.next().expect("output"));
    let archive = av_alembic::read(std::path::Path::new(&input)).expect("read");
    av_alembic::write(&archive, std::path::Path::new(&output)).expect("write");
    let again = av_alembic::read(std::path::Path::new(&output)).expect("read again");
    assert!(archive == again, "the archive changed");
    println!(
        "{} -> {} bytes, identical model",
        std::fs::metadata(&input).unwrap().len(),
        std::fs::metadata(&output).unwrap().len()
    );
}
