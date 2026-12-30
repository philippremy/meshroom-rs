//! Making views of images: listing them, completing their description and identifiers, and
//! reading rigs and image groups from the folder names.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use av_core::{IdHasher, IndexT, UNDEFINED_INDEX};
use av_sfmdata::{
    ImageGroupKind, ImageInfo, Rig, RigMember, SfmData, SubPose, SubPoseStatus, View,
};
use av_system::progress::Progress;
use regex::Regex;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error(transparent)]
    Image(#[from] av_image::Error),
    #[error("'{0}' is not a folder or a file")]
    NotFound(PathBuf),
    #[error("the path '{0:?}' is not valid UTF-8")]
    Encoding(PathBuf),
    #[error("the pattern '{pattern}' does not find a number in the file name '{name}'")]
    ViewIdPattern { pattern: String, name: String },
    #[error("'{0}' is part of a rig and has no pose identifier")]
    RigWithoutPose(String),
    #[error("a view refers to the intrinsic {0}, which is not declared")]
    MissingIntrinsic(IndexT),
    #[error("sub-pose {sub_pose} of a rig with {count} sub-poses: they must count from 0")]
    SubPoseOutOfRange { sub_pose: IndexT, count: usize },
    #[error("several views of one rig camera have the same frame number")]
    DuplicateFrame,
}

/// The image files of a folder and the folders in it, sorted.
pub fn list_images(path: &Path) -> Result<Vec<PathBuf>, Error> {
    fn visit(path: &Path, into: &mut Vec<PathBuf>) -> Result<(), Error> {
        let io_error = |source| Error::Io {
            path: path.to_owned(),
            source,
        };
        if path.is_dir() {
            for entry in fs::read_dir(path).map_err(io_error)? {
                visit(&entry.map_err(io_error)?.path(), into)?;
            }
        } else if av_image::is_image(path) {
            // macOS leaves files of attributes named like the image on some drives.
            let hidden = path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("._"));
            if !hidden {
                into.push(path.to_owned());
            }
        } else if av_image::is_unread_image(path) {
            tracing::warn!(
                "leaving out '{}': its format is not supported",
                path.display()
            );
        }
        Ok(())
    }
    if !path.exists() {
        return Err(Error::NotFound(path.to_owned()));
    }
    let mut images = Vec::new();
    visit(path, &mut images)?;
    images.sort();
    Ok(images)
}

/// Where the identifier of a new view comes from.
#[derive(Clone, Debug)]
pub enum ViewIds {
    Metadata,
    /// The number that the pattern's one group finds in the file name.
    FileName(Regex),
}

/// A view of an image file, with nothing else known yet.
pub fn new_view(path: &Path) -> Result<View, Error> {
    let path = path
        .to_str()
        .ok_or_else(|| Error::Encoding(path.to_owned()))?;
    Ok(View {
        id: UNDEFINED_INDEX,
        pose: None,
        rig: None,
        frame: None,
        image_group: None,
        intrinsic: None,
        resection: None,
        independent_pose: true,
        image: ImageInfo {
            path: path.to_owned(),
            ..ImageInfo::default()
        },
        ancestors: Vec::new(),
    })
}

