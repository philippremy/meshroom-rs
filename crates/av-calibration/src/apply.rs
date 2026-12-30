//! Applying a calibration made beforehand, of a camera, a rig or a lens, to a scene.

use av_camera::{CameraModel, FocalAxis, InitMode, Intrinsic, Undistortion, UndistortionKind};
use av_core::IndexT;
use av_sfmdata::{SfmData, SubPoseStatus};
use nalgebra::Vector2;
use serde::Deserialize;

/// The most that two images' ratios of height to width, or of width to height, may differ.
const SAME_RATIO: f64 = 1e-2;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "the calibration must have one intrinsic, or one rig and several intrinsics; it has \
         {intrinsics} and {rigs} rigs"
    )]
    Setup { intrinsics: usize, rigs: usize },
    #[error("a rig's calibration needs a scene with one rig, not {0}")]
    Rigs(usize),
    #[error("the scene's rig has {scene} cameras, the calibration's {calibration}")]
    SubPoses { scene: usize, calibration: usize },
    #[error("no camera of the calibration is in the place in the rig that intrinsic {0} has")]
    NoIntrinsic(IndexT),
    #[error(
        "the images of intrinsic {intrinsic} have the size {}x{}, which does not fit the \
         calibration's {}x{}",
        size.0, size.1, calibration.0, calibration.1
    )]
    Ratio {
        intrinsic: IndexT,
        size: (u32, u32),
        calibration: (u32, u32),
    },
    #[error("the calibration says its distortion is calibrated, but has none")]
    NoUndistortion,
    #[error("a lens file needs a scene with one intrinsic, not {0}")]
    Intrinsics(usize),
    #[error("a lens file needs a pinhole camera")]
    NotPinhole,
    #[error("a lens file with an offset of the filmback is not supported")]
    FilmbackOffset,
    #[error("the images' ratio {image:.3} does not fit the filmback's {filmback:.3}")]
    Filmback { image: f64, filmback: f64 },
}

/// The intrinsic of a calibration for the scene's `intrinsic`: the only one, or for a rig that
/// of the camera in the same place.
fn partner<'a>(
    sfm: &SfmData,
    calibration: &'a SfmData,
    intrinsic: IndexT,
) -> Option<&'a Intrinsic> {
    if calibration.intrinsics.len() == 1 {
        return calibration.intrinsics.values().next();
    }
    let place = |view: &av_sfmdata::View| view.rig.map(|member| member.sub_pose);
    let view = (sfm.views.values()).find(|view| view.intrinsic == Some(intrinsic))?;
    let wanted = place(view)?;
    calibration.intrinsics.iter().find_map(|(&id, found)| {
        (calibration.views.values())
            .any(|view| view.intrinsic == Some(id) && place(view) == Some(wanted))
            .then_some(found)
    })
}

/// Takes from a calibrated scene what it says is calibrated: the places of a rig's cameras,
/// the focal length and principal point, and the distortion.
pub fn apply(sfm: &mut SfmData, calibration: &SfmData) -> Result<(), Error> {
    let count = calibration.intrinsics.len();
    let rigs = calibration.rigs.len();
    if count == 0 || (count > 1 && rigs != 1) {
        return Err(Error::Setup {
            intrinsics: count,
            rigs,
        });
    }
    // All of them are found before anything is changed.
    let ids: Vec<IndexT> = sfm.intrinsics.keys().copied().collect();
    let mut changed = Vec::new();
    for id in ids {
        let calibrated = partner(sfm, calibration, id).ok_or(Error::NoIntrinsic(id))?;
        changed.push((id, apply_intrinsic(id, &sfm.intrinsics[&id], calibrated)?));
    }

    if count > 1 {
        let calibrated = calibration.rigs.values().next().expect("there is one");
        if sfm.rigs.len() != 1 {
            return Err(Error::Rigs(sfm.rigs.len()));
        }
        let rig = sfm.rigs.values_mut().next().expect("there is one");
        if rig.sub_poses.len() != calibrated.sub_poses.len() {
            return Err(Error::SubPoses {
                scene: rig.sub_poses.len(),
                calibration: calibrated.sub_poses.len(),
            });
        }
        for (mine, theirs) in rig.sub_poses.iter_mut().zip(&calibrated.sub_poses) {
            if theirs.status == SubPoseStatus::Constant {
                mine.pose = theirs.pose.clone();
                mine.status = SubPoseStatus::Estimated;
            }
        }
        for view in sfm.views.values_mut().filter(|view| view.rig.is_some()) {
            view.independent_pose = false;
        }
    }
    sfm.intrinsics.extend(changed);
    Ok(())
}

