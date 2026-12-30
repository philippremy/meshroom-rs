//! Choosing the frames of a video that a reconstruction starts from: sharp ones, with enough
//! motion between them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use av_camera::Intrinsic;
use av_core::IndexT;
use av_image::{ColorConfig, RgbImage, SensorDatabase, read_rgb};
use av_sfmdata::{ImageGroupKind, Rig, RigMember, SfmData, SubPose, SubPoseStatus};
use av_system::progress::Progress;
use av_video::Video;
use rayon::prelude::*;

use crate::flow::{Plane, dense_flow};
use av_ingest::intrinsics;
use av_ingest::views::{self, ViewIds, add_views, new_view, number_in_name};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Views(#[from] views::Error),
    #[error(transparent)]
    Image(#[from] av_image::Error),
    #[error(transparent)]
    Video(#[from] av_video::Error),
    #[error("a sharpness window needs at least 4 pixels")]
    SmallWindow,
    #[error("the sharpness window of {window} pixels is larger than the frames' {width}x{height}")]
    Window {
        window: usize,
        width: usize,
        height: usize,
    },
    #[error("the flow's cells of {cell} pixels must be from 1 to the frames' width, {width}")]
    Cell { cell: usize, width: usize },
    #[error("the mask '{0}' does not have its image's size")]
    MaskSize(PathBuf),
    #[error("the folder with the masks has {masks} for {frames} images")]
    MaskCount { masks: usize, frames: usize },
    #[error("none of the images can be read")]
    NoFrames,
    #[error("cannot write '{path}': {source}")]
    Write {
        path: PathBuf,
        source: Box<av_image::Error>,
    },
}

/// A picture of one channel with 8 bits.
struct Gray {
    width: usize,
    height: usize,
    values: Vec<u8>,
}

impl Gray {
    fn row(&self, y: usize) -> &[u8] {
        &self.values[y * self.width..][..self.width]
    }

    fn plane(&self) -> Plane {
        Plane {
            width: self.width,
            height: self.height,
            values: self.values.iter().map(|&v| f32::from(v)).collect(),
        }
    }

    /// The brightness, at no more than the given width; 0: at the image's.
    fn new(image: &RgbImage, width: usize) -> Self {
        // As upstream weighs them, which has red and blue swapped.
        let gray = Self {
            width: image.width,
            height: image.height,
            values: (image.pixels.iter())
                .map(|&[r, g, b]| {
                    let sum = 3735 * u32::from(r) + 19235 * u32::from(g) + 9798 * u32::from(b);
                    ((sum + (1 << 14)) >> 15) as u8
                })
                .collect(),
        };
        if width == 0 || gray.width <= width {
            return gray;
        }
        let height = gray.height as f64 * width as f64 / gray.width as f64;
        gray.resized(width, (height as usize).max(1))
    }

    /// OpenCV's bilinear resizing of 8 bits.
    fn resized(&self, width: usize, height: usize) -> Self {
        let mut values = Vec::with_capacity(width * height);
        if self.width == 2 * width && self.height == 2 * height {
            for y in 0..height {
                let (above, below) = (self.row(2 * y), self.row(2 * y + 1));
                values.extend((0..width).map(|x| {
                    let sum = [
                        above[2 * x],
                        above[2 * x + 1],
                        below[2 * x],
                        below[2 * x + 1],
                    ]
                    .map(u32::from)
                    .iter()
                    .sum::<u32>();
                    ((sum + 2) >> 2) as u8
                }));
            }
        } else {
            // The two pixels each new one lies between, and their shares of 2048.
            let places = |old: usize, new: usize| -> Vec<([usize; 2], [i32; 2])> {
                let scale = old as f64 / new as f64;
                (0..new)
                    .map(|k| {
                        let at = ((k as f64 + 0.5) * scale - 0.5) as f32;
                        let first = at.floor();
                        let share = at - first;
                        let place = |k: f32| (k.max(0.0) as usize).min(old - 1);
                        let whole = |v: f32| (v * 2048.0).round_ties_even() as i32;
                        (
                            [place(first), place(first + 1.0)],
                            [whole(1.0 - share), whole(share)],
                        )
                    })
                    .collect()
            };
            let columns = places(self.width, width);
            let across = |y: usize| -> Vec<i32> {
                let row = self.row(y);
                (columns.iter())
                    .map(|([a, b], [p, q])| i32::from(row[*a]) * p + i32::from(row[*b]) * q)
                    .collect()
            };
            for ([a, b], [p, q]) in places(self.height, height) {
                let rows = across(a).into_iter().zip(across(b));
                values.extend(rows.map(|(a, b)| {
                    let sum = ((p * (a >> 4)) >> 16) + ((q * (b >> 4)) >> 16);
                    ((sum + 2) >> 2).clamp(0, 255) as u8
                }));
            }
        }
        Self {
            width,
            height,
            values,
        }
    }
}

/// The sums over all pixels above and left of each corner.
struct Sums {
    stride: usize,
    values: Vec<f64>,
}

impl Sums {
    fn new(width: usize, height: usize, value: impl Fn(usize, usize) -> f64) -> Self {
        let stride = width + 1;
        let mut values = vec![0.0; stride * (height + 1)];
        for y in 0..height {
            let mut row = 0.0;
            for x in 0..width {
                row += value(x, y);
                values[(y + 1) * stride + x + 1] = values[y * stride + x + 1] + row;
            }
        }
        Self { stride, values }
    }

    /// Over the pixels from `(x, y)` on.
    fn over(&self, (x, y): (usize, usize), (width, height): (usize, usize)) -> f64 {
        let at = |x: usize, y: usize| self.values[y * self.stride + x];
        at(x + width, y + height) + at(x, y) - at(x + width, y) - at(x, y + height)
    }
}

/// How sharp an image is at its sharpest: the largest standard deviation of its Laplacian in
/// any square of `window` pixels, of the pixels that the mask, if any, does not cover. Squares
/// of which it covers more than half do not count.
fn sharpness(image: &Gray, window: usize, mask: Option<&Gray>) -> Result<f64, Error> {
    let (width, height) = (image.width, image.height);
    if window < 4 {
        return Err(Error::SmallWindow);
    }
    if window > width || window > height {
        return Err(Error::Window {
            window,
            width,
            height,
        });
    }
    // Mirrored at the border.
    let inside = |k: isize, count: usize| -> usize {
        let last = count as isize - 1;
        let k = k.abs();
        (if k > last { 2 * last - k } else { k }) as usize
    };
    let laplacian = Plane {
        width,
        height,
        values: (0..width * height)
            .map(|k| {
                let (x, y) = ((k % width) as isize, (k / width) as isize);
                let at = |x: isize, y: isize| {
                    f32::from(image.values[inside(y, height) * width + inside(x, width)])
                };
                at(x - 1, y) + at(x + 1, y) + at(x, y - 1) + at(x, y + 1) - 4.0 * at(x, y)
            })
            .collect(),
    };
    let seen = |x: usize, y: usize| mask.is_none_or(|mask| mask.row(y)[x] != 0);
    let value = |x: usize, y: usize| {
        if seen(x, y) {
            f64::from(laplacian.values[y * width + x])
        } else {
            0.0
        }
    };
    let sums = Sums::new(width, height, value);
    let squares = Sums::new(width, height, |x, y| value(x, y).powi(2));
    let counts = mask.map(|_| Sums::new(width, height, |x, y| f64::from(u8::from(seen(x, y)))));
    let whole = (window * window) as f64;
    let deviation = |x: usize, y: usize| {
        let size = (window, window);
        let count = (counts.as_ref()).map_or(whole, |counts| counts.over((x, y), size));
        if count < 0.5 * whole {
            return 0.0;
        }
        let sum = sums.over((x, y), size);
        let variance = (squares.over((x, y), size) - sum * sum / count) / count;
        variance.max(0.0).sqrt()
    };
    // The last square of a row ends at the image's border, as does the last row, of which
    // upstream looks at the last square alone.
    let (right, bottom) = (width - window, height - window);
    let mut sharpest: f64 = 0.0;
    for y in (1..=bottom).step_by(window / 4) {
        for x in (1..=right).step_by(window / 4) {
            sharpest = sharpest.max(deviation(x, y));
        }
        sharpest = sharpest.max(deviation(right, y));
    }
    Ok(sharpest.max(deviation(right, bottom)))
}

/// How far the image moves: the median over square cells of the length of the mean flow in
/// each. Cells that the mask covers by half do not count.
fn motion([u, v]: &[Plane; 2], cell: usize, mask: Option<&Gray>) -> f64 {
    let (width, height) = (u.width, u.height);
    let mut lengths = Vec::new();
    for top in (0..height).step_by(cell) {
        for left in (0..width).step_by(cell) {
            let (right, bottom) = ((left + cell).min(width), (top + cell).min(height));
            let size = (right - left) * (bottom - top);
            let seen = |x: usize, y: usize| mask.is_none_or(|mask| mask.row(y)[x] != 0);
            let mut count = 0;
            let mut sum = [0.0f64; 2];
            for y in top..bottom {
                for x in left..right {
                    if !seen(x, y) {
                        continue;
                    }
                    count += 1;
                    // As upstream, which leaves out a cell's first row and column in the sum.
                    if x > left && y > top {
                        sum[0] += f64::from(u.values[y * width + x]);
                        sum[1] += f64::from(v.values[y * width + x]);
                    }
                }
            }
            if 2 * count > size {
                lengths.push(sum[0].hypot(sum[1]) / count as f64);
            }
        }
    }
    lengths.sort_by(f64::total_cmp);
    let middle = lengths.len() / 2;
    match lengths.len() {
        0 => 0.0,
        n if n % 2 == 0 => (lengths[middle - 1] + lengths[middle]) / 2.0,
        _ => lengths[middle],
    }
}

/// Where the frames of a camera are, in their order.
#[derive(Clone, Debug)]
pub enum Frames {
    Images(Vec<PathBuf>),
    Video(Video),
}

impl Frames {
    pub fn len(&self) -> usize {
        match self {
            Self::Images(images) => images.len(),
            Self::Video(video) => video.info().frames,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn is_video(&self) -> bool {
        matches!(self, Self::Video(_))
    }

    /// Reads them, best in their order.
    pub fn reader(&self) -> FrameReader<'_> {
        FrameReader {
            frames: self,
            open: None,
        }
    }
}

/// Reads the frames of a camera, for one thread.
pub struct FrameReader<'a> {
    frames: &'a Frames,
    open: Option<av_video::Frames<'a>>,
}

impl FrameReader<'_> {
    pub fn read(&mut self, index: usize, colors: &ColorConfig) -> Result<RgbImage, Error> {
        /// As many frames of a video are rather passed over than jumped, which starts anew at
        /// the last frame that is stored whole.
        const PASSED: usize = 30;
        let video = match self.frames {
            Frames::Images(images) => return Ok(read_rgb(&images[index], colors)?),
            Frames::Video(video) => video,
        };
        let frames = match self.open.take() {
            Some(open) if (open.number()..=open.number() + PASSED).contains(&index) => open,
            _ => video.frames(index)?,
        };
        let frames = self.open.insert(frames);
        while frames.number() < index {
            // One that cannot be read is no loss here.
            let _ = frames.skip_frame();
        }
        let frame = (frames.next()).unwrap_or_else(|| {
            Err(av_video::Error::Frame {
                path: video.path().to_owned(),
                frame: index,
                reason: "there are fewer frames".to_owned(),
            })
        })?;
        Ok(RgbImage {
            width: frame.width,
            height: frame.height,
            pixels: frame.pixels,
        })
    }
}

/// The frames of one camera.
#[derive(Clone, Debug)]
pub struct Media {
    pub frames: Frames,
    /// One for each frame, or none: where it is black, a frame is not looked at.
    pub masks: Vec<PathBuf>,
}

/// The images of a folder by their names, or the one that a path names.
pub fn list_frames(path: &Path) -> Result<Vec<PathBuf>, Error> {
    if !path.is_dir() {
        return Ok(vec![path.to_owned()]);
    }
    let failed = |source| views::Error::Io {
        path: path.to_owned(),
        source,
    };
    let mut frames = Vec::new();
    for entry in std::fs::read_dir(path).map_err(failed)? {
        let file = entry.map_err(failed)?.path();
        let hidden = (file.file_name()).is_none_or(|name| name.to_string_lossy().starts_with('.'));
        if av_image::is_image(&file) && !hidden {
            frames.push(file);
        }
    }
    frames.sort();
    Ok(frames)
}

/// The masks for frames, of a folder's: those named like them, or else as many as there are
/// frames, in the same order. The frames of a video have no names.
pub fn match_masks(frames: &Frames, masks: Vec<PathBuf>) -> Result<Vec<PathBuf>, Error> {
    let named: BTreeMap<_, _> = (masks.iter())
        .filter_map(|mask| Some((mask.file_stem()?, mask)))
        .collect();
    let same: Option<Vec<PathBuf>> = match frames {
        Frames::Images(images) => (images.iter())
            .map(|image| named.get(image.file_stem()?).map(|&mask| mask.clone()))
            .collect(),
        Frames::Video(_) => None,
    };
    match same {
        Some(same) => Ok(same),
        None if masks.len() == frames.len() => Ok(masks),
        None => Err(Error::MaskCount {
            masks: masks.len(),
            frames: frames.len(),
        }),
    }
}

/// How the frames are looked at.
#[derive(Clone, Copy, Debug)]
pub struct ScoreOptions {
    /// Whether the sharpness is wanted; without, all frames are equally sharp.
    pub sharpness: bool,
    /// The widths the frames are shrunk to; 0: none.
    pub sharpness_width: usize,
    pub flow_width: usize,
    pub sharpness_window: usize,
    pub flow_cell: usize,
    /// The fewest frames in a row for one thread.
    pub min_block: usize,
}

/// What is known of each frame; for a rig, the worst of its cameras. -1 where a frame cannot
/// be read, and for the motion of one without a frame before it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scores {
    pub sharpness: Vec<f64>,
    /// How far the image moved since the frame before, in pixels.
    pub motion: Vec<f64>,
    /// The smaller side of the images that the motion was measured in.
    pub side: usize,
}

