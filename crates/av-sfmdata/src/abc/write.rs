//! SfMData to an Alembic archive.

use std::collections::BTreeMap;
use std::path::Path;

use av_alembic::{
    Archive, CameraSample, Matrix44, MetaData, Object, Property, camera_object, points_object,
    set_visible, xform_container, xform_object,
};
use av_camera::{Intrinsic, Projection};
use av_core::IndexT;
use nalgebra::{Matrix4, Vector3};

use super::{ALICEVISION_VERSION, MAX_ID, VERSION};
use crate::{CameraPose, Error, ImageInfo, Parts, Pose, SfmData, SubPoseStatus, View, folders};

/// The camera or xform matrix: AliceVision's pose in computer vision's axes, turned to the
/// graphics convention and inverted, in Imath's layout (the transpose).
fn pose_matrix(pose: &Pose) -> Matrix44 {
    let mut t = Matrix4::identity();
    t.fixed_view_mut::<3, 3>(0, 0).copy_from(&pose.rotation);
    t.fixed_view_mut::<3, 1>(0, 3)
        .copy_from(&(-(pose.rotation * pose.center)));
    let m = Matrix4::from_diagonal(&nalgebra::Vector4::new(1.0, -1.0, -1.0, 1.0));
    // Singular only for a broken pose; the identity is as good an answer then.
    let t2 = (m * t * m).try_inverse().unwrap_or_else(Matrix4::identity);
    let mut out = [[0.0; 4]; 4];
    for (j, row) in out.iter_mut().enumerate() {
        for (i, value) in row.iter_mut().enumerate() {
            *value = t2[(i, j)];
        }
    }
    out
}

fn strings(map: &BTreeMap<String, String>) -> Vec<String> {
    map.iter()
        .flat_map(|(k, v)| [k.clone(), v.clone()])
        .collect()
}

/// What `addCamera` gets: a view, and the pose and the intrinsic that it has to write.
struct CameraInput<'a> {
    name: &'a str,
    view: &'a View,
    pose: Option<&'a CameraPose>,
    intrinsic: Option<&'a Intrinsic>,
    group: Option<&'a crate::ImageGroupKind>,
}

/// The lens of a camera in Alembic's terms. As upstream does, in single precision.
fn camera_sample(camera: &Intrinsic) -> CameraSample {
    let width = camera.width as f32;
    let height = camera.height as f32;
    let sensor_width = camera.sensor_width as f32;
    let sensor_width_pix = width.max(height);
    let focal_x = camera.scale.x as f32;
    let focal_y = camera.scale.y as f32;
    let focal_length_mm = sensor_width * focal_x / sensor_width_pix;
    let squeeze = focal_x / focal_y;
    let pix_to_mm = sensor_width / sensor_width_pix;
    // The origin is the top left corner for AliceVision and the centre for Alembic, and its
    // vertical axis points up. The values are in centimetres.
    let h_aperture = (0.1 * f64::from(width) * f64::from(pix_to_mm)) as f32;
    let v_aperture = (0.1 * f64::from(height) * f64::from(pix_to_mm)) as f32;
    let offset_x = (0.1 * camera.offset.x * f64::from(pix_to_mm)) as f32;
    let offset_y = (0.1 * (-camera.offset.y) * f64::from(pix_to_mm)) as f32;
    CameraSample {
        focal_length: f64::from(focal_length_mm),
        horizontal_aperture: f64::from(h_aperture),
        vertical_aperture: f64::from(v_aperture),
        lens_squeeze_ratio: f64::from(squeeze),
        horizontal_film_offset: f64::from(offset_x),
        vertical_film_offset: f64::from(offset_y),
        ..CameraSample::default()
    }
}

