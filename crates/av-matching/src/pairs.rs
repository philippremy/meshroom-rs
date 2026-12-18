//! Lists of image pairs to match, as `imageMatching` writes them.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

use av_core::IndexT;

/// Pairs of views. The order within a pair is kept: it need not be ascending.
pub type Pairs = BTreeSet<(IndexT, IndexT)>;

/// Adds the pairs of a list: lines of a view followed by the views it is paired with. Each
/// pair is stored with the lower id first.
pub fn read(path: &Path, pairs: &mut Pairs) -> io::Result<()> {
    parse(&fs::read_to_string(path)?, pairs)
}

fn parse(text: &str, pairs: &mut Pairs) -> io::Result<()> {
    for (number, line) in text.lines().enumerate() {
        let invalid = || {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("line {} is not a list of views", number + 1),
            )
        };
        let views: Vec<IndexT> = line
            .split_ascii_whitespace()
            .map(str::parse)
            .collect::<Result<_, _>>()
            .map_err(|_| invalid())?;
        let Some((&first, rest)) = views.split_first().filter(|(_, rest)| !rest.is_empty()) else {
            return Err(invalid());
        };
        pairs.extend(
            rest.iter()
                .map(|&other| (first.min(other), first.max(other))),
        );
    }
    Ok(())
}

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
    fn lists_read_back_with_the_lower_id_first() {
        let mut pairs = Pairs::new();
        parse("3 1\t2\r\n1  2\n", &mut pairs).unwrap();
        assert_eq!(pairs, Pairs::from([(1, 3), (2, 3), (1, 2)]));
        assert!(parse("7\n", &mut pairs).is_err());
        assert!(parse("7 x\n", &mut pairs).is_err());
    }

    #[test]
    fn one_line_for_each_first_view() {
        let pairs = Pairs::from([(2, 3), (1, 3), (1, 2)]);
        assert_eq!(text(&pairs), "1 2 3\n2 3\n");
        assert_eq!(text(&Pairs::new()), "");
    }
}