/// Told the camera, frame and flow.
pub type FlowSink<'a> = dyn Fn(usize, usize, &[Plane; 2]) -> Result<(), Error> + Sync + 'a;

struct Frame {
    gray: Gray,
    mask: Option<Gray>,
    sharpness: f64,
}

fn read_frame(
    media: &Media,
    reader: &mut FrameReader,
    index: usize,
    options: &ScoreOptions,
    with_sharpness: bool,
    colors: &ColorConfig,
) -> Result<Option<Frame>, Error> {
    let image = match reader.read(index, colors) {
        Ok(image) => image,
        Err(error) => {
            tracing::warn!("a frame is left out: {error}");
            return Ok(None);
        }
    };
    let mask = match media.masks.get(index) {
        Some(path) => {
            let mask = read_rgb(path, colors)?;
            if (mask.width, mask.height) != (image.width, image.height) {
                return Err(Error::MaskSize(path.clone()));
            }
            Some(mask)
        }
        None => None,
    };
    let shrunk = |width: usize| {
        (
            Gray::new(&image, width),
            mask.as_ref().map(|m| Gray::new(m, width)),
        )
    };
    let mut sharp = 1.0;
    if with_sharpness && options.sharpness {
        let (gray, mask) = shrunk(options.sharpness_width);
        sharp = sharpness(&gray, options.sharpness_window, mask.as_ref())?;
    }
    let (gray, mask) = shrunk(options.flow_width);
    if options.flow_cell == 0 || options.flow_cell > gray.width {
        return Err(Error::Cell {
            cell: options.flow_cell,
            width: gray.width,
        });
    }
    Ok(Some(Frame {
        gray,
        mask,
        sharpness: sharp,
    }))
}

