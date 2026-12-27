//! The camera's response from samples: upstream's `DebevecCalibrate`, `GrossbergCalibrate` and
//! `LaguerreBACalibration`.

mod debevec;
mod grossberg;
mod laguerre;

pub use debevec::debevec;
pub use grossberg::grossberg;
pub use laguerre::{laguerre, laguerre_function};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sampling::{Bracket, Options, Sample, extract};
    use crate::{Curve, Error, Function};

    const SIZE: usize = 512;
    const QUANTIZATION: usize = 1024;

    /// Upstream's test images: flat blocks, seen through a known response. Other than there, the
    /// exposures are not all numbers that single precision holds.
    fn images(response: impl Fn(f32, usize) -> f32) -> (Vec<f64>, Vec<Vec<[f32; 3]>>) {
        let exposures = vec![0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1];
        let images = exposures
            .iter()
            .map(|&exposure| {
                (0..SIZE * SIZE)
                    .map(|i| {
                        let block = (i / SIZE / 11) * 64 + (i % SIZE) / 11;
                        let light = (block % 4096) as f32 / 1023.0;
                        let light = (light * exposure as f32).min(1.0);
                        std::array::from_fn(|c| response(light, c).min(1.0))
                    })
                    .collect()
            })
            .collect();
        (exposures, images)
    }

    fn samples(exposures: &[f64], images: &[Vec<[f32; 3]>]) -> Vec<Vec<Sample>> {
        let brackets: Vec<Bracket> = exposures
            .iter()
            .zip(images)
            .map(|(&exposure, pixels)| Bracket {
                view: 0,
                exposure,
                pixels,
            })
            .collect();
        let options = Options {
            block_size: 256,
            radius: 5,
            max_count: 100,
            quantization: QUANTIZATION,
            seed: 1,
            grid: false,
        };
        vec![extract(&brackets, (SIZE, SIZE), &options).unwrap()]
    }

    /// Upstream's check: how far the light is from being the same in neighbouring images.
    fn worst(response: &Curve, exposures: &[f64], images: &[Vec<[f32; 3]>]) -> f64 {
        let mut worst = 0f64;
        for k in 0..images.len() - 1 {
            let ratio = exposures[k] / exposures[k + 1];
            for (a, b) in images[k].iter().zip(&images[k + 1]) {
                for c in 0..3 {
                    let (light_a, light_b) = (
                        f64::from(response.at(a[c], c)),
                        f64::from(response.at(b[c], c)),
                    );
                    if a[c] >= 0.01
                        && b[c] <= 0.96
                        && light_a / exposures[k] <= 0.99
                        && light_b / exposures[k + 1] <= 0.99
                    {
                        worst = worst.max((light_a - ratio * light_b).abs());
                    }
                }
            }
        }
        worst
    }

    const PARAMETERS: [f64; 3] = [-0.8, 0.8, -0.3];

    #[test]
    fn debevec_finds_a_response() {
        let (exposures, images) =
            images(|x, c| laguerre_function(PARAMETERS[c], f64::from(x)) as f32);
        let samples = samples(&exposures, &images);
        let weight = Curve::weight(Function::Triangle, QUANTIZATION);
        let response = debevec(&samples, &weight, 0.001).unwrap();
        let error = worst(&response, &exposures, &images);
        assert!(error < 0.01, "{error}");
    }

    #[test]
    fn laguerre_finds_a_response() {
        let (exposures, images) =
            images(|x, c| laguerre_function(PARAMETERS[c], f64::from(x)) as f32);
        let samples = samples(&exposures, &images);
        let response = laguerre(&samples, QUANTIZATION).unwrap();
        for (c, parameter) in PARAMETERS.iter().enumerate() {
            for (i, &found) in response.channels[c].iter().enumerate() {
                let x = i as f64 / (QUANTIZATION - 1) as f64;
                let expected = laguerre_function(-parameter, x);
                assert!((f64::from(found) - expected).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn grossberg_finds_a_response() {
        // A response of the model's own family.
        let weights = [0.6, -0.4, 0.2, 0.1, -0.1];
        let table = crate::curve::inverse_emor();
        let inverse: Vec<f32> = (0..QUANTIZATION)
            .map(|i| table[0][i] + (0..5).map(|d| weights[d] * table[d + 1][i]).sum::<f32>())
            .collect();
        assert!(inverse.is_sorted());
        let (exposures, images) = images(|x, _| {
            let above = inverse.partition_point(|&v| v < x).min(QUANTIZATION - 1);
            if above == 0 {
                return 0.0;
            }
            let (a, b) = (inverse[above - 1], inverse[above]);
            (above as f32 - 1.0 + (x - a) / (b - a)) / (QUANTIZATION - 1) as f32
        });
        let samples = samples(&exposures, &images);
        let response = grossberg(&samples, QUANTIZATION).unwrap();
        for channel in &response.channels {
            for (found, expected) in channel.iter().zip(&inverse) {
                assert!((found - expected).abs() < 1e-3, "{found} {expected}");
            }
        }
    }

    #[test]
    fn nothing_to_calibrate_with() {
        let weight = Curve::weight(Function::Triangle, 256);
        assert!(matches!(
            debevec(&[Vec::new()], &weight, 1.0),
            Err(Error::NoSamples)
        ));
        assert!(matches!(laguerre(&[], 1024), Err(Error::NoSamples)));
        assert!(matches!(grossberg(&[], 1024), Err(Error::NoSamples)));
        assert!(matches!(grossberg(&[], 256), Err(Error::Quantization)));
    }
}
