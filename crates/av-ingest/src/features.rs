//! Extracts the features of views and writes them next to each other in one folder, as
//! upstream's `FeatureExtractor` does.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use av_camera::{FisheyeCircle, Projection};
use av_features::sift::Describer;
use av_features::vlfeat::Buffers;
use av_features::{PointFeature, Regions};
use av_image::{ColorConfig, Mask};
use av_sfmdata::{SfmData, View};
use av_system::progress::Progress;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Image(#[from] av_image::Error),
    #[error("cannot write '{path}': {source}")]
    Write { path: PathBuf, source: io::Error },
    #[error(
        "cannot extract features from '{0}': images whose pixels are not square \
         (PixelAspectRatio) are not supported yet"
    )]
    PixelAspectRatio(String),
}

/// Images that hide parts of views from the extraction.
#[derive(Clone, Debug)]
pub struct Masks {
    pub folder: PathBuf,
    pub extension: String,
    /// Keep the features on the black pixels instead.
    pub invert: bool,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub describers: Vec<Describer>,
    pub output: PathBuf,
    pub masks: Option<Masks>,
}

/// A view with the describers that have yet to be run on it.
pub struct Job<'a> {
    view: &'a View,
    describers: Vec<&'a Describer>,
}

impl Job<'_> {
    /// An estimate of the memory the job takes, in bytes. Describers run one after another.
    pub fn memory_needed(&self) -> u64 {
        let (width, height) = (self.view.image.width, self.view.image.height);
        self.describers
            .iter()
            .map(|d| d.memory_needed(width as usize, height as usize))
            .max()
            .unwrap_or(0)
    }
}

/// The work left to do for `views`. Files that exist are kept.
pub fn plan<'a>(views: &[&'a View], settings: &'a Settings) -> Vec<Job<'a>> {
    views
        .iter()
        .filter_map(|&view| {
            let describers: Vec<&Describer> = settings
                .describers
                .iter()
                .filter(|describer| {
                    let (features, descriptors) = files(&settings.output, view, describer);
                    !(features.exists() && descriptors.exists())
                })
                .collect();
            (!describers.is_empty()).then_some(Job { view, describers })
        })
        .collect()
}

/// The `.feat` and `.desc` files of a view.
fn files(output: &Path, view: &View, describer: &Describer) -> (PathBuf, PathBuf) {
    let stem = format!("{}.{}", view.id, describer.kind());
    (
        output.join(format!("{stem}.feat")),
        output.join(format!("{stem}.desc")),
    )
}

/// Runs the jobs, `images` at a time. Each image is itself processed by the threads of
/// rayon's pool. The first failure stops the extraction. `progress` counts the jobs.
pub fn run(
    data: &SfmData,
    jobs: &[Job],
    settings: &Settings,
    colors: &ColorConfig,
    images: usize,
    progress: &Progress,
) -> Result<(), Error> {
    progress.set_total(jobs.len() as u64);
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let failure = Mutex::new(None);
    thread::scope(|scope| {
        for _ in 0..images.clamp(1, jobs.len().max(1)) {
            scope.spawn(|| {
                let mut buffers = Buffers::default();
                while !failed.load(Ordering::Relaxed) {
                    let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) else {
                        break;
                    };
                    if let Err(error) = extract(data, job, settings, colors, &mut buffers) {
                        failed.store(true, Ordering::Relaxed);
                        if let Ok(mut failure) = failure.lock() {
                            failure.get_or_insert(error);
                        }
                    }
                    progress.add(1);
                }
            });
        }
    });
    match failure.into_inner() {
        Ok(Some(error)) => Err(error),
        _ => Ok(()),
    }
}

fn extract(
    data: &SfmData,
    job: &Job,
    settings: &Settings,
    colors: &ColorConfig,
    buffers: &mut Buffers,
) -> Result<(), Error> {
    let view = job.view;
    let path = &view.image.path;
    let ratio = view.image.metadata.get("PixelAspectRatio");
    if ratio
        .and_then(|r| r.trim().parse::<f64>().ok())
        .is_some_and(|r| r != 1.0)
    {
        return Err(Error::PixelAspectRatio(path.clone()));
    }
    let image = av_image::read_gray(Path::new(path), colors)?;
    let mask = match &settings.masks {
        Some(masks) => find_mask(masks, view, colors)?,
        None => None,
    };
    let circle = fisheye_circle(data, view);
    for describer in &job.describers {
        let kind = describer.kind();
        tracing::info!("Extracting {kind} features from view '{path}'");
        let mut regions = describer.describe(&image.pixels, image.width, image.height, buffers);
        hide(&mut regions, circle, mask.as_ref(), settings);
        let (features, descriptors) = files(&settings.output, view, describer);
        regions
            .write_features(&features)
            .map_err(|source| Error::Write {
                path: features,
                source,
            })?;
        regions
            .write_descriptors(&descriptors)
            .map_err(|source| Error::Write {
                path: descriptors,
                source,
            })?;
        tracing::info!(
            "{} {kind} features extracted from view '{path}'",
            regions.features.len()
        );
    }
    Ok(())
}

/// The mask of a view, if the folder has one: named by the view's id, or else like its image.
fn find_mask(masks: &Masks, view: &View, colors: &ColorConfig) -> Result<Option<Mask>, Error> {
    let by_id = PathBuf::from(view.id.to_string());
    let by_name = PathBuf::from(Path::new(&view.image.path).file_name().unwrap_or_default());
    for name in [by_id, by_name] {
        let path = masks.folder.join(name.with_extension(&masks.extension));
        if fs::exists(&path).unwrap_or(false) {
            return Ok(Some(av_image::read_mask(&path, colors)?));
        }
    }
    Ok(None)
}

/// The image circle of the view's camera, if it is a fisheye with a known one.
fn fisheye_circle<'a>(data: &'a SfmData, view: &View) -> Option<&'a FisheyeCircle> {
    match &data.intrinsics.get(&view.intrinsic?)?.projection {
        Projection::Equidistant(circle) if circle.radius > 1.0 => Some(circle),
        _ => None,
    }
}

/// Removes the features outside the image circle or on hidden parts of the mask.
fn hide(
    regions: &mut Regions,
    circle: Option<&FisheyeCircle>,
    mask: Option<&Mask>,
    settings: &Settings,
) {
    if circle.is_none() && mask.is_none() {
        return;
    }
    let invert = settings.masks.as_ref().is_some_and(|m| m.invert);
    regions.retain(|feature: &PointFeature| {
        let (x, y) = (f64::from(feature.x), f64::from(feature.y));
        if circle.is_some_and(|c| (x - c.center.x).hypot(y - c.center.y) > c.radius) {
            return false;
        }
        let Some(mask) = mask else {
            return true;
        };
        // The feature and the four points one scale away from it.
        let scale = f64::from(feature.scale);
        [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (0.0, 0.0)]
            .into_iter()
            .all(|(dx, dy)| {
                // Truncated, so that positions just left of the image count as inside.
                let px = (x + scale * dx) as i64;
                let py = (y + scale * dy) as i64;
                let inside =
                    (0..mask.width as i64).contains(&px) && (0..mask.height as i64).contains(&py);
                !inside || mask.set[py as usize * mask.width + px as usize] != invert
            })
    });
}
