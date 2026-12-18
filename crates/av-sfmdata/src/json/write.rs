//! Writing, in the newest version of the format, with upstream's field order.

use std::collections::BTreeMap;
use std::fmt::Display;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use av_camera::{Intrinsic, Projection};
use av_core::IndexT;
use av_features::DescriberType;
use serde_json::{Map, Value};

use super::VERSION;
use crate::{ImageInfo, Landmark, Parts, Pose, SfmData, View, folders};

fn text(value: impl Display) -> Value {
    Value::String(value.to_string())
}

fn list(items: impl IntoIterator<Item = Value>) -> Value {
    let items: Vec<_> = items.into_iter().collect();
    if items.is_empty() {
        text("")
    } else {
        Value::Array(items)
    }
}

fn texts<T: Display>(items: impl IntoIterator<Item = T>) -> Value {
    list(items.into_iter().map(text))
}

#[derive(Default)]
struct Object(Map<String, Value>);

impl Object {
    fn put(&mut self, key: &str, value: impl Display) {
        self.0.insert(key.to_owned(), text(value));
    }

    fn put_some(&mut self, key: &str, value: Option<impl Display>) {
        if let Some(value) = value {
            self.put(key, value);
        }
    }

    fn add(&mut self, key: &str, value: Value) {
        self.0.insert(key.to_owned(), value);
    }

    /// Adds a list unless it is empty.
    fn add_list(&mut self, key: &str, items: impl IntoIterator<Item = Value>) {
        let items: Vec<_> = items.into_iter().collect();
        if !items.is_empty() {
            self.add(key, Value::Array(items));
        }
    }

    fn into_value(self) -> Value {
        if self.0.is_empty() {
            text("")
        } else {
            Value::Object(self.0)
        }
    }
}

fn metadata(entries: &BTreeMap<String, String>) -> Value {
    let mut object = Object::default();
    for (key, value) in entries {
        object.put(key, value);
    }
    object.into_value()
}

fn view(view: &View) -> Value {
    let mut object = Object::default();
    object.put("viewId", view.id);
    object.put_some("poseId", view.pose);
    if let Some(member) = view.rig {
        object.put("rigId", member.rig);
        object.put("subPoseId", member.sub_pose);
    }
    object.put_some("frameId", view.frame);
    object.put_some("imageGroupId", view.image_group);
    object.put_some("intrinsicId", view.intrinsic);
    object.put_some("resectionId", view.resection);
    if !view.is_pose_independent() {
        object.put("isPoseIndependant", false);
    }
    object.put("path", &view.image.path);
    object.put("width", view.image.width);
    object.put("height", view.image.height);
    object.add("metadata", metadata(&view.image.metadata));
    if !view.ancestors.is_empty() {
        object.add("ancestors", texts(&view.ancestors));
    }
    object.into_value()
}

fn ancestor(id: IndexT, image: &ImageInfo) -> Value {
    let mut object = Object::default();
    object.put("ancestorId", id);
    object.put("path", &image.path);
    object.put("width", image.width);
    object.put("height", image.height);
    object.add("metadata", metadata(&image.metadata));
    object.into_value()
}

fn intrinsic(id: IndexT, camera: &Intrinsic) -> Value {
    let mut object = Object::default();
    object.put("intrinsicId", id);
    object.put("width", camera.width);
    object.put("height", camera.height);
    object.put("sensorWidth", camera.sensor_width);
    object.put("sensorHeight", camera.sensor_height);
    object.put("serialNumber", &camera.serial_number);
    object.put("type", camera.model());
    object.put("initializationMode", camera.initialization_mode);
    object.put("initialFocalLength", camera.initial_focal_length());
    object.put("focalLength", camera.focal_length());
    object.put("pixelRatio", camera.pixel_aspect_ratio());
    object.put("pixelRatioLocked", camera.ratio_locked);
    object.put("offsetLocked", camera.offset_locked);
    object.put("scaleLocked", camera.scale_locked);
    object.add("principalPoint", texts(camera.offset.iter()));

    if let Some(distortion) = &camera.distortion {
        object.put("distortionLocked", distortion.locked);
    }
    object.put(
        "distortionInitializationMode",
        camera.distortion_initialization_mode,
    );
    object.add(
        "distortionParams",
        texts(camera.distortion.iter().flat_map(|d| &d.params)),
    );
    if let Some(undistortion) = &camera.undistortion {
        object.add("undistortionOffset", texts(undistortion.offset.iter()));
        object.put("undistortionDiagonal", undistortion.diagonal);
        object.put("pixelAspectRatio", undistortion.pixel_aspect_ratio());
        object.put("isDesqueezed", undistortion.is_desqueezed());
        object.put("isLocked", undistortion.locked);
    } else {
        object.add("undistortionOffset", texts([0, 0]));
    }
    object.add(
        "undistortionParams",
        texts(camera.undistortion.iter().flat_map(|u| &u.params)),
    );

    if let Projection::Equidistant(circle) = &camera.projection {
        object.put("fisheyeCircleCenterX", circle.center.x);
        object.put("fisheyeCircleCenterY", circle.center.y);
        object.put("fisheyeCircleRadius", circle.radius);
    }

    match &camera.distortion {
        Some(distortion) => object.put("distortionType", distortion.kind),
        None => object.put("distortionType", "none"),
    }
    match &camera.undistortion {
        Some(undistortion) => object.put("undistortionType", undistortion.kind),
        None => object.put("undistortionType", "none"),
    }
    object.put("locked", camera.locked);
    object.into_value()
}

