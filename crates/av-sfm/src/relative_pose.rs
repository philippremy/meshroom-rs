//! The relative pose of a pair of images, from the points both see.

use std::io::{self, Write};

use av_camera::{Intrinsic, rotation_exp, rotation_log};
use av_core::IndexT;
use av_multiview::kernels::RayKernel;
use av_multiview::motion_from_essential;
use av_numeric::random::Mt19937;
use av_robust::acransac;
use nalgebra::{Matrix3, Vector2, Vector3};
use serde::{Deserialize, Serialize};

use crate::hull_area;

#[derive(Clone, Debug)]
pub struct Options {
    pub min_inliers: usize,
    /// Of the robust estimation.
    pub iterations: usize,
    /// The largest error of an inlier, in pixels. 0: chosen by the estimation.
    pub distance_threshold: f64,
    /// Fit a rotation alone, without translation.
    pub rotation_only: bool,
}

/// What a pairs file says of one pair.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct RelativePose {
    pub reference: IndexT,
    pub next: IndexT,
    /// The rotation vector from the reference camera to the next.
    #[serde(rename = "R")]
    pub rotation: [f64; 3],
    #[serde(rename = "t")]
    pub translation: [f64; 3],
    /// How good a start of a reconstruction the pair is: the share of the common points
    /// that fit and how far they spread, half each.
    pub score: f64,
    /// The largest angle between a point and the model, in radians.
    #[serde(rename = "errorMax")]
    pub error_max: f64,
}

impl RelativePose {
    /// The rotation from the reference camera to the next.
    pub fn rotation_matrix(&self) -> Matrix3<f64> {
        rotation_exp(&self.rotation.into())
    }
}

/// Reads a pairs file: a JSON list, or several one after another, as upstream writes past a
/// thousand pairs.
pub fn read(data: &[u8]) -> io::Result<Vec<RelativePose>> {
    let lists = serde_json::Deserializer::from_slice(data).into_iter::<Vec<RelativePose>>();
    let mut poses = Vec::new();
    for list in lists {
        poses.extend(list?);
    }
    Ok(poses)
}

/// One image of a pair: its id, its camera and where it sees the common points, in pixels.
pub struct Side<'a> {
    pub view: IndexT,
    pub camera: &'a Intrinsic,
    pub points: Vec<Vector2<f64>>,
}

impl Side<'_> {
    fn image_area(&self) -> f64 {
        f64::from(self.camera.width) * f64::from(self.camera.height)
    }

    fn rays(&self) -> Vec<Vector3<f64>> {
        self.points
            .iter()
            .map(|&p| self.camera.back_project(p))
            .collect()
    }
}

/// The pose of `next` relative to `reference`, whose points correspond one to one. `None`
/// if too few of them fit a model.
pub fn estimate(
    options: &Options,
    reference: &Side,
    next: &Side,
    generator: &mut Mt19937,
) -> Option<RelativePose> {
    let count = reference.points.len();
    let (x, y) = (reference.rays(), next.rays());
    let threshold = if options.distance_threshold > 0.0 {
        reference
            .camera
            .pixel_to_angle(options.distance_threshold)
            .max(next.camera.pixel_to_angle(options.distance_threshold))
    } else {
        f64::INFINITY
    };
    let kernel = RayKernel::new(
        x.clone(),
        y.clone(),
        options.rotation_only,
        next.camera.pixel_probability(),
    );
    let found = acransac(&kernel, generator, options.iterations, threshold);
    if found.inliers.len() < options.min_inliers {
        return None;
    }
    let model = found.model?;
    let (rotation, translation, inliers): (Matrix3<f64>, Vector3<f64>, Vec<usize>) =
        if options.rotation_only {
            (model, Vector3::zeros(), found.inliers)
        } else {
            let motion = motion_from_essential(&model, &x, &y, &found.inliers)?;
            (motion.rotation, motion.translation, motion.inliers)
        };
    if inliers.len() < options.min_inliers {
        return None;
    }

    let spread = |side: &Side| {
        let points: Vec<_> = inliers.iter().map(|&k| side.points[k]).collect();
        hull_area(&points)
    };
    let area = (spread(reference) + spread(next)) / (reference.image_area() + next.image_area());
    let share = inliers.len() as f64 / count as f64;
    Some(RelativePose {
        reference: reference.view,
        next: next.view,
        rotation: rotation_log(&rotation).into(),
        translation: translation.into(),
        score: 0.5 * share + 0.5 * area,
        error_max: found.threshold,
    })
}

/// Writes a pairs file: one JSON list. Upstream writes several, one after another, once
/// there are more than a thousand pairs; its reader takes either.
pub fn write(out: &mut impl Write, poses: &[RelativePose]) -> io::Result<()> {
    serde_json::to_writer(out, poses).map_err(io::Error::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_that_follow_each_other_are_read() {
        let one = r#"{"reference":1,"next":2,"R":[0.0,0.0,0.0],"t":[1E0,0,0],"score":0.5,"errorMax":1E-3}"#;
        let poses = read(format!("[{one}]\n[{one},{one}]").as_bytes()).unwrap();
        assert_eq!(poses.len(), 3);
        assert_eq!(poses[0].translation, [1.0, 0.0, 0.0]);
        assert!(read(b"[{").is_err());
        assert!(read(b"").unwrap().is_empty());
    }
}