fn intrinsic_properties(camera: &Intrinsic, props: &mut Vec<Property>) {
    props.push(Property::u32_array(
        "mvg_sensorSizePix",
        &[camera.width, camera.height],
    ));
    props.push(Property::f64_array(
        "mvg_sensorSizeMm",
        &[camera.sensor_width, camera.sensor_height],
    ));
    props.push(Property::string_scalar(
        "mvg_intrinsicType",
        &camera.model().to_string(),
    ));
    props.push(Property::string_scalar(
        "mvg_intrinsicInitializationMode",
        &camera.initialization_mode.to_string(),
    ));
    props.push(Property::f64_scalar(
        "mvg_initialFocalLength",
        camera.initial_focal_length(),
    ));
    props.push(Property::string_scalar(
        "mvg_intrinsicSerialNumber",
        &camera.serial_number,
    ));
    props.push(Property::bool_scalar("mvg_intrinsicLocked", camera.locked));
    props.push(Property::bool_scalar(
        "mvg_intrinsicPixelRatioLocked",
        camera.ratio_locked,
    ));
    props.push(Property::bool_scalar(
        "mvg_intrinsicOffsetLocked",
        camera.offset_locked,
    ));
    props.push(Property::bool_scalar(
        "mvg_intrinsicScaleLocked",
        camera.scale_locked,
    ));
    props.push(Property::string_scalar(
        "mvg_intrinsicDistortionInitializationMode",
        &camera.distortion_initialization_mode.to_string(),
    ));
    props.push(Property::f64_array(
        "mvg_intrinsicParams",
        &[
            camera.scale.x,
            camera.scale.y,
            camera.offset.x,
            camera.offset.y,
        ],
    ));
    if let Some(distortion) = &camera.distortion {
        props.push(Property::f64_array(
            "mvg_distortionParams",
            &distortion.params,
        ));
        props.push(Property::bool_scalar(
            "mvg_distortionLocked",
            distortion.locked,
        ));
    }
    if let Some(undistortion) = &camera.undistortion {
        props.push(Property::f64_array(
            "mvg_undistortionParams",
            &undistortion.params,
        ));
        props.push(Property::f64_scalar(
            "mvg_undistortionOffsetX",
            undistortion.offset.x,
        ));
        props.push(Property::f64_scalar(
            "mvg_undistortionOffsetY",
            undistortion.offset.y,
        ));
        props.push(Property::f64_scalar(
            "mvg_undistortionDiagonal",
            undistortion.diagonal,
        ));
        props.push(Property::f64_scalar(
            "mvg_undistortionPixelAspectRatio",
            undistortion.pixel_aspect_ratio(),
        ));
        props.push(Property::bool_scalar(
            "mvg_undistortionDesqueezed",
            undistortion.is_desqueezed(),
        ));
        props.push(Property::bool_scalar(
            "mvg_undistortionLocked",
            undistortion.locked,
        ));
    }
    props.push(Property::string_scalar(
        "mvg_distortionType",
        &camera
            .distortion
            .as_ref()
            .map_or("none".to_string(), |d| d.kind.to_string()),
    ));
    props.push(Property::string_scalar(
        "mvg_undistortionType",
        &camera
            .undistortion
            .as_ref()
            .map_or("none".to_string(), |u| u.kind.to_string()),
    ));
    if let Projection::Equidistant(circle) = &camera.projection {
        props.push(Property::f64_scalar(
            "mvg_fisheyeCircleCenterX",
            circle.center.x,
        ));
        props.push(Property::f64_scalar(
            "mvg_fisheyeCircleCenterY",
            circle.center.y,
        ));
        props.push(Property::f64_scalar(
            "mvg_fisheyeCircleRadius",
            circle.radius,
        ));
    }
}

