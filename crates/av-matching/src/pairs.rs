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
#[path = "../tests/unit/pairs.rs"]
mod tests;
