//! The features of one image with their descriptors, and the files that hold them.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

/// Where a feature is, in pixels, and the frame its descriptor was computed in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointFeature {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    /// In radians.
    pub orientation: f32,
}

/// One descriptor of 128 values per feature.
#[derive(Clone, Debug, PartialEq)]
pub enum Descriptors {
    Bytes(Vec<[u8; 128]>),
    Floats(Vec<[f32; 128]>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Regions {
    pub features: Vec<PointFeature>,
    pub descriptors: Descriptors,
}

impl Regions {
    /// Reads a `.feat` and a `.desc` file. `floats` says what the descriptors are stored as,
    /// which the file does not.
    pub fn load(features: &Path, descriptors: &Path, floats: bool) -> io::Result<Self> {
        let features = read_features(features)?;
        let data = fs::read(descriptors)?;
        let invalid = |what: &str| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: {what}", descriptors.display()),
            )
        };
        let (count, values) = data
            .split_first_chunk::<8>()
            .ok_or_else(|| invalid("too short"))?;
        if u64::from_le_bytes(*count) != features.len() as u64 {
            return Err(invalid("not one descriptor for each feature"));
        }
        let size = if floats { 512 } else { 128 };
        if values.len() != features.len() * size {
            return Err(invalid("unexpected descriptor size"));
        }
        Ok(Self {
            features,
            descriptors: decode(values, floats),
        })
    }

    /// Keeps the features for which `keep` is true, with their descriptors.
    pub fn retain(&mut self, keep: impl Fn(&PointFeature) -> bool) {
        let kept: Vec<bool> = self.features.iter().map(keep).collect();
        fn filter<T>(values: &mut Vec<T>, kept: &[bool]) {
            let mut flags = kept.iter();
            values.retain(|_| flags.next() == Some(&true));
        }
        filter(&mut self.features, &kept);
        match &mut self.descriptors {
            Descriptors::Bytes(values) => filter(values, &kept),
            Descriptors::Floats(values) => filter(values, &kept),
        }
    }

    /// Writes a `.feat` file: a line `x y scale orientation` per feature.
    pub fn write_features(&self, path: &Path) -> io::Result<()> {
        let mut line = String::new();
        replace(path, |file| {
            for f in &self.features {
                line.clear();
                for (i, value) in [f.x, f.y, f.scale, f.orientation].into_iter().enumerate() {
                    if i > 0 {
                        line.push(' ');
                    }
                    push_general(&mut line, value);
                }
                line.push('\n');
                file.write_all(line.as_bytes())?;
            }
            Ok(())
        })
    }

    /// Writes a `.desc` file: the number of descriptors in 8 bytes, then their values.
    pub fn write_descriptors(&self, path: &Path) -> io::Result<()> {
        replace(path, |file| {
            file.write_all(&(self.features.len() as u64).to_le_bytes())?;
            match &self.descriptors {
                Descriptors::Bytes(values) => file.write_all(values.as_flattened()),
                Descriptors::Floats(values) => values
                    .as_flattened()
                    .iter()
                    .try_for_each(|v| file.write_all(&v.to_le_bytes())),
            }
        })
    }
}

/// Reads the first `limit` descriptors of a `.desc` file, or all for 0.
pub fn read_descriptors(path: &Path, floats: bool, limit: usize) -> io::Result<Descriptors> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    let mut count = [0; 8];
    file.read_exact(&mut count)?;
    let count = u64::from_le_bytes(count);
    let size = if floats { 512 } else { 128 };
    if count.checked_mul(size).and_then(|n| n.checked_add(8)) != Some(length) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: unexpected descriptor size", path.display()),
        ));
    }
    let wanted = match limit {
        0 => count,
        limit => count.min(limit as u64),
    };
    let mut values = Vec::new();
    file.take(wanted * size).read_to_end(&mut values)?;
    Ok(decode(&values, floats))
}

