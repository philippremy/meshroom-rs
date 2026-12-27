//! Writing, with the prims, attributes and types upstream authors.

use std::fmt::Display;
use std::path::Path;

use av_camera::{Intrinsic, Projection};
use av_core::{IndexT, UNDEFINED_INDEX};
use nalgebra::{Vector2, Vector3};
use openusd::gf::{self, f16};
use openusd::sdf::{self, AbstractData, Variability};
use openusd::tf::Token;
use openusd::vt::Value;

use super::{LOCKED, PARALLAX_ROBUST, pose_matrix, rotation_matrix};
use crate::json::VERSION;
use crate::{ImageInfo, Observation, Parts, SfmData, SubPoseStatus, folders};

type Authored = Result<(), sdf::AuthoringError>;

/// The scene's layer, and that of the landmarks.
pub struct Layers {
    pub main: sdf::Data,
    pub payload: Option<sdf::Data>,
}

struct Prim<'a> {
    data: &'a mut sdf::Data,
    path: String,
}

/// Defines a prim. Its parent must have been defined.
fn define<'a>(
    data: &'a mut sdf::Data,
    path: impl Into<String>,
    type_name: &str,
) -> Result<Prim<'a>, sdf::AuthoringError> {
    let path = path.into();
    sdf::PrimSpecMut::new(data, path.as_str(), sdf::Specifier::Def, type_name)?;
    Ok(Prim { data, path })
}

/// Defines many prims under one that has none yet. `define` looks through all of the parent's
/// children for each new one, which takes minutes for the tens of thousands of constraints of a
/// panorama. So each is made in a layer of its own, and the parent is told of all at once.
fn define_all<T>(
    data: &mut sdf::Data,
    parent: &str,
    items: impl IntoIterator<Item = (String, T)>,
    mut author: impl FnMut(&mut sdf::Data, String, T) -> Authored,
) -> Authored {
    let parent = sdf::Path::new(parent).map_err(sdf::AuthoringError::from)?;
    let mut names = Vec::new();
    for (path, item) in items {
        let mut layer = sdf::Data::new();
        author(&mut layer, path.clone(), item)?;
        let path = sdf::Path::new(&path).map_err(sdf::AuthoringError::from)?;
        for (at, spec) in layer.iter().filter(|(at, _)| at.has_prefix(&path)) {
            *data.create_spec(at.clone(), spec.ty) = spec.clone();
        }
        names.extend(path.name().map(Token::from));
    }
    if !names.is_empty() {
        let children = sdf::ChildrenKey::PrimChildren.as_str();
        data.set_field(&parent, children, Value::TokenVec(names));
    }
    Ok(())
}

impl Prim<'_> {
    fn field(&mut self, path: &str, key: &str, value: Value) -> Authored {
        let path = sdf::Path::new(path).map_err(sdf::AuthoringError::from)?;
        self.data.set_field(&path, key, value);
        Ok(())
    }

    fn property(
        &mut self,
        name: &str,
        type_name: &str,
        value: Value,
        variability: Variability,
        custom: bool,
    ) -> Authored {
        let path = format!("{}.{name}", self.path);
        sdf::AttributeSpecMut::new(self.data, path.as_str(), type_name, variability, custom)?;
        self.field(&path, "default", value)
    }

    /// An attribute of AliceVision's own.
    fn set(&mut self, name: &str, type_name: &str, value: Value) -> Authored {
        self.property(name, type_name, value, Variability::Varying, true)
    }

    /// An attribute that belongs to the prim's type.
    fn set_builtin(&mut self, name: &str, type_name: &str, value: Value) -> Authored {
        self.property(name, type_name, value, Variability::Varying, false)
    }

    fn relate(&mut self, name: &str, target: &str) -> Authored {
        let path = format!("{}.{name}", self.path);
        sdf::RelationshipSpecMut::new(self.data, path.as_str(), Variability::Uniform, true)?;
        let target = sdf::Path::new(target).map_err(sdf::AuthoringError::from)?;
        let targets = sdf::PathListOp::explicit([target]);
        self.field(&path, "targetPaths", Value::PathListOp(targets))
    }

    fn uint(&mut self, name: &str, value: u32) -> Authored {
        self.set(name, "uint", Value::Uint(value))
    }

    fn uints(&mut self, name: &str, values: Vec<u32>) -> Authored {
        self.set(name, "uint[]", Value::UintVec(values))
    }

    fn uchar(&mut self, name: &str, value: u8) -> Authored {
        self.set(name, "uchar", Value::Uchar(value))
    }

    fn int(&mut self, name: &str, value: i32) -> Authored {
        self.set(name, "int", Value::Int(value))
    }

    fn flag(&mut self, name: &str, value: bool) -> Authored {
        self.set(name, "bool", Value::Bool(value))
    }

    fn double(&mut self, name: &str, value: f64) -> Authored {
        self.set(name, "double", Value::Double(value))
    }

    fn double2(&mut self, name: &str, value: Vector2<f64>) -> Authored {
        let value = gf::Vec2d {
            x: value.x,
            y: value.y,
        };
        self.set(name, "double2", Value::Vec2d(value))
    }

    fn float2(&mut self, name: &str, value: Vector2<f64>) -> Authored {
        self.set(name, "float2", Value::Vec2f(vec2f(value)))
    }

    fn float3(&mut self, name: &str, value: Vector3<f64>) -> Authored {
        self.set(name, "float3", Value::Vec3f(vec3f(value)))
    }

    fn token(&mut self, name: &str, value: impl Display) -> Authored {
        self.set(name, "token", Value::token(value.to_string()))
    }

    fn string(&mut self, name: &str, value: &str) -> Authored {
        self.set(name, "string", Value::String(value.to_owned()))
    }

    fn strings(&mut self, name: &str, values: Vec<String>) -> Authored {
        self.set(name, "string[]", Value::StringVec(values))
    }
}

