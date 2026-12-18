//! Reading. Like upstream, an attribute that is absent keeps its default, and a prim without its
//! ID is skipped. An attribute of the wrong type is an error here.

use std::collections::BTreeMap;
use std::path::Path;

use av_camera::{CameraModel, DistortionKind, InitMode, Intrinsic, Projection, UndistortionKind};
use av_core::{IndexT, UNDEFINED_INDEX, Version};
use av_features::DescriberType;
use nalgebra::{Vector2, Vector3};
use openusd::gf::{self, f16};
use openusd::tf::Token;
use openusd::usd::{Prim, Stage};
use openusd::vt::FromValue;

use super::{LOCKED, PARALLAX_ROBUST, matrix_pose, matrix_rotation};
use crate::json::VERSION;
use crate::{
    CameraPose, Constraint2d, ConstraintPoint, Error, ImageGroupKind, ImageInfo, Landmark,
    Observation, Pose, Rig, RigMember, RotationPrior, SfmData, SubPose, SubPoseStatus, SurveyPoint,
    View, folders,
};

fn failure(error: impl std::fmt::Display) -> Error {
    Error::Usd(error.to_string())
}

fn attribute<T>(prim: &Prim, name: &str) -> Result<Option<T>, Error>
where
    T: FromValue,
    T::Error: Into<openusd::Error>,
{
    prim.attribute(name)
        .get::<T>()
        .map_err(|e| failure(format!("{}.{name}: {e}", prim.path())))
}

fn or<T>(prim: &Prim, name: &str, default: T) -> Result<T, Error>
where
    T: FromValue,
    T::Error: Into<openusd::Error>,
{
    Ok(attribute(prim, name)?.unwrap_or(default))
}

fn array<T>(prim: &Prim, name: &str) -> Result<Vec<T>, Error>
where
    Vec<T>: FromValue,
    <Vec<T> as TryFrom<openusd::vt::Value>>::Error: Into<openusd::Error>,
{
    Ok(attribute(prim, name)?.unwrap_or_default())
}

/// An index, where upstream's marker and an absent attribute mean none.
fn index(prim: &Prim, name: &str) -> Result<Option<IndexT>, Error> {
    Ok(attribute(prim, name)?.filter(|&id| id != UNDEFINED_INDEX))
}

fn text(prim: &Prim, name: &str) -> Result<Option<String>, Error> {
    Ok(attribute::<Token>(prim, name)?.map(|t| t.to_string()))
}

fn string(prim: &Prim, name: &str) -> Result<String, Error> {
    Ok(attribute(prim, name)?.unwrap_or_default())
}

fn numbered<T: Copy>(all: &[T], number: impl TryInto<usize>, what: &str) -> Result<T, Error> {
    number
        .try_into()
        .ok()
        .and_then(|n| all.get(n).copied())
        .ok_or_else(|| failure(format!("unknown {what}")))
}

fn prim_at(stage: &Stage, path: &str) -> Result<Prim, Error> {
    stage.prim(path).map_err(failure)
}

/// The children of a prim, none if it does not exist.
fn children(stage: &Stage, path: &str) -> Result<Vec<Prim>, Error> {
    let prim = prim_at(stage, path)?;
    if prim.type_name().map_err(failure)?.is_none() {
        return Ok(Vec::new());
    }
    prim.children().map_err(failure)
}

/// The prim that a relationship points to.
fn related(stage: &Stage, prim: &Prim, name: &str) -> Result<Option<Prim>, Error> {
    let targets = prim.relationship(name).targets().map_err(failure)?;
    targets
        .first()
        .map(|target| prim_at(stage, target.as_str()))
        .transpose()
}

fn vector2(v: gf::Vec2d) -> Vector2<f64> {
    Vector2::new(v.x, v.y)
}

fn widen2(v: gf::Vec2f) -> Vector2<f64> {
    Vector2::new(v.x.into(), v.y.into())
}

fn widen3(v: gf::Vec3f) -> Vector3<f64> {
    Vector3::new(v.x.into(), v.y.into(), v.z.into())
}

