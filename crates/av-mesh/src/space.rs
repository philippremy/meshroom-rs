//! The box that meshing works in, and the cameras that see it: upstream's `Fuser::divideSpace*`,
//! `BoundingBox` and `MultiViewParams::findCamsWhichIntersectsHexahedron`.

use std::path::Path;

use av_image::read_exr_map;
use av_sfmdata::{Landmark, SfmData};
use nalgebra::{Matrix3, Matrix4, UnitQuaternion, Vector2, Vector3, Vector4};

use rayon::prelude::*;

use crate::cameras::{Camera, Cameras};
use crate::hexahedron::{self, Hexahedron};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Failed to estimate space from SfM: The space bounding box is too small.")]
    TooSmall,
    #[error("Failed to estimate space from SfM: there are no landmarks to estimate it from.")]
    NoLandmarks,
    #[error("Failed to estimate space from depth maps: they have no depths.")]
    NoDepths,
    #[error("Failed to estimate space from depth maps: The space bounding box is too small.")]
    SmallDepths,
    #[error("Invalid number of values for bounding box.")]
    BoundingBoxCount,
    #[error("Invalid value '{0}' for bounding box.")]
    BoundingBoxValue(String),
    #[error(transparent)]
    Image(#[from] av_image::Error),
}

/// A cube of side two around the origin, scaled, rotated and moved.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BoundingBox {
    pub translation: Vector3<f64>,
    /// Pitch, yaw and roll in degrees.
    pub rotation: Vector3<f64>,
    pub scale: Vector3<f64>,
}

impl BoundingBox {
    pub fn is_initialized(&self) -> bool {
        self.scale.x != 0.0
    }

