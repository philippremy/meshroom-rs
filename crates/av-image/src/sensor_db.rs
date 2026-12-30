//! The camera sensor database: the sensor width of each make and model.
//!
//! The file is upstream's `cameraSensors.db`, with lines of `make;model;width;source`.

use std::fs;
use std::io;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Sensor {
    pub make: String,
    pub model: String,
    /// In millimetres.
    pub width: f64,
}

#[derive(Clone, Debug, Default)]
pub struct SensorDatabase {
    sensors: Vec<Sensor>,
}

/// Whether a character counts in a name: neither C's `ispunct` nor `isspace`.
fn counts(c: char) -> bool {
    !c.is_ascii_punctuation() && !c.is_ascii_whitespace() && c != '\x0b'
}

/// Whether a word of the name starts after so many characters that count.
fn starts_word(name: &str, after: usize) -> bool {
    let mut counted = 0;
    let mut in_word = false;
    for c in name.chars() {
        if counts(c) && !in_word && counted == after {
            return true;
        }
        in_word = counts(c);
        counted += usize::from(in_word);
    }
    counted == after
}

/// A name as compared: without case, punctuation or spaces.
fn normalized(name: &str) -> String {
    name.chars()
        .filter(|c| counts(*c))
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

impl SensorDatabase {
    pub fn parse(text: &str) -> Self {
        let sensors = text
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| {
                let mut fields = line.split(';');
                let (make, model, width) = (fields.next()?, fields.next()?, fields.next()?);
                // A line needs a fourth field.
                fields.next()?;
                let Ok(width) = width.trim().parse() else {
                    tracing::warn!("ignoring the sensor database line '{line}'");
                    return None;
                };
                Some(Sensor {
                    make: make.to_owned(),
                    model: model.to_owned(),
                    width,
                })
            })
            .collect();
        Self { sensors }
    }

    pub fn read(path: &Path) -> io::Result<Self> {
        Ok(Self::parse(&String::from_utf8_lossy(&fs::read(path)?)))
    }

    pub fn is_empty(&self) -> bool {
        self.sensors.is_empty()
    }

    /// The camera's sensor. One make must begin the other. The first with the same model is taken,
    /// whether or not that has the make in front, or else the first of which one model ends with
    /// the other, from the start of a word: `DMC-TZ70` is a `Panasonic Lumix DMC-TZ70`, but an
    /// `X-T200` is no `FinePix T200`.
    pub fn find(&self, make: &str, model: &str) -> Option<&Sensor> {
        let make = normalized(make);
        let written = model;
        let model = normalized(model);
        // Upstream takes a missing model to fit any, and so gives the first sensor of the make.
        if model.is_empty() {
            return None;
        }
        let of_make = || {
            (self.sensors.iter())
                .map(|sensor| (sensor, normalized(&sensor.make), normalized(&sensor.model)))
                .filter(|(_, other, _)| make.starts_with(other) || other.starts_with(&make))
        };
        let same = |makes: [&str; 2], a: &str, b: &str| {
            a == b || makes.iter().any(|make| a.strip_prefix(make) == Some(b))
        };
        let ends_with = |long: &str, written: &str, short: &str| {
            long.strip_suffix(short)
                .is_some_and(|start| starts_word(written, start.chars().count()))
        };
        of_make()
            .find(|(_, other_make, other)| {
                let makes = [make.as_str(), other_make.as_str()];
                same(makes, other, &model) || same(makes, &model, other)
            })
            .or_else(|| {
                of_make().find(|(sensor, _, other)| {
                    !other.is_empty()
                        && (ends_with(other, &sensor.model, &model)
                            || ends_with(&model, written, other))
                })
            })
            .map(|(sensor, ..)| sensor)
    }
}

#[cfg(test)]
#[path = "../tests/unit/sensor_db.rs"]
mod tests;