fn file_stem(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Completes views from their images and adds them to the scene, whose intrinsics they may
/// refer to. Views that are already complete are taken as they are, without opening the image.
pub fn add_views(
    data: &mut SfmData,
    views: Vec<View>,
    ids: &ViewIds,
    progress: &Progress,
) -> Result<(), Error> {
    progress.start().set_total(views.len() as u64);
    let mut given: HashSet<IndexT> = views.iter().map(|v| v.id).collect();
    for mut view in views {
        if let Some(id) = view.intrinsic {
            let intrinsic = data
                .intrinsics
                .get(&id)
                .ok_or(Error::MissingIntrinsic(id))?;
            view.image.width = intrinsic.width.into();
            view.image.height = intrinsic.height.into();
        }
        let complete = view.id != UNDEFINED_INDEX
            && view.intrinsic.is_some()
            && view.pose == Some(view.id)
            && view.image.width > 0
            && view.image.height > 0;
        if !complete {
            let spec = av_image::read_spec(Path::new(&view.image.path))?;
            view.image.width = spec.width;
            view.image.height = spec.height;
            if view.image.metadata.is_empty() {
                view.image.metadata = spec.metadata;
            }
            if view.id == UNDEFINED_INDEX {
                view.id = match ids {
                    ViewIds::Metadata => {
                        // A file listed twice is one view. Different files that come out
                        // the same get different identifiers; upstream drops all but one.
                        let identity = view.image.view_identity();
                        let same = |id| {
                            data.views
                                .get(&id)
                                .is_some_and(|other| other.image.path == view.image.path)
                        };
                        let id = identity.finish_unused(|id| given.contains(&id) && !same(id));
                        if id != identity.finish() {
                            tracing::warn!(
                                "'{}' has the same name and metadata as another image",
                                view.image.path
                            );
                        }
                        id
                    }
                    ViewIds::FileName(pattern) => id_from_name(pattern, &view.image.path)?,
                };
                given.insert(view.id);
            }
            if view.pose.is_none() {
                if view.rig.is_some() {
                    return Err(Error::RigWithoutPose(view.image.path));
                }
                view.pose = Some(view.id);
            } else if view.rig.is_none() && view.pose != Some(view.id) {
                tracing::warn!(
                    "'{}' has a pose identifier other than its view's",
                    view.image.path
                );
            }
        }
        // The first of two views with one identifier stays.
        if let Some(other) = data.views.get(&view.id) {
            if other.image.path != view.image.path {
                tracing::warn!(
                    "'{}' has the identifier of '{}' and is left out",
                    view.image.path,
                    other.image.path
                );
            }
        } else {
            data.views.insert(view.id, view);
        }
        progress.add(1);
    }
    Ok(())
}

fn id_from_name(pattern: &Regex, path: &str) -> Result<IndexT, Error> {
    let name = file_stem(path);
    pattern
        .captures(&name)
        .filter(|found| found.len() == 2)
        .and_then(|found| found.get(1)?.as_str().parse().ok())
        .ok_or_else(|| Error::ViewIdPattern {
            pattern: pattern.to_string(),
            name,
        })
}

/// The number in a file or folder name such as `12`, `left_12` or `IMG_12-preview`: the last
/// one that is not followed by another after a `-`, `_` or `.` with letters.
pub(crate) fn number_in_name(name: &str) -> Option<IndexT> {
    let pattern = Regex::new(r"^(.*\D)?([0-9]+)([\-_\.].*[[:alpha:]].*)?$").ok()?;
    pattern.captures(name)?.get(2)?.as_str().parse().ok()
}

/// Takes each view's frame number from its file name, and recognises rigs by their layout,
/// `<folder named rig...>/<camera number>/<image>`, recording each with its number of cameras.
pub fn detect_rigs_and_frames(data: &mut SfmData) -> Result<(), Error> {
    // By rig, the cameras and how many views each has.
    let mut found: BTreeMap<IndexT, BTreeMap<IndexT, usize>> = BTreeMap::new();
    for view in data.views.values_mut() {
        let path = Path::new(&view.image.path);
        let stem = |p: &Path| file_stem(&p.to_string_lossy());
        if let Some(frame) = number_in_name(&stem(path)) {
            view.frame = Some(frame);
        }
        let (Some(camera_folder), Some(rig_folder)) =
            (path.parent(), path.parent().and_then(Path::parent))
        else {
            continue;
        };
        if !stem(rig_folder).starts_with("rig") {
            continue;
        }
        match number_in_name(&stem(camera_folder)) {
            Some(sub_pose) => {
                let mut hasher = IdHasher::new();
                hasher.text(&rig_folder.to_string_lossy());
                let rig = hasher.finish();
                view.rig = Some(RigMember { rig, sub_pose });
                *found.entry(rig).or_default().entry(sub_pose).or_default() += 1;
            }
            None => tracing::warn!(
                "'{}': no camera number in the folder name, so it is used on its own",
                view.image.path
            ),
        }
    }

    for (rig, cameras) in found {
        let count = cameras.len();
        let first = cameras.values().next().copied().unwrap_or(0);
        for (&sub_pose, &views) in &cameras {
            if sub_pose as usize >= count {
                return Err(Error::SubPoseOutOfRange { sub_pose, count });
            }
            if views != first {
                tracing::warn!("the cameras of a rig have {views} and {first} images");
            }
        }
        let sub_poses = vec![
            SubPose {
                status: SubPoseStatus::Uninitialized,
                pose: Default::default(),
            };
            count
        ];
        data.rigs.entry(rig).or_insert(Rig { sub_poses });
    }
    Ok(())
}

/// Views in a folder named `ps_...` or `hdr_...` show one viewpoint and get one pose: that of
/// the image named "ambient", or else of the one in the middle of the series.
pub fn group_poses(data: &mut SfmData) {
    let mut groups: BTreeMap<PathBuf, Vec<IndexT>> = BTreeMap::new();
    for (&id, view) in &data.views {
        let Some(folder) = Path::new(&view.image.path).parent() else {
            continue;
        };
        let name = file_stem(&folder.to_string_lossy());
        if name.to_ascii_lowercase().starts_with("ps_") || name.starts_with("hdr_") {
            groups.entry(folder.to_owned()).or_default().push(id);
        }
    }
    for ids in groups.into_values() {
        let ambient = ids.iter().copied().find(|id| {
            file_stem(&data.views[id].image.path)
                .to_ascii_lowercase()
                .contains("ambient")
        });
        let pose = ambient.or_else(|| {
            let mut ordered: Vec<(i64, &str, IndexT)> = ids
                .iter()
                .map(|&id| {
                    let image = &data.views[&id].image;
                    (image.timestamp().unwrap_or(-1), image.path.as_str(), id)
                })
                .collect();
            ordered.sort_unstable();
            ordered.get(ordered.len() / 2).map(|&(_, _, id)| id)
        });
        for id in ids {
            if let Some(view) = data.views.get_mut(&id) {
                view.pose = pose;
            }
        }
    }
}

/// Whether no camera of a rig has two views of one frame.
pub fn check_rig_frames(data: &SfmData) -> Result<(), Error> {
    let mut seen = BTreeSet::new();
    for view in data.views.values() {
        if let Some(member) = view.rig
            && !seen.insert((member.rig, member.sub_pose, view.frame))
        {
            return Err(Error::DuplicateFrame);
        }
    }
    Ok(())
}

/// Puts all views in one image group, identified by its views.
pub fn group_images(data: &mut SfmData, kind: ImageGroupKind) {
    if data.views.is_empty() {
        return;
    }
    let mut hasher = IdHasher::new();
    for &id in data.views.keys() {
        hasher.integer(id.into());
    }
    let group = hasher.finish();
    for view in data.views.values_mut() {
        view.image_group = Some(group);
    }
    data.image_groups.insert(group, kind);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(paths: &[&str]) -> SfmData {
        let mut data = SfmData::default();
        for (id, path) in (0..).zip(paths) {
            let mut view = new_view(Path::new(path)).unwrap();
            view.id = id;
            view.pose = Some(id);
            data.views.insert(id, view);
        }
        data
    }

    #[test]
    fn numbers_in_names() {
        assert_eq!(number_in_name("12"), Some(12));
        assert_eq!(number_in_name("cam_3"), Some(3));
        assert_eq!(number_in_name("IMG_0042-preview"), Some(42));
        assert_eq!(number_in_name("left"), None);
    }

    #[test]
    fn rigs_from_folders() {
        let mut data = scene(&[
            "/s/rig/0/1.jpg",
            "/s/rig/0/2.jpg",
            "/s/rig/1/1.jpg",
            "/s/rig/1/2.jpg",
            "/s/other/0/1.jpg",
        ]);
        detect_rigs_and_frames(&mut data).unwrap();
        assert_eq!(data.rigs.len(), 1);
        assert_eq!(data.rigs.values().next().unwrap().sub_poses.len(), 2);
        assert_eq!(data.views[&3].rig.unwrap().sub_pose, 1);
        assert_eq!(data.views[&3].frame, Some(2));
        assert_eq!(data.views[&4].rig, None);
        check_rig_frames(&data).unwrap();

        let mut wrong = scene(&["/s/rig/5/1.jpg"]);
        assert!(detect_rigs_and_frames(&mut wrong).is_err());
    }

    #[test]
    fn one_pose_for_a_series() {
        let mut data = scene(&[
            "/s/ps_1/c.jpg",
            "/s/ps_1/a.jpg",
            "/s/ps_1/b.jpg",
            "/s/hdr_2/x.jpg",
            "/s/hdr_2/Ambient.jpg",
            "/s/plain/y.jpg",
        ]);
        group_poses(&mut data);
        let poses: Vec<_> = data.views.values().map(|v| v.pose).collect();
        assert_eq!(poses, [2, 2, 2, 4, 4, 5].map(Some));
    }
}