/// Looks at every frame that all cameras have. Counts them in `progress`.
pub fn score(
    media: &[Media],
    options: &ScoreOptions,
    colors: &ColorConfig,
    flows: Option<&FlowSink>,
    progress: &Progress,
) -> Result<Scores, Error> {
    let count = media.iter().map(|m| m.frames.len()).min().unwrap_or(0);
    if count == 0 {
        return Err(Error::NoFrames);
    }
    progress.set_total((count * media.len()) as u64);
    let block = (count / rayon::current_num_threads() + 1).max(options.min_block.max(1));
    let blocks: Vec<(usize, usize)> = (0..media.len())
        .flat_map(|camera| (0..count).step_by(block).map(move |first| (camera, first)))
        .collect();
    let scored: Vec<Vec<(f64, f64, usize)>> = blocks
        .par_iter()
        .map(|&(camera, first)| {
            let media = &media[camera];
            let mut reader = media.frames.reader();
            let mut read =
                |index, sharp| read_frame(media, &mut reader, index, options, sharp, colors);
            // The last one before the block that can be read.
            let mut before = None;
            for index in (0..first).rev() {
                before = read(index, false)?;
                if before.is_some() {
                    break;
                }
            }
            let mut scores = Vec::new();
            for index in first..(first + block).min(count) {
                let Some(frame) = read(index, true)? else {
                    scores.push((-1.0, -1.0, 0));
                    progress.add(1);
                    continue;
                };
                let gray = &frame.gray;
                let same = |b: &Frame| (b.gray.width, b.gray.height) == (gray.width, gray.height);
                let mut moved = -1.0;
                if let Some(before) = before.as_ref().filter(|before| same(before)) {
                    let flow = dense_flow(&gray.plane(), &before.gray.plane());
                    moved = motion(&flow, options.flow_cell, frame.mask.as_ref());
                    if let Some(flows) = flows {
                        flows(camera, index, &flow)?;
                    }
                }
                scores.push((frame.sharpness, moved, gray.width.min(gray.height)));
                before = Some(frame);
                progress.add(1);
            }
            Ok(scores)
        })
        .collect::<Result<_, Error>>()?;
    let mut scores = Scores {
        sharpness: vec![f64::INFINITY; count],
        motion: vec![f64::INFINITY; count],
        side: 0,
    };
    for (&(_, first), scored) in blocks.iter().zip(scored) {
        for (k, (sharpness, motion, side)) in scored.into_iter().enumerate() {
            let k = first + k;
            scores.sharpness[k] = scores.sharpness[k].min(sharpness);
            scores.motion[k] = scores.motion[k].min(motion);
            if scores.side == 0 {
                scores.side = side;
            }
        }
    }
    if scores.side == 0 {
        return Err(Error::NoFrames);
    }
    Ok(scores)
}

