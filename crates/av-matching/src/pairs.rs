//! Lists of image pairs to match, as `imageMatching` writes them.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use av_core::IndexT;

/// Pairs of views. The order within a pair is kept: it need not be ascending.
pub type Pairs = BTreeSet<(IndexT, IndexT)>;

/// Writes one line for each first view, followed by all the views it is paired with.
pub fn write(path: &Path, pairs: &Pairs) -> io::Result<()> {
    let mut out = BufWriter::new(File::create(path)?);
    write_to(&mut out, pairs)?;
    out.flush()
}

fn write_to(out: &mut impl Write, pairs: &Pairs) -> io::Result<()> {
    let mut line = None;
    for &(first, second) in pairs {
        if line != Some(first) {
            if line.is_some() {
                writeln!(out)?;
            }
            write!(out, "{first}")?;
            line = Some(first);
        }
        write!(out, " {second}")?;
    }
    if line.is_some() {
        writeln!(out)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(pairs: &Pairs) -> String {
        let mut out = Vec::new();
        write_to(&mut out, pairs).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn one_line_for_each_first_view() {
        let pairs = Pairs::from([(2, 3), (1, 3), (1, 2)]);
        assert_eq!(text(&pairs), "1 2 3\n2 3\n");
        assert_eq!(text(&Pairs::new()), "");
    }
}
