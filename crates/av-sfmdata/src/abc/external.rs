//! Cameras of an Alembic file that another program wrote: poses and lenses over time, as
//! upstream's `ExternalAlembicImporter` takes them for `importAlembic`.

use std::path::Path;

use av_alembic::{
    Archive, CameraSample, Matrix44, Object, TimeSampling, camera_samples, multiply,
    schema_compound, xform_matrices,
};
use av_camera::{CameraModel, FocalAxis, Intrinsic};
use nalgebra::{Matrix4, Vector2};

use crate::{CameraPose, Error, ImageInfo, Pose, SfmData, View};

fn invalid(message: impl Into<String>) -> Error {
    Error::Alembic(message.into())
}

/// The last sample at or before `time`.
fn floor_index(sampling: &TimeSampling, count: usize, time: f64) -> usize {
    const EPSILON: f64 = 1e-5;
    let (mut low, mut high) = (0, count.max(1));
    while high - low > 1 {
        let middle = (low + high) / 2;
        if sampling.time(middle) <= time + EPSILON {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// The times of a property's samples, which must all fall on a frame.
fn frame_times(
    archive: &Archive,
    time_sampling: u32,
    count: usize,
    frame_rate: f64,
    times: &mut Vec<f64>,
) -> Result<(), Error> {
    let sampling = archive
        .time_samplings
        .get(time_sampling as usize)
        .ok_or_else(|| invalid("a property has a time sampling the archive does not have"))?;
    for index in 0..count {
        let time = sampling.time(index);
        let position = time * frame_rate;
        if (position.round() - position).abs() > 1e-6 {
            return Err(invalid("The framerate seems off (non integer frame)."));
        }
        times.push(time);
    }
    Ok(())
}

struct Xform<'a> {
    object: &'a Object,
    time_sampling: u32,
    count: usize,
}

fn xform_of(object: &Object) -> Option<Xform<'_>> {
    if object.schema() != Some(av_alembic::XFORM_SCHEMA) {
        return None;
    }
    let schema = schema_compound(object)?;
    let property = schema.find(".vals").or_else(|| schema.find(".inherits"))?;
    let count = [".inherits", ".vals"]
        .iter()
        .filter_map(|name| schema.find(name))
        .map(|p| p.samples().len())
        .max()
        .unwrap_or(1);
    Some(Xform {
        object,
        time_sampling: property.time_sampling(),
        count,
    })
}

fn pose_of(matrix: &Matrix44) -> Pose {
    let mut world_from_camera = Matrix4::identity();
    for i in 0..4 {
        for j in 0..4 {
            world_from_camera[(i, j)] = matrix[j][i];
        }
    }
    let flip = Matrix4::from_diagonal(&nalgebra::Vector4::new(1.0, -1.0, -1.0, 1.0));
    let camera_from_world = (flip * world_from_camera * flip)
        .try_inverse()
        .unwrap_or_else(Matrix4::identity);
    let rotation = camera_from_world.fixed_view::<3, 3>(0, 0).into_owned();
    let translation = camera_from_world.fixed_view::<3, 1>(0, 3).into_owned();
    Pose {
        center: -(rotation.transpose() * translation),
        rotation,
    }
}

fn intrinsic(lens: &CameraSample, width: u32) -> Intrinsic {
    const CM_TO_MM: f64 = 10.0;
    let horizontal = lens.horizontal_aperture * CM_TO_MM;
    let vertical = lens.vertical_aperture * CM_TO_MM;
    let w = f64::from(width);
    let height = (w * vertical / horizontal).round() as u32;
    let mut camera = Intrinsic::new(CameraModel::Pinhole, None, None, width, height);
    camera.scale = Vector2::new(1.0, 1.0);
    camera.offset = Vector2::zeros();
    camera.sensor_width = horizontal;
    camera.sensor_height = vertical;
    camera.set_focal_length(lens.focal_length, 1.0, FocalAxis::Y);
    let millimetres_to_pixels = w / horizontal;
    camera.offset = Vector2::new(
        lens.horizontal_film_offset * CM_TO_MM * millimetres_to_pixels,
        -lens.vertical_film_offset * CM_TO_MM * millimetres_to_pixels,
    );
    camera
}

/// Every camera object with the transforms above it, outermost first.
fn find_cameras<'a>(
    object: &'a Object,
    path: &mut Vec<&'a Object>,
    out: &mut Vec<(&'a Object, Vec<&'a Object>)>,
) {
    if object.schema() == Some(av_alembic::CAMERA_SCHEMA) {
        out.push((object, path.clone()));
    }
    path.push(object);
    for child in &object.children {
        find_cameras(child, path, out);
    }
    path.pop();
}

pub fn read(path: &Path, frame_rate: f64, image_width: u32) -> Result<SfmData, Error> {
    let archive = av_alembic::read(path).map_err(|e| invalid(e.to_string()))?;
    let mut cameras = Vec::new();
    find_cameras(&archive.top, &mut Vec::new(), &mut cameras);
    tracing::info!("Found {} different camera(s).", cameras.len());

    let mut data = SfmData::default();
    for (camera, parents) in cameras {
        let xforms: Vec<Xform<'_>> = parents.iter().filter_map(|o| xform_of(o)).collect();
        let lenses = camera_samples(camera).ok_or_else(|| invalid("a camera cannot be read"))?;
        let core = schema_compound(camera)
            .and_then(|s| s.find(".core"))
            .ok_or_else(|| invalid("a camera has no lens"))?;

        let mut times = Vec::new();
        for xform in &xforms {
            frame_times(
                &archive,
                xform.time_sampling,
                xform.count,
                frame_rate,
                &mut times,
            )?;
        }
        frame_times(
            &archive,
            core.time_sampling(),
            lenses.len(),
            frame_rate,
            &mut times,
        )?;
        times.sort_by(f64::total_cmp);
        times.dedup();
        tracing::info!("Found {} samples for camera.", times.len());

        let matrices: Vec<Vec<Matrix44>> = xforms
            .iter()
            .map(|x| xform_matrices(x.object).ok_or_else(|| invalid("an xform cannot be read")))
            .collect::<Result<_, _>>()?;
        let lens_sampling = &archive.time_samplings[core.time_sampling() as usize];

        for &time in &times {
            // The innermost transform comes last in the product, as the walk upwards puts it.
            let mut world = av_alembic::IDENTITY;
            for (xform, all) in xforms.iter().zip(&matrices).rev() {
                let sampling = &archive.time_samplings[xform.time_sampling as usize];
                let index = floor_index(sampling, all.len(), time).min(all.len() - 1);
                world = multiply(&all[index], &world);
            }
            let frame = (time * frame_rate).round() as u32;
            data.poses.insert(
                frame,
                CameraPose {
                    pose: pose_of(&world),
                    locked: false,
                    rotation_only: false,
                    removable: true,
                    uncertainty: [0.0; 6],
                },
            );
            let lens =
                &lenses[floor_index(lens_sampling, lenses.len(), time).min(lenses.len() - 1)];
            let camera = intrinsic(lens, image_width);
            let view = View {
                id: frame,
                pose: Some(frame),
                rig: None,
                frame: Some(frame),
                image_group: None,
                intrinsic: Some(frame),
                resection: None,
                independent_pose: true,
                image: ImageInfo {
                    path: format!("{frame:012}.exr"),
                    width: u64::from(camera.width),
                    height: u64::from(camera.height),
                    metadata: Default::default(),
                },
                ancestors: Vec::new(),
            };
            data.intrinsics.entry(frame).or_insert(camera);
            data.views.insert(frame, view);
        }
    }
    Ok(data)
}