fn vec2f(value: Vector2<f64>) -> gf::Vec2f {
    gf::Vec2f {
        x: value.x as f32,
        y: value.y as f32,
    }
}

fn vec3f(value: Vector3<f64>) -> gf::Vec3f {
    gf::Vec3f {
        x: value.x as f32,
        y: value.y as f32,
        z: value.z as f32,
    }
}

/// Upstream narrows to `float` first, which can round differently than in one step.
fn half(value: f64) -> f16 {
    f16::from_f32(value as f32)
}

fn child(parent: &str, prefix: &str, id: u32) -> String {
    format!("{parent}/{prefix}_{id:06}")
}

/// The position of a variant in its enum, which is its number in upstream's.
fn ordinal<T: PartialEq>(all: &[T], value: &T) -> u8 {
    all.iter().position(|v| v == value).unwrap_or_default() as u8
}

fn image_info(prim: &mut Prim, id: u32, image: &ImageInfo) -> Authored {
    prim.uint("av:id", id)?;
    prim.string("av:imagePath", &image.path)?;
    prim.uint("av:imageWidth", image.width as u32)?;
    prim.uint("av:imageHeight", image.height as u32)?;
    prim.strings("av:metadataKeys", image.metadata.keys().cloned().collect())?;
    prim.strings(
        "av:metadataValues",
        image.metadata.values().cloned().collect(),
    )
}

fn views(stage: &mut sdf::Data, data: &SfmData) -> Authored {
    for (info_id, view) in (0u32..).zip(data.views.values()) {
        let path = child("/SfM/ViewImageInfos", "imageInfo", info_id);
        image_info(
            &mut define(stage, path, "AvImageInfo")?,
            info_id,
            &view.image,
        )?;

        let path = child("/SfM/Views", "view", view.id);
        let mut prim = define(stage, path, "AvView")?;
        let id = |value: Option<IndexT>| value.unwrap_or(UNDEFINED_INDEX);
        prim.uint("av:viewId", view.id)?;
        prim.uint("av:imageInfoId", info_id)?;
        prim.uint("av:intrinsicId", id(view.intrinsic))?;
        prim.uint("av:poseId", id(view.pose))?;
        prim.uint("av:rigId", id(view.rig.map(|m| m.rig)))?;
        prim.uint("av:subPoseId", id(view.rig.map(|m| m.sub_pose)))?;
        prim.uint("av:frameId", id(view.frame))?;
        prim.uint("av:resectionId", id(view.resection))?;
        prim.uint("av:imageGroupId", id(view.image_group))?;
        prim.uints("av:ancestorIds", view.ancestors.clone())?;
        // Upstream loses this, and reads a rig view back as independent.
        if !view.is_pose_independent() {
            prim.flag("av:isPoseIndependant", false)?;
        }
    }
    for (&id, kind) in &data.image_groups {
        let path = child("/SfM/ImageGroups", "imageGroup", id);
        let mut prim = define(stage, path, "AvImageGroup")?;
        prim.uint("av:id", id)?;
        prim.int(
            "av:type",
            i32::from(ordinal(crate::ImageGroupKind::ALL, kind)),
        )?;
    }
    Ok(())
}

