//! Reading, including files of older versions.

use std::collections::BTreeMap;
use std::path::Path;
use std::str::FromStr;

use av_camera::{
    CameraModel, DistortionKind, FocalAxis, InitMode, Intrinsic, Projection, UndistortionKind,
};
use av_core::{IndexT, UNDEFINED_INDEX, Version};
use nalgebra::{Matrix3, Vector2, Vector3};
use serde_json::Value;

use super::VERSION;
use crate::{
    CameraPose, Error, ImageInfo, Landmark, Observation, Pose, Rig, RigMember, SfmData, SubPose,
    SurveyPoint, View, folders,
};

fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}

/// A scalar as text, whether the file has it as a string or as a JSON number or boolean.
fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

trait Scalar: Sized {
    fn parse(text: &str) -> Option<Self>;
}

macro_rules! scalar_from_str {
    ($($type:ty),*) => {$(
        impl Scalar for $type {
            fn parse(text: &str) -> Option<Self> {
                text.trim().parse().ok()
            }
        }
    )*};
}
scalar_from_str!(u8, u32, u64, f64);

impl Scalar for bool {
    fn parse(text: &str) -> Option<Self> {
        match text.trim() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        }
    }
}

impl Scalar for String {
    fn parse(text: &str) -> Option<Self> {
        Some(text.to_owned())
    }
}

fn scalar<T: Scalar>(value: &Value, name: &str) -> Result<T, Error> {
    text(value)
        .and_then(|t| T::parse(&t))
        .ok_or_else(|| invalid(format!("'{name}' has the unusable value {value}")))
}

fn optional<T: Scalar>(object: &Value, key: &str) -> Result<Option<T>, Error> {
    object.get(key).map(|v| scalar(v, key)).transpose()
}

fn get_or<T: Scalar>(object: &Value, key: &str, default: T) -> Result<T, Error> {
    Ok(optional(object, key)?.unwrap_or(default))
}

fn child<'a>(object: &'a Value, key: &str) -> Result<&'a Value, Error> {
    object
        .get(key)
        .ok_or_else(|| invalid(format!("'{key}' is missing")))
}

fn get<T: Scalar>(object: &Value, key: &str) -> Result<T, Error> {
    scalar(child(object, key)?, key)
}

/// An index that may be absent.
fn index(object: &Value, key: &str) -> Result<Option<IndexT>, Error> {
    Ok(optional(object, key)?.filter(|&id| id != UNDEFINED_INDEX))
}

fn named<T: FromStr>(object: &Value, key: &str) -> Result<T, Error>
where
    T::Err: std::fmt::Display,
{
    get::<String>(object, key)?
        .parse()
        .map_err(|e: T::Err| invalid(e.to_string()))
}

/// Like [`named`], where "none" or nothing stands for no value.
fn named_or_none<T: FromStr>(name: &str) -> Result<Option<T>, Error>
where
    T::Err: std::fmt::Display,
{
    if name.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    name.parse()
        .map(Some)
        .map_err(|e: T::Err| invalid(e.to_string()))
}

/// The elements of a list, or the values of an object.
fn items(value: &Value) -> Result<Vec<&Value>, Error> {
    match value {
        Value::Array(items) => Ok(items.iter().collect()),
        Value::Object(map) => Ok(map.values().collect()),
        Value::String(s) if s.is_empty() => Ok(Vec::new()),
        other => Err(invalid(format!("expected a list, found {other}"))),
    }
}

/// The elements of a list that may be left out altogether.
fn items_of<'a>(object: &'a Value, key: &str) -> Result<Vec<&'a Value>, Error> {
    object.get(key).map_or(Ok(Vec::new()), items)
}

fn numbers<T: Scalar>(object: &Value, key: &str) -> Result<Vec<T>, Error> {
    items(child(object, key)?)?
        .into_iter()
        .map(|v| scalar(v, key))
        .collect()
}

fn array<T: Scalar, const N: usize>(object: &Value, key: &str) -> Result<[T; N], Error> {
    numbers(object, key)?
        .try_into()
        .map_err(|_| invalid(format!("'{key}' must have {N} elements")))
}

fn vector2(object: &Value, key: &str) -> Result<Vector2<f64>, Error> {
    Ok(Vector2::from(array::<f64, 2>(object, key)?))
}

fn vector3(object: &Value, key: &str) -> Result<Vector3<f64>, Error> {
    Ok(Vector3::from(array::<f64, 3>(object, key)?))
}

