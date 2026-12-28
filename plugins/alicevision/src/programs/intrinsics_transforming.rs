//! `aliceVision_intrinsicsTransforming`: gives a scene ideal cameras, and moves what was
//! observed with the old ones to where the new ones would have seen it.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, bail};
use av_camera::{CameraModel, Intrinsic, Projection};
use av_core::IndexT;
use av_matching::tracks;
use av_sfmdata::{Parts, SfmData};
use clap::{Arg, ArgMatches, Command, value_parser};
use nalgebra::{Vector2, Vector3};

fn camera_model(name: &str) -> Result<CameraModel, String> {
    name.to_ascii_lowercase()
        .parse()
        .map_err(|_| "expected pinhole, equidistant or equirectangular".to_owned())
}

fn command() -> Command {
    let text = |name: &'static str| Arg::new(name).long(name).default_value("");
    Command::new("aliceVision_intrinsicsTransforming")
        .about("AliceVision intrinsicsTransforming")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("Input SfMData file."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("Output SfMData file."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("fakeFov")
                .long("fakeFov")
                .value_name("degrees")
                .value_parser(value_parser!(f64))
                .default_value("90")
                .help("Virtual FOV if the output is pinhole and the input is not."),
        )
        .arg(
            Arg::new("scaleFactor")
                .long("scaleFactor")
                .value_name("number")
                .value_parser(value_parser!(f64))
                .default_value("1")
                .help("Rescale the size of the images in the SfMData description."),
        )
        .arg(
            Arg::new("type")
                .long("type")
                .value_parser(camera_model)
                .default_value("pinhole")
                .help("Camera model of the output: pinhole, equirectangular."),
        )
        .arg(
            av_cli::boolean("correctPrincipalPoint", false)
                .help("Force the principal point to the image centre."),
        )
        .arg(text("inputTracks").help("Input tracks file. Empty: none."))
        .arg(text("outputTracks").help("Output tracks file, for the input tracks."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(transform(&matches))
}

fn get<'a>(arguments: &'a ArgMatches, name: &str) -> &'a str {
    arguments.get_one::<String>(name).expect("has a value")
}

/// An ideal pinhole camera in place of each of the scene's, with the views' sizes scaled.
///
/// A pinhole keeps its focal length and principal point without distortion; any other camera
/// gets the focal length of a camera with the field of view `fake_fov` (in radians) across its
/// width.
fn to_pinhole(sfm: &mut SfmData, fake_fov: f64, scale_factor: f64) -> BTreeMap<IndexT, Intrinsic> {
    if scale_factor != 1.0 {
        for view in sfm.views.values_mut() {
            view.image.width = (view.image.width as f64 * scale_factor).round() as u64;
            view.image.height = (view.image.height as f64 * scale_factor).round() as u64;
        }
    }
    sfm.intrinsics
        .iter()
        .map(|(&id, original)| {
            let half_width = f64::from(original.width) * 0.5;
            let (scale, offset) = if original.projection == Projection::Pinhole {
                (original.scale, original.offset)
            } else {
                let focal = half_width / (fake_fov * 0.5).tan();
                (Vector2::new(focal, focal), Vector2::zeros())
            };
            let width = (f64::from(original.width) * scale_factor).round() as u32;
            let height = (f64::from(original.height) * scale_factor).round() as u32;
            let mut camera = Intrinsic::new(CameraModel::Pinhole, None, None, width, height);
            camera.scale = scale * scale_factor;
            camera.offset = offset * scale_factor;
            keep_description(&mut camera, original);
            (id, camera)
        })
        .collect()
}

/// An equirectangular camera in place of each of the scene's, as high as the smaller side of
/// the old one's image.
fn to_equirectangular(sfm: &SfmData) -> BTreeMap<IndexT, Intrinsic> {
    sfm.intrinsics
        .iter()
        .map(|(&id, original)| {
            let size = original.width.min(original.height);
            let mut camera =
                Intrinsic::new(CameraModel::Equirectangular, None, None, size * 2, size);
            let focal = f64::from(size) / std::f64::consts::PI;
            camera.scale = Vector2::new(focal, focal);
            (id, camera)
        })
        .collect()
}

/// A pinhole's sensor and where it came from are not changed by what is done to its image.
fn keep_description(camera: &mut Intrinsic, original: &Intrinsic) {
    camera.sensor_width = original.sensor_width;
    camera.sensor_height = original.sensor_height;
    camera.serial_number = original.serial_number.clone();
    camera.initialization_mode = original.initialization_mode;
}

/// Where the new camera sees what the old one saw at `pixel`; `None` if it is behind a pinhole
/// camera.
fn moved(old: &Intrinsic, new: &Intrinsic, pixel: Vector2<f64>) -> Option<Vector2<f64>> {
    let ray: Vector3<f64> = old.back_project(pixel);
    // A pinhole camera would put what is behind it in the image upside down.
    if new.projection == Projection::Pinhole && ray.z <= 0.0 {
        return None;
    }
    Some(new.project(ray))
}

/// Moves the landmarks' observations; those that fall outside the new image are dropped.
fn convert_observations(
    old: &SfmData,
    landmarks: &mut BTreeMap<IndexT, av_sfmdata::Landmark>,
    new: &BTreeMap<IndexT, Intrinsic>,
) -> anyhow::Result<()> {
    for landmark in landmarks.values_mut() {
        let observed = std::mem::take(&mut landmark.observations);
        for (view, mut observation) in observed {
            let Some(id) = old.views.get(&view).and_then(|v| v.intrinsic) else {
                continue;
            };
            let (before, after) = intrinsics_of(old, new, id)?;
            let Some(pixel) = moved(before, after, observation.position) else {
                continue;
            };
            let inside = pixel.x >= 0.0
                && pixel.y >= 0.0
                && pixel.x < f64::from(after.width)
                && pixel.y < f64::from(after.height);
            // As upstream tests it, a coordinate that is not a number stays.
            if !inside && !(pixel.x.is_nan() || pixel.y.is_nan()) {
                continue;
            }
            observation.position = pixel;
            landmark.observations.insert(view, observation);
        }
    }
    Ok(())
}

fn intrinsics_of<'a>(
    old: &'a SfmData,
    new: &'a BTreeMap<IndexT, Intrinsic>,
    id: IndexT,
) -> anyhow::Result<(&'a Intrinsic, &'a Intrinsic)> {
    let before = old
        .intrinsics
        .get(&id)
        .with_context(|| format!("intrinsic {id} is not in the scene"))?;
    Ok((before, &new[&id]))
}