fn intrinsic(stage: &mut sdf::Data, id: IndexT, camera: &Intrinsic) -> Authored {
    let type_name = match camera.projection {
        Projection::Pinhole => "AvIntrinsicPinhole",
        Projection::Equidistant(_) => "AvIntrinsicEquidistant",
        Projection::Equirectangular => "AvIntrinsicEquirectangular",
    };
    let path = child("/SfM/Intrinsics", "intrinsic", id);
    let mode = |mode| i32::from(ordinal(av_camera::InitMode::ALL, &mode));

    let mut prim = define(stage, path.as_str(), type_name)?;
    prim.uint("av:id", id)?;
    prim.token("av:modelType", camera.model())?;
    prim.flag("av:locked", camera.locked)?;
    prim.uint("av:imageWidth", camera.width)?;
    prim.uint("av:imageHeight", camera.height)?;
    prim.double("av:sensorWidth", camera.sensor_width)?;
    prim.double("av:sensorHeight", camera.sensor_height)?;
    prim.string("av:serialNumber", &camera.serial_number)?;
    prim.int("av:initializationMode", mode(camera.initialization_mode))?;
    prim.double2("av:focalLengthPix", camera.scale)?;
    let half_size = Vector2::new(f64::from(camera.width), f64::from(camera.height)) * 0.5;
    prim.double2("av:principalPoint", camera.offset + half_size)?;
    prim.double2("av:initialScale", camera.initial_scale)?;
    prim.flag("av:ratioLocked", camera.ratio_locked)?;
    prim.flag("av:offsetLocked", camera.offset_locked)?;
    prim.flag("av:scaleLocked", camera.scale_locked)?;
    if let Projection::Equidistant(circle) = &camera.projection {
        prim.double("av:circleRadius", circle.radius)?;
        prim.double2("av:circleCenter", circle.center)?;
    }
    // Upstream does not store this at all.
    if camera.distortion_initialization_mode != av_camera::InitMode::None {
        prim.int(
            "av:distortionInitializationMode",
            mode(camera.distortion_initialization_mode),
        )?;
    }

    if let Some(distortion) = &camera.distortion {
        let target = format!("{path}/distortion");
        let mut prim = define(stage, target.as_str(), "AvDistortion")?;
        prim.token("av:modelType", distortion.kind)?;
        prim.flag("av:locked", distortion.locked)?;
        let params = Value::DoubleVec(distortion.params.clone());
        prim.set("av:parameters", "double[]", params)?;
        Prim {
            data: stage,
            path: path.clone(),
        }
        .relate("av:distortion", &target)?;
    }
    if let Some(undistortion) = &camera.undistortion {
        let target = format!("{path}/undistortion");
        let mut prim = define(stage, target.as_str(), "AvUndistortion")?;
        prim.token("av:modelType", undistortion.kind)?;
        prim.flag("av:locked", undistortion.locked)?;
        prim.flag("av:desqueezed", undistortion.is_desqueezed())?;
        prim.double("av:pixelAspectRatio", undistortion.pixel_aspect_ratio())?;
        prim.double("av:diagonal", undistortion.diagonal)?;
        let (width, height) = undistortion.size();
        prim.double2("av:size", Vector2::new(f64::from(width), f64::from(height)))?;
        prim.double2("av:offset", undistortion.offset)?;
        let params = Value::DoubleVec(undistortion.params.clone());
        prim.set("av:parameters", "double[]", params)?;
        Prim { data: stage, path }.relate("av:undistortion", &target)?;
    }
    Ok(())
}