fn apply_intrinsic(
    id: IndexT,
    intrinsic: &Intrinsic,
    calibrated: &Intrinsic,
) -> Result<Intrinsic, Error> {
    let mut result = intrinsic.clone();
    let camera = calibrated.initialization_mode == InitMode::Calibrated;
    let distortion = calibrated.distortion_initialization_mode == InitMode::Calibrated;
    if !camera && !distortion {
        return Ok(result);
    }
    let size = (intrinsic.width, intrinsic.height);
    let its_size = (calibrated.width, calibrated.height);
    if size != its_size {
        tracing::warn!(
            "the images of intrinsic {id} have the size {}x{}, those of the calibration {}x{}",
            size.0,
            size.1,
            its_size.0,
            its_size.1
        );
    }
    let ratio = |(width, height): (u32, u32)| f64::from(height) / f64::from(width);
    if (ratio(size) - ratio(its_size)).abs() > SAME_RATIO {
        // A piece cut out of the middle still has the calibrated distortion.
        let smaller = size.0 <= its_size.0 && size.1 <= its_size.1;
        if camera || !smaller {
            return Err(Error::Ratio {
                intrinsic: id,
                size,
                calibration: its_size,
            });
        }
        tracing::warn!("the images are taken for a part of the calibration's");
    }
    let to_size = Vector2::new(
        f64::from(size.0) / f64::from(its_size.0),
        f64::from(size.1) / f64::from(its_size.1),
    );
    if camera {
        result.scale = calibrated.scale.component_mul(&to_size);
        result.offset = calibrated.offset.component_mul(&to_size);
        result.initialization_mode = InitMode::Estimated;
    }
    if distortion {
        let theirs = (calibrated.undistortion.as_ref()).ok_or(Error::NoUndistortion)?;
        let mut undistortion = undistortion(
            theirs.kind,
            size,
            theirs.pixel_aspect_ratio(),
            theirs.is_desqueezed(),
            theirs.params.clone(),
        );
        undistortion.offset = theirs.offset.component_mul(&to_size);
        result.distortion = None;
        result.undistortion = Some(undistortion);
        result.distortion_initialization_mode = InitMode::Calibrated;
    }
    Ok(result)
}

fn undistortion(
    kind: UndistortionKind,
    (width, height): (u32, u32),
    pixel_aspect_ratio: f64,
    desqueezed: bool,
    params: Vec<f64>,
) -> Undistortion {
    let mut result = Undistortion::new(kind, width, height);
    result.set_pixel_aspect_ratio(pixel_aspect_ratio);
    result.set_desqueezed(desqueezed);
    result.params = params;
    result
}

/// A lens as 3DEqualizer describes it. Lengths are in millimetres, angles in degrees.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lens {
    focal_length: f64,
    filmback_width: f64,
    filmback_height: f64,
    filmback_offset_x: f64,
    filmback_offset_y: f64,
    pixel_aspect: f64,
    #[serde(flatten)]
    model: LensModel,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "distortionModel")]