    /// From the nine numbers of `--boundingBox`: translation, rotation, scale.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let values: Vec<&str> = text.split(',').collect();
        if values.len() != 9 {
            return Err(Error::BoundingBoxCount);
        }
        let numbers = values
            .iter()
            .map(|v| {
                v.trim()
                    .parse::<f64>()
                    .map_err(|_| Error::BoundingBoxValue((*v).to_owned()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            translation: Vector3::new(numbers[0], numbers[1], numbers[2]),
            rotation: Vector3::new(numbers[3], numbers[4], numbers[5]),
            scale: Vector3::new(numbers[6], numbers[7], numbers[8]),
        })
    }

    /// The rotation, from Euler angles in the order Z, X, Y that Qt uses.
    fn rotation_matrix(&self) -> Matrix3<f64> {
        let pitch = self.rotation.x.to_radians() * 0.5;
        let yaw = self.rotation.y.to_radians() * 0.5;
        let roll = self.rotation.z.to_radians() * 0.5;
        let (cy, sy) = (yaw.cos(), yaw.sin());
        let (cr, sr) = (roll.cos(), roll.sin());
        let (cp, sp) = (pitch.cos(), pitch.sin());
        let (cycr, sysr) = (cy * cr, sy * sr);
        let w = cycr * cp + sysr * sp;
        let x = cycr * sp + sysr * cp;
        let y = sy * cr * cp - cy * sr * sp;
        let z = cy * sr * cp - sy * cr * sp;
        UnitQuaternion::from_quaternion(nalgebra::Quaternion::new(w, x, y, z))
            .to_rotation_matrix()
            .into_inner()
    }

    fn model_matrix(&self) -> Matrix4<f64> {
        let mut m = Matrix4::identity();
        m.fixed_view_mut::<3, 3>(0, 0)
            .copy_from(&(self.rotation_matrix() * Matrix3::from_diagonal(&self.scale)));
        m.set_column(3, &self.translation.push(1.0));
        m
    }

    pub fn to_hexahedron(&self) -> Hexahedron {
        let model = self.model_matrix();
        let origin = Vector4::new(-1.0, -1.0, -1.0, 1.0);
        let (vx, vy, vz) = (
            Vector4::new(2.0, 0.0, 0.0, 0.0),
            Vector4::new(0.0, 2.0, 0.0, 0.0),
            Vector4::new(0.0, 0.0, 2.0, 0.0),
        );
        let at = |offset: Vector4<f64>| {
            let v = model * (origin + offset);
            Vector3::new(v.x, v.y, v.z)
        };
        [
            at(Vector4::zeros()),
            at(vx),
            at(vx + vy),
            at(vy),
            at(vz),
            at(vz + vx),
            at(vz + vx + vy),
            at(vz + vy),
        ]
    }

    pub fn from_hexahedron(h: &Hexahedron) -> Self {
        let scale = Vector3::new(
            (h[0] - h[1]).norm() / 2.0,
            (h[0] - h[3]).norm() / 2.0,
            (h[0] - h[4]).norm() / 2.0,
        );
        let centre = h.iter().fold(Vector3::zeros(), |s, p| s + p) / 8.0;
        let cx = ((h[1] + h[2] + h[5] + h[6]) / 4.0 - centre).normalize();
        let cy = ((h[3] + h[2] + h[7] + h[6]) / 4.0 - centre).normalize();
        let cz = ((h[7] + h[4] + h[5] + h[6]) / 4.0 - centre).normalize();
        let rotation = Matrix3::from_columns(&[cx, cy, cz]);
        let [a, b, c] = euler_angles_yxz(&rotation);
        Self {
            translation: centre,
            rotation: Vector3::new(b, a, c).map(f64::to_degrees),
            scale,
        }
    }

    /// The text `boundingBox.txt` holds: one number to a line.
    pub fn to_text(&self) -> String {
        self.translation
            .iter()
            .chain(self.rotation.iter())
            .chain(self.scale.iter())
            .map(|v| format!("{v}\n"))
            .collect()
    }
}

/// The angles of Eigen's `eulerAngles(1, 0, 2)`: the axes Y, X, Z, which is an odd permutation
/// with `i = 1`, `j = 0` and `k = 2`.
fn euler_angles_yxz(m: &Matrix3<f64>) -> [f64; 3] {
    let (i, j, k) = (1usize, 0usize, 2usize);
    let pi = std::f64::consts::PI;
    let mut res = [0.0f64; 3];
    res[0] = m[(j, k)].atan2(m[(k, k)]);
    let c2 = Vector2::new(m[(i, i)], m[(i, j)]).norm();
    if res[0] < 0.0 {
        res[0] += pi;
        res[1] = (-m[(i, k)]).atan2(-c2);
    } else {
        res[1] = (-m[(i, k)]).atan2(c2);
    }
    let (s1, c1) = (res[0].sin(), res[0].cos());
    res[2] = (s1 * m[(k, i)] - c1 * m[(j, i)]).atan2(c1 * m[(j, j)] - s1 * m[(k, j)]);
    res
}

/// Whether two views of a landmark see it under the least angle.
fn seen_under_angle(sfm: &SfmData, landmark: &Landmark, least: f64) -> bool {
    let rays: Vec<Vector3<f64>> = landmark
        .observations
        .iter()
        .filter_map(|(view, o)| {
            let (intrinsic, pose) = sfm.camera(sfm.views.get(view)?)?;
            Some((pose.rotation.transpose() * intrinsic.back_project(o.position)).normalize())
        })
        .collect();
    rays.iter().enumerate().any(|(i, a)| {
        rays.iter().enumerate().any(|(j, b)| {
            i != j && {
                let cosine = a.dot(b) / (a.norm() * b.norm());
                cosine.clamp(-1.0 + 1e-8, 1.0 - 1e-8).acos().to_degrees() >= least
            }
        })
    })
}

/// The element boost's `tail_quantile` picks: the `ceil(count * (1 - percentile))`-th from the
/// end. `ascending` says which end.
fn tail_quantile(values: &mut [f64], percentile: f64, ascending: bool) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    if !ascending {
        values.reverse();
    }
    let n = (values.len() as f64 * (1.0 - percentile)).ceil() as usize;
    values.get(n.max(1) - 1).copied()
}