fn image_infos(stage: &Stage, scope: &str) -> Result<BTreeMap<IndexT, ImageInfo>, Error> {
    let mut infos = BTreeMap::new();
    for prim in children(stage, scope)? {
        let Some(id) = attribute::<u32>(&prim, "av:id")? else {
            continue;
        };
        let keys: Vec<String> = array(&prim, "av:metadataKeys")?;
        let values: Vec<String> = array(&prim, "av:metadataValues")?;
        let info = ImageInfo {
            path: string(&prim, "av:imagePath")?,
            width: or(&prim, "av:imageWidth", 0u32)?.into(),
            height: or(&prim, "av:imageHeight", 0u32)?.into(),
            metadata: keys.into_iter().zip(values).collect(),
        };
        infos.insert(id, info);
    }
    Ok(infos)
}

fn views(stage: &Stage, data: &mut SfmData) -> Result<(), Error> {
    let infos = image_infos(stage, "/SfM/ViewImageInfos")?;
    for prim in children(stage, "/SfM/Views")? {
        let Some(id) = attribute::<u32>(&prim, "av:viewId")? else {
            continue;
        };
        let rig = match index(&prim, "av:rigId")? {
            Some(rig) => Some(RigMember {
                rig,
                sub_pose: or(&prim, "av:subPoseId", UNDEFINED_INDEX)?,
            }),
            None => None,
        };
        let info_id = or(&prim, "av:imageInfoId", 0u32)?;
        let view = View {
            id,
            pose: index(&prim, "av:poseId")?,
            rig,
            frame: index(&prim, "av:frameId")?,
            image_group: index(&prim, "av:imageGroupId")?,
            intrinsic: index(&prim, "av:intrinsicId")?,
            resection: index(&prim, "av:resectionId")?,
            independent_pose: or(&prim, "av:isPoseIndependant", true)?,
            image: infos.get(&info_id).cloned().unwrap_or_default(),
            ancestors: array(&prim, "av:ancestorIds")?,
        };
        data.views.insert(id, view);
    }
    for prim in children(stage, "/SfM/ImageGroups")? {
        let Some(id) = attribute::<u32>(&prim, "av:id")? else {
            continue;
        };
        let kind = or(&prim, "av:type", 0i32)?;
        data.image_groups
            .insert(id, numbered(ImageGroupKind::ALL, kind, "image group type")?);
    }
    Ok(())
}

fn pose(prim: &Prim, name: &str) -> Result<Pose, Error> {
    Ok(attribute::<gf::Mat4d>(prim, name)?
        .map(|m| matrix_pose(&m))
        .unwrap_or_default())
}

fn extrinsics(stage: &Stage, data: &mut SfmData) -> Result<(), Error> {
    for prim in children(stage, "/SfM/Poses")? {
        let Some(id) = attribute::<u32>(&prim, "av:id")? else {
            continue;
        };
        let mut uncertainty = [0.0; 6];
        let stored: Vec<f32> = array(&prim, "av:uncertainty")?;
        if stored.len() >= 6 {
            uncertainty = std::array::from_fn(|i| stored[i].into());
        }
        let pose = CameraPose {
            pose: pose(&prim, "av:worldFromCamera")?,
            locked: or(&prim, "av:locked", false)?,
            rotation_only: or(&prim, "av:rotationOnly", false)?,
            removable: or(&prim, "av:removable", true)?,
            uncertainty,
        };
        data.poses.insert(id, pose);
    }

    for prim in children(stage, "/SfM/Rigs")? {
        let Some(id) = attribute::<u32>(&prim, "av:id")? else {
            continue;
        };
        let ids: Vec<u32> = array(&prim, "av:subPoseIds")?;
        let count = ids
            .iter()
            .fold(ids.len(), |count, &id| count.max(id as usize + 1));
        let unknown = SubPose {
            status: SubPoseStatus::Uninitialized,
            pose: Pose::default(),
        };
        let mut rig = Rig {
            sub_poses: vec![unknown; count],
        };
        for child in prim.children().map_err(failure)? {
            let Some(sub_id) = attribute::<u32>(&child, "av:id")? else {
                continue;
            };
            let status = or(&child, "av:status", 0u8)?;
            if let Some(slot) = rig.sub_poses.get_mut(sub_id as usize) {
                *slot = SubPose {
                    status: numbered(SubPoseStatus::ALL, status, "rig sub-pose status")?,
                    pose: pose(&child, "av:transform")?,
                };
            }
        }
        data.rigs.insert(id, rig);
    }

    let mut priors = BTreeMap::new();
    for prim in children(stage, "/SfM/RotationPriors")? {
        let Some(id) = attribute::<u32>(&prim, "av:id")? else {
            continue;
        };
        let prior = RotationPrior {
            first: or(&prim, "av:viewFirst", UNDEFINED_INDEX)?,
            second: or(&prim, "av:viewSecond", UNDEFINED_INDEX)?,
            second_from_first: attribute::<gf::Mat3d>(&prim, "av:secondRFirst")?
                .map_or_else(nalgebra::Matrix3::identity, |m| matrix_rotation(&m)),
        };
        priors.insert(id, prior);
    }
    data.rotation_priors = priors.into_values().collect();
    Ok(())
}

