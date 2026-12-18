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

/// A name as compared: without case, punctuation or spaces.
fn normalized(name: &str) -> String {
    name.chars()
        // The same characters as C's `ispunct` and `isspace`.
        .filter(|c| !c.is_ascii_punctuation() && !c.is_ascii_whitespace() && *c != '\x0b')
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

    /// The first sensor whose names fit: one make must begin the other, and one model must end
    /// the other.
    pub fn find(&self, make: &str, model: &str) -> Option<&Sensor> {
        let make = normalized(make);
        let model = normalized(model);
        // Upstream takes a missing model to fit any, and so gives the first sensor of the make.
        if model.is_empty() {
            return None;
        }
        self.sensors.iter().find(|sensor| {
            let other_make = normalized(&sensor.make);
            let other_model = normalized(&sensor.model);
            (make.starts_with(&other_make) || other_make.starts_with(&make))
                && (model.ends_with(&other_model) || other_model.ends_with(&model))
        })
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
    fn a_model_is_needed() {
        assert_eq!(width("Apple", ""), None);
        assert_eq!(width("Short", "Line"), None);
    }
}