/// Upstream's `divideSpaceFromSfM`: the box around the landmarks, less the few that are far out
/// and widened by a margin.
pub fn divide_space_from_sfm(
    sfm: &SfmData,
    min_observations: usize,
    min_observation_angle: f32,
    percentile: f64,
) -> Result<Hexahedron, Error> {
    tracing::info!("Estimate space from SfM.");
    let mut coordinates = [Vec::new(), Vec::new(), Vec::new()];
    for landmark in sfm.landmarks.values() {
        if landmark.observations.len() < min_observations {
            continue;
        }
        if !seen_under_angle(sfm, landmark, f64::from(min_observation_angle)) {
            continue;
        }
        for (axis, values) in coordinates.iter_mut().enumerate() {
            values.push(landmark.position[axis]);
        }
    }
    let mut limits = [(0.0, 0.0); 3];
    for (axis, values) in coordinates.iter_mut().enumerate() {
        let min = tail_quantile(values, percentile, true).ok_or(Error::NoLandmarks)?;
        let max = tail_quantile(values, percentile, false).ok_or(Error::NoLandmarks)?;
        let margin = (max - min) * 0.05;
        limits[axis] = (min - margin, max + margin);
    }
    let h = hexahedron::from_limits(
        Vector3::new(limits[0].0, limits[1].0, limits[2].0),
        Vector3::new(limits[0].1, limits[1].1, limits[2].1),
    );
    let volume = hexahedron::volume(&h);
    if volume.is_nan() || volume < f64::EPSILON {
        return Err(Error::TooSmall);
    }
    tracing::info!("Estimate space done.");
    Ok(h)
}

/// Upstream's `divideSpaceFromDepthMaps`: the box around what the depth maps show, along the
/// directions it spreads in, less the few points that are far out. `cameras` have the depth maps
/// for their images.
pub fn divide_space_from_depth_maps(
    cameras: &Cameras,
    percentile: f64,
) -> Result<Hexahedron, Error> {
    tracing::info!("Estimate space from depth maps.");
    let read = |camera: &Camera| read_exr_map(&camera.path);
    // Counted first, so that a million points or two are kept and not all.
    let counts = (cameras.cameras.par_iter())
        .map(|camera| Ok(read(camera)?.values.iter().filter(|&&d| d > 0.0).count()))
        .collect::<Result<Vec<_>, Error>>()?;
    let step = (counts.iter().sum::<usize>() / 1_000_000).max(1);
    let points: Vec<Vec<Vector3<f64>>> = (cameras.cameras.par_iter())
        .map(|camera| {
            let map = read(camera)?;
            Ok((0..map.values.len())
                .step_by(step)
                .filter(|&k| map.values[k] > 0.0)
                .map(|k| {
                    let pixel = Vector2::new((k % map.width) as f64, (k / map.width) as f64);
                    camera.center + camera.ray(pixel).normalize() * f64::from(map.values[k])
                })
                .collect())
        })
        .collect::<Result<_, Error>>()?;
    let h = box_around(&points.concat(), percentile)?;
    tracing::info!("Estimate space done.");
    Ok(h)
}

fn box_around(points: &[Vector3<f64>], percentile: f64) -> Result<Hexahedron, Error> {
    if points.is_empty() {
        return Err(Error::NoDepths);
    }
    let count = points.len() as f64;
    let center = points.iter().sum::<Vector3<f64>>() / count;
    let spread = (points.iter())
        .map(|p| (p - center) * (p - center).transpose())
        .sum::<Matrix3<f64>>()
        / count;
    let eigen = spread.symmetric_eigen();
    let mut order = [0, 1, 2];
    order.sort_by(|&a, &b| eigen.eigenvalues[b].total_cmp(&eigen.eigenvalues[a]));
    let mut axes = order.map(|k| eigen.eigenvectors.column(k).into_owned());
    // A mirrored box has no rotation, which its file holds.
    axes[2] = axes[0].cross(&axes[1]);
    let limits = axes.map(|axis| {
        let (mut below, mut above) = (Vec::new(), Vec::new());
        for point in points {
            let along = (point - center).dot(&axis);
            if along < 0.0 {
                below.push(-along);
            } else {
                above.push(along);
            }
        }
        // Each side leaves out its own part.
        let end = |values: &mut [f64]| tail_quantile(values, percentile, false).unwrap_or(0.0);
        (-end(&mut below), end(&mut above))
    });
    let least = Vector3::from(limits.map(|l| l.0));
    let most = Vector3::from(limits.map(|l| l.1));
    let turn = Matrix3::from_columns(&axes);
    let h = hexahedron::from_limits(least, most).map(|corner| center + turn * corner);
    let volume = hexahedron::volume(&h);
    if volume.is_nan() || volume < f64::EPSILON {
        return Err(Error::SmallDepths);
    }
    Ok(h)
}