fn pose(object: &Value) -> Result<Pose, Error> {
    Ok(Pose {
        // Stored column by column.
        rotation: Matrix3::from_column_slice(&array::<f64, 9>(object, "rotation")?),
        center: vector3(object, "center")?,
    })
}

/// Metadata keys containing dots come out of upstream's writer as nested objects.
fn metadata(object: &Value) -> Result<BTreeMap<String, String>, Error> {
    fn flatten(
        prefix: &str,
        value: &Value,
        into: &mut BTreeMap<String, String>,
    ) -> Result<(), Error> {
        if let Value::Object(map) = value {
            for (key, value) in map {
                flatten(&format!("{prefix}.{key}"), value, into)?;
            }
        } else {
            into.insert(prefix.to_owned(), scalar(value, prefix)?);
        }
        Ok(())
    }

    let mut result = BTreeMap::new();
    if let Some(Value::Object(map)) = object.get("metadata") {
        for (key, value) in map {
            flatten(key, value, &mut result)?;
        }
    }
    Ok(result)
}

fn view(object: &Value, incomplete: bool) -> Result<View, Error> {
    let rig = match index(object, "rigId")? {
        Some(rig) => Some(RigMember {
            rig,
            sub_pose: get(object, "subPoseId")?,
        }),
        None => None,
    };
    Ok(View {
        id: if incomplete {
            get_or(object, "viewId", UNDEFINED_INDEX)?
        } else {
            get(object, "viewId")?
        },
        pose: index(object, "poseId")?,
        rig,
        frame: index(object, "frameId")?,
        image_group: index(object, "imageGroupId")?,
        intrinsic: index(object, "intrinsicId")?,
        resection: index(object, "resectionId")?,
        independent_pose: get_or(object, "isPoseIndependant", true)?,
        image: ImageInfo {
            path: get(object, "path")?,
            width: get_or(object, "width", 0)?,
            height: get_or(object, "height", 0)?,
            metadata: metadata(object)?,
        },
        ancestors: items_of(object, "ancestors")?
            .into_iter()
            .map(|v| scalar(v, "ancestors"))
            .collect::<Result<_, _>>()?,
    })
}

/// The single type name used before version 1.2.8.
pub(crate) fn legacy_models(
    name: &str,
) -> Result<
    (
        CameraModel,
        Option<DistortionKind>,
        Option<UndistortionKind>,
    ),
    Error,
> {
    use CameraModel::{Equidistant, Pinhole};
    use DistortionKind as D;
    Ok(match name.to_ascii_lowercase().as_str() {
        "pinhole" => (Pinhole, None, None),
        "radial1" => (Pinhole, Some(D::RadialK1), None),
        "radial3" => (Pinhole, Some(D::RadialK3), None),
        "brown" => (Pinhole, Some(D::Brown), None),
        "fisheye4" => (Pinhole, Some(D::Fisheye), None),
        "fisheye1" => (Pinhole, Some(D::Fisheye1), None),
        "3deanamorphic4" => (Pinhole, None, Some(UndistortionKind::Anamorphic4)),
        "equidistant" => (Equidistant, None, None),
        "equidistant_r3" => (Equidistant, Some(D::RadialK3Pt), None),
        _ => return Err(invalid(format!("unknown camera type '{name}'"))),
    })
}

