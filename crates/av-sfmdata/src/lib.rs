//! SfM scene data and its file formats.
//!
//! Ports the upstream modules: sfmData, sfmDataIO.

mod baf;
mod folders;
mod gt;
mod image_info;
mod io;
mod json;
mod ply;
mod usd;

use std::collections::BTreeMap;
use std::path::PathBuf;

use av_camera::Intrinsic;
use av_core::IndexT;
use av_features::DescriberType;
use nalgebra::{Matrix3, Vector2, Vector3};

pub use io::{Error, load, load_incomplete, save};

/// A reconstruction: images, cameras and the points seen by them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SfmData {
    /// Folders are held as absolute paths. Files store them relative to their own directory.
    pub features_folders: Vec<PathBuf>,
    pub matches_folders: Vec<PathBuf>,
    pub views: BTreeMap<IndexT, View>,
    pub image_groups: BTreeMap<IndexT, ImageGroupKind>,
    /// Images that views were derived from.
    pub ancestors: BTreeMap<IndexT, ImageInfo>,
    pub intrinsics: BTreeMap<IndexT, Intrinsic>,
    pub poses: BTreeMap<IndexT, CameraPose>,
    pub rigs: BTreeMap<IndexT, Rig>,
    pub landmarks: BTreeMap<IndexT, Landmark>,
    /// Manually surveyed points, by view.
    pub survey_points: BTreeMap<IndexT, Vec<SurveyPoint>>,
    // The `.sfm` format holds none of the following.
    pub rotation_priors: Vec<RotationPrior>,
    pub constraints_2d: Vec<Constraint2d>,
    pub constraint_points: BTreeMap<IndexT, ConstraintPoint>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImageInfo {
    pub path: String,
    pub width: u64,
    pub height: u64,
    pub metadata: BTreeMap<String, String>,
}

/// The place of a view in a camera rig.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigMember {
    pub rig: IndexT,
    pub sub_pose: IndexT,
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub id: IndexT,
    pub pose: Option<IndexT>,
    pub rig: Option<RigMember>,
    pub frame: Option<IndexT>,
    pub image_group: Option<IndexT>,
    pub intrinsic: Option<IndexT>,
    pub resection: Option<IndexT>,
    /// For a view in a rig: its pose is solved on its own for now.
    pub independent_pose: bool,
    pub image: ImageInfo,
    pub ancestors: Vec<IndexT>,
}

impl View {
    pub fn is_pose_independent(&self) -> bool {
        self.rig.is_none() || self.independent_pose
    }
}

av_core::named_enum! {
    ImageGroupKind as "image group type" {
        Set = "ImageSet",
        Sequence = "ImageSequence",
    }
}

/// A camera position: the rotation from world to camera, and the camera centre in the world.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub rotation: Matrix3<f64>,
    pub center: Vector3<f64>,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            rotation: Matrix3::identity(),
            center: Vector3::zeros(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CameraPose {
    pub pose: Pose,
    pub locked: bool,
    pub rotation_only: bool,
    pub removable: bool,
    /// Uncertainty of the rotation and centre. Zero if unknown; `.sfm` files do not hold it.
    pub uncertainty: [f64; 6],
}

av_core::named_enum! {
    SubPoseStatus as "rig sub-pose status" {
        Uninitialized = "uninitialized",
        Estimated = "estimated",
        Constant = "constant",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SubPose {
    pub status: SubPoseStatus,
    pub pose: Pose,
}

/// Cameras mounted together; the position of each within the rig.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rig {
    pub sub_poses: Vec<SubPose>,
}

/// Where a landmark appears in one view.
#[derive(Clone, Debug, PartialEq)]
pub struct Observation {
    pub feature: Option<IndexT>,
    /// In pixels.
    pub position: Vector2<f64>,
    pub scale: f64,
    /// Negative if unknown.
    pub depth: f64,
}

impl Default for Observation {
    fn default() -> Self {
        Self {
            feature: None,
            position: Vector2::zeros(),
            scale: 0.0,
            depth: -1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Landmark {
    pub describer: DescriberType,
    pub parallax_robust: bool,
    pub locked: bool,
    /// The view in whose frame the position is parameterised, if any.
    pub reference_view: Option<IndexT>,
    pub color: [u8; 3],
    pub position: Vector3<f64>,
    /// By view.
    pub observations: BTreeMap<IndexT, Observation>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SurveyPoint {
    pub position: Vector3<f64>,
    pub observed: Vector2<f64>,
    pub residual: Vector2<f64>,
}

impl SfmData {
    /// The intrinsic of a view and where its camera is, which for a rig view combines the rig's
    /// pose with the view's place in the rig. `None` if the view has no complete camera.
    pub fn camera(&self, view: &View) -> Option<(&Intrinsic, Pose)> {
        let intrinsic = self.intrinsics.get(&view.intrinsic?)?;
        let pose = &self.poses.get(&view.pose?)?.pose;
        let pose = match view.rig {
            Some(member) if !view.is_pose_independent() => {
                let sub_pose = self
                    .rigs
                    .get(&member.rig)?
                    .sub_poses
                    .get(member.sub_pose as usize)?;
                if sub_pose.status == SubPoseStatus::Uninitialized {
                    return None;
                }
                Pose {
                    rotation: sub_pose.pose.rotation * pose.rotation,
                    center: pose.center + pose.rotation.transpose() * sub_pose.pose.center,
                }
            }
            _ => pose.clone(),
        };
        Some((intrinsic, pose))
    }
}

/// A known rotation between the cameras of two views.
#[derive(Clone, Debug, PartialEq)]
pub struct RotationPrior {
    pub first: IndexT,
    pub second: IndexT,
    pub second_from_first: Matrix3<f64>,
}

/// Two observations, in two views, known to show the same point.
#[derive(Clone, Debug, PartialEq)]
pub struct Constraint2d {
    pub describer: DescriberType,
    pub first_view: IndexT,
    pub first: Observation,
    pub second_view: IndexT,
    pub second: Observation,
}

/// A surface point and normal that a landmark should lie on.
#[derive(Clone, Debug, PartialEq)]
pub struct ConstraintPoint {
    pub landmark: IndexT,
    pub normal: Vector3<f64>,
    pub position: Vector3<f64>,
}

/// Which parts of a scene to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts {
    pub views: bool,
    pub ancestors: bool,
    pub intrinsics: bool,
    pub extrinsics: bool,
    pub structure: bool,
    /// Observations of landmarks, with their features.
    pub observations: bool,
    pub surveys: bool,
    pub constraints: bool,
}

impl Parts {
    pub const ALL: Self = Self {
        views: true,
        ancestors: true,
        intrinsics: true,
        extrinsics: true,
        structure: true,
        observations: true,
        surveys: true,
        constraints: true,
    };
}