/// Frames at even steps, between `min_step` and `max_step` (0: no limit) if `max_frames`
/// (0: no limit) allows it.
pub fn select_evenly(
    count: usize,
    min_step: usize,
    max_step: usize,
    max_frames: usize,
) -> Vec<usize> {
    let mut step = min_step;
    if max_step > 0 {
        step += max_step.saturating_sub(min_step) / 2;
    }
    if max_frames > 0 && count / max_frames > step {
        step = count / max_frames + 1;
        if max_step > 0 {
            step = step.min(max_step);
        }
    }
    let limit = if max_frames > 0 {
        max_frames
    } else {
        usize::MAX
    };
    (0..count).step_by(step.max(1)).take(limit).collect()
}

/// Splits the frames where the motion adds up to `step`: where each part starts, and the last
/// frame.
fn split_by_motion(motion: &[f64], step: f32) -> Vec<usize> {
    let last = motion.len() - 1;
    let mut limits = vec![0];
    let mut moved = 0.0;
    for (index, &motion) in motion.iter().enumerate().take(last).skip(1) {
        moved += motion.max(0.0);
        if moved >= f64::from(step) {
            limits.push(index);
            moved = 0.0;
        }
    }
    limits.push(last);
    limits
}

/// The sharpest frame of each part in which the image moves by `displacement` percent of its
/// smaller side. The parts are made smaller or larger until there are at least `min_frames`
/// and at most `max_frames` (0: no limit).
pub fn select_by_motion(
    scores: &Scores,
    displacement: f32,
    min_frames: usize,
    max_frames: usize,
) -> Vec<usize> {
    /// By how much the motion of a part is changed at a time.
    const CHANGE: f64 = 0.5;
    let count = scores.motion.len();
    if count <= 1 {
        return (0..count).collect();
    }
    let mut step = (f64::from(displacement * scores.side as f32) / 100.0) as f32;
    let mut limits = split_by_motion(&scores.motion, step);
    if limits.len() - 1 < min_frames {
        while limits.len() - 1 < min_frames {
            step = (f64::from(step) - CHANGE).max(0.0) as f32;
            if step == 0.0 {
                tracing::info!("the image moves too little: the frames are split evenly");
                limits = vec![0];
                limits.extend((1..count - 1).step_by(count / min_frames + 1));
                limits.push(count - 1);
                break;
            }
            limits = split_by_motion(&scores.motion, step);
        }
    } else if max_frames > 0 {
        while limits.len() - 1 > max_frames {
            step = (f64::from(step) + CHANGE) as f32;
            limits = split_by_motion(&scores.motion, step);
        }
    }
    (limits.windows(2))
        .map(|part| {
            let (first, size) = (part[0], part[1] - part[0]);
            // From 1 at the ends of the part to 2 in its middle.
            let mut weights = vec![2.0; size];
            let decrease = 1.0 / ((size as f64 - 1.0) / 2.0);
            let mut weight = 2.0f32;
            for k in (0..size.saturating_sub(1) / 2).rev() {
                weight = (f64::from(weight) - decrease) as f32;
                weights[k] = f64::from(weight);
                weights[size - 1 - k] = f64::from(weight);
            }
            // Without a sharp one, that in the middle.
            let mut best = (0.0, first + size / 2);
            for (index, weight) in (first..part[1]).zip(weights) {
                let sharpness = scores.sharpness[index] * weight;
                if sharpness > best.0 {
                    best = (sharpness, index);
                }
            }
            best.1
        })
        .collect()
}

