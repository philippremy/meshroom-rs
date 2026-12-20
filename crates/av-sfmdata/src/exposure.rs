//! How much light an image received: upstream's `ExposureSetting`.

/// The shutter speed in seconds, the f-number and the ISO of an image; a value
/// that is not known is not a positive normal number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExposureSetting {
    pub shutter: f64,
    pub fnumber: f64,
    pub iso: f64,
}

fn known(value: f64) -> bool {
    value > 0.0 && value.is_normal()
}

impl ExposureSetting {
    pub fn has_shutter(&self) -> bool {
        known(self.shutter)
    }

    pub fn has_fnumber(&self) -> bool {
        known(self.fnumber)
    }

    /// The exposure as if taken at `reference_iso` and `reference_fnumber`
    /// (upstream's defaults are 100 and 1); -1 with neither a shutter speed nor
    /// an f-number.
    pub fn exposure(&self, reference_iso: f64, reference_fnumber: f64) -> f64 {
        let (valid_shutter, valid_fnumber) = (self.has_shutter(), self.has_fnumber());
        if !valid_shutter && !valid_fnumber {
            return -1.0;
        }
        let valid_reference = known(reference_fnumber);
        let shutter = if valid_shutter {
            self.shutter
        } else {
            1.0 / 200.0
        };
        // Lens contacts may fail: rely on the shutter speed alone then.
        let fnumber = match (valid_fnumber, valid_reference) {
            (true, _) => self.fnumber,
            (false, true) => reference_fnumber,
            (false, false) => 2.0,
        };
        let reference = if valid_reference {
            reference_fnumber
        } else {
            fnumber
        };
        // A higher ISO is a smaller aperture with the same light.
        let iso_to_aperture = if self.iso > 1e-6 && reference_iso > 1e-6 {
            (self.iso / reference_iso).sqrt()
        } else {
            1.0
        };
        let fnumber = fnumber * iso_to_aperture;
        shutter * (reference / fnumber) * (reference / fnumber)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposures() {
        let at = |shutter, fnumber, iso| {
            ExposureSetting {
                shutter,
                fnumber,
                iso,
            }
            .exposure(100.0, 1.0)
        };
        // ISO 400 is the light of ISO 100 at twice the f-number.
        assert_eq!(at(1.0, 2.0, 400.0), at(1.0, 4.0, 100.0));
        assert_eq!(at(0.01, 4.0, 100.0), 0.01 / 16.0);
        assert_eq!(at(-1.0, -1.0, 100.0), -1.0);
        // No f-number: the reference one.
        assert_eq!(at(0.5, -1.0, 0.0), 0.5);
        // No shutter speed: 1/200 s.
        assert_eq!(at(-1.0, 1.0, 0.0), 1.0 / 200.0);
    }
}