fn distortion(
    intrinsic_prim: &Prim,
    stage: &Stage,
) -> Result<Option<(Prim, DistortionKind)>, Error> {
    let Some(prim) = related(stage, intrinsic_prim, "av:distortion")? else {
        return Ok(None);
    };
    // Upstream ignores a model it does not know, as it does "none".
    let kind = text(&prim, "av:modelType")?.and_then(|t| t.parse().ok());
    Ok(kind.map(|kind| (prim, kind)))
}

fn undistortion(
    intrinsic_prim: &Prim,
    stage: &Stage,
) -> Result<Option<(Prim, UndistortionKind)>, Error> {
    let Some(prim) = related(stage, intrinsic_prim, "av:undistortion")? else {
        return Ok(None);
    };
    let kind = text(&prim, "av:modelType")?.and_then(|t| t.parse().ok());
    Ok(kind.map(|kind| (prim, kind)))
}

fn intrinsic(stage: &Stage, prim: &Prim) -> Result<Intrinsic, Error> {
    let width = or(prim, "av:imageWidth", 0u32)?;
    let height = or(prim, "av:imageHeight", 0u32)?;

    let model = text(prim, "av:modelType")?.unwrap_or_else(|| "pinhole".to_owned());
    let model = match model.parse() {
        Ok(model) => model,
        Err(_) => match prim.type_name().map_err(failure)?.as_deref() {
            Some("AvIntrinsicEquidistant") => CameraModel::Equidistant,
            Some("AvIntrinsicEquirectangular") => CameraModel::Equirectangular,
            _ => CameraModel::Pinhole,
        },
    };

    let distortion = distortion(prim, stage)?;
    let undistortion = undistortion(prim, stage)?;
    let mut camera = Intrinsic::new(
        model,
        distortion.as_ref().map(|d| d.1),
        undistortion.as_ref().map(|u| u.1),
        width,
        height,
    );

    let unit = gf::Vec2d { x: 1.0, y: 1.0 };
    camera.scale = vector2(or(prim, "av:focalLengthPix", unit)?);
    let half_size = Vector2::new(f64::from(width), f64::from(height)) * 0.5;
    if let Some(point) = attribute::<gf::Vec2d>(prim, "av:principalPoint")? {
        camera.offset = vector2(point) - half_size;
    }
    camera.locked = or(prim, "av:locked", false)?;
    camera.sensor_width = or(prim, "av:sensorWidth", camera.sensor_width)?;
    camera.sensor_height = or(prim, "av:sensorHeight", camera.sensor_height)?;
    camera.serial_number = string(prim, "av:serialNumber")?;
    let mode = |name| -> Result<InitMode, Error> {
        numbered(InitMode::ALL, or(prim, name, 0i32)?, "initialization mode")
    };
    camera.initialization_mode = mode("av:initializationMode")?;
    camera.distortion_initialization_mode = mode("av:distortionInitializationMode")?;
    if let Some(scale) = attribute::<gf::Vec2d>(prim, "av:initialScale")? {
        camera.initial_scale = vector2(scale);
    }
    camera.ratio_locked = or(prim, "av:ratioLocked", true)?;
    camera.offset_locked = or(prim, "av:offsetLocked", false)?;
    camera.scale_locked = or(prim, "av:scaleLocked", false)?;

    if let Projection::Equidistant(circle) = &mut camera.projection {
        circle.radius = or(prim, "av:circleRadius", circle.radius)?;
        if let Some(center) = attribute::<gf::Vec2d>(prim, "av:circleCenter")? {
            circle.center = vector2(center);
        }
    }

    if let (Some(target), Some((prim, _))) = (&mut camera.distortion, &distortion) {
        let params: Vec<f64> = array(prim, "av:parameters")?;
        if params.len() == target.params.len() {
            target.params = params;
        }
        target.locked = or(prim, "av:locked", false)?;
    }
    if let (Some(target), Some((prim, _))) = (&mut camera.undistortion, &undistortion) {
        let params: Vec<f64> = array(prim, "av:parameters")?;
        if params.len() == target.params.len() {
            target.params = params;
        }
        target.locked = or(prim, "av:locked", false)?;
        target.set_desqueezed(or(prim, "av:desqueezed", false)?);
        target.set_pixel_aspect_ratio(or(prim, "av:pixelAspectRatio", 1.0)?);
        if let Some(size) = attribute::<gf::Vec2d>(prim, "av:size")? {
            target.set_size(size.x.round() as u32, size.y.round() as u32);
        }
        if let Some(offset) = attribute::<gf::Vec2d>(prim, "av:offset")? {
            target.offset = vector2(offset);
        }
        // After the setters, which derive it from the size.
        target.diagonal = or(prim, "av:diagonal", target.diagonal)?;
    }
    Ok(camera)
}