enum LensModel {
    #[serde(rename = "anamorphic4", rename_all = "camelCase")]
    Anamorphic4 {
        cx02_degree2: f64,
        cy02_degree2: f64,
        cx22_degree2: f64,
        cy22_degree2: f64,
        cx04_degree4: f64,
        cy04_degree4: f64,
        cx24_degree4: f64,
        cy24_degree4: f64,
        cx44_degree4: f64,
        cy44_degree4: f64,
        lens_rotation: f64,
        squeeze_x: f64,
        squeeze_y: f64,
    },
    #[serde(rename = "classicLD", rename_all = "camelCase")]
    ClassicLd {
        distortion: f64,
        anamorphic_squeeze: f64,
        curvature_x: f64,
        curvature_y: f64,
        quartic_distortion: f64,
    },
    #[serde(rename = "radial4", rename_all = "camelCase")]
    Radial4 {
        distortion_degree2: f64,
        u_degree2: f64,
        v_degree2: f64,
        quartic_distortion_degree4: f64,
        u_degree4: f64,
        v_degree4: f64,
        phi_cylindric_direction: f64,
        b_cylindric_bending: f64,
    },
}

impl LensModel {
    fn parameters(&self) -> (UndistortionKind, Vec<f64>) {
        match *self {
            Self::Anamorphic4 {
                cx02_degree2,
                cy02_degree2,
                cx22_degree2,
                cy22_degree2,
                cx04_degree4,
                cy04_degree4,
                cx24_degree4,
                cy24_degree4,
                cx44_degree4,
                cy44_degree4,
                lens_rotation,
                squeeze_x,
                squeeze_y,
            } => (
                UndistortionKind::Anamorphic4,
                vec![
                    cx02_degree2,
                    cy02_degree2,
                    cx22_degree2,
                    cy22_degree2,
                    cx04_degree4,
                    cy04_degree4,
                    cx24_degree4,
                    cy24_degree4,
                    cx44_degree4,
                    cy44_degree4,
                    lens_rotation.to_radians(),
                    squeeze_x,
                    squeeze_y,
                ],
            ),
            Self::ClassicLd {
                distortion,
                anamorphic_squeeze,
                curvature_x,
                curvature_y,
                quartic_distortion,
            } => (
                UndistortionKind::ClassicLd,
                vec![
                    distortion,
                    anamorphic_squeeze,
                    curvature_x,
                    curvature_y,
                    quartic_distortion,
                ],
            ),
            Self::Radial4 {
                distortion_degree2,
                u_degree2,
                v_degree2,
                quartic_distortion_degree4,
                u_degree4,
                v_degree4,
                phi_cylindric_direction,
                b_cylindric_bending,
            } => (
                UndistortionKind::Radial4,
                vec![
                    distortion_degree2,
                    u_degree2,
                    v_degree2,
                    quartic_distortion_degree4,
                    u_degree4,
                    v_degree4,
                    phi_cylindric_direction.to_radians(),
                    b_cylindric_bending,
                ],
            ),
        }
    }
}

/// Reads a lens file's text.
pub fn parse_lens(text: &str) -> serde_json::Result<Lens> {
    serde_json::from_str(text)
}

/// Gives the scene's one camera the focal length, the sensor and the distortion of a lens.
pub fn apply_lens(sfm: &mut SfmData, lens: &Lens) -> Result<(), Error> {
    let count = sfm.intrinsics.len();
    let mut only = sfm.intrinsics.values_mut();
    let (Some(intrinsic), None) = (only.next(), only.next()) else {
        return Err(Error::Intrinsics(count));
    };
    if intrinsic.model() != CameraModel::Pinhole {
        return Err(Error::NotPinhole);
    }
    if lens.filmback_offset_x.abs() > 1e-12 || lens.filmback_offset_y.abs() > 1e-12 {
        return Err(Error::FilmbackOffset);
    }
    let size = (intrinsic.width, intrinsic.height);
    let image = f64::from(size.0) / f64::from(size.1);
    let filmback = lens.filmback_width / lens.filmback_height;
    let aspect = lens.pixel_aspect;
    // Images whose pixels were made square already have the filmback's ratio as they are.
    let desqueezed = (image - filmback).abs() < SAME_RATIO && (aspect - 1.0).abs() > 1e-4;
    if desqueezed {
        tracing::info!("the images look desqueezed");
    } else if (image * aspect - filmback).abs() > SAME_RATIO {
        return Err(Error::Filmback {
            image: image * aspect,
            filmback,
        });
    }
    intrinsic.sensor_width = if desqueezed {
        lens.filmback_width
    } else {
        lens.filmback_width / aspect
    };
    intrinsic.sensor_height = lens.filmback_height;
    intrinsic.set_focal_length(lens.focal_length, aspect, FocalAxis::Y);
    intrinsic.set_initial_focal_length(lens.focal_length, aspect, FocalAxis::Y);
    let (kind, params) = lens.model.parameters();
    intrinsic.distortion = None;
    intrinsic.undistortion = Some(undistortion(kind, size, aspect, desqueezed, params));
    intrinsic.distortion_initialization_mode = InitMode::Calibrated;
    Ok(())
}

