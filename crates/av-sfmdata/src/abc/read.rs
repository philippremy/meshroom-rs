//! An Alembic archive to SfMData, as upstream's `AlembicImporter` does it, with the same
//! tolerance for what Maya writes: arrays for scalars and signed for unsigned integers.

use std::collections::BTreeMap;
use std::path::Path;

use av_alembic::{
    Matrix44, Object, Property, camera_samples, schema_compound, user_properties, xform_matrices,
};
use av_camera::{CameraModel, DistortionKind, FocalAxis, Intrinsic, Projection, UndistortionKind};
use av_core::{IndexT, UNDEFINED_INDEX, Version};
use av_features::DescriberType;
use nalgebra::{Matrix3, Matrix4, Vector2, Vector3};

use super::VERSION;
use crate::json::legacy_models;
use crate::{
    CameraPose, Error, ImageInfo, Landmark, Observation, Parts, Pose, Rig, RigMember, SfmData,
    SubPose, SubPoseStatus, SurveyPoint, View, folders,
};

fn invalid(message: impl Into<String>) -> Error {
    Error::Alembic(message.into())
}

fn index(value: u32) -> Option<IndexT> {
    (value != UNDEFINED_INDEX).then_some(value)
}

/// The user properties of an object's schema compound.
struct Props<'a>(Option<&'a Property>);

impl<'a> Props<'a> {
    fn of(object: &'a Object) -> Self {
        Self(schema_compound(object).and_then(user_properties))
    }

    fn get(&self, name: &str) -> Option<&'a Property> {
        self.0?.find(name)
    }

    fn uint(&self, name: &str, frame: usize) -> Option<u32> {
        self.get(name)?.first_u32(frame)
    }

    fn index(&self, name: &str, frame: usize) -> Option<IndexT> {
        self.uint(name, frame).and_then(index)
    }

    fn bool(&self, name: &str, frame: usize) -> Option<bool> {
        self.get(name)?.first_bool(frame)
    }

    fn f64(&self, name: &str, frame: usize) -> Option<f64> {
        self.get(name)?.first_f64(frame)
    }

    fn string(&self, name: &str, frame: usize) -> Option<String> {
        self.get(name)?.first_string(frame)
    }

    fn f64s(&self, name: &str, frame: usize) -> Option<Vec<f64>> {
        self.get(name)?.f64s(frame)
    }

    fn u32s(&self, name: &str, frame: usize) -> Option<Vec<u32>> {
        self.get(name)?.u32s(frame)
    }
}

struct Importer<'a> {
    version: Version,
    parts: Parts,
    data: &'a mut SfmData,
}

/// The transform that `matrix` (Imath's) stands for, as a pose.
fn pose_from(matrix: &Matrix44, inverse_of: impl Fn(&Matrix4<f64>) -> Matrix4<f64>) -> Pose {
    let mut t = Matrix4::identity();
    for i in 0..4 {
        for j in 0..4 {
            t[(i, j)] = matrix[j][i];
        }
    }
    let t2 = inverse_of(&t);
    let rotation: Matrix3<f64> = t2.fixed_view::<3, 3>(0, 0).into_owned();
    let translation: Vector3<f64> = t2.fixed_view::<3, 1>(0, 3).into_owned();
    Pose {
        center: -(rotation.transpose() * translation),
        rotation,
    }
}

fn flip() -> Matrix4<f64> {
    Matrix4::from_diagonal(&nalgebra::Vector4::new(1.0, -1.0, -1.0, 1.0))
}

fn invert(m: Matrix4<f64>) -> Matrix4<f64> {
    m.try_inverse().unwrap_or_else(Matrix4::identity)
}