fn observation(position: gf::Vec2f, feature: IndexT, scale: f16, depth: f16) -> Observation {
    Observation {
        feature: Some(feature).filter(|&id| id != UNDEFINED_INDEX),
        position: widen2(position),
        scale: scale.to_f32().into(),
        depth: depth.to_f32().into(),
    }
}

fn describer(code: u8) -> Result<DescriberType, Error> {
    DescriberType::from_code(code).ok_or_else(|| failure(format!("unknown describer type {code}")))
}

fn constraints(stage: &Stage, data: &mut SfmData) -> Result<(), Error> {
    for prim in children(stage, "/SfM/Constraints2D")? {
        let side = |prefix: &str| -> Result<Observation, Error> {
            let zero = gf::Vec2f { x: 0.0, y: 0.0 };
            Ok(observation(
                or(&prim, &format!("{prefix}XY"), zero)?,
                or(&prim, &format!("{prefix}FeatureId"), UNDEFINED_INDEX)?,
                or(&prim, &format!("{prefix}Scale"), f16::from_f32(0.0))?,
                or(&prim, &format!("{prefix}Depth"), f16::from_f32(-1.0))?,
            ))
        };
        data.constraints_2d.push(Constraint2d {
            describer: describer(or(
                &prim,
                "av:descType",
                DescriberType::Uninitialized.code(),
            )?)?,
            first_view: or(&prim, "av:viewFirst", UNDEFINED_INDEX)?,
            first: side("av:observationFirst")?,
            second_view: or(&prim, "av:viewSecond", UNDEFINED_INDEX)?,
            second: side("av:observationSecond")?,
        });
    }
    let zero = gf::Vec3f {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    for prim in children(stage, "/SfM/ConstraintPoints")? {
        let Some(id) = attribute::<u32>(&prim, "av:id")? else {
            continue;
        };
        let point = ConstraintPoint {
            landmark: or(&prim, "av:landmarkId", UNDEFINED_INDEX)?,
            normal: widen3(or(&prim, "av:normal", zero)?),
            position: widen3(or(&prim, "av:point", zero)?),
        };
        data.constraint_points.insert(id, point);
    }
    Ok(())
}

fn surveys(stage: &Stage, data: &mut SfmData) -> Result<(), Error> {
    let zero = gf::Vec3f {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    let zero2 = gf::Vec2f { x: 0.0, y: 0.0 };
    for group in children(stage, "/SfM/SurveyPoints")? {
        let Some(view) = attribute::<u32>(&group, "av:id")? else {
            continue;
        };
        let points = data.survey_points.entry(view).or_default();
        for prim in group.children().map_err(failure)? {
            points.push(SurveyPoint {
                position: widen3(or(&prim, "av:point3d", zero)?),
                observed: widen2(or(&prim, "av:survey", zero2)?),
                residual: widen2(or(&prim, "av:residual", zero2)?),
            });
        }
    }
    Ok(())
}

fn landmarks(stage: &Stage, data: &mut SfmData) -> Result<(), Error> {
    let prim = prim_at(stage, "/SfM/Landmarks")?;
    if prim.type_name().map_err(failure)?.as_deref() != Some("Points") {
        return Ok(());
    }
    let points: Vec<gf::Vec3f> = array(&prim, "points")?;
    let colors: Vec<gf::Vec3f> = array(&prim, "primvars:displayColor")?;
    let ids: Vec<u32> = array(&prim, "av:ids")?;
    let descriptors: Vec<u8> = array(&prim, "av:descType")?;
    let flags: Vec<u8> = array(&prim, "av:flags")?;
    let references: Vec<u32> = array(&prim, "av:referenceViewId")?;
    let offsets: Vec<u32> = array(&prim, "av:obsOffsets")?;
    let views: Vec<u32> = array(&prim, "av:obsViewId")?;
    let features: Vec<u32> = array(&prim, "av:obsFeatureId")?;
    let positions: Vec<gf::Vec2f> = array(&prim, "av:obsXY")?;
    let scales: Vec<f16> = array(&prim, "av:obsScale")?;
    let depths: Vec<f16> = array(&prim, "av:obsDepth")?;
    let observed = views
        .len()
        .min(features.len())
        .min(positions.len())
        .min(scales.len())
        .min(depths.len());

    for (i, (&id, &point)) in ids.iter().zip(&points).enumerate() {
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let flag = flags.get(i).copied().unwrap_or_default();
        let position = widen3(point);
        let begin = offsets.get(i).map_or(0, |&o| o as usize);
        let end = offsets.get(i + 1).map_or(views.len(), |&o| o as usize);
        let observations = (begin..end.min(observed))
            .map(|j| {
                let seen = observation(positions[j], features[j], scales[j], depths[j]);
                (views[j], seen)
            })
            .collect();
        let landmark = Landmark {
            describer: match descriptors.get(i) {
                Some(&code) => describer(code)?,
                None => DescriberType::Uninitialized,
            },
            parallax_robust: flag & PARALLAX_ROBUST != 0,
            locked: flag & LOCKED != 0,
            reference_view: references
                .get(i)
                .copied()
                .filter(|view| data.views.contains_key(view)),
            color: colors
                .get(i)
                .map_or([255; 3], |c| [byte(c.x), byte(c.y), byte(c.z)]),
            position: Vector3::new(position.x, -position.y, -position.z),
            observations,
        };
        data.landmarks.insert(id, landmark);
    }
    Ok(())
}

/// Reads the scene in the stage rooted at `path`.
pub fn read(path: &Path) -> Result<SfmData, Error> {
    let identifier = path
        .to_str()
        .ok_or_else(|| failure("the path is not valid UTF-8"))?;
    let stage = Stage::open(identifier).map_err(failure)?;
    let root = prim_at(&stage, "/SfM")?;
    if root.type_name().map_err(failure)?.is_none() {
        return Err(failure("there is no AliceVision scene in this file"));
    }
    if let Some(v) = attribute::<gf::Vec3i>(&root, "av:version")? {
        let version = Version::new(v.x as u32, v.y as u32, v.z as u32);
        if version > VERSION {
            tracing::warn!("file version {version} is newer than the supported {VERSION}");
        }
    }

    let base = folders::base_of(path).map_err(Error::io(path))?;
    let mut data = SfmData {
        features_folders: folders::resolve(array::<String>(&root, "av:featuresFolders")?, &base),
        matches_folders: folders::resolve(array::<String>(&root, "av:matchesFolders")?, &base),
        ..SfmData::default()
    };
    views(&stage, &mut data)?;
    data.ancestors = image_infos(&stage, "/SfM/Ancestors")?;
    extrinsics(&stage, &mut data)?;
    for prim in children(&stage, "/SfM/Intrinsics")? {
        if let Some(id) = attribute::<u32>(&prim, "av:id")? {
            data.intrinsics.insert(id, intrinsic(&stage, &prim)?);
        }
    }
    constraints(&stage, &mut data)?;
    surveys(&stage, &mut data)?;
    landmarks(&stage, &mut data)?;
    // A layer that is missing would silently leave parts of the scene out. Stages compose as
    // they are queried, so this has to come last.
    if let Some(error) = stage.composition_errors().first() {
        return Err(failure(error));
    }
    Ok(data)
}