#[cfg(test)]
mod tests {
    use av_camera::DistortionKind;
    use av_sfmdata::{ImageInfo, Pose, Rig, RigMember, SubPose, View};
    use nalgebra::Vector3;

    use super::*;

    fn camera(width: u32, height: u32) -> Intrinsic {
        let distortion = Some(DistortionKind::RadialK3);
        let mut camera = Intrinsic::new(CameraModel::Pinhole, distortion, None, width, height);
        camera.scale = Vector2::new(f64::from(width), f64::from(width));
        camera
    }

    fn one(intrinsic: Intrinsic) -> SfmData {
        SfmData {
            intrinsics: [(1, intrinsic)].into(),
            ..SfmData::default()
        }
    }

    /// A calibration with a focal length of 1.2 widths.
    fn calibrated(width: u32, height: u32) -> Intrinsic {
        let mut result = camera(width, height);
        result.scale *= 1.2;
        result.offset = Vector2::new(10.0, -4.0);
        result.initialization_mode = InitMode::Calibrated;
        result.distortion = None;
        let mut undistortion = Undistortion::new(UndistortionKind::RadialK3, width, height);
        undistortion.params = vec![0.1, 0.0, 0.0];
        undistortion.offset = Vector2::new(8.0, 6.0);
        result.undistortion = Some(undistortion);
        result.distortion_initialization_mode = InitMode::Calibrated;
        result
    }

    #[test]
    fn a_calibration_is_scaled_to_the_images() {
        let mut sfm = one(camera(2000, 1000));
        apply(&mut sfm, &one(calibrated(4000, 2000))).unwrap();
        let got = &sfm.intrinsics[&1];
        assert_eq!(got.scale, Vector2::new(2400.0, 2400.0));
        assert_eq!(got.offset, Vector2::new(5.0, -2.0));
        assert_eq!(got.distortion, None);
        let undistortion = got.undistortion.as_ref().unwrap();
        assert_eq!(undistortion.size(), (2000, 1000));
        assert_eq!(undistortion.offset, Vector2::new(4.0, 3.0));

        // The same point of the image is undistorted to the same place.
        let whole = calibrated(4000, 2000).undistortion.unwrap();
        let half = undistortion.undistort(Vector2::new(300.0, 200.0)) * 2.0;
        assert!((whole.undistort(Vector2::new(600.0, 400.0)) - half).norm() < 1e-9);
    }

    #[test]
    fn what_does_not_fit_is_refused() {
        let mut sfm = one(camera(2000, 1500));
        let before = sfm.clone();
        let mut calibration = one(calibrated(4000, 2000));
        assert!(matches!(
            apply(&mut sfm, &calibration),
            Err(Error::Ratio { .. })
        ));
        // Only the distortion is calibrated, and the images may be a part of the others.
        calibration
            .intrinsics
            .get_mut(&1)
            .unwrap()
            .initialization_mode = InitMode::Unknown;
        apply(&mut sfm, &calibration).unwrap();
        assert_eq!(sfm.intrinsics[&1].scale, before.intrinsics[&1].scale);
        calibration.intrinsics.get_mut(&1).unwrap().undistortion = None;
        assert!(matches!(
            apply(&mut sfm, &calibration),
            Err(Error::NoUndistortion)
        ));
        assert!(matches!(
            apply(&mut sfm, &SfmData::default()),
            Err(Error::Setup { .. })
        ));
    }

