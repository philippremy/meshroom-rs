//! Keeping the camera of a video from shaking: a smooth path in the bundle adjustment, and
//! poses for the frames that have none.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use av_camera::{inverse_left_jacobian, left_jacobian, rotation_exp, rotation_vector};
use av_core::IndexT;
use av_sfmdata::{CameraPose, ImageGroupKind, Pose, SfmData};
use av_solver::CostFunction;
use nalgebra::{Matrix3, UnitQuaternion, Vector3};

/// Added under the square roots of lengths, whose derivatives are then finite where cameras
/// are in one place.
const SQUARED_EPSILON: f64 = 1e-12;

/// How much a smooth path counts. The first of three weights is for the change from one frame
/// to the next, the second for how that changes, the third for how that does again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weights {
    pub positions: f64,
    pub orientations: f64,
    pub position_orders: [f64; 3],
    pub orientation_orders: [f64; 3],
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            positions: 10.0,
            orientations: 10.0,
            position_orders: [0.0, 1.0, 1.0],
            orientation_orders: [0.0, 1.0, 1.0],
        }
    }
}

impl Weights {
    /// The weights of each order for positions and orientations, for a mean focal length in
    /// millimetres, by which upstream scales them.
    pub(crate) fn scaled(&self, focal: f64) -> ([f64; 3], [f64; 3]) {
        (
            self.position_orders.map(|w| w * focal * self.positions),
            self.orientation_orders
                .map(|w| w * focal * self.orientations),
        )
    }
}

/// The frames of a video.
pub(crate) struct Sequence {
    /// The views, one for each frame, in their order.
    pub views: Vec<IndexT>,
    /// The mean focal length, in millimetres.
    pub focal: f64,
}

/// The image sequences of the scene. If a group holds several, told by the names of their
/// files, the longest counts. One with frames missing in between is left out.
pub(crate) fn sequences(sfm: &SfmData) -> Vec<Sequence> {
    let mut found = Vec::new();
    for (&group, &kind) in &sfm.image_groups {
        if kind != ImageGroupKind::Sequence {
            continue;
        }
        let views = || (sfm.views.values()).filter(move |view| view.image_group == Some(group));
        let mut named: BTreeMap<String, BTreeMap<IndexT, IndexT>> = BTreeMap::new();
        let mut twice = BTreeSet::new();
        for view in views() {
            let path = Path::new(&view.image.path);
            let folder = path.parent().unwrap_or(Path::new("")).to_string_lossy();
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            let digits = |c: char| c.is_ascii_digit();
            let name = format!("{folder}/{}", file.replace(digits, ""));
            let frame = view.frame.unwrap_or(av_core::UNDEFINED_INDEX);
            let frames = named.entry(name.clone()).or_default();
            if frames.insert(frame, view.id).is_some() {
                twice.insert(name);
            }
        }
        let whole = |frames: &BTreeMap<IndexT, IndexT>| {
            let (first, _) = frames.first_key_value()?;
            let (last, _) = frames.last_key_value()?;
            Some((last - first) as usize + 1 == frames.len())
        };
        // Of equally long ones, the first counts.
        let longest = (named.into_iter().rev())
            .filter(|(name, frames)| !twice.contains(name) && whole(frames) == Some(true))
            .map(|(_, frames)| frames)
            .max_by_key(BTreeMap::len)
            .filter(|frames| frames.len() > 1);
        let Some(longest) = longest else {
            tracing::warn!(
                "the image sequence {group} has frames missing, or several with one number: its \
                 path is not smoothed"
            );
            continue;
        };
        let focals: Vec<f64> = views()
            .filter_map(|view| Some(sfm.intrinsics.get(&view.intrinsic?)?.focal_length()))
            .collect();
        found.push(Sequence {
            views: longest.into_values().collect(),
            focal: if focals.is_empty() {
                1.0
            } else {
                focals.iter().sum::<f64>() / focals.len() as f64
            },
        });
    }
    found
}

/// How the last of two to four poses in a row, a `[rotation vector, centre]` each, moves on
/// from those before it.
pub(crate) struct Smoothness {
    /// The weights of each order.
    pub positions: [f64; 3],
    pub orientations: [f64; 3],
    pub count: usize,
}

/// A rotation, and its derivatives by those of the poses, all as small turns after it.
struct Turned {
    rotation: Matrix3<f64>,
    by: [Matrix3<f64>; 4],
}

impl Turned {
    /// `self * other⁻¹`.
    fn from(&self, other: &Self) -> Self {
        let rotation = self.rotation * other.rotation.transpose();
        Self {
            rotation,
            by: std::array::from_fn(|k| self.by[k] - rotation * other.by[k]),
        }
    }
}

