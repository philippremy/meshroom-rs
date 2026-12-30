//! The colors of the landmarks, taken from the images.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use av_core::IndexT;
use av_image::{ColorConfig, read_rgb};
use av_sfmdata::SfmData;
use av_system::progress::Progress;
use rayon::prelude::*;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("a landmark is observed by view {0}, which the scene does not have")]
    NoView(IndexT),
    #[error(transparent)]
    Image(#[from] av_image::Error),
    #[error("'{0}' is empty")]
    Empty(PathBuf),
}

/// Gives every landmark the color of the pixel at which one view sees it: of the views that
/// see it, the one that sees the most landmarks, so that few images are read.
pub fn colorize(sfm: &mut SfmData, colors: &ColorConfig, progress: &Progress) -> Result<(), Error> {
    let mut seen: BTreeMap<IndexT, usize> = BTreeMap::new();
    for landmark in sfm.landmarks.values() {
        for &view in landmark.observations.keys() {
            *seen.entry(view).or_default() += 1;
        }
    }
    let mut order: Vec<(IndexT, usize)> = seen.into_iter().collect();
    // Of views that see as many, the one with the lower id comes first.
    order.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
    let rank: BTreeMap<IndexT, usize> = order.iter().map(|&(view, _)| view).zip(0..).collect();

    // For each view, the landmarks it colors and where it sees them.
    let mut tasks: BTreeMap<IndexT, Vec<(IndexT, [f64; 2])>> = BTreeMap::new();
    for (&id, landmark) in &sfm.landmarks {
        let chosen = landmark
            .observations
            .iter()
            .min_by_key(|(view, _)| rank[view]);
        if let Some((&view, observation)) = chosen {
            let at = [observation.position.x, observation.position.y];
            tasks.entry(view).or_default().push((id, at));
        }
    }

    progress.start().set_total(tasks.len() as u64);
    let found: Vec<Vec<(IndexT, [u8; 3])>> = tasks
        .into_par_iter()
        .map(|(view, landmarks)| {
            let path = &sfm.views.get(&view).ok_or(Error::NoView(view))?.image.path;
            let image = read_rgb(Path::new(path), colors)?;
            if image.width == 0 || image.height == 0 {
                return Err(Error::Empty(path.into()));
            }
            // A marker's center may lie outside the image.
            let inside = |value: f64, size: usize| value.clamp(0.0, (size - 1) as f64) as usize;
            progress.add(1);
            Ok(landmarks
                .into_iter()
                .map(|(id, [x, y])| {
                    let at = inside(y, image.height) * image.width + inside(x, image.width);
                    (id, image.pixels[at])
                })
                .collect())
        })
        .collect::<Result<_, _>>()?;

    for (id, color) in found.into_iter().flatten() {
        if let Some(landmark) = sfm.landmarks.get_mut(&id) {
            landmark.color = color;
        }
    }
    Ok(())
}