fn extrinsics(stage: &mut sdf::Data, data: &SfmData) -> Authored {
    for (&id, pose) in &data.poses {
        let mut prim = define(stage, child("/SfM/Poses", "pose", id), "AvPose")?;
        prim.uint("av:id", id)?;
        let matrix = Value::Matrix4d(pose_matrix(&pose.pose));
        prim.set("av:worldFromCamera", "matrix4d", matrix)?;
        prim.flag("av:locked", pose.locked)?;
        prim.flag("av:rotationOnly", pose.rotation_only)?;
        prim.flag("av:removable", pose.removable)?;
        let uncertainty = Value::FloatVec(pose.uncertainty.map(|u| u as f32).to_vec());
        prim.set("av:uncertainty", "float[]", uncertainty)?;
    }
    for (&id, rig) in &data.rigs {
        let path = child("/SfM/Rigs", "rig", id);
        define(stage, path.as_str(), "AvRig")?.uint("av:id", id)?;
        for (sub_id, sub_pose) in (0u32..).zip(&rig.sub_poses) {
            let mut prim = define(stage, child(&path, "subPose", sub_id), "AvRigSubPose")?;
            prim.uint("av:id", sub_id)?;
            prim.uchar("av:status", ordinal(SubPoseStatus::ALL, &sub_pose.status))?;
            let matrix = Value::Matrix4d(pose_matrix(&sub_pose.pose));
            prim.set("av:transform", "matrix4d", matrix)?;
        }
        let ids = (0u32..).take(rig.sub_poses.len()).collect();
        Prim { data: stage, path }.uints("av:subPoseIds", ids)?;
    }
    for (id, prior) in (0u32..).zip(&data.rotation_priors) {
        let path = child("/SfM/RotationPriors", "rotationPrior", id);
        let mut prim = define(stage, path, "AvRotationPrior")?;
        prim.uint("av:id", id)?;
        prim.uint("av:viewFirst", prior.first)?;
        prim.uint("av:viewSecond", prior.second)?;
        let matrix = Value::Matrix3d(rotation_matrix(&prior.second_from_first));
        prim.set("av:secondRFirst", "matrix3d", matrix)?;
    }
    Ok(())
}

/// The cameras as USD's own, for other tools. Upstream never reads them back.
fn cameras(stage: &mut sdf::Data, data: &SfmData) -> Authored {
    define(stage, "/Cameras", "Scope")?;
    for view in data.views.values() {
        let Some((camera, pose)) = data.camera(view) else {
            continue;
        };
        let mut prim = define(stage, child("/Cameras", "camera", view.id), "Camera")?;
        let matrix = Value::Matrix4d(pose_matrix(&pose));
        prim.set_builtin("xformOp:transform", "matrix4d", matrix)?;
        let order = Value::TokenVec(vec!["xformOp:transform".into()]);
        prim.property(
            "xformOpOrder",
            "token[]",
            order,
            Variability::Uniform,
            false,
        )?;
        prim.relate("av:view", &child("/SfM/Views", "view", view.id))?;
        if camera.width == 0 || camera.height == 0 {
            continue;
        }
        prim.set_builtin("projection", "token", Value::token("perspective"))?;
        let sensor = |size: f64, default: f64| if size <= 0.0 { default } else { size };
        let sensor_width = sensor(camera.sensor_width, 36.0);
        let sensor_height = sensor(camera.sensor_height, 24.0);
        let (width, height) = (f64::from(camera.width), f64::from(camera.height));
        let mut float =
            |name: &str, value: f64| prim.set_builtin(name, "float", Value::Float(value as f32));
        float("focalLength", camera.scale.x * sensor_width / width)?;
        float("horizontalAperture", sensor_width)?;
        float("verticalAperture", sensor_height)?;
        float(
            "horizontalApertureOffset",
            camera.offset.x * sensor_width / width,
        )?;
        float(
            "verticalApertureOffset",
            -camera.offset.y * sensor_height / height,
        )?;
        let range = gf::Vec2f { x: 0.1, y: 1.0e6 };
        prim.set_builtin("clippingRange", "float2", Value::Vec2f(range))?;
    }
    Ok(())
}

fn constraints(stage: &mut sdf::Data, data: &SfmData) -> Authored {
    let scope = "/SfM/Constraints2D";
    let all = (0u32..).zip(&data.constraints_2d);
    let all = all.map(|(id, constraint)| (child(scope, "constraint2D", id), constraint));
    define_all(stage, scope, all, |layer, path, constraint| {
        let mut prim = define(layer, path, "AvConstraint2D")?;
        prim.uchar("av:descType", constraint.describer.code())?;
        prim.uint("av:viewFirst", constraint.first_view)?;
        prim.uint("av:viewSecond", constraint.second_view)?;
        let mut observation = |prefix: &str, observation: &Observation| -> Authored {
            prim.float2(&format!("{prefix}XY"), observation.position)?;
            prim.uint(
                &format!("{prefix}FeatureId"),
                observation.feature.unwrap_or(UNDEFINED_INDEX),
            )?;
            let scale = Value::Half(half(observation.scale));
            prim.set(&format!("{prefix}Scale"), "half", scale)?;
            let depth = Value::Half(half(observation.depth));
            prim.set(&format!("{prefix}Depth"), "half", depth)
        };
        observation("av:observationFirst", &constraint.first)?;
        observation("av:observationSecond", &constraint.second)
    })?;
    let scope = "/SfM/ConstraintPoints";
    let all = data.constraint_points.iter();
    let all = all.map(|(id, point)| (child(scope, "constraintPoint", *id), (id, point)));
    define_all(stage, scope, all, |layer, path, (&id, point)| {
        let mut prim = define(layer, path, "AvConstraintPoint")?;
        prim.uint("av:id", id)?;
        prim.uint("av:landmarkId", point.landmark)?;
        prim.float3("av:normal", point.normal)?;
        prim.float3("av:point", point.position)
    })
}

