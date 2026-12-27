//! SfM scene data and its file formats.
//!
//! Ports the upstream modules: sfmData, sfmDataIO.

mod abc;
mod baf;
mod folders;
mod gt;
mod image_info;
mod io;
mod json;
mod ply;
mod usd;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use av_camera::Intrinsic;
use av_core::IndexT;
use av_features::DescriberType;
use nalgebra::{Matrix3, Vector2, Vector3};

pub use abc::{
    AnimatedCamera, Frame, Keyframe, read_external as load_external_alembic, write_animated,
};
pub use image_info::{BadGps, ExposureSetting};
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

impl Pose {
    /// A point of the world in the camera's frame.
    pub fn to_camera(&self, point: Vector3<f64>) -> Vector3<f64> {
        self.rotation * (point - self.center)
    }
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
    /// The median of the views' exposure settings that differ, as upstream takes it: the
    /// middle one of those with a known shutter time or f-number, in order of exposure. All
    /// unknown if no view has any.
    pub fn median_exposure_setting(&self) -> ExposureSetting {
        let mut settings: Vec<(f64, ExposureSetting)> = Vec::new();
        for view in self.views.values() {
            let setting = view.image.exposure_setting();
            if !setting.is_partially_defined() {
                continue;
            }
            let exposure = setting.standard_exposure();
            if !settings.iter().any(|&(known, _)| known == exposure) {
                settings.push((exposure, setting));
            }
        }
        settings.sort_by(|a, b| a.0.total_cmp(&b.0));
        settings
            .get(settings.len() / 2)
            .map_or_else(ExposureSetting::default, |&(_, setting)| setting)
    }

    /// The first view named by `name`: its id, its image's path or the path's file name.
    pub fn find_view(&self, name: &str) -> Option<IndexT> {
        self.views
            .iter()
            .find(|(id, view)| {
                let path = Path::new(&view.image.path);
                name == id.to_string()
                    || path.file_name().is_some_and(|file| file == name)
                    || name == view.image.path
            })
            .map(|(&id, _)| id)
    }

    /// Whether the view has an intrinsic and a pose, which for a view of a rig that moves with
    /// it also means that the rig knows where the view is.
    pub fn is_pose_and_intrinsic_defined(&self, view: &View) -> bool {
        let (Some(pose), Some(intrinsic)) = (view.pose, view.intrinsic) else {
            return false;
        };
        if !self.intrinsics.contains_key(&intrinsic) || !self.poses.contains_key(&pose) {
            return false;
        }
        match view.rig {
            Some(member) if !view.is_pose_independent() => self
                .rigs
                .get(&member.rig)
                .and_then(|rig| rig.sub_poses.get(member.sub_pose as usize))
                .is_some_and(|sub| sub.status != SubPoseStatus::Uninitialized),
            _ => true,
        }
    }

    /// The intrinsic of a view and where its camera is, which for a rig view combines the rig's
    /// pose with the view's place in the rig. `None` if the view has no complete camera.
    pub fn camera(&self, view: &View) -> Option<(&Intrinsic, Pose)> {
        let intrinsic = self.intrinsics.get(&view.intrinsic?)?;
        Some((intrinsic, self.pose_of(view)?.pose))
    }

    /// Removes what no view uses any more and observations by views without a
    /// camera, as upstream's `repair`: intrinsics, poses, landmarks without
    /// observations, image groups and survey points.
    pub fn repair(&mut self) {
        let views = &self.views;
        let intrinsics: BTreeSet<IndexT> = views.values().filter_map(|v| v.intrinsic).collect();
        self.intrinsics.retain(|id, _| intrinsics.contains(id));
        let poses: BTreeSet<IndexT> = views.values().filter_map(|v| v.pose).collect();
        self.poses.retain(|id, _| poses.contains(id));
        let valid: BTreeSet<IndexT> = (views.iter())
            .filter(|(_, v)| self.camera(v).is_some())
            .map(|(&id, _)| id)
            .collect();
        for landmark in self.landmarks.values_mut() {
            landmark.observations.retain(|view, _| valid.contains(view));
        }
        self.landmarks.retain(|_, l| !l.observations.is_empty());
        let groups: BTreeSet<IndexT> = views.values().filter_map(|v| v.image_group).collect();
        self.image_groups.retain(|id, _| groups.contains(id));
        self.survey_points
            .retain(|view, _| views.contains_key(view));
    }

    /// Where a view's camera is, as upstream's `getPose`: for a rig view, the
    /// rig's pose with the view's place in the rig, and the rig pose's flags.
    /// `None` where upstream's `isPoseDefined` is false.
    pub fn pose_of(&self, view: &View) -> Option<CameraPose> {
        let pose = self.poses.get(&view.pose?)?;
        match view.rig {
            Some(member) if !view.is_pose_independent() => {
                let sub_pose = self
                    .rigs
                    .get(&member.rig)?
                    .sub_poses
                    .get(member.sub_pose as usize)?;
                if sub_pose.status == SubPoseStatus::Uninitialized {
                    return None;
                }
                let rig = &pose.pose;
                Some(CameraPose {
                    pose: Pose {
                        rotation: sub_pose.pose.rotation * rig.rotation,
                        center: rig.center + rig.rotation.transpose() * sub_pose.pose.center,
                    },
                    ..pose.clone()
                })
            }
            _ => Some(pose.clone()),
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("cannot combine two scenes that both have rigs")]
pub struct BothHaveRigs;

/// Adds what `from` has and `into` lacks.
fn add<K: Ord, V>(into: &mut BTreeMap<K, V>, from: BTreeMap<K, V>) {
    for (key, value) in from {
        into.entry(key).or_insert(value);
    }
}

impl SfmData {
    /// Adds the contents of another scene. Where both have an entry with the same identifier,
    /// this scene's is kept.
    pub fn combine(&mut self, other: SfmData) -> Result<(), BothHaveRigs> {
        if !self.rigs.is_empty() && !other.rigs.is_empty() {
            return Err(BothHaveRigs);
        }
        for (mine, theirs) in [
            (&mut self.features_folders, other.features_folders),
            (&mut self.matches_folders, other.matches_folders),
        ] {
            for folder in theirs {
                if !mine.contains(&folder) {
                    mine.push(folder);
                }
            }
        }
        add(&mut self.views, other.views);
        add(&mut self.ancestors, other.ancestors);
        add(&mut self.intrinsics, other.intrinsics);
        add(&mut self.poses, other.poses);
        add(&mut self.rigs, other.rigs);
        add(&mut self.landmarks, other.landmarks);
        add(&mut self.constraint_points, other.constraint_points);
        self.rotation_priors.extend(other.rotation_priors);
        self.constraints_2d.extend(other.constraints_2d);
        for (view, points) in other.survey_points {
            let mine = self.survey_points.entry(view).or_default();
            for point in points {
                if !mine.contains(&point) {
                    mine.push(point);
                }
            }
        }
        // A sequence says more than a set.
        for (id, group) in other.image_groups {
            if group == ImageGroupKind::Sequence {
                self.image_groups.insert(id, group);
            } else {
                self.image_groups.entry(id).or_insert(group);
            }
        }
        Ok(())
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

    /// Upstream's `ALL_DENSE`: what a dense point cloud needs, without survey points.
    pub const ALL_DENSE: Self = Self {
        surveys: false,
        ..Self::ALL
    };
}
