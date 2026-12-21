//! Cameras that move: the views of a scene that belong to one camera, in the order of the
//! frames, as `exportAlembic` and `exportAnimatedCamera` group them.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use av_core::IndexT;
use av_sfmdata::{AnimatedCamera, Frame, Keyframe, SfmData, View};
use regex::Regex;

/// Splits an image file name (without its extension) into the frame number and what is around
/// it, if it has one: `prefix`, the number, then a suffix that starts with a separator and has a
/// letter in it.
pub fn frame_number(stem: &str) -> Option<(IndexT, String, String)> {
    static PATTERN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(.*[^0-9])?([0-9]+)([\-_.].*[A-Za-z].*)?$").expect("a valid expression")
    });
    let captures = PATTERN.captures(stem)?;
    let text = |index| {
        captures
            .get(index)
            .map_or_else(String::new, |m| m.as_str().to_owned())
    };
    match captures[2].parse() {
        Ok(number) => Some((number, text(1), text(3))),
        Err(_) => {
            tracing::warn!("Number in stem of file {stem} is out of range.");
            None
        }
    }
}

/// The date of a photo as a number that grows with time, or -1 if it cannot be read.
fn timestamp(text: &str) -> i64 {
    static PATTERN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^([0-9]+):([0-9]+):([0-9]+) ([0-9]+):([0-9]+):([0-9]+)$")
            .expect("a valid expression")
    });
    let Some(captures) = PATTERN.captures(text) else {
        return -1;
    };
    let number = |i: usize| captures[i].parse::<i64>().unwrap_or(0);
    (((((number(1) * 12 + number(2)) * 31 + number(3)) * 24 + number(4)) * 60 + number(5)) * 60)
        + number(6)
}

const DATE_NAMES: &[&str] = &[
    "Exif:DateTimeOriginal",
    "DateTimeOriginal",
    "DateTime",
    "Date Time",
    "Create Date",
    "ctime",
];

/// Views by camera: those of a video by frame, the others by time.
#[derive(Default)]
pub struct Cameras {
    pub video: BTreeMap<String, BTreeMap<usize, IndexT>>,
    pub photos: BTreeMap<String, Vec<(i64, IndexT)>>,
}

impl Cameras {
    /// Groups the views for which `keep` is true and that have a pose and an intrinsic.
    pub fn of(data: &SfmData, keep: impl Fn(&View) -> bool) -> Self {
        let mut cameras = Self::default();
        for view in data.views.values() {
            if !keep(view) || !data.is_pose_and_intrinsic_defined(view) {
                continue;
            }
            let mut name = format!("{}_{}", view.image.make(), view.image.model());
            if let Some(member) = view.rig {
                name += &format!("_{}", member.sub_pose);
            }
            let stem = Path::new(&view.image.path)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if let Some((frame, prefix, suffix)) = frame_number(&stem) {
                name = if prefix.is_empty() && suffix.is_empty() {
                    format!("Undefined_{name}")
                } else {
                    format!("{prefix}frame{suffix}_{name}")
                };
                cameras
                    .video
                    .entry(name)
                    .or_default()
                    .insert(frame as usize, view.id);
            } else {
                let key = view.image.metadata_value(DATE_NAMES).map_or(0, timestamp);
                cameras.photos.entry(name).or_default().push((key, view.id));
            }
        }
        for views in cameras.photos.values_mut() {
            views.sort_unstable();
        }
        cameras
    }

    /// The animated cameras, with the images that `image_path` names for each view. A video
    /// camera has a frame for each number from its first to its last, so that a frame without
    /// a view repeats the one before it.
    pub fn animated<'a>(
        &self,
        data: &'a SfmData,
        frame_rate: f64,
        image_path: impl Fn(&View) -> String,
    ) -> Vec<AnimatedCamera<'a>> {
        let keyframe = |id: IndexT| -> Option<Frame<'a>> {
            let view = data.views.get(&id)?;
            let (intrinsic, pose) = data.camera(view)?;
            Some(Frame::Key(Keyframe {
                pose,
                intrinsic,
                image_path: image_path(view),
                view: id,
                intrinsic_id: view.intrinsic?,
            }))
        };
        let mut cameras = Vec::new();
        for (name, frames) in &self.video {
            let (Some(&first), Some(&last)) = (frames.keys().next(), frames.keys().next_back())
            else {
                continue;
            };
            cameras.push(AnimatedCamera {
                name: name.clone(),
                start_frame: first,
                frame_rate,
                frames: (first..=last)
                    .map(|frame| {
                        frames
                            .get(&frame)
                            .and_then(|&id| keyframe(id))
                            .unwrap_or(Frame::Jump)
                    })
                    .collect(),
            });
        }
        for (name, views) in &self.photos {
            cameras.push(AnimatedCamera {
                name: name.clone(),
                // Upstream's defaults: the first frame is 1, at 24 images a second.
                start_frame: 1,
                frame_rate: 24.0,
                frames: views.iter().filter_map(|&(_, id)| keyframe(id)).collect(),
            });
        }
        cameras
    }
}

/// Upstream's way to write a set of image paths: `*` is any text, `?` one character, `@` one
/// or more digits and `#` one digit, and what is left is an ordinary expression.
pub fn filter_regex(filter: &str) -> anyhow::Result<Regex> {
    let expression = filter
        .replace('.', "\\.")
        .replace('@', "[0-9]+")
        .replace('#', "[0-9]")
        .replace('*', "(.*)")
        .replace('?', "(.)");
    Regex::new(&format!("^(?:{expression})$")).map_err(|error| {
        anyhow::anyhow!(
            "Invalid regex conversion, your input filter may be invalid.\n\
             Generated regex: '{expression}' ({error})"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_found_in_names() {
        let split = |s| frame_number(s);
        assert_eq!(split("0012"), Some((12, String::new(), String::new())));
        assert_eq!(split("img_0012"), Some((12, "img_".into(), String::new())));
        assert_eq!(
            split("frame0012_left"),
            Some((12, "frame".into(), "_left".into()))
        );
        // A suffix needs a letter.
        assert_eq!(split("a12_34"), Some((34, "a12_".into(), String::new())));
        assert_eq!(split("photo"), None);
    }

    #[test]
    fn dates_grow_with_time() {
        assert!(timestamp("2020:01:02 03:04:05") < timestamp("2020:01:02 03:04:06"));
        assert_eq!(timestamp("not a date"), -1);
    }

    #[test]
    fn filters_match_whole_paths() {
        let filter = filter_regex("/images/img_@.jpg").unwrap();
        assert!(filter.is_match("/images/img_012.jpg"));
        assert!(!filter.is_match("/images/img_012.jpg.png"));
        assert!(!filter.is_match("/images/img_.jpg"));
    }
}