impl CostFunction for Smoothness {
    fn residual_size(&self) -> usize {
        6 * (self.count - 1)
    }

    fn evaluate(
        &self,
        parameters: &[&[f64]],
        residuals: &mut [f64],
        mut jacobians: Option<&mut [&mut [f64]]>,
    ) {
        let n = self.count;
        let part = |k: usize, at: usize| {
            Vector3::new(
                parameters[k][at],
                parameters[k][at + 1],
                parameters[k][at + 2],
            )
        };
        let mut put = |row: usize, value: Vector3<f64>, column: usize, by: [Matrix3<f64>; 4]| {
            residuals[row..row + 3].copy_from_slice(value.as_slice());
            if let Some(jacobians) = &mut jacobians {
                for (k, by) in by.iter().take(n).enumerate() {
                    for i in 0..3 {
                        for j in 0..3 {
                            jacobians[k][(row + i) * 6 + column + j] = by[(i, j)];
                        }
                    }
                }
            }
        };

        // Each order's differences are the turns from one of those of the order before to the
        // next, and the last one counts.
        let mut turned: Vec<Turned> = (0..n)
            .map(|k| Turned {
                rotation: rotation_exp(&part(k, 0)),
                by: std::array::from_fn(|i| {
                    if i == k {
                        Matrix3::identity()
                    } else {
                        Matrix3::zeros()
                    }
                }),
            })
            .collect();
        for (order, &weight) in self.orientations.iter().enumerate().take(n - 1) {
            turned = turned.windows(2).map(|w| w[1].from(&w[0])).collect();
            let last = turned.last().expect("one less than before, which were two");
            let angle = rotation_vector(&last.rotation);
            let by_turn = inverse_left_jacobian(&angle) * weight;
            let by = std::array::from_fn(|k| {
                if k < n {
                    by_turn * last.by[k] * left_jacobian(&part(k, 0))
                } else {
                    Matrix3::zeros()
                }
            });
            put(6 * order, angle * weight, 0, by);
        }

        // The differences of positions, for the higher orders by the length of the path.
        const DIFFERENCES: [[f64; 4]; 3] = [
            [-1.0, 1.0, 0.0, 0.0],
            [-1.0, 2.0, -1.0, 0.0],
            [-1.0, 3.0, -3.0, 1.0],
        ];
        for (order, factors) in DIFFERENCES.iter().enumerate().take(n - 1) {
            let first = n - 2 - order;
            let centers: Vec<Vector3<f64>> = (first..n).map(|k| part(k, 3)).collect();
            let sum: Vector3<f64> = (centers.iter().zip(factors))
                .map(|(center, factor)| center * *factor)
                .sum();
            let steps: Vec<Vector3<f64>> = centers.windows(2).map(|w| w[1] - w[0]).collect();
            let length = if order == 0 {
                1.0
            } else {
                let squared: f64 = steps.iter().map(|step| step.norm_squared()).sum();
                (SQUARED_EPSILON + squared).sqrt()
            };
            let weight = self.positions[order];
            let by = std::array::from_fn(|k| {
                if k < first || k >= n {
                    return Matrix3::zeros();
                }
                let k = k - first;
                let mut by = Matrix3::from_diagonal_element(factors[k] / length);
                if order > 0 {
                    let mut by_length = Vector3::zeros();
                    if k > 0 {
                        by_length += steps[k - 1];
                    }
                    if k < steps.len() {
                        by_length -= steps[k];
                    }
                    by -= sum * by_length.transpose() / length.powi(3);
                }
                by * weight
            });
            put(6 * order + 3, sum * (weight / length), 3, by);
        }
    }
}

/// How many frames the smoothing filter sees.
const WINDOW: usize = 9;

/// A Savitzky-Golay filter, which fits a parabola to nine frames: the weights that each of them
/// has for the fit's value at each. Near the ends of a path the fit is that of its first or
/// last nine.
fn filter_weights() -> [[f64; WINDOW]; WINDOW] {
    std::array::from_fn(|at| {
        std::array::from_fn(|j| {
            let (t, j) = (at as f64 - 4.0, j as f64 - 4.0);
            let constant = (59.0 - 5.0 * j * j) / 231.0;
            let linear = j / 60.0;
            let quadratic = (3.0 * j * j - 20.0) / 924.0;
            constant + linear * t + quadratic * t * t
        })
    })
}