/// An xform with a camera in it, for one view.
fn camera(input: &CameraInput<'_>) -> Object {
    let view = input.view;
    let label = format!(
        "camxform_{:05}_{}_{}_{}",
        view.resection.unwrap_or(MAX_ID),
        view.pose.unwrap_or(MAX_ID),
        input.name,
        view.id
    );
    let mut props: Vec<Property> = Vec::new();
    let matrix = input.pose.map(|p| pose_matrix(&p.pose));
    if let Some(pose) = input.pose {
        props.push(Property::bool_scalar("mvg_poseLocked", pose.locked));
        props.push(Property::bool_scalar(
            "mvg_rotationOnly",
            pose.rotation_only,
        ));
        props.push(Property::bool_scalar("mvg_removable", pose.removable));
    }
    if !view.image.path.is_empty() {
        props.push(Property::string_scalar("mvg_imagePath", &view.image.path));
    }
    props.push(Property::u32_scalar("mvg_viewId", view.id));
    props.push(Property::u32_scalar(
        "mvg_poseId",
        view.pose.unwrap_or(MAX_ID),
    ));
    props.push(Property::u32_scalar(
        "mvg_intrinsicId",
        view.intrinsic.unwrap_or(MAX_ID),
    ));
    props.push(Property::u32_scalar(
        "mvg_resectionId",
        view.resection.unwrap_or(MAX_ID),
    ));
    if let Some(member) = view.rig {
        props.push(Property::u32_scalar("mvg_rigId", member.rig));
        props.push(Property::u32_scalar("mvg_subPoseId", member.sub_pose));
    }
    if let Some(frame) = view.frame {
        props.push(Property::u32_scalar("mvg_frameId", frame));
    }
    if let Some(group) = view.image_group {
        props.push(Property::u32_scalar("mvg_imageGroupId", group));
    }
    if let Some(group) = input.group {
        props.push(Property::string_scalar(
            "mvg_imageGroupType",
            &group.to_string(),
        ));
    }
    if !view.is_pose_independent() {
        props.push(Property::bool_scalar("mvg_poseIndependant", false));
    }
    props.push(Property::string_array(
        "mvg_metadata",
        &strings(&view.image.metadata),
    ));
    props.push(Property::u32_array("mvg_ancestorsParams", &view.ancestors));

    let mut sample = None;
    if let Some(intrinsic) = input.intrinsic {
        intrinsic_properties(intrinsic, &mut props);
        sample = Some(camera_sample(intrinsic));
    }

    let mut xform = xform_object(&label, matrix.as_ref());
    let camera = camera_object(
        &format!("camera_{label}"),
        &sample
            .map(|s| vec![s])
            .unwrap_or_else(|| vec![CameraSample::default()]),
        0,
        props,
    );
    xform.children.push(camera);
    if input.pose.is_none() || input.intrinsic.is_none() {
        set_visible(&mut xform, false);
    }
    xform
}

