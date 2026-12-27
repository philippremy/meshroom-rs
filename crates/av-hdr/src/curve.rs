//! A function of a color value for each channel, as a table: upstream's `rgbCurve`.

use std::fmt::Write;
use std::path::Path;
use std::sync::OnceLock;

use crate::Error;

/// The functions weights are made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    Gaussian,
    Triangle,
    Plateau,
}

impl std::str::FromStr for Function {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        match name.to_ascii_lowercase().as_str() {
            "gaussian" => Ok(Self::Gaussian),
            "triangle" => Ok(Self::Triangle),
            "plateau" => Ok(Self::Plateau),
            _ => Err("expected gaussian, triangle or plateau".to_owned()),
        }
    }
}

/// The values at evenly spaced places from 0 to 1, for red, green and blue.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub channels: [Vec<f32>; 3],
}

impl Curve {
    fn uniform(values: Vec<f32>) -> Self {
        Self {
            channels: [values.clone(), values.clone(), values],
        }
    }

    pub fn linear(size: usize) -> Self {
        let step = 1.0 / (size - 1) as f32;
        Self::uniform((0..size).map(|i| i as f32 * step).collect())
    }

    pub fn weight(function: Function, size: usize) -> Self {
        let last = (size - 1) as f32;
        let value = |i: usize| match function {
            Function::Gaussian => {
                let sigma = 1.0 / (5.0 * 2f64.sqrt());
                let x = (f64::from(i as f32 / last) - 0.5) as f32;
                (f64::from(-x * x) / (2.0 * sigma * sigma)).exp() as f32
            }
            Function::Triangle => {
                let x = i as f32 * (2.0 / last);
                if x > 1.0 { 2.0 - x } else { x }
            }
            // Rises around 0.2 and falls around 0.85.
            Function::Plateau => {
                let x = i as f32 * (1.0 / last);
                let step = |centre: f32, width: f32| {
                    1.0 / (1.0 + (10.0 * f64::from(x - centre) / f64::from(width)).exp())
                };
                (step(0.85, 0.22) - step(0.2, 0.5)) as f32
            }
        };
        Self::uniform((0..size).map(value).collect())
    }

    pub fn size(&self) -> usize {
        self.channels[0].len()
    }

    /// The value at `x`, which is cut to 0..1, between the two nearest entries.
    pub fn at(&self, x: f32, channel: usize) -> f32 {
        interpolate(&self.channels[channel], x)
    }

    /// The first half gets the value of the middle.
    pub(crate) fn freeze_first_part(&mut self) {
        for values in &mut self.channels {
            let middle = values.len() / 2;
            let value = values[middle];
            values[..middle].fill(value);
        }
    }

    /// The second half gets the value of the middle.
    pub(crate) fn freeze_second_part(&mut self) {
        for values in &mut self.channels {
            let middle = values.len() / 2;
            let value = values[middle];
            values[middle..].fill(value);
        }
    }

    /// Scales all channels alike so that the values reach from 0 to 1.
    pub fn scale(&mut self) {
        let all = || self.channels.iter().flatten().copied();
        let least = all().fold(f32::INFINITY, f32::min);
        let most = all().fold(f32::NEG_INFINITY, f32::max);
        for value in self.channels.iter_mut().flatten() {
            *value = (*value - least) / (most - least);
        }
    }

    /// Writes upstream's CSV file: a line for each entry, six decimals.
    pub fn write(&self, path: &Path) -> Result<(), Error> {
        let mut text = String::from("rgbCurve,Red,Green,Blue,\n");
        let [red, green, blue] = &self.channels;
        for (i, ((r, g), b)) in red.iter().zip(green).zip(blue).enumerate() {
            writeln!(text, "{i},{r:.6},{g:.6},{b:.6},").expect("writing to a string");
        }
        std::fs::write(path, text).map_err(|e| Error::Io(path.to_owned(), e))
    }

