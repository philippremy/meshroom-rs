//! Bundle Adjustment Files, a plain text export for other solvers. Nothing reads them back.
//!
//! The file has the numbers of intrinsics, views and landmarks on a line each, then:
//!
//! - for each intrinsic, the focal length in pixels and the offset of the principal point from
//!   the image centre, x and y of each. Distortion is not part of the format.
//! - for each view, the world to camera rotation, column by column, and the camera centre. A
//!   view without a camera has the identity and zero.
//! - for each landmark, its position, the number of observations, and the intrinsic ID, pose ID,
//!   x and y of each.
//!
//! Every value is followed by a space, as upstream writes it. A second file lists the image,
//! intrinsic ID and pose ID of each view.

use std::fmt::Display;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use av_core::{IndexT, UNDEFINED_INDEX};
use nalgebra::{Matrix3, Vector3};

use crate::{Error, Parts, SfmData, View};

fn values(out: &mut impl Write, values: impl IntoIterator<Item: Display>) -> io::Result<()> {
    for value in values {
        write!(out, "{value} ")?;
    }
    Ok(())
}

fn ids(view: &View) -> [IndexT; 2] {
    [view.intrinsic, view.pose].map(|id| id.unwrap_or(UNDEFINED_INDEX))
}

fn create(
    path: &Path,
    content: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>,
) -> Result<(), Error> {
    let written = || {
        let mut out = BufWriter::new(File::create(path)?);
        content(&mut out)?;
        out.flush()
    };
    written().map_err(Error::io(path))
}

pub fn write(data: &SfmData, parts: Parts, path: &Path) -> Result<(), Error> {
    let count = |wanted: bool, len: usize| if wanted { len } else { 0 };
    create(path, |out| {
        writeln!(out, "{}", count(parts.intrinsics, data.intrinsics.len()))?;
        writeln!(out, "{}", count(parts.views, data.views.len()))?;
        writeln!(out, "{}", count(parts.structure, data.landmarks.len()))?;

        for camera in data.intrinsics.values().filter(|_| parts.intrinsics) {
            values(out, camera.scale.iter().chain(camera.offset.iter()))?;
            writeln!(out)?;
        }

        for view in data.views.values().filter(|_| parts.views) {
            // For a view in a rig, this is its own camera and not the rig's.
            let (rotation, center) = data
                .camera(view)
                .filter(|_| parts.extrinsics)
                .map_or((Matrix3::identity(), Vector3::zeros()), |(_, pose)| {
                    (pose.rotation, pose.center)
                });
            values(out, rotation.iter().chain(center.iter()))?;
            writeln!(out)?;
        }

        for landmark in data.landmarks.values().filter(|_| parts.structure) {
            let observations: Vec<_> = landmark
                .observations
                .iter()
                .filter(|_| parts.observations)
                .filter_map(|(id, seen)| Some((data.views.get(id)?, seen)))
                .collect();
            values(out, landmark.position.iter())?;
            values(out, [observations.len()])?;
            for (view, seen) in observations {
                values(out, ids(view))?;
                values(out, seen.position.iter())?;
            }
            writeln!(out)?;
        }
        Ok(())
    })
}

/// Writes the list of images that goes with the file.
pub fn write_image_list(data: &SfmData, parts: Parts, path: &Path) -> Result<(), Error> {
    create(path, |out| {
        for view in data.views.values().filter(|_| parts.views) {
            let [intrinsic, pose] = ids(view);
            writeln!(out, "{} {intrinsic} {pose}", view.image.path)?;
        }
        Ok(())
    })
}