fn surveys(stage: &mut sdf::Data, data: &SfmData) -> Authored {
    for (&view, points) in &data.survey_points {
        let path = child("/SfM/SurveyPoints", "surveyGroup", view);
        define(stage, path.as_str(), "AvSurveyPointGroup")?.uint("av:id", view)?;
        let all = (0u32..).zip(points);
        let all = all.map(|(id, point)| (child(&path, "surveyPoint", id), (id, point)));
        define_all(stage, &path, all, |layer, path, (id, point)| {
            let mut prim = define(layer, path, "AvSurveyPoint")?;
            prim.uint("av:id", id)?;
            prim.float3("av:point3d", point.position)?;
            prim.float2("av:survey", point.observed)?;
            prim.float2("av:residual", point.residual)
        })?;
    }
    Ok(())
}

/// The landmarks as one set of arrays. The observations of landmark `i` are those from
/// `obsOffsets[i]` to `obsOffsets[i + 1]`; the `view*` arrays index the same by view.
fn landmarks(stage: &mut sdf::Data, data: &SfmData, with_observations: bool) -> Authored {
    let count = data.landmarks.len();
    let (mut ids, mut descriptors, mut flags) = (Vec::new(), Vec::new(), Vec::new());
    let (mut points, mut colors) = (Vec::with_capacity(count), Vec::with_capacity(count));
    let mut references = Vec::with_capacity(count);
    let mut offsets = vec![0u32];
    let (mut views, mut features) = (Vec::new(), Vec::new());
    let (mut positions, mut scales, mut depths) = (Vec::new(), Vec::new(), Vec::new());
    let mut by_view = std::collections::BTreeMap::<IndexT, Vec<(u32, u32)>>::new();

    for (index, (&id, landmark)) in (0u32..).zip(&data.landmarks) {
        ids.push(id);
        let p = landmark.position;
        points.push(vec3f(Vector3::new(p.x, -p.y, -p.z)));
        let [r, g, b] = landmark.color.map(|c| f32::from(c) / 255.0);
        colors.push(gf::Vec3f { x: r, y: g, z: b });
        descriptors.push(landmark.describer.code());
        let robust = if landmark.parallax_robust {
            PARALLAX_ROBUST
        } else {
            0
        };
        flags.push(robust | if landmark.locked { LOCKED } else { 0 });
        references.push(landmark.reference_view.unwrap_or(UNDEFINED_INDEX));

        for (&view, observation) in landmark.observations.iter().filter(|_| with_observations) {
            by_view
                .entry(view)
                .or_default()
                .push((index, views.len() as u32));
            views.push(view);
            features.push(observation.feature.unwrap_or(UNDEFINED_INDEX));
            positions.push(vec2f(observation.position));
            scales.push(half(observation.scale));
            depths.push(half(observation.depth));
        }
        offsets.push(views.len() as u32);
    }

    let mut view_ids = Vec::new();
    let mut view_offsets = vec![0u32];
    let (mut view_landmarks, mut view_observations) = (Vec::new(), Vec::new());
    for (view, entries) in by_view {
        view_ids.push(view);
        for (landmark, observation) in entries {
            view_landmarks.push(landmark);
            view_observations.push(observation);
        }
        view_offsets.push(view_observations.len() as u32);
    }

    let mut prim = define(stage, "/SfM/Landmarks", "Points")?;
    prim.set_builtin("points", "point3f[]", Value::Vec3fVec(points))?;
    let color_path = format!("{}.primvars:displayColor", prim.path);
    prim.set_builtin(
        "primvars:displayColor",
        "color3f[]",
        Value::Vec3fVec(colors),
    )?;
    prim.field(&color_path, "interpolation", Value::token("vertex"))?;
    prim.uints("av:ids", ids)?;
    prim.set("av:descType", "uchar[]", Value::UcharVec(descriptors))?;
    prim.set("av:flags", "uchar[]", Value::UcharVec(flags))?;
    prim.uints("av:referenceViewId", references)?;
    prim.uints("av:obsOffsets", offsets)?;
    prim.uints("av:obsViewId", views)?;
    prim.uints("av:obsFeatureId", features)?;
    prim.set("av:obsXY", "float2[]", Value::Vec2fVec(positions))?;
    prim.set("av:obsScale", "half[]", Value::HalfVec(scales))?;
    prim.set("av:obsDepth", "half[]", Value::HalfVec(depths))?;
    prim.uints("av:viewIds", view_ids)?;
    prim.uints("av:viewObsOffsets", view_offsets)?;
    prim.uints("av:viewObsLandmarkIndex", view_landmarks)?;
    prim.uints("av:viewObsIndex", view_observations)
}