    pub fn read(path: &Path) -> Result<Self, Error> {
        let text = std::fs::read_to_string(path).map_err(|e| Error::Io(path.to_owned(), e))?;
        let invalid = || Error::Response(path.to_owned());
        let mut channels = [Vec::new(), Vec::new(), Vec::new()];
        for line in text.lines().skip(1).filter(|l| !l.trim().is_empty()) {
            let mut fields = line.split(',').skip(1);
            for values in &mut channels {
                let value = fields.next().and_then(|f| f.trim().parse::<f32>().ok());
                values.push(value.filter(|v| v.is_finite()).ok_or_else(invalid)?);
            }
        }
        if channels[0].len() < 2 {
            return Err(invalid());
        }
        Ok(Self { channels })
    }
}

/// The value of a table at `x` in 0..1.
pub(crate) fn interpolate(values: &[f32], x: f32) -> f32 {
    let last = values.len() - 1;
    // In this order, what is not a number counts as 1, as upstream.
    #[allow(clippy::manual_clamp)]
    let place = x.min(1.0).max(0.0) * last as f32;
    let below = place as usize;
    if below >= last {
        return values[last];
    }
    let part = place - below as f32;
    (1.0 - part) * values[below] + part * values[below + 1]
}

/// How many entries the curves of `inverse_emor` have.
pub(crate) const EMOR_SIZE: usize = 1024;

/// The inverse of the empirical model of response of Grossberg and Nayar: the mean of the
/// inverse responses of many cameras and films, then the first five directions they differ in.
pub(crate) fn inverse_emor() -> &'static [Vec<f32>; 6] {
    static CURVES: OnceLock<[Vec<f32>; 6]> = OnceLock::new();
    CURVES.get_or_init(|| {
        let mut curves: [Vec<f32>; 6] = Default::default();
        for line in include_str!("emor_inverse.txt").lines() {
            for (curve, value) in curves.iter_mut().zip(line.split(' ')) {
                // Through double precision, as upstream's table.
                curve.push(value.parse::<f64>().expect("the table is valid") as f32);
            }
        }
        curves
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup() {
        let curve = Curve::linear(5);
        for (x, y) in [(0.0, 0.0), (0.3, 0.3), (1.0, 1.0), (7.0, 1.0), (-1.0, 0.0)] {
            assert!((curve.at(x, 1) - y).abs() < 1e-6);
        }
        assert_eq!(curve.at(f32::NAN, 0), 1.0);
    }

    #[test]
    fn weights() {
        let gaussian = Curve::weight(Function::Gaussian, 1025);
        assert_eq!(gaussian.channels[0][512], 1.0);
        assert!(gaussian.channels[0][0] < 0.002);
        let triangle = Curve::weight(Function::Triangle, 1025);
        assert_eq!(triangle.channels[2][512], 1.0);
        assert_eq!(triangle.channels[2][1024], 0.0);
        let plateau = Curve::weight(Function::Plateau, 1025);
        assert!(plateau.at(0.5, 0) > 0.99 && plateau.at(1.0, 0) < 0.01);
    }

    #[test]
    fn files() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/tests");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("hdr_response.csv");
        let mut curve = Curve::linear(9);
        curve.channels[2][3] = -0.25;
        curve.write(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("rgbCurve,Red,Green,Blue,\n0,0.000000,0.000000,0.000000,\n"));
        assert_eq!(Curve::read(&path).unwrap(), curve);
        std::fs::write(&path, "rgbCurve,Red,Green,Blue,\n0,1.0,x,2,\n").unwrap();
        assert!(matches!(Curve::read(&path), Err(Error::Response(_))));
    }

    #[test]
    fn emor() {
        let curves = inverse_emor();
        assert!(curves.iter().all(|c| c.len() == EMOR_SIZE));
        assert!(curves[0].is_sorted());
        assert_eq!((curves[0][0], curves[0][1023]), (0.0, 1.0));
    }
}