fn pose(pose: &Pose) -> Value {
    let mut object = Object::default();
    // Column by column.
    object.add("rotation", texts(pose.rotation.iter()));
    object.add("center", texts(pose.center.iter()));
    object.into_value()
}

fn landmark(id: IndexT, landmark: &Landmark, with_observations: bool) -> Value {
    let mut object = Object::default();
    object.put("landmarkId", id);
    object.put(
        "referenceViewIndex",
        landmark.reference_view.unwrap_or(av_core::UNDEFINED_INDEX),
    );
    // Upstream has no name for an uninitialised type, so it could not read one.
    let describer = match landmark.describer {
        DescriberType::Uninitialized => DescriberType::Unknown,
        describer => describer,
    };
    object.put("descType", describer);
    object.put("isParallaxRobust", landmark.parallax_robust);
    object.put("isLocked", landmark.locked);
    object.add("color", texts(landmark.color));
    object.add("X", texts(landmark.position.iter()));
    // Upstream cannot read a landmark without this entry, so write it even when empty.
    let observations = landmark
        .observations
        .iter()
        .filter(|_| with_observations)
        .map(|(view, observation)| {
            let mut item = Object::default();
            item.put("observationId", view);
            item.put(
                "featureId",
                observation.feature.unwrap_or(av_core::UNDEFINED_INDEX),
            );
            item.add("x", texts(observation.position.iter()));
            item.put("scale", observation.scale);
            item.put("depth", observation.depth);
            item.into_value()
        });
    object.add("observations", list(observations));
    object.into_value()
}

fn folder_names(all: &[PathBuf], base: &Path) -> Vec<Value> {
    all.iter()
        .map(|folder| text(folders::relative_to(folder, base).display()))
        .collect()
}

/// The JSON for a scene that will be stored in the directory `base`.
pub fn to_value(data: &SfmData, parts: Parts, base: &Path) -> Value {
    let mut file = Object::default();
    file.add(
        "version",
        texts([VERSION.major, VERSION.minor, VERSION.revision]),
    );
    file.add_list(
        "featuresFolders",
        folder_names(&data.features_folders, base),
    );
    file.add_list("matchesFolders", folder_names(&data.matches_folders, base));

    if parts.views {
        file.add_list("views", data.views.values().map(view));
        file.add_list(
            "imageGroups",
            data.image_groups.iter().map(|(id, kind)| {
                let mut object = Object::default();
                object.put("imageGroupId", id);
                object.put("imageGroupType", kind);
                object.into_value()
            }),
        );
    }
    if parts.ancestors && !data.ancestors.is_empty() {
        // Upstream keys these by ID instead of listing them.
        let mut object = Object::default();
        for (&id, image) in &data.ancestors {
            object.add(&id.to_string(), ancestor(id, image));
        }
        file.add("ancestors", object.into_value());
    }
    if parts.intrinsics {
        file.add_list(
            "intrinsics",
            data.intrinsics.iter().map(|(&id, c)| intrinsic(id, c)),
        );
    }
    if parts.extrinsics {
        file.add_list(
            "poses",
            data.poses.iter().map(|(id, camera_pose)| {
                let mut inner = Object::default();
                inner.add("transform", pose(&camera_pose.pose));
                inner.put("locked", camera_pose.locked);
                inner.put("rotationOnly", camera_pose.rotation_only);
                inner.put("removable", camera_pose.removable);
                let mut object = Object::default();
                object.put("poseId", id);
                object.add("pose", inner.into_value());
                object.into_value()
            }),
        );
        file.add_list(
            "rigs",
            data.rigs.iter().map(|(id, rig)| {
                let mut object = Object::default();
                object.put("rigId", id);
                let sub_poses = rig.sub_poses.iter().map(|sub_pose| {
                    let mut item = Object::default();
                    item.put("status", sub_pose.status);
                    item.add("pose", pose(&sub_pose.pose));
                    item.into_value()
                });
                object.add("subPoses", list(sub_poses));
                object.into_value()
            }),
        );
    }
    if parts.structure {
        file.add_list(
            "structure",
            data.landmarks
                .iter()
                .map(|(&id, l)| landmark(id, l, parts.observations)),
        );
    }
    if parts.surveys {
        let views = data.survey_points.iter().map(|(view, points)| {
            let points = points.iter().map(|point| {
                let mut object = Object::default();
                object.put("X", point.position.x);
                object.put("Y", point.position.y);
                object.put("Z", point.position.z);
                object.put("u", point.observed.x);
                object.put("v", point.observed.y);
                object.put("ru", point.residual.x);
                object.put("rv", point.residual.y);
                object.into_value()
            });
            let mut object = Object::default();
            object.put("viewId", view);
            object.add("points", list(points));
            object.into_value()
        });
        file.add("surveys", list(views));
    }
    file.into_value()
}

pub fn write(value: &Value, path: &Path) -> io::Result<()> {
    let mut out = BufWriter::new(File::create_new(path)?);
    serde_json::to_writer_pretty(&mut out, value)?;
    out.write_all(b"\n")?;
    out.flush()
}
