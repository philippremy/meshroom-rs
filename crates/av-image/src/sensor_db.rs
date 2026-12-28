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
mod tests {
    use super::*;

    const DATABASE: &str = "# comment\n\
        Canon;Canon EOS 5D;35.8;x\n\
        Apple;iPhone 7;4.89;x\n\
        Apple;iPhone 7 Plus;4.80;x\n\
        Short;Line;1.0\n";

    fn width(make: &str, model: &str) -> Option<f64> {
        SensorDatabase::parse(DATABASE)
            .find(make, model)
            .map(|s| s.width)
    }

    #[test]
    fn names_are_compared_loosely() {
        assert_eq!(width("APPLE", "iphone-7"), Some(4.89));
        assert_eq!(width("Apple Inc.", "iPhone 7 Plus"), Some(4.80));
        // The model in the database may leave out the make.
        assert_eq!(width("Canon", "EOS 5D"), Some(35.8));
        assert_eq!(width("Canon", "EOS 6D"), None);
    }

    #[test]
    fn the_whole_model_goes_before_its_end() {
        let database = SensorDatabase::parse(
            "Fujifilm;Fujifilm FinePix T200;6.17;x\n\
             Fujifilm;Fujifilm X-T200;23.5;x\n\
             Panasonic;Panasonic Lumix DMC-TZ70;6.17;x\n\
             Canon;Canon EOS 5D;35.8;x\n",
        );
        let width = |make, model| database.find(make, model).map(|s| s.width);
        assert_eq!(width("FUJIFILM", "X-T200"), Some(23.5));
        assert_eq!(width("Panasonic", "DMC-TZ70"), Some(6.17));
        assert_eq!(width("Canon", "Canon EOS 5D"), Some(35.8));
        // Not from within a word.
        let finepix = SensorDatabase::parse("Fujifilm;Fujifilm FinePix T200;6.17;x\n");
        assert!(finepix.find("FUJIFILM", "X-T200").is_none());
        assert!(finepix.find("FUJIFILM", "T200").is_some());
    }

    #[test]
    fn a_model_is_needed() {
        assert_eq!(width("Apple", ""), None);
        assert_eq!(width("Short", "Line"), None);
    }
}