fn name_of(view: &View) -> String {
    Path::new(&view.image.path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn point_cloud(data: &SfmData, with_visibility: bool) -> Object {
    let mut positions = Vec::with_capacity(data.landmarks.len());
    let mut colors = Vec::with_capacity(data.landmarks.len());
    let mut describers = Vec::new();
    let mut robust = Vec::new();
    let mut locked = Vec::new();
    let mut references = Vec::new();
    for landmark in data.landmarks.values() {
        let p = landmark.position;
        positions.push([p.x as f32, (-p.y) as f32, (-p.z) as f32]);
        colors.push(landmark.color.map(|c| f32::from(c) / 255.0));
        describers.push(u32::from(landmark.describer.code()));
        robust.push(landmark.parallax_robust);
        locked.push(landmark.locked);
        references.push(landmark.reference_view.unwrap_or(MAX_ID));
    }
    // Upstream numbers the points from 0 here and loses the identifiers; they are kept.
    let ids: Vec<u64> = data.landmarks.keys().map(|&id| u64::from(id)).collect();
    let mut props = vec![
        Property::u32_array("mvg_describerType", &describers),
        Property::bool_array("mvg_isParallaxRobust", &robust),
        Property::bool_array("mvg_isLocked", &locked),
        Property::u32_array("mvg_referenceViewIndices", &references),
    ];
    if with_visibility {
        let sizes: Vec<u32> = data
            .landmarks
            .values()
            .map(|l| l.observations.len() as u32)
            .collect();
        let mut views = Vec::new();
        let (mut features, mut positions_2d, mut scales, mut depths) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for landmark in data.landmarks.values() {
            for (view, observation) in &landmark.observations {
                views.push(*view);
                features.push(observation.feature.unwrap_or(MAX_ID));
                positions_2d.push(observation.position.x as f32);
                positions_2d.push(observation.position.y as f32);
                scales.push(observation.scale as f32);
                depths.push(observation.depth as f32);
            }
        }
        props.push(Property::u32_array("mvg_visibilitySize", &sizes));
        props.push(Property::u32_array("mvg_visibilityViewId", &views));
        props.push(Property::u32_array("mvg_visibilityFeatId", &features));
        props.push(Property::f32_array("mvg_visibilityFeatPos", &positions_2d));
        props.push(Property::f32_array("mvg_visibilityFeatScale", &scales));
        props.push(Property::f32_array("mvg_visibilityFeatDepth", &depths));
    }
    points_object("particleShape1", &positions, &ids, Some(&colors), props)
}

fn surveys(data: &SfmData) -> Object {
    let mut positions = Vec::new();
    let mut ids = Vec::new();
    let mut numbers = Vec::new();
    for (view, points) in &data.survey_points {
        for point in points {
            let p: Vector3<f64> = point.position;
            positions.push([p.x as f32, (-p.y) as f32, (-p.z) as f32]);
            ids.push(*view);
            numbers.extend([
                p.x,
                p.y,
                p.z,
                point.observed.x,
                point.observed.y,
                point.residual.x,
                point.residual.y,
            ]);
        }
    }
    let point_ids: Vec<u64> = (0..positions.len() as u64).collect();
    points_object(
        "surveys",
        &positions,
        &point_ids,
        None,
        vec![
            Property::u32_array("mvg_surveyIds", &ids),
            Property::f64_array("mvg_surveyData", &numbers),
        ],
    )
}

fn ancestor(id: IndexT, image: &ImageInfo) -> Object {
    let label = format!("ancestorxform_{id}");
    let mut xform = xform_container(&label);
    let props = vec![
        Property::string_scalar("mvg_ancestorImagePath", &image.path),
        Property::u32_scalar("mvg_ancestorImageWidth", image.width as u32),
        Property::u32_scalar("mvg_ancestorImageHeight", image.height as u32),
        Property::string_array("mvg_ancestorImageRawMetadata", &strings(&image.metadata)),
    ];
    let sample = CameraSample {
        focal_length: -1.0,
        ..CameraSample::default()
    };
    xform.children.push(camera_object(
        &format!("camera_{label}"),
        &[sample],
        0,
        props,
    ));
    xform
}

/// The scene as an archive; `base` is the folder of the file, which folders are relative to.
pub fn archive(data: &SfmData, parts: Parts, base: &Path) -> Archive {
    let mut cameras = xform_container("mvgCameras");
    let mut undefined = xform_container("mvgCamerasUndefined");
    set_visible(&mut undefined, false);
    let mut cloud = xform_container("mvgCloud");
    let mut point_cloud_group = xform_container("mvgPointCloud");
    let mut survey_group = xform_container("mvgSurveys");
    let mut ancestors = xform_container("mvgAncestors");

    let mut root = xform_container("mvgRoot");
    let relative = |folders: &[std::path::PathBuf]| -> Vec<String> {
        folders
            .iter()
            .map(|f| folders::relative_to(f, base).to_string_lossy().into_owned())
            .collect()
    };
    root.properties.push(Property::u32_array(
        "mvg_ABC_version",
        &[VERSION.major, VERSION.minor, VERSION.revision],
    ));
    root.properties.push(Property::u32_array(
        "mvg_aliceVision_version",
        &ALICEVISION_VERSION,
    ));
    root.properties.push(Property::string_array(
        "mvg_featuresFolders",
        &relative(&data.features_folders),
    ));
    root.properties.push(Property::string_array(
        "mvg_matchesFolders",
        &relative(&data.matches_folders),
    ));

    if parts.structure && !data.landmarks.is_empty() {
        point_cloud_group
            .children
            .push(point_cloud(data, parts.observations));
    }
    if parts.surveys {
        survey_group.children.push(surveys(data));
    }

    if parts.views || parts.extrinsics {
        // The views of a rig that move with it, by rig and pose.
        let mut rigs: BTreeMap<IndexT, BTreeMap<IndexT, Vec<IndexT>>> = BTreeMap::new();
        for view in data.views.values() {
            if view.rig.is_some() && !view.is_pose_independent() {
                if let (Some(member), pose) = (view.rig, view.pose.unwrap_or(MAX_ID)) {
                    rigs.entry(member.rig)
                        .or_default()
                        .entry(pose)
                        .or_default()
                        .push(view.id);
                }
                continue;
            }
            let pose = if parts.extrinsics {
                view.pose.and_then(|p| data.poses.get(&p))
            } else {
                None
            };
            let intrinsic = if parts.intrinsics {
                view.intrinsic.and_then(|i| data.intrinsics.get(&i))
            } else {
                None
            };
            let group = view.image_group.and_then(|g| data.image_groups.get(&g));
            let name = name_of(view);
            let object = camera(&CameraInput {
                name: &name,
                view,
                pose,
                intrinsic,
                group,
            });
            if data.is_pose_and_intrinsic_defined(view) && parts.extrinsics {
                cameras.children.push(object);
            } else {
                undefined.children.push(object);
            }
        }
        for (rig_id, poses) in &rigs {
            for view_ids in poses.values() {
                rig(data, parts, *rig_id, view_ids, &mut cameras, &mut undefined);
            }
        }
    }

    if parts.ancestors {
        for (id, image) in &data.ancestors {
            ancestors.children.push(ancestor(*id, image));
        }
    }

    cloud.children.push(point_cloud_group);
    cloud.children.push(survey_group);
    root.children.extend([cameras, undefined, cloud, ancestors]);

    let mut archive = Archive {
        metadata: MetaData::new().with("_ai_AlembicVersion", "alicevision-rs (Ogawa)"),
        ..Archive::default()
    };
    archive.top.metadata = archive.metadata.clone();
    archive.top.children.push(root);
    archive
}

/// One rig at one pose: an xform for the rig and a camera for each view.
fn rig(
    data: &SfmData,
    parts: Parts,
    rig_id: IndexT,
    view_ids: &[IndexT],
    reconstructed: &mut Object,
    unreconstructed: &mut Object,
) {
    let Some(rig) = data.rigs.get(&rig_id) else {
        return;
    };
    let first = &data.views[&view_ids[0]];
    let rig_pose_id = first.pose.unwrap_or(MAX_ID);
    let rig_pose = data.poses.get(&rig_pose_id);
    let matrix = rig_pose.map(|p| pose_matrix(&p.pose));
    let label = format!("rigxform_{rig_id:05}_{rig_pose_id}");

    // Two rig xforms may exist: one for the cameras that have a pose, one for the others.
    let mut made: [Option<Object>; 2] = [None, None];
    for &view_id in view_ids {
        let view = &data.views[&view_id];
        let member = view.rig.expect("a rig view");
        let sub_pose = rig.sub_poses.get(member.sub_pose as usize);
        let is_reconstructed = sub_pose.is_some_and(|s| s.status != SubPoseStatus::Uninitialized);
        let name = name_of(view);
        let intrinsic = if parts.intrinsics {
            view.intrinsic.and_then(|i| data.intrinsics.get(&i))
        } else {
            None
        };
        let pose = match sub_pose {
            Some(s) if is_reconstructed && parts.extrinsics => Some(CameraPose {
                pose: s.pose.clone(),
                locked: false,
                rotation_only: false,
                removable: true,
                uncertainty: [0.0; 6],
            }),
            _ => None,
        };
        let slot = &mut made[usize::from(is_reconstructed)];
        let object = slot.get_or_insert_with(|| {
            let mut object = xform_object(&label, matrix.as_ref());
            // The user properties of an xform are in its schema compound.
            let props = vec![
                Property::u32_scalar("mvg_rigId", rig_id),
                Property::u32_scalar("mvg_poseId", rig_pose_id),
                Property::u16_scalar("mvg_nbSubPoses", rig.sub_poses.len() as u16),
                Property::bool_scalar("mvg_rigPoseLocked", rig_pose.is_some_and(|p| p.locked)),
            ];
            if let Some(schema) = object.properties.first_mut()
                && let av_alembic::Body::Compound(children) = &mut schema.body
            {
                children.push(Property::compound(
                    ".userProperties",
                    MetaData::new(),
                    props,
                ));
            }
            object
        });
        let camera = camera(&CameraInput {
            name: &name,
            view,
            pose: pose.as_ref(),
            intrinsic,
            group: None,
        });
        object.children.push(camera);
    }
    let [unreconstructed_rig, reconstructed_rig] = made;
    if let Some(object) = reconstructed_rig {
        reconstructed.children.push(object);
    }
    if let Some(object) = unreconstructed_rig {
        unreconstructed.children.push(object);
    }
}

pub fn write(data: &SfmData, parts: Parts, path: &Path, base: &Path) -> Result<(), Error> {
    let archive = archive(data, parts, base);
    av_alembic::write(&archive, path).map_err(|e| Error::Alembic(e.to_string()))
}

/// A frame of an animated camera.
pub enum Frame<'a> {
    Key(Keyframe<'a>),
    /// A frame without a view: the camera stays where it was.
    Jump,
}

pub struct Keyframe<'a> {
    pub pose: Pose,
    pub intrinsic: &'a Intrinsic,
    pub image_path: String,
    pub view: IndexT,
    pub intrinsic_id: IndexT,
}

/// A camera that moves, one sample for each frame from `start_frame` on.
pub struct AnimatedCamera<'a> {
    pub name: String,
    pub start_frame: usize,
    pub frame_rate: f64,
    pub frames: Vec<Frame<'a>>,
}

