//! The cameras of a scene as seen by the images to work on: upstream's `MultiViewParams`.
//!
//! The images are usually those of `prepareDenseScene`, which hold their projection matrix in
//! their metadata. They may be processed at a smaller size, which scales the matrix.

use std::fs;
use std::path::{Path, PathBuf};

use av_camera::Intrinsic;
use av_core::IndexT;
use av_sfmdata::{Pose, SfmData};
use nalgebra::{Matrix3, Matrix3x4, Vector2, Vector3};

use crate::geometry::{inverse, lines_meet};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Image(#[from] av_image::Error),
    #[error("cannot list the images folder '{path}': {source}")]
    Folder {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("no image of view {view} in the folder '{folder}'")]
    NoImage { view: IndexT, folder: PathBuf },
    #[error("several images of view {view} in the folder '{folder}'")]
    SeveralImages { view: IndexT, folder: PathBuf },
    #[error("the image '{0}' is not scaled by the same factor in width and height")]
    Scale(PathBuf),
    #[error("view {0} has no usable projection matrix")]
    Projection(IndexT),
}

/// A view that has a pose and an intrinsic.
#[derive(Debug, Clone)]
pub struct Camera {
    pub view: IndexT,
    pub path: PathBuf,
    /// How much smaller than the view's full image it is processed.
    pub downscale: u32,
    /// The size of the image as it is processed.
    pub width: u32,
    pub height: u32,
    /// From the world to pixels of the processed image.
    pub projection: Matrix3x4<f64>,
    pub calibration: Matrix3<f64>,
    pub rotation: Matrix3<f64>,
    pub center: Vector3<f64>,
    /// From rotated pixels back to the world.
    pub inverse_rotation: Matrix3<f64>,
    /// From a pixel to the direction it sees, in the world, with a depth of one.
    pub pixel_to_ray: Matrix3<f64>,
}

impl Camera {
    pub(crate) fn new(
        view: IndexT,
        path: PathBuf,
        downscale: u32,
        (width, height): (u32, u32),
        projection: Matrix3x4<f64>,
    ) -> Option<Self> {
        let (calibration, rotation, center) = decompose(&projection)?;
        let inverse_rotation = inverse(&rotation)?;
        let pixel_to_ray = inverse_rotation * inverse(&calibration)?;
        Some(Self {
            view,
            path,
            downscale,
            width,
            height,
            projection,
            calibration,
            rotation,
            center,
            inverse_rotation,
            pixel_to_ray,
        })
    }

    /// The direction the camera looks, of unit length.
    pub fn forward(&self) -> Vector3<f64> {
        (self.inverse_rotation * Vector3::z()).normalize()
    }

    /// Where a point appears, in pixels; `(-1, -1)` for a point behind the camera.
    pub fn project(&self, point: Vector3<f64>) -> Vector2<f64> {
        let p = self.projection * point.push(1.0);
        if p.z <= 0.0 {
            Vector2::new(-1.0, -1.0)
        } else {
            Vector2::new(p.x / p.z, p.y / p.z)
        }
    }

    /// The direction a pixel sees, with a depth of one.
    pub fn ray(&self, pixel: Vector2<f64>) -> Vector3<f64> {
        self.pixel_to_ray * pixel.push(1.0)
    }

    /// Whether the pixel nearest to a point is at least two from the border.
    pub fn contains(&self, pixel: Vector2<f64>) -> bool {
        let inside = |v: f64, size: u32| {
            let v = (v + 0.5).floor();
            v >= 2.0 && v < f64::from(size) - 2.0
        };
        inside(pixel.x, self.width) && inside(pixel.y, self.height)
    }

    /// The point that two cameras see at these two pixels.
    pub fn triangulate(
        &self,
        pixel: Vector2<f64>,
        other: &Camera,
        other_pixel: Vector2<f64>,
    ) -> Option<Vector3<f64>> {
        let ray = self.ray(pixel).normalize();
        let other_ray = other.ray(other_pixel).normalize();
        lines_meet(
            self.center,
            ray + self.center,
            other.center,
            other_ray + other.center,
        )
    }
}

