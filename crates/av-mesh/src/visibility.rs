//! Which cameras see which points of the mesh, taken over from the reference points of the dense
//! scene: upstream's `createRefMeshFromDenseSfMData` and `meshVisibility`.

use std::num::NonZeroUsize;

use av_sfmdata::SfmData;
use kiddo::{ImmutableKdTree, SquaredEuclidean};
use nalgebra::Vector3;
use rayon::prelude::*;

use crate::bvh::TriangleBvh;
use crate::mesh::Mesh;
use av_mvs::Cameras;

/// For each point, the indices of the cameras that see it.
pub type Visibility = Vec<Vec<u32>>;

/// How the reference points' cameras reach the mesh (`--visibilityRemappingMethod`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Remapping {
    /// Each point takes those of the nearest reference point.
    Pull,
    /// Each reference point gives its cameras to the corners of the nearest triangle.
    Push,
    PullPush,
    /// Each point sees through to the cameras that nothing is in the way of; not ported.
    MeshItself,
}

impl Remapping {
    pub fn pulls(self) -> bool {
        matches!(self, Self::Pull | Self::PullPush)
    }

    pub fn pushes(self) -> bool {
        matches!(self, Self::Push | Self::PullPush)
    }
}

/// The landmarks of the dense scene as points, each with the cameras that observe it (those of
/// observing views that have no camera are left out).
pub fn reference_points(sfm: &SfmData, cameras: &Cameras) -> (Vec<Vector3<f64>>, Visibility) {
    let mut points = Vec::with_capacity(sfm.landmarks.len());
    let mut visibility = Vec::with_capacity(sfm.landmarks.len());
    for landmark in sfm.landmarks.values() {
        points.push(landmark.position);
        visibility.push(
            landmark
                .observations
                .keys()
                .filter_map(|&view| cameras.of_view(view))
                .map(|c| c as u32)
                .collect(),
        );
    }
    (points, visibility)
}

/// The index of the points could not be built.
#[derive(Debug, thiserror::Error)]
#[error("cannot build the nearest neighbour index of the points: {0}")]
pub struct TreeError(String);

/// Nearest neighbours among points.
pub struct PointTree {
    tree: Option<ImmutableKdTree<f64, 3>>,
}

impl PointTree {
    pub fn new(points: &[Vector3<f64>]) -> Result<Self, TreeError> {
        if points.is_empty() {
            return Ok(Self { tree: None });
        }
        let array: Vec<[f64; 3]> = points.iter().map(|p| [p.x, p.y, p.z]).collect();
        let tree = ImmutableKdTree::new_from_slice(&array).map_err(|e| TreeError(e.to_string()))?;
        Ok(Self { tree: Some(tree) })
    }

    pub fn nearest(&self, p: &Vector3<f64>) -> Option<usize> {
        let found = self
            .tree
            .as_ref()?
            .query(&[p.x, p.y, p.z])
            .nearest_one::<SquaredEuclidean<f64>>()
            .execute();
        Some(found.item as usize)
    }

    /// The `n` nearest points as (index, squared distance), nearest first.
    pub fn nearest_n(&self, p: &Vector3<f64>, n: usize) -> Vec<(usize, f64)> {
        let (Some(tree), Some(n)) = (&self.tree, NonZeroUsize::new(n)) else {
            return Vec::new();
        };
        tree.query(&[p.x, p.y, p.z])
            .nearest_n::<SquaredEuclidean<f64>>(n)
            .execute()
            .into_iter()
            .map(|found| (found.item as usize, found.distance))
            .collect()
    }
}

/// Each point of the mesh gets the cameras of the nearest reference point
/// (`remapMeshVisibilities_pullVerticesVisibility`).
pub fn pull(
    reference: &[Vector3<f64>],
    reference_visibility: &Visibility,
    mesh: &Mesh,
    visibility: &mut Visibility,
) -> Result<(), TreeError> {
    let tree = PointTree::new(reference)?;
    visibility.resize(mesh.points.len(), Vec::new());
    visibility
        .par_iter_mut()
        .zip(&mesh.points)
        .for_each(|(out, p)| {
            if let Some(i) = tree
                .nearest(p)
                .filter(|&i| !reference_visibility[i].is_empty())
            {
                *out = reference_visibility[i].clone();
            }
        });
    Ok(())
}

/// Each reference point gives its cameras to the three corners of the triangle nearest to it,
/// if it is nearer than the triangle's average edge length
/// (`remapMeshVisibilities_pushVerticesVisibilityToTriangles`).
pub fn push(
    reference: &[Vector3<f64>],
    reference_visibility: &Visibility,
    mesh: &Mesh,
    visibility: &mut Visibility,
) {
    visibility.resize(mesh.points.len(), Vec::new());
    let bvh = TriangleBvh::new(&mesh.points, &mesh.triangles);
    let nearest: Vec<Option<u32>> = reference
        .par_iter()
        .zip(reference_visibility)
        .map(|(p, cameras)| {
            if cameras.is_empty() {
                return None;
            }
            let (triangle, squared) = bvh.nearest(p)?;
            let [a, b, c] = mesh.triangles[triangle as usize].map(|i| mesh.points[i as usize]);
            let average_edge = ((b - a).norm() + (c - b).norm() + (a - c).norm()) / 3.0;
            (squared.sqrt() <= average_edge).then_some(triangle)
        })
        .collect();
    // In the order of the reference points, so that the lists do not depend on threads.
    for (cameras, triangle) in reference_visibility.iter().zip(nearest) {
        let Some(triangle) = triangle else { continue };
        for &corner in &mesh.triangles[triangle as usize] {
            let list = &mut visibility[corner as usize];
            for &camera in cameras {
                if !list.contains(&camera) {
                    list.push(camera);
                }
            }
        }
    }
}