fn transform(arguments: &ArgMatches) -> anyhow::Result<()> {
    let input = get(arguments, "input");
    let output = get(arguments, "output");
    let model = *arguments
        .get_one::<CameraModel>("type")
        .expect("has a default");
    let fake_fov = *arguments.get_one::<f64>("fakeFov").expect("has a default");
    let scale_factor = *arguments
        .get_one::<f64>("scaleFactor")
        .expect("has a default");
    let correct_principal_point = *arguments
        .get_one::<bool>("correctPrincipalPoint")
        .expect("has a default");
    let input_tracks = get(arguments, "inputTracks");
    let output_tracks = get(arguments, "outputTracks");

    let tracked = if input_tracks.is_empty() { 0.0 } else { 3.0 };
    let [reading, transforming, tracking, writing] = av_cli::progress().steps([
        ("Read the scene", 2.0),
        ("Transform the cameras", 1.0),
        ("Transform the tracks", tracked),
        ("Write the scene", 2.0),
    ]);
    reading.start();
    let old = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("the input SfMData file '{input}' cannot be read"))?;

    reading.then(&transforming);
    let mut sfm = old.clone();
    let mut new = match model {
        CameraModel::Pinhole => to_pinhole(&mut sfm, fake_fov.to_radians(), scale_factor),
        CameraModel::Equirectangular => to_equirectangular(&old),
        CameraModel::Equidistant => bail!("Invalid camera model"),
    };
    if correct_principal_point {
        for camera in new.values_mut() {
            camera.offset = Vector2::zeros();
        }
    }

    convert_observations(&old, &mut sfm.landmarks, &new)?;

    transforming.then(&tracking);
    if !input_tracks.is_empty() {
        tracing::info!("Load tracks");
        let mut stored = tracks::load(Path::new(input_tracks))
            .with_context(|| format!("the input tracks file '{input_tracks}' cannot be read"))?;
        for track in stored.values_mut() {
            for (view, observation) in &mut track.observations {
                let Some(id) = old.views.get(view).and_then(|v| v.intrinsic) else {
                    continue;
                };
                let (before, after) = intrinsics_of(&old, &new, id)?;
                let pixel = Vector2::new(observation.coords[0], observation.coords[1]);
                // Where the camera sees nothing a track keeps the coordinates it had.
                if let Some(pixel) = moved(before, after, pixel) {
                    observation.coords = [pixel.x, pixel.y];
                }
            }
        }
        if output_tracks.is_empty() {
            tracing::warn!("There is no --outputTracks: the converted tracks are not saved.");
        } else {
            tracks::save_stored(&stored, Path::new(output_tracks)).with_context(|| {
                format!("the output tracks file '{output_tracks}' cannot be written")
            })?;
        }
    }

    tracking.then(&writing);
    sfm.intrinsics = new;
    tracing::info!("Export SfM: {output}");
    av_sfmdata::save(&sfm, Path::new(output), Parts::ALL)
        .with_context(|| format!("the output SfMData file '{output}' cannot be written"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use av_camera::DistortionKind;

    fn pinhole_with_distortion() -> Intrinsic {
        let mut camera = Intrinsic::new(
            CameraModel::Pinhole,
            Some(DistortionKind::RadialK3),
            None,
            400,
            300,
        );
        camera.scale = Vector2::new(350.0, 352.0);
        camera.offset = Vector2::new(3.0, -2.0);
        if let Some(distortion) = &mut camera.distortion {
            distortion.params = vec![-0.05, 0.01, 0.0];
        }
        camera
    }

    #[test]
    fn a_pinhole_keeps_its_focal_length_and_offset_but_not_its_distortion() {
        let mut sfm = SfmData::default();
        sfm.intrinsics.insert(7, pinhole_with_distortion());
        let new = to_pinhole(&mut sfm, 1.0, 0.5);
        let camera = &new[&7];
        assert_eq!((camera.width, camera.height), (200, 150));
        assert_eq!(camera.scale, Vector2::new(175.0, 176.0));
        assert_eq!(camera.offset, Vector2::new(1.5, -1.0));
        assert!(camera.distortion.is_none());
    }

    #[test]
    fn a_pixel_goes_to_where_the_ideal_camera_sees_the_same_ray() {
        let old = pinhole_with_distortion();
        let mut sfm = SfmData::default();
        sfm.intrinsics.insert(0, old.clone());
        let new = &to_pinhole(&mut sfm, 1.0, 1.0)[&0];
        // The principal point is the same pixel in both.
        let centre = old.principal_point();
        let there = moved(&old, new, centre).unwrap();
        assert!((there - centre).norm() < 1e-9);
        // A pixel away from it goes to where the distortion left out would put it.
        let pixel = Vector2::new(350.0, 40.0);
        let there = moved(&old, new, pixel).unwrap();
        assert!((there - old.undistorted_pixel(pixel)).norm() < 1e-6);
        assert!((there - pixel).norm() > 0.1);
    }

    #[test]
    fn a_camera_that_is_not_a_pinhole_gets_the_virtual_field_of_view() {
        let mut sfm = SfmData::default();
        sfm.intrinsics.insert(
            1,
            Intrinsic::new(CameraModel::Equidistant, None, None, 1000, 800),
        );
        let new = &to_pinhole(&mut sfm, 90f64.to_radians(), 1.0)[&1];
        assert!((new.scale.x - 500.0).abs() < 1e-9);
        assert_eq!(new.offset, Vector2::zeros());
    }

    #[test]
    fn the_equirectangular_camera_is_twice_as_wide_as_high() {
        let mut sfm = SfmData::default();
        sfm.intrinsics.insert(
            2,
            Intrinsic::new(CameraModel::Pinhole, None, None, 640, 480),
        );
        let new = &to_equirectangular(&sfm)[&2];
        assert_eq!((new.width, new.height), (960, 480));
        assert!((new.scale.x - 480.0 / std::f64::consts::PI).abs() < 1e-12);
    }
}