/// Splits a projection matrix into calibration, rotation and center, with a positive focal
/// length along both axes.
fn decompose(p: &Matrix3x4<f64>) -> Option<(Matrix3<f64>, Matrix3<f64>, Vector3<f64>)> {
    let h: Matrix3<f64> = p.fixed_view::<3, 3>(0, 0).into_owned();
    let row = |i: usize| Vector3::new(h[(i, 0)], h[(i, 1)], h[(i, 2)]);
    // Gram-Schmidt from the last row up gives the rotation's rows; the dot products with them
    // give the upper triangular calibration.
    let (a1, a2, a3) = (row(2), row(1), row(0));
    let projected = |onto: Vector3<f64>, v: Vector3<f64>| onto * (onto.dot(&v) / onto.dot(&onto));
    let e1 = a1.normalize();
    let e2 = (a2 - projected(e1, a2)).normalize();
    let e3 = (a3 - projected(e1, a3) - projected(e2, a3)).normalize();
    let mut rotation = Matrix3::from_rows(&[e3.transpose(), e2.transpose(), e1.transpose()]);
    let mut calibration = Matrix3::new(
        e3.dot(&a3),
        e2.dot(&a3),
        e1.dot(&a3),
        0.0,
        e2.dot(&a2),
        e1.dot(&a2),
        0.0,
        0.0,
        e1.dot(&a1),
    );
    let scale = calibration[(2, 2)];
    if scale == 0.0 {
        return None;
    }
    calibration /= scale.abs();
    for (axis, flip) in [(0, [-1.0, -1.0, 1.0]), (1, [1.0, -1.0, -1.0])] {
        if calibration[(axis, axis)] < 0.0 {
            let d = Matrix3::from_diagonal(&Vector3::from(flip));
            calibration *= d;
            rotation = d * rotation;
        }
    }
    let center = inverse(&-h)? * p.column(3);
    Some((calibration, rotation, center))
}

/// The cameras of all views that have a pose and an intrinsic, in the order of their views.
#[derive(Debug, Clone)]
pub struct Cameras {
    pub cameras: Vec<Camera>,
    /// How much smaller than the images they are processed.
    pub downscale: u32,
}

impl Cameras {
    /// Images are looked for in `images`, named by view id, or are those of the views if it is
    /// `None`.
    pub fn load(sfm: &SfmData, images: Option<&Path>, downscale: u32) -> Result<Self, Error> {
        let files = match images {
            Some(folder) => Some(image_files(folder)?),
            None => None,
        };
        Self::load_with(sfm, downscale, |id, view| match (&files, images) {
            (Some(files), Some(folder)) => {
                let name = id.to_string();
                let mut found = files
                    .iter()
                    .filter(|path| path.file_stem().is_some_and(|stem| stem == name.as_str()));
                let first = found.next().ok_or_else(|| Error::NoImage {
                    view: id,
                    folder: folder.to_owned(),
                })?;
                if found.next().is_some() {
                    return Err(Error::SeveralImages {
                        view: id,
                        folder: folder.to_owned(),
                    });
                }
                Ok(first.clone())
            }
            _ => Ok(PathBuf::from(&view.image.path)),
        })
    }

    /// The cameras as the depth maps in `folder` have them: files named `<view id>_depthMap.exr`,
    /// whose headers say how much smaller than the views' images they are.
    pub fn load_depth_maps(sfm: &SfmData, folder: &Path, downscale: u32) -> Result<Self, Error> {
        Self::load_with(sfm, downscale, |id, _| {
            let path = folder.join(format!("{id}_depthMap.exr"));
            if path.exists() {
                Ok(path)
            } else {
                Err(Error::NoImage {
                    view: id,
                    folder: folder.to_owned(),
                })
            }
        })
    }

    /// The cameras of views that have no images, such as the places of a laser scanner.
    pub fn without_images(sfm: &SfmData) -> Result<Self, Error> {
        let mut cameras = Vec::new();
        for (&id, view) in &sfm.views {
            let Some((intrinsic, pose)) = sfm.camera(view) else {
                continue;
            };
            let size = (view.image.width as u32, view.image.height as u32);
            let projection = projection(intrinsic, &pose, 1.0);
            let camera = Camera::new(id, PathBuf::from(&view.image.path), 1, size, projection);
            cameras.push(camera.ok_or(Error::Projection(id))?);
        }
        Ok(Self {
            cameras,
            downscale: 1,
        })
    }