/// The views of a scene in the order they are looked at: by the camera's serial number, then
/// by frame.
pub fn ordered_views(sfm: &SfmData) -> Vec<IndexT> {
    let serial = |id: Option<IndexT>| {
        (id.and_then(|id| sfm.intrinsics.get(&id))).map(|camera| camera.serial_number.as_str())
    };
    let mut views: Vec<_> = sfm.views.values().collect();
    views.sort_by_key(|view| {
        let frame = view.frame.unwrap_or(av_core::UNDEFINED_INDEX);
        (serial(view.intrinsic), frame, view.id)
    });
    views.iter().map(|view| view.id).collect()
}

/// Splits a scene into the keyframes and the others. `selected` is by [`ordered_views`]; views
/// that have a camera are always keyframes, and keep it.
pub fn split_scene(sfm: &SfmData, selected: &[bool]) -> [SfmData; 2] {
    // Neither part is a whole sequence any more.
    let groups = (sfm.image_groups.keys())
        .map(|&id| (id, ImageGroupKind::Set))
        .collect();
    let empty = SfmData {
        image_groups: groups,
        rigs: sfm.rigs.clone(),
        ..SfmData::default()
    };
    let mut scenes = [empty.clone(), empty];
    for (index, id) in ordered_views(sfm).into_iter().enumerate() {
        let view = &sfm.views[&id];
        let posed = sfm.is_pose_and_intrinsic_defined(view);
        let chosen = posed || selected.get(index).copied().unwrap_or(false);
        let scene = &mut scenes[usize::from(!chosen)];
        if let Some((id, pose)) =
            (view.pose.filter(|_| posed)).and_then(|id| Some((id, sfm.poses.get(&id)?)))
        {
            scene.poses.insert(id, pose.clone());
        }
        if let Some((id, camera)) =
            (view.intrinsic).and_then(|id| Some((id, sfm.intrinsics.get(&id)?)))
        {
            scene.intrinsics.insert(id, camera.clone());
        }
        if let Some(points) = sfm.survey_points.get(&id) {
            scene.survey_points.insert(id, points.clone());
        }
        scene.views.insert(id, view.clone());
    }
    scenes
}