/// The lens of a keyframe. Unlike a still camera's, the film offset is the motion of the
/// image: it has the opposite sign.
fn keyframe_sample(camera: &Intrinsic) -> CameraSample {
    let still = camera_sample(camera);
    let width = camera.width as f32;
    let height = camera.height as f32;
    let sensor_width = camera.sensor_width as f32;
    let pix_to_mm = sensor_width / width.max(height);
    CameraSample {
        horizontal_film_offset: f64::from((-0.1 * camera.offset.x * f64::from(pix_to_mm)) as f32),
        vertical_film_offset: f64::from((-0.1 * (-camera.offset.y) * f64::from(pix_to_mm)) as f32),
        ..still
    }
}

fn animated_camera(camera: &AnimatedCamera<'_>, time_sampling: u32) -> Object {
    use av_alembic::{DataType, Pod, Sample, xform_object_animated};

    let default_intrinsic = Intrinsic::new(av_camera::CameraModel::Pinhole, None, None, 1, 1);

    #[derive(Default)]
    struct Columns {
        matrices: Vec<Option<Matrix44>>,
        lenses: Vec<CameraSample>,
        pixels: Vec<Sample>,
        paths: Vec<Sample>,
        views: Vec<Sample>,
        intrinsic_ids: Vec<Sample>,
        types: Vec<Sample>,
        params: Vec<Sample>,
    }
    impl Columns {
        fn add(&mut self, key: &Keyframe<'_>) {
            self.matrices.push(Some(pose_matrix(&key.pose)));
            self.lenses.push(keyframe_sample(key.intrinsic));
            let c = key.intrinsic;
            let bytes = |values: &[f64]| values.iter().flat_map(|v| v.to_le_bytes()).collect();
            self.pixels.push(Sample::from_bytes(
                [c.width, c.height]
                    .iter()
                    .flat_map(|v| v.to_le_bytes())
                    .collect(),
            ));
            self.paths.push(Sample::from_strings(&[&key.image_path]));
            self.views
                .push(Sample::from_bytes(key.view.to_le_bytes().to_vec()));
            self.intrinsic_ids
                .push(Sample::from_bytes(key.intrinsic_id.to_le_bytes().to_vec()));
            self.types
                .push(Sample::from_strings(&[c.model().to_string()]));
            self.params.push(Sample::from_bytes(bytes(&[
                c.scale.x, c.scale.y, c.offset.x, c.offset.y,
            ])));
        }
    }

    let mut columns = Columns::default();
    for (index, frame) in camera.frames.iter().enumerate() {
        match frame {
            Frame::Key(key) => columns.add(key),
            // Before the first keyframe there is nothing to repeat: a default one is made.
            Frame::Jump if columns.matrices.is_empty() => columns.add(&Keyframe {
                pose: Pose::default(),
                intrinsic: &default_intrinsic,
                image_path: (camera.start_frame + index).to_string(),
                view: 0,
                intrinsic_id: 0,
            }),
            Frame::Jump => {
                let matrix = *columns.matrices.last().expect("not empty");
                let lens = *columns.lenses.last().expect("not empty");
                columns.matrices.push(matrix);
                columns.lenses.push(lens);
            }
        }
    }
    let Columns {
        matrices,
        lenses,
        pixels,
        paths,
        views,
        intrinsic_ids,
        types,
        params,
    } = columns;

    let mut xform = xform_object_animated(
        &format!("animxform_{}", camera.name),
        &matrices,
        time_sampling,
    );
    let user = |name: &str, data_type: DataType, array: bool, samples: Vec<Sample>| {
        if array {
            Property::array(name, data_type, time_sampling, samples)
        } else {
            Property::scalar(name, data_type, time_sampling, samples)
        }
    };
    let user_properties = vec![
        user(
            "mvg_sensorSizePix",
            DataType::new(Pod::U32, 1),
            true,
            pixels,
        ),
        user("mvg_imagePath", DataType::new(Pod::String, 1), false, paths),
        user("mvg_viewId", DataType::new(Pod::U32, 1), false, views),
        user(
            "mvg_intrinsicId",
            DataType::new(Pod::U32, 1),
            false,
            intrinsic_ids,
        ),
        user(
            "mvg_intrinsicType",
            DataType::new(Pod::String, 1),
            false,
            types,
        ),
        user(
            "mvg_intrinsicParams",
            DataType::new(Pod::F64, 1),
            true,
            params,
        ),
    ];
    xform.children.push(camera_object(
        &format!("animcam_{}", camera.name),
        &lenses,
        time_sampling,
        user_properties,
    ));
    xform
}