/// The descriptors in the bytes of a `.desc` file that follow their count.
fn decode(values: &[u8], floats: bool) -> Descriptors {
    if floats {
        let (values, _) = values.as_chunks::<4>();
        let (rows, _) = values.as_chunks::<128>();
        Descriptors::Floats(rows.iter().map(|r| r.map(f32::from_le_bytes)).collect())
    } else {
        Descriptors::Bytes(values.as_chunks::<128>().0.to_vec())
    }
}

/// Reads a `.feat` file.
pub fn read_features(path: &Path) -> io::Result<Vec<PointFeature>> {
    let text = fs::read_to_string(path)?;
    let values: Vec<f32> = text
        .split_ascii_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: {e}", path.display()),
            )
        })?;
    let (features, rest) = values.as_chunks::<4>();
    if !rest.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: incomplete feature", path.display()),
        ));
    }
    Ok(features
        .iter()
        .map(|&[x, y, scale, orientation]| PointFeature {
            x,
            y,
            scale,
            orientation,
        })
        .collect())
}

/// Writes a file under another name, then renames it, so that `path` is never half written.
fn replace(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>,
) -> io::Result<()> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let mut name = path.file_stem().unwrap_or_default().to_owned();
    name.push(format!(
        ".{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }
    let temporary = path.with_file_name(name);
    let written = File::create(&temporary).and_then(|file| {
        let mut file = BufWriter::new(file);
        write(&mut file)?;
        file.flush()
    });
    let renamed = written.and_then(|()| fs::rename(&temporary, path));
    if renamed.is_err() {
        // The error of the write matters more than one from cleaning up.
        let _ = fs::remove_file(&temporary);
    }
    renamed
}

/// Appends `value` as C++ streams and `%g` print it: six significant digits.
fn push_general(out: &mut String, value: f32) {
    if !value.is_finite() {
        // `inf`, `-inf` and `nan`.
        let _ = write!(out, "{}", value.to_string().to_lowercase());
        return;
    }
    let scientific = format!("{value:.5e}");
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return;
    };
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let trimmed = |digits: &str| -> usize {
        if digits.contains('.') {
            digits.trim_end_matches('0').trim_end_matches('.').len()
        } else {
            digits.len()
        }
    };
    if (-4..6).contains(&exponent) {
        let start = out.len();
        let _ = write!(out, "{value:.*}", (5 - exponent) as usize);
        let end = start + trimmed(&out[start..]);
        out.truncate(end);
    } else {
        out.push_str(&mantissa[..trimmed(mantissa)]);
        let sign = if exponent < 0 { '-' } else { '+' };
        let _ = write!(out, "e{sign}{:02}", exponent.abs());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_files_read_back() {
        let folder = std::env::current_dir()
            .unwrap()
            .join("../../tmp/test-regions");
        fs::create_dir_all(&folder).unwrap();
        let (feat, desc) = (folder.join("1.sift.feat"), folder.join("1.sift.desc"));
        let regions = Regions {
            features: vec![PointFeature {
                x: 1.5,
                y: 2.0,
                scale: 3.25,
                orientation: -0.5,
            }],
            descriptors: Descriptors::Floats(vec![[0.25; 128]]),
        };
        regions.write_features(&feat).unwrap();
        regions.write_descriptors(&desc).unwrap();
        assert_eq!(Regions::load(&feat, &desc, true).unwrap(), regions);
        assert!(Regions::load(&feat, &desc, false).is_err());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn numbers_print_as_in_cpp() {
        let printed = |value: f32| {
            let mut out = String::new();
            push_general(&mut out, value);
            out
        };
        for (value, text) in [
            (0.0, "0"),
            (-0.0, "-0"),
            (1.0, "1"),
            (2.5, "2.5"),
            (-2.891_234_5, "-2.89123"),
            (1234.5678, "1234.57"),
            (100_000.0, "100000"),
            (999_999.5, "1e+06"),
            (1_234_567.0, "1.23457e+06"),
            (0.0001, "0.0001"),
            (0.000_012_5, "1.25e-05"),
            (-9.999_999e-5, "-0.0001"),
        ] {
            assert_eq!(printed(value), text, "{value}");
        }
    }
}