const SCOPES: [(&str, &str); 11] = [
    ("av:views", "Views"),
    ("av:viewImageInfos", "ViewImageInfos"),
    ("av:intrinsics", "Intrinsics"),
    ("av:poses", "Poses"),
    ("av:rigs", "Rigs"),
    ("av:ancestors", "Ancestors"),
    ("av:imageGroups", "ImageGroups"),
    ("av:constraints2d", "Constraints2D"),
    ("av:constraintPoints", "ConstraintPoints"),
    ("av:rotationPriors", "RotationPriors"),
    ("av:surveyPoints", "SurveyPoints"),
];

fn folder_names(all: &[std::path::PathBuf], base: &Path) -> Vec<String> {
    all.iter()
        .map(|folder| folders::relative_to(folder, base).display().to_string())
        .collect()
}

/// The layers for a scene that will be stored in the directory `base`, with its landmarks, if
/// written, in the file `payload_name` next to it.
pub fn layers(
    data: &SfmData,
    parts: Parts,
    base: &Path,
    payload_name: &str,
) -> Result<Layers, sdf::AuthoringError> {
    let mut main = sdf::Data::new();
    let stage = &mut main;

    let mut root = define(stage, "/SfM", "AvSfMData")?;
    root.field("/", "defaultPrim", Value::token("SfM"))?;
    let version = gf::Vec3i {
        x: VERSION.major as i32,
        y: VERSION.minor as i32,
        z: VERSION.revision as i32,
    };
    root.set("av:version", "int3", Value::Vec3i(version))?;
    root.strings(
        "av:featuresFolders",
        folder_names(&data.features_folders, base),
    )?;
    root.strings(
        "av:matchesFolders",
        folder_names(&data.matches_folders, base),
    )?;
    for (relationship, scope) in SCOPES {
        root.relate(relationship, &format!("/SfM/{scope}"))?;
    }
    root.relate("av:landmarks", "/SfM/Landmarks")?;
    for (_, scope) in SCOPES {
        define(stage, format!("/SfM/{scope}"), "Scope")?;
    }

    if parts.views {
        views(stage, data)?;
    }
    if parts.ancestors {
        for (&id, image) in &data.ancestors {
            let path = child("/SfM/Ancestors", "ancestorImageInfo", id);
            image_info(&mut define(stage, path, "AvImageInfo")?, id, image)?;
        }
    }
    if parts.extrinsics {
        extrinsics(stage, data)?;
    }
    if parts.intrinsics {
        for (&id, camera) in &data.intrinsics {
            intrinsic(stage, id, camera)?;
        }
    }
    if parts.constraints {
        constraints(stage, data)?;
    }
    if parts.surveys {
        surveys(stage, data)?;
    }

    let mut payload = None;
    let mut points = define(stage, "/SfM/Landmarks", "Points")?;
    if parts.structure {
        let target = sdf::Payload {
            asset_path: payload_name.to_owned(),
            prim_path: sdf::Path::new("/SfM/Landmarks").map_err(sdf::AuthoringError::from)?,
            ..Default::default()
        };
        let list = sdf::PayloadListOp::prepended([target]);
        points.field("/SfM/Landmarks", "payload", Value::PayloadListOp(list))?;

        let mut layer = sdf::Data::new();
        define(&mut layer, "/SfM", "")?;
        landmarks(&mut layer, data, parts.observations)?;
        payload = Some(layer);
    }

    if parts.views && parts.extrinsics && parts.intrinsics {
        cameras(stage, data)?;
    }
    Ok(Layers { main, payload })
}