/// For a frame, where its window starts and where it is in it.
fn window(frame: usize, count: usize) -> (usize, usize) {
    let start = frame.saturating_sub(WINDOW / 2).min(count - WINDOW);
    (start, frame - start)
}

fn smooth_positions(path: &[Vector3<f64>]) -> Vec<Vector3<f64>> {
    let weights = filter_weights();
    (0..path.len())
        .map(|frame| {
            let (start, at) = window(frame, path.len());
            (path[start..start + WINDOW].iter().zip(&weights[at]))
                .map(|(p, w)| p * *w)
                .sum()
        })
        .collect()
}

/// The same for rotations, by the turns between them, which are small enough to be added.
fn smooth_rotations(path: &[UnitQuaternion<f64>]) -> Vec<UnitQuaternion<f64>> {
    let weights = filter_weights();
    let steps: Vec<Vector3<f64>> = (path.windows(2))
        .map(|w| (w[1] * w[0].inverse()).scaled_axis())
        .collect();
    (0..path.len())
        .map(|frame| {
            let (start, at) = window(frame, path.len());
            let mut turn = Vector3::zeros();
            // From the frame itself outwards, each step counts for all frames beyond it.
            let mut beyond = 0.0;
            for j in (at + 1..WINDOW).rev() {
                beyond += weights[at][j];
                turn += steps[start + j - 1] * beyond;
            }
            beyond = 0.0;
            for j in 0..at {
                beyond += weights[at][j];
                turn -= steps[start + j] * beyond;
            }
            let mut turned = UnitQuaternion::from_scaled_axis(turn) * path[frame];
            turned.renormalize();
            turned
        })
        .collect()
}

/// Smooths the values that are not `known` over and over, first those of every eighth frame,
/// then of ever closer ones.
fn fill<T: Copy>(path: &mut [T], known: &[bool], smooth: impl Fn(&[T]) -> Vec<T>) {
    const ITERATIONS: usize = 1000;
    for stride in [8, 6, 4, 3, 2, 1] {
        for phase in 0..stride {
            let frames: Vec<usize> = (phase..path.len()).step_by(stride).collect();
            if frames.len() < WINDOW || frames.iter().all(|&k| known[k]) {
                continue;
            }
            let mut values: Vec<T> = frames.iter().map(|&k| path[k]).collect();
            for _ in 0..ITERATIONS {
                let smoothed = smooth(&values);
                for ((value, new), &k) in values.iter_mut().zip(smoothed).zip(&frames) {
                    if !known[k] {
                        *value = new;
                    }
                }
            }
            for (&k, value) in frames.iter().zip(values) {
                path[k] = value;
            }
        }
    }
}

/// Gives the frames of videos that have no pose one on a smooth path through the others'.
/// Returns how many got one.
pub fn fill_missing_poses(sfm: &mut SfmData) -> usize {
    let mut filled = 0;
    for sequence in sequences(sfm) {
        let poses: Vec<Option<Pose>> = (sequence.views.iter())
            .map(|id| Some(sfm.pose_of(&sfm.views[id])?.pose))
            .collect();
        let known: Vec<bool> = poses.iter().map(Option::is_some).collect();
        let Some(first) = poses.iter().flatten().next() else {
            continue;
        };
        if known.iter().all(|&known| known) {
            continue;
        }
        // A frame without a pose starts with that of the last one that has one.
        let mut last = first;
        let start: Vec<&Pose> = (poses.iter())
            .map(|pose| {
                last = pose.as_ref().unwrap_or(last);
                last
            })
            .collect();
        let mut centers: Vec<Vector3<f64>> = start.iter().map(|pose| pose.center).collect();
        let mut rotations: Vec<UnitQuaternion<f64>> = (start.iter())
            .map(|pose| UnitQuaternion::from_matrix(&pose.rotation))
            .collect();
        fill(&mut centers, &known, smooth_positions);
        fill(&mut rotations, &known, smooth_rotations);
        for (k, id) in sequence.views.iter().enumerate() {
            let Some(view) = sfm.views.get_mut(id).filter(|_| !known[k]) else {
                continue;
            };
            // The pose of a rig is not this view's alone.
            if !view.is_pose_independent() {
                continue;
            }
            let pose = CameraPose {
                pose: Pose {
                    rotation: rotations[k].to_rotation_matrix().into_inner(),
                    center: centers[k],
                },
                locked: false,
                rotation_only: false,
                removable: true,
                uncertainty: [0.0; 6],
            };
            sfm.poses.insert(*view.pose.get_or_insert(*id), pose);
            filled += 1;
        }
    }
    filled
}

#[cfg(test)]
#[path = "../tests/unit/smoothness.rs"]
mod tests;
