//! Choosing which images to match with each other.

use std::collections::BTreeMap;

use av_core::IndexT;
use av_sfmdata::SfmData;
use av_system::progress::Progress;

use crate::pairs::Pairs;
use crate::voctree::{Database, Document};

/// Every view with every other.
pub fn exhaustive(data: &SfmData, pairs: &mut Pairs) {
    for &first in data.views.keys() {
        for (&second, _) in data.views.range(first..).skip(1) {
            pairs.insert((first, second));
        }
    }
}

/// Every view of one scene with every view of another.
pub fn between(first: &SfmData, second: &SfmData, pairs: &mut Pairs) {
    for &a in first.views.keys() {
        pairs.extend(second.views.keys().map(|&b| (a, b)));
    }
}

/// Each view with itself.
pub fn mirrored(data: &SfmData, pairs: &mut Pairs) {
    pairs.extend(data.views.keys().map(|&view| (view, view)));
}

fn ordered(a: IndexT, b: IndexT) -> (IndexT, IndexT) {
    (a.min(b), a.max(b))
}

/// Each view with the `neighbours` that follow it when sorted by image path, or with all of
/// them for 0.
pub fn sequential(data: &SfmData, neighbours: usize, pairs: &mut Pairs) {
    let mut views: Vec<(&str, IndexT)> = data
        .views
        .values()
        .map(|view| (view.image.path.as_str(), view.id))
        .collect();
    views.sort_unstable();
    let neighbours = if neighbours == 0 {
        views.len()
    } else {
        neighbours
    };
    for (i, &(_, view)) in views.iter().enumerate() {
        for &(_, other) in views[i + 1..].iter().take(neighbours) {
            pairs.insert(ordered(view, other));
        }
    }
}

/// Each query with the `count` images of the database most like it, or with all of them for 0.
/// The queries are the views of one scene: pairs within it are ordered, pairs across it keep
/// the query first.
pub fn similar(
    queries: &BTreeMap<IndexT, Document>,
    database: &Database,
    count: usize,
    pairs: &mut Pairs,
    progress: &Progress,
) {
    for (&view, document) in queries {
        for other in database.most_similar(document, view, count) {
            pairs.insert(if queries.contains_key(&other) {
                ordered(view, other)
            } else {
                (view, other)
            });
        }
        progress.add(1);
    }
}

#[derive(Debug, thiserror::Error)]
pub enum KeyframesError {
    #[error("the number of keyframes must be greater than 0")]
    NoWindow,
    #[error("there are no keyframes")]
    NoKeyframes,
    #[error("the keyframe view {0} is not among all the views")]
    Unknown(IndexT),
    #[error("the view {0} has no frameId")]
    NoFrame(IndexT),
    #[error("the frameId {frame} is shared by the views {first} and {second}")]
    SharedFrame {
        frame: IndexT,
        first: IndexT,
        second: IndexT,
    },
}

/// Each view with those before and after it in time, on either side up to and including the
/// `count`th keyframe.
pub fn keyframes_window(
    all: &SfmData,
    keyframes: &SfmData,
    count: usize,
    pairs: &mut Pairs,
) -> Result<(), KeyframesError> {
    if count == 0 {
        return Err(KeyframesError::NoWindow);
    }
    if keyframes.views.is_empty() {
        return Err(KeyframesError::NoKeyframes);
    }
    if let Some(&view) = keyframes
        .views
        .keys()
        .find(|&view| !all.views.contains_key(view))
    {
        return Err(KeyframesError::Unknown(view));
    }

    let mut frames = BTreeMap::new();
    for view in all.views.values() {
        let frame = view.frame.ok_or(KeyframesError::NoFrame(view.id))?;
        if let Some(first) = frames.insert(frame, view.id) {
            return Err(KeyframesError::SharedFrame {
                frame,
                first,
                second: view.id,
            });
        }
    }
    let views: Vec<IndexT> = frames.into_values().collect();

    for (i, &view) in views.iter().enumerate() {
        let mut pair_up_to_window = |side: &mut dyn Iterator<Item = &IndexT>| {
            let mut reached = 0;
            for &other in side {
                pairs.insert(ordered(view, other));
                reached += usize::from(keyframes.views.contains_key(&other));
                if reached == count {
                    break;
                }
            }
        };
        pair_up_to_window(&mut views[..i].iter().rev());
        pair_up_to_window(&mut views[i + 1..].iter());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use av_sfmdata::{ImageInfo, View};

    use super::*;

    /// Views given as identifier, image path and frame.
    fn scene(views: &[(IndexT, &str, IndexT)]) -> SfmData {
        let mut data = SfmData::default();
        for &(id, path, frame) in views {
            let view = View {
                id,
                pose: None,
                rig: None,
                frame: Some(frame),
                image_group: None,
                intrinsic: None,
                resection: None,
                independent_pose: true,
                image: ImageInfo {
                    path: path.to_owned(),
                    ..ImageInfo::default()
                },
                ancestors: Vec::new(),
            };
            data.views.insert(id, view);
        }
        data
    }

    fn four() -> SfmData {
        scene(&[
            (10, "a/1.jpg", 3),
            (20, "a/10.jpg", 0),
            (30, "a/2.jpg", 1),
            (40, "a/3.jpg", 2),
        ])
    }

    #[test]
    fn exhaustive_pairs_each_view_once() {
        let mut pairs = Pairs::new();
        exhaustive(&four(), &mut pairs);
        let expected = [(10, 20), (10, 30), (10, 40), (20, 30), (20, 40), (30, 40)];
        assert_eq!(pairs, Pairs::from(expected));
    }

    #[test]
    fn neighbours_go_by_the_text_of_the_path() {
        // 1.jpg, 10.jpg, 2.jpg, 3.jpg
        let mut pairs = Pairs::new();
        sequential(&four(), 1, &mut pairs);
        assert_eq!(pairs, Pairs::from([(10, 20), (20, 30), (30, 40)]));

        let mut all = Pairs::new();
        sequential(&four(), 0, &mut all);
        assert_eq!(all.len(), 6);
    }

    #[test]
    fn window_reaches_the_next_keyframe_on_each_side() {
        // By frame: 20, 30, 40, 10. The keyframes are 30 and 10.
        let keyframes = scene(&[(10, "", 3), (30, "", 1)]);
        let mut pairs = Pairs::new();
        keyframes_window(&four(), &keyframes, 1, &mut pairs).unwrap();
        let expected = [(20, 30), (30, 40), (10, 30), (10, 40)];
        assert_eq!(pairs, Pairs::from(expected));
    }
}