    #[test]
    fn a_rigs_cameras_are_told_by_their_place() {
        let view = |id: IndexT, intrinsic, sub_pose| View {
            id,
            pose: Some(id),
            rig: Some(RigMember { rig: 9, sub_pose }),
            frame: Some(1),
            image_group: None,
            intrinsic: Some(intrinsic),
            resection: None,
            independent_pose: true,
            image: ImageInfo::default(),
            ancestors: Vec::new(),
        };
        let rig = |status, x| Rig {
            sub_poses: (0..2)
                .map(|k| SubPose {
                    status,
                    pose: Pose {
                        center: Vector3::new(x * f64::from(k), 0.0, 0.0),
                        ..Pose::default()
                    },
                })
                .collect(),
        };
        let mut sfm = SfmData {
            intrinsics: [(1, camera(100, 50)), (2, camera(100, 50))].into(),
            views: [(1, view(1, 1, 0)), (2, view(2, 2, 1))].into(),
            rigs: [(9, rig(SubPoseStatus::Uninitialized, 0.0))].into(),
            ..SfmData::default()
        };
        let mut second = calibrated(100, 50);
        second.scale *= 2.0;
        let calibration = SfmData {
            // In the other order.
            intrinsics: [(3, second), (4, calibrated(100, 50))].into(),
            views: [(1, view(1, 4, 0)), (2, view(2, 3, 1))].into(),
            rigs: [(5, rig(SubPoseStatus::Constant, 0.3))].into(),
            ..SfmData::default()
        };
        apply(&mut sfm, &calibration).unwrap();
        assert_eq!(sfm.intrinsics[&1].scale.x, 120.0);
        assert_eq!(sfm.intrinsics[&2].scale.x, 240.0);
        assert_eq!(sfm.rigs[&9], rig(SubPoseStatus::Estimated, 0.3));
        assert!(sfm.views.values().all(|view| !view.independent_pose));

        sfm.views.get_mut(&2).unwrap().rig = None;
        assert!(matches!(
            apply(&mut sfm, &calibration),
            Err(Error::NoIntrinsic(2))
        ));
    }

    #[test]
    fn a_lens_file_gives_the_sensor_and_the_distortion() {
        let text = r#"{"distortionModel": "classicLD", "focalLength": 40.0,
            "focusDistance": 100.0, "filmbackWidth": 48.0, "filmbackHeight": 18.0,
            "filmbackOffsetX": 0.0, "filmbackOffsetY": 0.0, "pixelAspect": 2.0,
            "distortion": 0.02, "anamorphicSqueeze": 1.1, "curvatureX": 0.03,
            "curvatureY": 0.04, "quarticDistortion": 0.05}"#;
        let lens = parse_lens(text).unwrap();
        // Squeezed images have the filmback's ratio only with their pixels' width.
        let mut squeezed = one(camera(2400, 1800));
        apply_lens(&mut squeezed, &lens).unwrap();
        let got = &squeezed.intrinsics[&1];
        assert_eq!((got.sensor_width, got.sensor_height), (24.0, 18.0));
        assert!((got.focal_length() - 40.0).abs() < 1e-9);
        assert!((got.pixel_aspect_ratio() - 2.0).abs() < 1e-12);
        let undistortion = got.undistortion.as_ref().unwrap();
        assert_eq!(undistortion.params, [0.02, 1.1, 0.03, 0.04, 0.05]);
        assert!(!undistortion.is_desqueezed());

        let mut desqueezed = one(camera(4800, 1800));
        apply_lens(&mut desqueezed, &lens).unwrap();
        let got = &desqueezed.intrinsics[&1];
        assert_eq!(got.sensor_width, 48.0);
        assert!(got.undistortion.as_ref().unwrap().is_desqueezed());

        let mut other = one(camera(3000, 1800));
        assert!(matches!(
            apply_lens(&mut other, &lens),
            Err(Error::Filmback { .. })
        ));
    }
}