    fn load_with(
        sfm: &SfmData,
        downscale: u32,
        mut locate: impl FnMut(IndexT, &av_sfmdata::View) -> Result<PathBuf, Error>,
    ) -> Result<Self, Error> {
        let mut cameras = Vec::new();
        for (&id, view) in &sfm.views {
            let Some((intrinsic, pose)) = sfm.camera(view) else {
                continue;
            };
            let path = locate(id, view)?;
            let spec = av_image::read_spec(&path)?;
            // How much the file is smaller than the view's image already.
            let scale = match spec
                .metadata
                .get("AliceVision:downscale")
                .and_then(|v| v.parse::<u64>().ok())
            {
                Some(scale) => scale,
                None => {
                    let (x, y) = (
                        view.image.width / spec.width.max(1),
                        view.image.height / spec.height.max(1),
                    );
                    if x != y {
                        return Err(Error::Scale(path));
                    }
                    x
                }
            }
            .max(1);
            let factor = scale as f64 * f64::from(downscale);
            let size = (
                (view.image.width / (scale * u64::from(downscale))) as u32,
                (view.image.height / (scale * u64::from(downscale))) as u32,
            );
            let stored = if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exr"))
            {
                av_image::read_exr_doubles(&path, "AliceVision:P")?.filter(|p| p.len() == 16)
            } else {
                None
            };
            let projection = match stored {
                Some(p) => {
                    let mut projection = Matrix3x4::from_row_slice(&p[..12]);
                    projection
                        .rows_mut(0, 2)
                        .iter_mut()
                        .for_each(|v| *v /= factor);
                    projection
                }
                // As the image's size in the file has to do with the scene's, so does the
                // projection the scene gives.
                None => projection(intrinsic, &pose, factor),
            };
            let total = (scale * u64::from(downscale)) as u32;
            cameras
                .push(Camera::new(id, path, total, size, projection).ok_or(Error::Projection(id))?);
        }
        Ok(Self { cameras, downscale })
    }

    /// The index of a view's camera.
    pub fn of_view(&self, view: IndexT) -> Option<usize> {
        self.cameras.binary_search_by_key(&view, |c| c.view).ok()
    }
}

/// From the world to pixels of an image `factor` times smaller than the camera's.
fn projection(intrinsic: &Intrinsic, pose: &Pose, factor: f64) -> Matrix3x4<f64> {
    let mut calibration = intrinsic.calibration_matrix();
    calibration
        .rows_mut(0, 2)
        .iter_mut()
        .for_each(|v| *v /= factor);
    let translation = -(pose.rotation * pose.center);
    let mut extrinsic = Matrix3x4::zeros();
    extrinsic
        .fixed_view_mut::<3, 3>(0, 0)
        .copy_from(&pose.rotation);
    extrinsic.set_column(3, &translation);
    calibration * extrinsic
}

fn image_files(folder: &Path) -> Result<Vec<PathBuf>, Error> {
    let error = |source| Error::Folder {
        path: folder.to_owned(),
        source,
    };
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).map_err(error)? {
        let path = entry.map_err(error)?.path();
        if av_image::is_image(&path) {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decomposing_gives_the_parts_back() {
        let calibration = Matrix3::new(800.0, 0.0, 320.0, 0.0, 790.0, 240.0, 0.0, 0.0, 1.0);
        let rotation = *nalgebra::Rotation3::from_euler_angles(0.3, -0.2, 1.1).matrix();
        let center = Vector3::new(1.0, -2.0, 0.5);
        let mut extrinsic = Matrix3x4::zeros();
        extrinsic.fixed_view_mut::<3, 3>(0, 0).copy_from(&rotation);
        extrinsic.set_column(3, &-(rotation * center));
        // A projection matrix is the same camera at any scale.
        let (k, r, c) = decompose(&(calibration * extrinsic * 2.5)).unwrap();
        assert!((k - calibration).norm() < 1e-9);
        assert!((r - rotation).norm() < 1e-12);
        assert!((c - center).norm() < 1e-12);
    }
}
