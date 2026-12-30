//! Ground truth of benchmark datasets: a folder with a camera file for each image in
//! `gt_dense_cameras`, and the images in `images`.
//!
//! A camera file is named after its image with one more extension. It is either `.camera`, as in
//! Strecha's datasets, or `.bin`, a projection matrix; `.bin` files are used if there are any.
//!
//! - `.camera`: text with the calibration matrix, three distortion values, the camera to world
//!   rotation, the camera centre, and the width and height the calibration is for.
//! - `.bin`: the 3x4 projection matrix, column by column, as twelve little-endian doubles.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use av_camera::{CameraModel, Intrinsic};
use av_core::IndexT;
use av_numeric::projection;
use nalgebra::{Matrix3, Matrix3x4, Vector2, Vector3};

use crate::{CameraPose, Error, ImageInfo, Pose, SfmData, View};

const CAMERAS: &str = "gt_dense_cameras";
const IMAGES: &str = "images";

fn failure(path: &Path, reason: impl std::fmt::Display) -> Error {
    Error::GroundTruth(format!("{}: {reason}", path.display()))
}

struct Camera {
    /// Focal length x and y, and the principal point, in pixels.
    focal: Vector2<f64>,
    principal: Vector2<f64>,
    pose: Pose,
    /// What the calibration is for, if the file says; else the size of the image.
    size: Option<(u32, u32)>,
}

fn strecha(path: &Path) -> Result<Camera, Error> {
    let text = fs::read(path).map_err(Error::io(path))?;
    let values: Vec<f64> = String::from_utf8_lossy(&text)
        .split_ascii_whitespace()
        .map_while(|word| word.parse().ok())
        .collect();
    if !matches!(values.len(), 26 | 27) {
        return Err(failure(path, "not a camera in Strecha's format"));
    }
    let calibration = Matrix3::from_row_slice(&values[0..9]);
    let to_world = Matrix3::from_row_slice(&values[12..21]);
    Ok(Camera {
        focal: Vector2::new(calibration[(0, 0)], calibration[(1, 1)]),
        principal: Vector2::new(calibration[(0, 2)], calibration[(1, 2)]),
        pose: Pose {
            rotation: to_world.transpose(),
            center: Vector3::from_column_slice(&values[21..24]),
        },
        size: Some((values[24] as u32, values[25] as u32)),
    })
}

fn binary(path: &Path) -> Result<Camera, Error> {
    let bytes = fs::read(path).map_err(Error::io(path))?;
    let values: Vec<f64> = bytes
        .as_chunks()
        .0
        .iter()
        .take(12)
        .map(|&chunk| f64::from_le_bytes(chunk))
        .collect();
    if values.len() != 12 {
        return Err(failure(path, "a projection matrix has twelve doubles"));
    }
    let parts = projection::decompose(&Matrix3x4::from_column_slice(&values))
        .ok_or_else(|| failure(path, "not a projection matrix of a camera"))?;
    let calibration = parts.calibration;
    Ok(Camera {
        focal: Vector2::new(calibration[(0, 0)], calibration[(1, 1)]),
        principal: Vector2::new(calibration[(0, 2)], calibration[(1, 2)]),
        pose: Pose {
            rotation: parts.rotation,
            center: -(parts.rotation.transpose() * parts.translation),
        },
        size: None,
    })
}

/// The first number in the image's name, which upstream takes for the view's ID.
fn view_id(image: &Path) -> Option<IndexT> {
    let stem = image.file_stem()?.to_string_lossy();
    let digits: String = stem
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// The camera files, sorted by name, and whether they hold projection matrices.
fn camera_files(folder: &Path) -> Result<(Vec<PathBuf>, bool), Error> {
    let mut matrices = Vec::new();
    let mut cameras = Vec::new();
    for entry in fs::read_dir(folder).map_err(Error::io(folder))? {
        let path = entry.map_err(Error::io(folder))?.path();
        if !path.is_file() {
            continue;
        }
        match path.extension().and_then(OsStr::to_str) {
            Some("bin") => matrices.push(path),
            Some("camera") => cameras.push(path),
            _ => {}
        }
    }
    let is_binary = !matrices.is_empty();
    let mut files = if is_binary { matrices } else { cameras };
    if files.is_empty() {
        return Err(failure(folder, "there are no camera files"));
    }
    files.sort();
    Ok((files, is_binary))
}

pub fn read(root: &Path) -> Result<SfmData, Error> {
    // Image paths are kept in the scene, which may be used from anywhere.
    let root = std::path::absolute(root).map_err(Error::io(root))?;
    let folder = root.join(CAMERAS);
    if !folder.is_dir() {
        return Err(failure(
            &root,
            format!("not a ground truth dataset: there is no {CAMERAS} folder"),
        ));
    }
    let (files, is_binary) = camera_files(&folder)?;

    let mut data = SfmData::default();
    for (index, file) in (0..).zip(&files) {
        let camera = if is_binary {
            binary(file)?
        } else {
            strecha(file)?
        };
        let name = file.file_stem().unwrap_or_default();
        let image = root.join(IMAGES).join(name);
        let av_image::ImageSpec {
            width,
            height,
            metadata,
        } = match av_image::read_spec(&image) {
            // The size is known of more formats than the metadata is.
            Err(av_image::Error::Unsupported(_)) => {
                let (width, height) = av_image::dimensions(&image)?;
                av_image::ImageSpec {
                    width,
                    height,
                    ..Default::default()
                }
            }
            spec => spec?,
        };
        let id = view_id(&image)
            .ok_or_else(|| failure(&image, "the name has no number small enough for a view ID"))?;

        let (calibrated_width, calibrated_height) =
            camera.size.unwrap_or((width as u32, height as u32));
        let mut intrinsic = Intrinsic::new(
            CameraModel::Pinhole,
            None,
            None,
            calibrated_width,
            calibrated_height,
        );
        intrinsic.scale = camera.focal;
        intrinsic.offset = camera.principal
            - Vector2::new(f64::from(calibrated_width), f64::from(calibrated_height)) * 0.5;

        let view = View {
            id,
            pose: Some(id),
            rig: None,
            frame: None,
            image_group: None,
            intrinsic: Some(index),
            resection: None,
            independent_pose: true,
            image: ImageInfo {
                path: image.to_string_lossy().into_owned(),
                width,
                height,
                metadata,
            },
            ancestors: Vec::new(),
        };
        if data.views.insert(id, view).is_some() {
            return Err(failure(
                &image,
                format!("another image also has the number {id}"),
            ));
        }
        data.poses.insert(
            id,
            CameraPose {
                pose: camera.pose,
                locked: false,
                rotation_only: false,
                removable: true,
                uncertainty: [0.0; 6],
            },
        );
        data.intrinsics.insert(index, intrinsic);
    }
    Ok(data)
}