/// An archive with animated cameras, and the landmarks if they are given.
pub fn animated_archive(cameras: &[AnimatedCamera<'_>], landmarks: Option<&SfmData>) -> Archive {
    let mut archive = Archive::default();
    let mut camera_group = xform_container("mvgCameras");
    for camera in cameras {
        // One keyframe for every frame.
        let sampling = av_alembic::TimeSampling::uniform(
            1.0 / camera.frame_rate,
            camera.start_frame as f64 / camera.frame_rate,
        );
        let index = archive.add_time_sampling(sampling);
        camera_group.children.push(animated_camera(camera, index));
    }
    let mut undefined = xform_container("mvgCamerasUndefined");
    set_visible(&mut undefined, false);
    let mut cloud = xform_container("mvgCloud");
    let mut points = xform_container("mvgPointCloud");
    if let Some(data) = landmarks
        && !data.landmarks.is_empty()
    {
        points.children.push(point_cloud(data, false));
    }
    cloud.children.push(points);
    cloud.children.push(xform_container("mvgSurveys"));

    let mut root = xform_container("mvgRoot");
    root.properties.push(Property::u32_array(
        "mvg_ABC_version",
        &[VERSION.major, VERSION.minor, VERSION.revision],
    ));
    root.properties.push(Property::u32_array(
        "mvg_aliceVision_version",
        &ALICEVISION_VERSION,
    ));
    root.children.extend([
        camera_group,
        undefined,
        cloud,
        xform_container("mvgAncestors"),
    ]);
    archive.metadata = MetaData::new().with("_ai_AlembicVersion", "alicevision-rs (Ogawa)");
    archive.top.metadata = archive.metadata.clone();
    archive.top.children.push(root);
    archive
}

/// Writes animated cameras to `path`.
pub fn write_animated(
    cameras: &[AnimatedCamera<'_>],
    landmarks: Option<&SfmData>,
    path: &Path,
) -> Result<(), Error> {
    let archive = animated_archive(cameras, landmarks);
    av_alembic::write(&archive, path).map_err(|e| Error::Alembic(e.to_string()))
}