/// The box a camera sees between two depths.
pub fn camera_hexahedron(camera: &Camera, min_depth: f32, max_depth: f32) -> Hexahedron {
    let (w, h) = (
        f64::from(camera.width as f32),
        f64::from(camera.height as f32),
    );
    let corner = |x: f64, y: f64, depth: f32| {
        camera.center + camera.ray(Vector2::new(x, y)).normalize() * f64::from(depth)
    };
    [
        corner(0.0, 0.0, min_depth),
        corner(w, 0.0, min_depth),
        corner(w, h, min_depth),
        corner(0.0, h, min_depth),
        corner(0.0, 0.0, max_depth),
        corner(w, 0.0, max_depth),
        corner(w, h, max_depth),
        corner(0.0, h, max_depth),
    ]
}

/// The cameras whose depth range meets the box. A camera with no range in its depth map is
/// taken to see all of it.
pub fn cameras_intersecting(cameras: &Cameras, h: &Hexahedron) -> Result<Vec<usize>, Error> {
    let mut found = Vec::new();
    for (index, camera) in cameras.cameras.iter().enumerate() {
        let (min, max) = depth_range(&camera.path)?;
        if min == -1.0 && max == -1.0 {
            tracing::warn!(
                "Cannot find min / max depth metadata in image: {}. Assumes that all images should be used.",
                camera.path.display()
            );
            found.push(index);
        } else if hexahedron::intersects(&camera_hexahedron(camera, min, max), h) {
            found.push(index);
        }
    }
    Ok(found)
}

fn depth_range(path: &Path) -> Result<(f32, f32), Error> {
    let spec = av_image::read_spec(path)?;
    let get = |name: &str| {
        spec.metadata
            .get(name)
            .and_then(|v| v.parse::<f64>().ok())
            .map_or(-1.0, |v| v as f32)
    };
    Ok((get("AliceVision:minDepth"), get("AliceVision:maxDepth")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_goes_through_a_hexahedron_and_back() {
        let b = BoundingBox {
            translation: Vector3::new(1.0, -2.0, 3.0),
            rotation: Vector3::new(10.0, 20.0, 30.0),
            scale: Vector3::new(2.0, 3.0, 4.0),
        };
        let h = b.to_hexahedron();
        let back = BoundingBox::from_hexahedron(&h);
        assert!((back.translation - b.translation).norm() < 1e-9);
        assert!((back.scale - b.scale).norm() < 1e-9);
        let again = back.to_hexahedron();
        for (a, b) in h.iter().zip(&again) {
            assert!((a - b).norm() < 1e-6, "{a} {b}");
        }
    }

    #[test]
    fn the_box_lies_along_what_it_holds() {
        let real = BoundingBox {
            translation: Vector3::new(1.0, -2.0, 3.0),
            rotation: Vector3::new(10.0, 20.0, 30.0),
            scale: Vector3::new(4.0, 2.0, 1.0),
        };
        let model = real.model_matrix();
        let along = |k: usize| f64::from(k as u32) / 10.0 - 1.0;
        let points: Vec<_> = (0..21usize.pow(3))
            .map(|k| Vector3::new(along(k % 21), along(k / 21 % 21), along(k / 441)))
            .map(|p| (model * p.push(1.0)).xyz())
            .chain([Vector3::new(25.0, 0.0, 0.0)])
            .collect();
        let found = BoundingBox::from_hexahedron(&box_around(&points, 0.999).unwrap());
        assert!((found.translation - real.translation).norm() < 0.2);
        assert!((found.scale - real.scale).norm() < 0.2, "{}", found.scale);
        let again = BoundingBox::from_hexahedron(&found.to_hexahedron());
        assert!((again.scale - found.scale).norm() < 1e-6);
        assert!(box_around(&points[..1], 0.999).is_err() && box_around(&[], 0.999).is_err());
    }

    #[test]
    fn tail_quantiles_pick_from_the_ends() {
        let mut v: Vec<f64> = (1..=1000).map(f64::from).collect();
        // 1000 * (1 - 0.99) is 10 up to rounding, so the tenth or eleventh from the end.
        let high = tail_quantile(&mut v, 0.99, false).unwrap();
        let low = tail_quantile(&mut v, 0.99, true).unwrap();
        assert!((989.0..=991.0).contains(&high), "{high}");
        assert!((10.0..=12.0).contains(&low), "{low}");
    }
}