impl Importer<'_> {
    fn since(&self, revision: u32) -> bool {
        self.version >= Version::new(1, 2, revision)
    }

    fn camera_pose(&self, matrix: &Matrix44) -> Pose {
        let m = flip();
        if self.since(3) {
            pose_from(matrix, |t| invert(m * t * m))
        } else {
            pose_from(matrix, |t| invert(t * m))
        }
    }

    fn intrinsic(&self, props: &Props<'_>, frame: usize) -> Result<Intrinsic, Error> {
        let text = |name: &str, default: &str| props.string(name, frame).unwrap_or(default.into());
        let sensor_pix = props.u32s("mvg_sensorSizePix", frame).unwrap_or(vec![0, 0]);
        if sensor_pix.len() != 2 {
            return Err(invalid(format!(
                "'sensorSizePix' property is supposed to be 2 values. Number of values is {}.",
                sensor_pix.len()
            )));
        }
        let sensor_mm = match props.f64s("mvg_sensorSizeMm", frame) {
            Some(v) if v.len() == 2 => v,
            Some(v) => {
                return Err(invalid(format!(
                    "'sensorSizeMm' property is supposed to be 2 values. Number of values is {}.",
                    v.len()
                )));
            }
            None => vec![24.0, 36.0],
        };

        let (model, distortion, undistortion): (
            CameraModel,
            Option<DistortionKind>,
            Option<UndistortionKind>,
        ) = if self.since(8) {
            let name = |s: String| (!s.eq_ignore_ascii_case("none")).then_some(s);
            (
                text("mvg_intrinsicType", "pinhole")
                    .parse()
                    .map_err(|e: av_core::UnknownName| invalid(e.to_string()))?,
                name(text("mvg_distortionType", "none"))
                    .map(|s| {
                        s.parse()
                            .map_err(|e: av_core::UnknownName| invalid(e.to_string()))
                    })
                    .transpose()?,
                name(text("mvg_undistortionType", "none"))
                    .map(|s| {
                        s.parse()
                            .map_err(|e: av_core::UnknownName| invalid(e.to_string()))
                    })
                    .transpose()?,
            )
        } else {
            legacy_models(&text("mvg_intrinsicType", "pinhole"))?
        };

        let (width, height) = (sensor_pix[0], sensor_pix[1]);
        let mut camera = Intrinsic::new(model, distortion, undistortion, width, height);
        camera.serial_number = text("mvg_intrinsicSerialNumber", "");
        camera.sensor_width = sensor_mm[0];
        camera.sensor_height = sensor_mm[1];

        // `importFromParams`.
        if let Some(params) = props.f64s("mvg_intrinsicParams", frame) {
            let params = if self.since(0) || params.is_empty() {
                params
            } else {
                let mut local = vec![params[0], params[0]];
                local.extend(&params[1..]);
                local
            };
            // Old files have the distortion parameters after these.
            if params.len() >= 4 {
                camera.scale = Vector2::new(params[0], params[1]);
                camera.offset = Vector2::new(params[2], params[3]);
                if let Some(distortion) = &mut camera.distortion
                    && params.len() == 4 + distortion.params.len()
                {
                    distortion.params = params[4..].to_vec();
                }
                if !self.since(1) {
                    camera.offset -= Vector2::new(f64::from(width) / 2.0, f64::from(height) / 2.0);
                }
            }
        }
        camera.initialization_mode = text("mvg_intrinsicInitializationMode", "none")
            .parse()
            .map_err(|e: av_core::UnknownName| invalid(e.to_string()))?;
        camera.distortion_initialization_mode =
            text("mvg_intrinsicDistortionInitializationMode", "none")
                .parse()
                .map_err(|e: av_core::UnknownName| invalid(e.to_string()))?;

        // The initial focal length is in pixels before 1.2.0, in millimetres afterwards.
        let ratio = camera.pixel_aspect_ratio();
        camera.initial_scale = Vector2::new(-1.0, -1.0);
        if let Some(pixels) = props.f64("mvg_initialFocalLengthPix", frame) {
            camera.initial_scale = if pixels > 0.0 {
                Vector2::new(pixels / ratio, pixels)
            } else {
                Vector2::new(pixels, pixels)
            };
        }
        if let Some(millimetres) = props.f64("mvg_initialFocalLength", frame) {
            camera.set_initial_focal_length(millimetres, ratio, FocalAxis::Y);
        }
        camera.ratio_locked = props
            .bool("mvg_intrinsicPixelRatioLocked", frame)
            .unwrap_or(true);
        camera.offset_locked = props
            .bool("mvg_intrinsicOffsetLocked", frame)
            .unwrap_or(false);
        camera.scale_locked = props
            .bool("mvg_intrinsicScaleLocked", frame)
            .unwrap_or(false);

        let distortion_params = props
            .f64s("mvg_distortionParams", frame)
            .unwrap_or_default();
        if let Some(distortion) = &mut camera.distortion {
            if distortion_params.len() == distortion.params.len() {
                distortion.params = distortion_params;
            } else if !distortion_params.is_empty() {
                tracing::warn!("ignoring {} distortion parameters", distortion_params.len());
            }
            if self.since(10) {
                distortion.locked = props.bool("mvg_distortionLocked", frame).unwrap_or(false);
            }
        }

        if let Some(undistortion) = &mut camera.undistortion {
            let params = props
                .f64s("mvg_undistortionParams", frame)
                .unwrap_or_default();
            if params.len() == undistortion.params.len() {
                undistortion.params = params;
            } else {
                tracing::warn!("ignoring {} undistortion parameters", params.len());
            }
            undistortion.offset = Vector2::new(
                props.f64("mvg_undistortionOffsetX", frame).unwrap_or(0.0),
                props.f64("mvg_undistortionOffsetY", frame).unwrap_or(0.0),
            );
            undistortion.locked = props.bool("mvg_undistortionLocked", frame).unwrap_or(false);
            if self.since(9) {
                undistortion.set_pixel_aspect_ratio(
                    props
                        .f64("mvg_undistortionPixelAspectRatio", frame)
                        .unwrap_or(1.0),
                );
                undistortion.set_desqueezed(
                    props
                        .bool("mvg_undistortionDesqueezed", frame)
                        .unwrap_or(false),
                );
            }
            // Last: the setters above derive it from the image size.
            if self.since(7) {
                undistortion.diagonal = props.f64("mvg_undistortionDiagonal", frame).unwrap_or(0.0);
            }
            // When there is an undistortion there is no distortion.
            camera.distortion = None;
        }

        if let Projection::Equidistant(circle) = &mut camera.projection {
            circle.center = Vector2::new(
                props.f64("mvg_fisheyeCircleCenterX", frame).unwrap_or(0.0),
                props.f64("mvg_fisheyeCircleCenterY", frame).unwrap_or(0.0),
            );
            circle.radius = props.f64("mvg_fisheyeCircleRadius", frame).unwrap_or(1.0);
        }
        camera.locked = props.bool("mvg_intrinsicLocked", frame).unwrap_or(false);
        Ok(camera)
    }

    /// `readCamera`: a camera object at the transform `matrix`, at sample `frame`.
    fn camera(
        &mut self,
        object: &Object,
        matrix: &Matrix44,
        frame: usize,
        reconstructed: bool,
    ) -> Result<(), Error> {
        let props = Props::of(object);
        let parts = self.parts;
        let wanted = parts.views || parts.intrinsics || parts.extrinsics;

        let views = self.data.views.len() as IndexT;
        let mut view_id = views;
        let mut pose_id = views;
        let mut intrinsic_id = self.data.intrinsics.len() as IndexT;
        let (mut rig, mut sub_pose) = (None, None);
        let (mut frame_id, mut resection, mut group_id) = (None, None, None);
        let mut path = String::new();
        let mut independent = true;
        let (mut pose_locked, mut rotation_only, mut removable) = (false, false, true);
        let mut group_kind = "ImageSet".to_owned();
        let mut raw_metadata = Vec::new();
        let mut ancestors = Vec::new();
        let mut size = (0, 0);

        if wanted && props.0.is_some() {
            path = props.string("mvg_imagePath", frame).unwrap_or_default();
            view_id = props.uint("mvg_viewId", frame).unwrap_or(view_id);
            pose_id = props.uint("mvg_poseId", frame).unwrap_or(pose_id);
            intrinsic_id = props.uint("mvg_intrinsicId", frame).unwrap_or(intrinsic_id);
            rig = props.index("mvg_rigId", frame);
            sub_pose = props.index("mvg_subPoseId", frame);
            frame_id = props.index("mvg_frameId", frame);
            group_id = props.index("mvg_imageGroupId", frame);
            resection = props.index("mvg_resectionId", frame);
            pose_locked = props.bool("mvg_poseLocked", frame).unwrap_or(false);
            rotation_only = props.bool("mvg_rotationOnly", frame).unwrap_or(false);
            removable = props.bool("mvg_removable", frame).unwrap_or(true);
            independent = props.bool("mvg_poseIndependant", frame).unwrap_or(true);
            if let Some(p) = props.get("mvg_metadata") {
                raw_metadata = p.strings(frame).unwrap_or_default();
                if raw_metadata.len() % 2 != 0 {
                    return Err(invalid(format!(
                        "'metadata' property is supposed to be key/values. Number of values is {}.",
                        raw_metadata.len()
                    )));
                }
            }
            if let Some(sensor) = props.u32s("mvg_sensorSizePix", frame) {
                if sensor.len() != 2 {
                    return Err(invalid(format!(
                        "'sensorSizePix' property is supposed to be 2 values. Number of values is {}.",
                        sensor.len()
                    )));
                }
                size = (sensor[0], sensor[1]);
            }
            group_kind = props
                .string("mvg_imageGroupType", frame)
                .unwrap_or(group_kind);
            // Upstream reads "mvg_ancestorImagesParams", but writes "mvg_ancestorsParams".
            ancestors = props
                .u32s("mvg_ancestorsParams", frame)
                .or_else(|| props.u32s("mvg_ancestorImagesParams", frame))
                .unwrap_or_default();
        }

        if parts.intrinsics {
            let intrinsic = self.intrinsic(&props, frame)?;
            self.data
                .intrinsics
                .entry(intrinsic_id)
                .or_insert(intrinsic);
        }

        let rig_member = match (rig, sub_pose) {
            (Some(rig), Some(sub_pose)) => Some(RigMember { rig, sub_pose }),
            _ => None,
        };
        let view = View {
            id: view_id,
            pose: index(pose_id),
            rig: rig_member,
            frame: if parts.views { frame_id } else { None },
            image_group: if parts.views { group_id } else { None },
            intrinsic: index(intrinsic_id),
            resection: if parts.views { resection } else { None },
            independent_pose: if parts.views { independent } else { true },
            image: ImageInfo {
                path,
                width: u64::from(size.0),
                height: u64::from(size.1),
                metadata: if parts.views {
                    raw_metadata
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|kv| (kv[0].clone(), kv[1].clone()))
                        .collect()
                } else {
                    BTreeMap::new()
                },
            },
            ancestors: if parts.views { ancestors } else { Vec::new() },
        };

        if parts.extrinsics && reconstructed {
            let pose = self.camera_pose(matrix);
            if let (Some(member), false) = (view.rig, view.is_pose_independent()) {
                let rig = self.data.rigs.entry(member.rig).or_default();
                let sub = member.sub_pose as usize;
                if sub >= rig.sub_poses.len() {
                    rig.sub_poses.resize_with(sub + 1, || SubPose {
                        status: SubPoseStatus::Uninitialized,
                        pose: Pose::default(),
                    });
                }
                if rig.sub_poses[sub].status == SubPoseStatus::Uninitialized {
                    rig.sub_poses[sub] = SubPose {
                        status: SubPoseStatus::Estimated,
                        pose,
                    };
                }
            } else if let Some(id) = view.pose {
                self.data.poses.insert(
                    id,
                    CameraPose {
                        pose,
                        locked: pose_locked,
                        rotation_only,
                        removable,
                        uncertainty: [0.0; 6],
                    },
                );
            }
        }

        if parts.views {
            if let Some(id) = group_id {
                let kind = group_kind
                    .parse()
                    .map_err(|e: av_core::UnknownName| invalid(e.to_string()))?;
                self.data.image_groups.entry(id).or_insert(kind);
            }
            self.data.views.entry(view_id).or_insert(view);
        }
        Ok(())
    }

    fn ancestor(&mut self, object: &Object) -> Result<(), Error> {
        let props = Props::of(object);
        if props.0.is_none() {
            return Ok(());
        }
        let raw = props
            .get("mvg_ancestorImageRawMetadata")
            .and_then(|p| p.strings(0))
            .unwrap_or_default();
        if !raw.len().is_multiple_of(2) {
            return Err(invalid(format!(
                "'metadata' property is supposed to be key/values. Number of values is {}.",
                raw.len()
            )));
        }
        let id = object
            .name
            .rsplit('_')
            .next()
            .and_then(|s| s.parse::<IndexT>().ok())
            .ok_or_else(|| invalid(format!("the ancestor '{}' has no identifier", object.name)))?;
        self.data.ancestors.insert(
            id,
            ImageInfo {
                path: props.string("mvg_ancestorImagePath", 0).unwrap_or_default(),
                width: u64::from(props.uint("mvg_ancestorImageWidth", 0).unwrap_or(0)),
                height: u64::from(props.uint("mvg_ancestorImageHeight", 0).unwrap_or(0)),
                metadata: raw
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|kv| (kv[0].clone(), kv[1].clone()))
                    .collect(),
            },
        );
        Ok(())
    }

    /// `readXform`: the matrix to carry on with, which is the identity below a rig.
    fn xform(
        &mut self,
        object: &Object,
        matrix: Matrix44,
        reconstructed: bool,
    ) -> Result<Matrix44, Error> {
        let matrices = xform_matrices(object).ok_or_else(|| invalid("an xform cannot be read"))?;
        if matrices.len() != 1 {
            // An animated camera: every frame is a camera.
            if let Some(child) = object.children.first() {
                for (frame, m) in matrices.iter().enumerate() {
                    self.camera(
                        child,
                        &av_alembic::multiply(&matrix, m),
                        frame,
                        reconstructed,
                    )?;
                }
            }
            return Ok(matrix);
        }
        let matrix = av_alembic::multiply(&matrix, &matrices[0]);

        let props = Props::of(object);
        let rig_id = props.index("mvg_rigId", 0);
        let pose_id = props.index("mvg_poseId", 0);
        if rig_id.is_none() && pose_id.is_none() {
            return Ok(matrix);
        }
        let sub_poses = props.uint("mvg_nbSubPoses", 0).unwrap_or(0) as usize;
        let locked = props.bool("mvg_rigPoseLocked", 0).unwrap_or(false);

        if self.parts.extrinsics && reconstructed {
            let m = flip();
            let pose = if self.since(3) {
                pose_from(&matrix, |t| invert(m * t * m))
            } else {
                pose_from(&matrix, |t| invert(*t))
            };
            if let Some(id) = pose_id {
                self.data.poses.entry(id).or_insert(CameraPose {
                    pose,
                    locked,
                    rotation_only: false,
                    removable: true,
                    uncertainty: [0.0; 6],
                });
            }
        }
        if let Some(id) = rig_id {
            self.data.rigs.entry(id).or_insert_with(|| Rig {
                sub_poses: (0..sub_poses)
                    .map(|_| SubPose {
                        status: SubPoseStatus::Uninitialized,
                        pose: Pose::default(),
                    })
                    .collect(),
            });
        }
        Ok(av_alembic::IDENTITY)
    }

    fn point_cloud(&mut self, object: &Object) -> Result<(), Error> {
        let Some(geom) = schema_compound(object) else {
            return Ok(());
        };
        let positions = geom.find("P").and_then(|p| p.f32s(0)).unwrap_or_default();
        let count = positions.len() / 3;
        let props = Props::of(object);
        let first = self.data.landmarks.len() as IndexT;
        // The identifiers of the points, if they can be kept: upstream's files number them from
        // 0 and its importer renumbers the points after those it has already.
        let ids: Vec<IndexT> = match geom.find(".pointIds").and_then(|p| p.numbers(0)) {
            Some(ids)
                if ids.len() == count
                    && ids
                        .iter()
                        .all(|&i| i >= 0.0 && i < f64::from(UNDEFINED_INDEX))
                    && {
                        let ids: std::collections::BTreeSet<u64> =
                            ids.iter().map(|&i| i as u64).collect();
                        ids.len() == count
                            && ids
                                .iter()
                                .all(|&i| !self.data.landmarks.contains_key(&(i as IndexT)))
                    } =>
            {
                ids.iter().map(|&i| i as IndexT).collect()
            }
            _ => (0..count as IndexT).map(|i| first + i).collect(),
        };

        let colors = geom
            .find(".arbGeomParams")
            .and_then(|g| g.find("color"))
            .and_then(|c| c.f32s(0))
            .filter(|c| {
                let fits = c.len() == positions.len();
                if !fits {
                    tracing::warn!(
                        "Alembic: colors will be ignored: {} for {count} points",
                        c.len() / 3
                    );
                }
                fits
            });
        let sized = |values: Option<Vec<u32>>, what: &str| {
            values.filter(|v| {
                let fits = v.len() == count;
                if !fits {
                    tracing::warn!(
                        "Alembic: {what} will be ignored: {} for {count} points",
                        v.len()
                    );
                }
                fits
            })
        };
        let describers = sized(props.u32s("mvg_describerType", 0), "the describer type");
        let robust = sized(props.u32s("mvg_isParallaxRobust", 0), "isParallaxRobust");
        let locked = sized(props.u32s("mvg_isLocked", 0), "isLocked");
        let references = sized(
            props.u32s("mvg_referenceViewIndices", 0),
            "the reference views",
        );

        for i in 0..count {
            let p = &positions[3 * i..3 * i + 3];
            let (x, y, z) = (f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
            let mut landmark = Landmark {
                describer: DescriberType::Unknown,
                parallax_robust: false,
                locked: false,
                reference_view: None,
                color: [0; 3],
                position: if self.version >= Version::new(1, 2, 3) {
                    Vector3::new(x, -y, -z)
                } else {
                    Vector3::new(x, y, z)
                },
                observations: BTreeMap::new(),
            };
            if let Some(c) = &colors {
                // Rounded: upstream truncates, which turns 51/255*255 into 50.
                landmark.color =
                    std::array::from_fn(|k| (c[3 * i + k] * 255.0).round().clamp(0.0, 255.0) as u8);
            }
            if let Some(d) = &describers {
                landmark.describer = u8::try_from(d[i])
                    .ok()
                    .and_then(DescriberType::from_code)
                    .unwrap_or(DescriberType::Unknown);
            }
            if let Some(v) = &robust {
                landmark.parallax_robust = v[i] != 0;
            }
            if let Some(v) = &locked {
                landmark.locked = v[i] != 0;
            }
            if let Some(v) = &references {
                landmark.reference_view = index(v[i]);
            }
            self.data.landmarks.insert(ids[i], landmark);
        }

        if self.parts.observations {
            self.observations(&props, &ids)?;
        }
        Ok(())
    }

    fn observations(&mut self, props: &Props<'_>, ids: &[IndexT]) -> Result<(), Error> {
        let count = ids.len();
        let sizes = props.u32s("mvg_visibilitySize", 0);
        let (Some(sizes), true) = (sizes, props.get("mvg_visibilitySize").is_some()) else {
            return Ok(());
        };
        if sizes.len() != count {
            return Err(invalid(format!(
                "number of observations per 3D point should be identical to the number of 3D points: {} and {count}",
                sizes.len()
            )));
        }
        // The first layout: view and feature identifiers interleaved.
        if let (Some(ids), Some(positions)) = (
            props.u32s("mvg_visibilityIds", 0),
            props.get("mvg_visibilityFeatPos").and_then(|p| p.f32s(0)),
        ) {
            if ids.len() != positions.len() {
                return Err(invalid(
                    "visibility Ids and features 2D pos should have the same size",
                ));
            }
            let mut global = 0;
            for (i, &size) in sizes.iter().enumerate() {
                for _ in 0..size {
                    let landmark = self.data.landmarks.get_mut(&ids[i]).expect("added above");
                    landmark.observations.insert(
                        ids[global],
                        Observation {
                            feature: index(ids[global + 1]),
                            position: Vector2::new(
                                f64::from(positions[global]),
                                f64::from(positions[global + 1]),
                            ),
                            ..Observation::default()
                        },
                    );
                    global += 2;
                }
            }
            return Ok(());
        }
        let Some(views) = props.u32s("mvg_visibilityViewId", 0) else {
            return Ok(());
        };
        let features = props.u32s("mvg_visibilityFeatId", 0);
        let positions = props.get("mvg_visibilityFeatPos").and_then(|p| p.f32s(0));
        let scales = props.get("mvg_visibilityFeatScale").and_then(|p| p.f32s(0));
        let depths = props.get("mvg_visibilityFeatDepth").and_then(|p| p.f32s(0));
        let detailed = match (&features, &positions) {
            (Some(f), Some(p)) => {
                if views.len() != f.len() || 2 * views.len() != p.len() {
                    return Err(invalid(
                        "visibility Ids and features id / 2D pos should have the same size",
                    ));
                }
                !f.is_empty()
            }
            _ => false,
        };
        let mut global = 0;
        for (i, &size) in sizes.iter().enumerate() {
            let landmark = self.data.landmarks.get_mut(&ids[i]).expect("added above");
            for _ in 0..size {
                let view = *views
                    .get(global)
                    .ok_or_else(|| invalid("not enough visibility entries"))?;
                let observation = if detailed {
                    let (features, positions) = (
                        features.as_ref().expect("detailed"),
                        positions.as_ref().expect("detailed"),
                    );
                    Observation {
                        feature: index(features[global]),
                        position: Vector2::new(
                            f64::from(positions[2 * global]),
                            f64::from(positions[2 * global + 1]),
                        ),
                        scale: scales.as_ref().map_or(0.0, |s| f64::from(s[global])),
                        depth: depths.as_ref().map_or(-1.0, |d| f64::from(d[global])),
                    }
                } else {
                    Observation::default()
                };
                landmark.observations.insert(view, observation);
                global += 1;
            }
        }
        Ok(())
    }

    fn surveys(&mut self, object: &Object) {
        let props = Props::of(object);
        let (Some(ids), Some(data)) = (
            props.u32s("mvg_surveyIds", 0),
            props.f64s("mvg_surveyData", 0),
        ) else {
            return;
        };
        const SIZE: usize = 7;
        if ids.len() * SIZE != data.len() {
            return;
        }
        for (i, &view) in ids.iter().enumerate() {
            let d = &data[i * SIZE..(i + 1) * SIZE];
            self.data
                .survey_points
                .entry(view)
                .or_default()
                .push(SurveyPoint {
                    position: Vector3::new(d[0], d[1], d[2]),
                    observed: Vector2::new(d[3], d[4]),
                    residual: Vector2::new(d[5], d[6]),
                });
        }
    }

    /// `visitObject`: a top down walk that carries the accumulated transform.
    fn visit(
        &mut self,
        object: &Object,
        mut matrix: Matrix44,
        mut reconstructed: bool,
    ) -> Result<(), Error> {
        if object.name == "mvgCamerasUndefined" {
            reconstructed = false;
        }
        let parts = self.parts;
        match object.schema() {
            Some(av_alembic::POINTS_SCHEMA) => {
                if object.name == "surveys" {
                    if parts.surveys {
                        self.surveys(object);
                    }
                } else if parts.structure {
                    self.point_cloud(object)?;
                }
            }
            Some(av_alembic::XFORM_SCHEMA) => {
                matrix = self.xform(object, matrix, reconstructed)?;
            }
            Some(av_alembic::CAMERA_SCHEMA)
                if (parts.views || parts.intrinsics || parts.extrinsics || parts.ancestors)
                    && camera_samples(object).is_some_and(|s| s.len() == 1) =>
            {
                if object.name.contains("camera_ancestor") {
                    if parts.ancestors {
                        self.ancestor(object)?;
                    }
                } else {
                    self.camera(object, &matrix, 0, reconstructed)?;
                }
            }
            _ => {}
        }
        for child in &object.children {
            self.visit(child, matrix, reconstructed)?;
        }
        Ok(())
    }
}