/// What is given of a camera, for images that do not say it.
#[derive(Clone, Debug, Default)]
pub struct CameraHint {
    pub make: String,
    pub model: String,
    /// In millimetres.
    pub focal_length: Option<f64>,
    /// What it is equivalent to on 35 mm film.
    pub focal_length_in_35mm: Option<f64>,
}

/// A frame that is there as an image.
struct Entry<'a> {
    path: &'a Path,
    /// Its number in a video.
    frame: Option<usize>,
    chosen: bool,
}

/// Makes the scenes of the keyframes and of the others from images. Several `media` are a rig.
/// `written` has the files that each camera's keyframes were written to; of a video, only those
/// are in the scenes.
pub fn scenes_from_images(
    media: &[Media],
    written: &[Vec<PathBuf>],
    hints: &[CameraHint],
    selected: &[bool],
    database: &SensorDatabase,
    progress: &Progress,
) -> Result<[SfmData; 2], Error> {
    let chosen = |k: usize| selected.get(k).copied().unwrap_or(false);
    let entries: Vec<Vec<Entry>> = (media.iter().zip(written))
        .map(|(media, written)| match &media.frames {
            Frames::Images(images) => (images.iter().enumerate())
                .map(|(k, path)| Entry {
                    path,
                    frame: None,
                    chosen: chosen(k),
                })
                .collect(),
            Frames::Video(video) => ((0..video.info().frames).filter(|&k| chosen(k)))
                .zip(written)
                .map(|(k, path)| Entry {
                    path,
                    frame: Some(k),
                    chosen: true,
                })
                .collect(),
        })
        .collect();
    let mut all = SfmData::default();
    let mut views = Vec::new();
    for (camera, (media, entries)) in media.iter().zip(&entries).enumerate() {
        let identity = match &media.frames {
            Frames::Images(_) => None,
            // Not by the written images, which are new each time.
            Frames::Video(video) => Some(new_view(video.path())?.image.view_identity()),
        };
        for entry in entries {
            let mut view = new_view(entry.path)?;
            if let (Some(identity), Some(frame)) = (&identity, entry.frame) {
                let mut identity = identity.clone();
                identity.integer(camera as u64);
                identity.integer(frame as u64);
                view.id = identity.finish_unused(|id| {
                    views.iter().any(|other: &av_sfmdata::View| other.id == id)
                });
            }
            views.push(view);
        }
    }
    add_views(&mut all, views, &ViewIds::Metadata, progress)?;
    let by_path: BTreeMap<String, IndexT> = (all.views.values())
        .map(|view| (view.image.path.clone(), view.id))
        .collect();

    let mut scenes = [SfmData::default(), SfmData::default()];
    if media.len() > 1 {
        let place = SubPose {
            status: SubPoseStatus::Uninitialized,
            pose: av_sfmdata::Pose::default(),
        };
        let rig = Rig {
            sub_poses: vec![place; media.len()],
        };
        for scene in &mut scenes {
            scene.rigs.insert(0, rig.clone());
        }
    }
    let mut next = 0;
    for (index, ((media, entries), hint)) in media.iter().zip(&entries).zip(hints).enumerate() {
        let mut cameras: Vec<(IndexT, Intrinsic)> = Vec::new();
        let mut last = None;
        for entry in entries {
            let path = entry.path;
            let id = by_path.get(&*path.to_string_lossy());
            let Some(mut view) = id.and_then(|id| all.views.remove(id)) else {
                continue;
            };
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            view.frame = (entry.frame.map(|frame| frame as IndexT))
                .or_else(|| number_in_name(&stem))
                .or(Some(last.map_or(1, |last| last + 1)));
            last = view.frame;
            if scenes[0].rigs.contains_key(&0) {
                view.rig = Some(RigMember {
                    rig: 0,
                    sub_pose: index as IndexT,
                });
            }
            for (name, known, given) in [
                ("Make", view.image.make().is_empty(), &hint.make),
                ("Model", view.image.model().is_empty(), &hint.model),
            ] {
                if known && !given.is_empty() {
                    view.image.metadata.insert(name.to_owned(), given.clone());
                }
            }
            if let (Some(focal), Some(equivalent)) = (hint.focal_length, hint.focal_length_in_35mm)
                && view.image.focal_length_in_35mm().is_none()
            {
                // Both together tell the size of the sensor.
                for (name, value) in [
                    ("Exif:FocalLength", focal),
                    ("Exif:FocalLengthIn35mmFilm", equivalent),
                ] {
                    (view.image.metadata).insert(name.to_owned(), av_core::format_g(value, 6));
                }
            }
            let options = intrinsics::Options {
                focal_length: (hint.focal_length).filter(|_| view.image.focal_length().is_none()),
                ..intrinsics::Options::default()
            };
            let found = intrinsics::initialize(&view, &options, database);
            let mut camera = found.intrinsic;
            if found.serial_is_fallback {
                let source = match &media.frames {
                    Frames::Images(_) => path,
                    Frames::Video(video) => video.path(),
                };
                let folder = source.parent().unwrap_or(Path::new("")).to_string_lossy();
                camera.serial_number = format!("{folder}{index}");
            }
            let known = cameras.iter().find(|(_, known)| *known == camera);
            let camera_id = known.map_or(next, |&(id, _)| id);
            if camera_id == next {
                cameras.push((next, camera.clone()));
                next += 1;
            }
            view.intrinsic = Some(camera_id);
            let scene = &mut scenes[usize::from(!entry.chosen)];
            scene.intrinsics.insert(camera_id, camera);
            scene.views.insert(view.id, view);
        }
    }
    Ok(scenes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: usize, height: usize, value: impl Fn(usize, usize) -> u8) -> Gray {
        Gray {
            width,
            height,
            values: (0..width * height)
                .map(|k| value(k % width, k / width))
                .collect(),
        }
    }

    #[test]
    fn a_mask_hides_what_is_sharp() {
        // Stripes left, nothing right.
        let image = picture(
            80,
            40,
            |x, _| if x < 40 { (x % 2 * 200) as u8 } else { 100 },
        );
        let all = sharpness(&image, 20, None).unwrap();
        assert!(all > 300.0, "{all}");
        let right = picture(80, 40, |x, _| if x > 42 { 255 } else { 0 });
        assert_eq!(sharpness(&image, 20, Some(&right)).unwrap(), 0.0);
        let left = picture(80, 40, |x, _| if x < 40 { 255 } else { 0 });
        let left = sharpness(&image, 20, Some(&left)).unwrap();
        assert!((left - all).abs() < 10.0, "{left}, {all}");
        assert!(sharpness(&image, 41, None).is_err());
    }

    #[test]
    fn even_steps_keep_to_their_limits() {
        assert_eq!(select_evenly(100, 12, 36, 0), [0, 24, 48, 72, 96]);
        assert_eq!(select_evenly(100, 12, 36, 3), [0, 34, 68]);
        assert_eq!(select_evenly(100, 10, 0, 4), [0, 26, 52, 78]);
        assert_eq!(select_evenly(100, 12, 20, 2), [0, 20]);
        assert_eq!(select_evenly(3, 0, 0, 0), [0, 1, 2]);
    }

    fn scores(motion: f64) -> Scores {
        let mut scores = Scores {
            sharpness: vec![1.0; 101],
            motion: vec![motion; 101],
            side: 100,
        };
        scores.motion[0] = -1.0;
        scores
    }

    #[test]
    fn the_sharpest_frame_between_motions_is_taken() {
        let mut scores = scores(1.0);
        // Parts of 25 frames, each with a middle.
        assert_eq!(select_by_motion(&scores, 25.0, 1, 0), [12, 37, 62, 87]);
        scores.sharpness[30] = 1.9;
        // Not enough, so close to the end.
        scores.sharpness[51] = 1.7;
        assert_eq!(select_by_motion(&scores, 25.0, 1, 0), [12, 30, 62, 87]);
        // Too few and too many.
        assert!(select_by_motion(&scores, 25.0, 10, 0).len() >= 10);
        assert!(select_by_motion(&scores, 2.0, 1, 10).len() <= 10);
    }

    #[test]
    fn frames_that_cannot_be_read_are_not_taken() {
        let mut scores = scores(1.0);
        for k in 5..20 {
            scores.sharpness[k] = -1.0;
            scores.motion[k] = -1.0;
        }
        let taken = select_by_motion(&scores, 25.0, 1, 0);
        assert!(taken.iter().all(|k| !(5..20).contains(k)), "{taken:?}");
        let still = Scores {
            motion: vec![0.0; 101],
            ..scores
        };
        assert_eq!(select_by_motion(&still, 25.0, 10, 0).len(), 10);
    }

    #[test]
    fn masks_belong_to_frames_by_name_or_order() {
        let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
        let frames = Frames::Images(paths(&["a/2.jpg", "a/1.jpg"]));
        let named = match_masks(&frames, paths(&["m/1.exr", "m/2.exr", "m/3.exr"])).unwrap();
        assert_eq!(named, paths(&["m/2.exr", "m/1.exr"]));
        let ordered = match_masks(&frames, paths(&["m/x.exr", "m/y.exr"])).unwrap();
        assert_eq!(ordered, paths(&["m/x.exr", "m/y.exr"]));
        assert!(match_masks(&frames, paths(&["m/x.exr"])).is_err());
    }
}