fn intrinsic(object: &Value, version: Version) -> Result<Intrinsic, Error> {
    let since = |revision| version >= Version::new(1, 2, revision);

    let (model, distortion, undistortion) = if since(8) {
        (
            named(object, "type")?,
            named_or_none(&get::<String>(object, "distortionType")?)?,
            named_or_none(&get::<String>(object, "undistortionType")?)?,
        )
    } else {
        legacy_models(&get::<String>(object, "type")?)?
    };

    let width: u32 = get(object, "width")?;
    let height: u32 = get(object, "height")?;
    let mut camera = Intrinsic::new(model, distortion, undistortion, width, height);

    camera.sensor_width = get_or(object, "sensorWidth", 36.0)?;
    camera.sensor_height = get_or(object, "sensorHeight", 24.0)?;
    camera.serial_number = get(object, "serialNumber")?;
    camera.initialization_mode = match object.get("initializationMode") {
        Some(_) => named(object, "initializationMode")?,
        None => InitMode::Calibrated,
    };
    camera.locked = get_or(object, "locked", false)?;

    camera.offset = vector2(object, "principalPoint")?;
    if !since(1) {
        camera.offset -= Vector2::new(f64::from(width) / 2.0, f64::from(height) / 2.0);
    }

    // Focal length.
    if !since(0) {
        let focal = get_or(object, "pxFocalLength", -1.0)?;
        camera.scale = Vector2::new(focal, focal);
    } else if !since(2) {
        camera.scale = vector2(object, "pxFocalLength")?;
    } else {
        let millimetres: f64 = get_or(object, "focalLength", 1.0)?;
        let ratio: f64 = get_or(object, "pixelRatio", 1.0)?;
        if !since(5) {
            // "pixelRatio" held the ratio of the focal lengths.
            let x = (millimetres / camera.sensor_width) * f64::from(width);
            camera.scale = Vector2::new(x, x / ratio);
        } else {
            let axis = if since(11) {
                FocalAxis::Y
            } else {
                FocalAxis::X
            };
            camera.set_focal_length(millimetres, ratio, axis);
        }
    }

    // Initial focal length.
    if !since(2) {
        let x: f64 = get(object, "pxInitialFocalLength")?;
        let y = if x > 0.0 {
            x * camera.scale.y / camera.scale.x
        } else {
            -1.0
        };
        camera.initial_scale = Vector2::new(x, y);
    } else {
        let millimetres = get(object, "initialFocalLength")?;
        let ratio = get_or(object, "pixelRatio", 1.0)?;
        let axis = if since(11) {
            FocalAxis::Y
        } else {
            FocalAxis::X
        };
        camera.set_initial_focal_length(millimetres, ratio, axis);
        camera.ratio_locked = get(object, "pixelRatioLocked")?;
    }

    if since(10) {
        camera.offset_locked = get(object, "offsetLocked")?;
        camera.scale_locked = get(object, "scaleLocked")?;
    }

    camera.distortion_initialization_mode = match object.get("distortionInitializationMode") {
        Some(_) => named(object, "distortionInitializationMode")?,
        None => InitMode::None,
    };

    if let Some(undistortion) = &mut camera.undistortion {
        let params: Vec<f64> = numbers(object, "undistortionParams")?;
        if params.len() == undistortion.params.len() {
            undistortion.params = params;
            undistortion.offset = vector2(object, "undistortionOffset")?;
            undistortion.locked = get_or(object, "isLocked", true)?;
            if since(9) {
                undistortion.set_pixel_aspect_ratio(get(object, "pixelAspectRatio")?);
                undistortion.set_desqueezed(get(object, "isDesqueezed")?);
            }
            // Last: the setters above derive it from the image size, which differs from the
            // saved value after a non integer rescale.
            if since(7) {
                undistortion.diagonal = get(object, "undistortionDiagonal")?;
            }
        } else {
            tracing::warn!("ignoring {} undistortion parameters", params.len());
        }
    }

    if let Some(distortion) = &mut camera.distortion {
        let params: Vec<f64> = numbers(object, "distortionParams")?;
        if params.len() == distortion.params.len() {
            distortion.params = params;
        } else {
            tracing::warn!("ignoring {} distortion parameters", params.len());
        }
        if since(10) {
            distortion.locked = get(object, "distortionLocked")?;
        }
    }

    if let Projection::Equidistant(circle) = &mut camera.projection {
        circle.center = Vector2::new(
            get_or(object, "fisheyeCircleCenterX", 0.0)?,
            get_or(object, "fisheyeCircleCenterY", 0.0)?,
        );
        circle.radius = get_or(object, "fisheyeCircleRadius", 1.0)?;
    }

    Ok(camera)
}

fn camera_pose(object: &Value) -> Result<CameraPose, Error> {
    Ok(CameraPose {
        pose: pose(child(object, "transform")?)?,
        locked: get_or(object, "locked", false)?,
        rotation_only: get_or(object, "rotationOnly", false)?,
        removable: get_or(object, "removable", false)?,
        uncertainty: [0.0; 6],
    })
}

fn rig(object: &Value) -> Result<Rig, Error> {
    let sub_poses = items(child(object, "subPoses")?)?
        .into_iter()
        .map(|sub_pose| {
            Ok(SubPose {
                status: named(sub_pose, "status")?,
                pose: pose(child(sub_pose, "pose")?)?,
            })
        })
        .collect::<Result<_, Error>>()?;
    Ok(Rig { sub_poses })
}