pub fn read(path: &Path) -> Result<SfmData, Error> {
    let archive = av_alembic::read(path).map_err(|e| Error::Alembic(e.to_string()))?;
    let base = folders::base_of(path).map_err(Error::io(path))?;
    from_archive(&archive, &base)
}

/// The scene of an archive; folders in it are relative to `base`.
pub fn from_archive(archive: &av_alembic::Archive, base: &Path) -> Result<SfmData, Error> {
    let root = archive
        .top
        .child("mvgRoot")
        .ok_or_else(|| invalid("the archive has no 'mvgRoot': it is not an AliceVision scene"))?;

    let prop = |name: &str| root.property(name);
    let mut numbers = prop("mvg_ABC_version")
        .and_then(|p| p.u32s(0))
        .unwrap_or_default();
    // Old versions held only major and minor.
    numbers.resize(3.max(numbers.len()), 0);
    let version = Version::new(numbers[0], numbers[1], numbers[2]);
    if VERSION < version {
        return Err(Error::TooRecent(version));
    }

    let mut data = SfmData::default();
    let strings = |name: &str| prop(name).and_then(|p| p.strings(0)).unwrap_or_default();
    data.features_folders = folders::resolve(strings("mvg_featuresFolders"), base);
    data.matches_folders = folders::resolve(strings("mvg_matchesFolders"), base);
    // Files that had a single folder for each.
    if let Some(folder) = prop("mvg_featureFolder").and_then(|p| p.first_string(0)) {
        let mut all: Vec<String> = data
            .features_folders
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        all.push(folder);
        data.features_folders = folders::resolve(all, base);
    }
    if let Some(folder) = prop("mvg_matchingFolder").and_then(|p| p.first_string(0)) {
        let mut all: Vec<String> = data
            .matches_folders
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        all.push(folder);
        data.matches_folders = folders::resolve(all, base);
    }

    let mut importer = Importer {
        version,
        parts: Parts::ALL,
        data: &mut data,
    };
    importer.visit(&archive.top, av_alembic::IDENTITY, true)?;
    Ok(data)
}