fn landmark(object: &Value) -> Result<Landmark, Error> {
    let mut observations = BTreeMap::new();
    for item in items_of(object, "observations")? {
        let observation = Observation {
            feature: index(item, "featureId")?,
            position: match item.get("x") {
                Some(_) => vector2(item, "x")?,
                None => Vector2::zeros(),
            },
            scale: get_or(item, "scale", 0.0)?,
            depth: get_or(item, "depth", -1.0)?,
        };
        observations.insert(get(item, "observationId")?, observation);
    }
    Ok(Landmark {
        describer: named(object, "descType")?,
        parallax_robust: get_or(object, "isParallaxRobust", false)?,
        locked: get_or(object, "isLocked", false)?,
        reference_view: index(object, "referenceViewIndex")?,
        color: array(object, "color")?,
        position: vector3(object, "X")?,
        observations,
    })
}

fn survey_point(object: &Value) -> Result<SurveyPoint, Error> {
    Ok(SurveyPoint {
        position: Vector3::new(get(object, "X")?, get(object, "Y")?, get(object, "Z")?),
        observed: Vector2::new(get(object, "u")?, get(object, "v")?),
        residual: Vector2::new(get(object, "ru")?, get(object, "rv")?),
    })
}

/// Reads a scene. `base` is the directory of the file.
pub fn from_value(file: &Value, base: &Path) -> Result<SfmData, Error> {
    Ok(scene(file, base, false)?.0)
}

/// Reads a scene whose views are still to be completed: they may have no identifier and no
/// size, and so are returned apart, in the order of the file. Landmarks and surveys, which
/// refer to views, are left out.
pub fn partial_from_value(file: &Value, base: &Path) -> Result<(SfmData, Vec<View>), Error> {
    scene(file, base, true)
}

fn scene(file: &Value, base: &Path, incomplete: bool) -> Result<(SfmData, Vec<View>), Error> {
    let [major, minor, revision] = array(file, "version")?;
    let version = Version::new(major, minor, revision);
    if version > VERSION {
        return Err(Error::TooRecent(version));
    }

    let mut data = SfmData::default();

    let folders_of = |key| {
        items_of(file, key)?
            .into_iter()
            .map(|v| scalar::<String>(v, key))
            .collect::<Result<Vec<_>, _>>()
            .map(|names| folders::resolve(names, base))
    };
    data.features_folders = folders_of("featuresFolders")?;
    data.matches_folders = folders_of("matchesFolders")?;

    for item in items_of(file, "intrinsics")? {
        data.intrinsics
            .insert(get(item, "intrinsicId")?, intrinsic(item, version)?);
    }
    for item in items_of(file, "ancestors")? {
        let info = ImageInfo {
            path: get(item, "path")?,
            width: get(item, "width")?,
            height: get(item, "height")?,
            metadata: metadata(item)?,
        };
        data.ancestors.insert(get(item, "ancestorId")?, info);
    }
    let mut incomplete_views = Vec::new();
    for item in items_of(file, "views")? {
        let view = view(item, incomplete)?;
        if incomplete {
            incomplete_views.push(view);
        } else {
            data.views.insert(view.id, view);
        }
    }
    for item in items_of(file, "imageGroups")? {
        data.image_groups
            .insert(get(item, "imageGroupId")?, named(item, "imageGroupType")?);
    }
    for item in items_of(file, "poses")? {
        data.poses
            .insert(get(item, "poseId")?, camera_pose(child(item, "pose")?)?);
    }
    for item in items_of(file, "rigs")? {
        data.rigs.insert(get(item, "rigId")?, rig(item)?);
    }
    if incomplete {
        return Ok((data, incomplete_views));
    }
    for item in items_of(file, "structure")? {
        let id: IndexT = get(item, "landmarkId")?;
        let landmark = landmark(item).map_err(|e| invalid(format!("landmark {id}: {e}")))?;
        if let Some(view) = landmark.reference_view
            && !data.views.contains_key(&view)
        {
            return Err(invalid(format!(
                "landmark {id} refers to unknown view {view}"
            )));
        }
        data.landmarks.insert(id, landmark);
    }
    for item in items_of(file, "surveys")? {
        let points = items(child(item, "points")?)?
            .into_iter()
            .map(survey_point)
            .collect::<Result<Vec<_>, _>>()?;
        data.survey_points
            .entry(get(item, "viewId")?)
            .or_default()
            .extend(points);
    }
    Ok((data, incomplete_views))
}
