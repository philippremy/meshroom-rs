//! What the 3D viewer shows of an SfMData file, made ready for the GPU.

use std::{collections::HashMap, path::Path};

use av_sfmdata::{Pose, SfmData};
use nalgebra::{Matrix3, Vector3};

/// Position and RGBA8 colour, as the shaders read them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub color: [u8; 4],
}

/// A camera drawn as a pyramid: its position and the corners of its picture.
#[derive(Clone, Debug)]
pub struct Camera {
    pub view_id: i64,
    pub apex: [f32; 3],
    pub corners: [[f32; 3]; 4],
}

impl Camera {
    /// Its picture this many times as far from its position.
    pub fn scaled(&self, scale: f32) -> Camera {
        let apex = self.apex;
        let corners = self
            .corners
            .map(|c| [0, 1, 2].map(|i| apex[i] + (c[i] - apex[i]) * scale));
        Camera {
            view_id: self.view_id,
            apex,
            corners,
        }
    }

    /// Its lines, two vertices each.
    pub fn lines(&self, color: [u8; 4]) -> [Vertex; 16] {
        let at = |position| Vertex { position, color };
        let c = self.corners;
        let ends = [
            self.apex, c[0], self.apex, c[1], self.apex, c[2], self.apex, c[3], c[0], c[1], c[1],
            c[2], c[2], c[3], c[3], c[0],
        ];
        ends.map(at)
    }
}

pub struct Scene {
    pub points: Vec<Vertex>,
    pub cameras: Vec<Camera>,
    pub center: [f32; 3],
    /// Holds most of the points.
    pub radius: f32,
}

/// AliceVision's cameras look along +z with y down; the viewer has y up.
fn up(p: Vector3<f64>) -> [f32; 3] {
    [p.x as f32, -p.y as f32, -p.z as f32]
}

pub fn load(path: &Path) -> Result<Scene, String> {
    let data = av_sfmdata::load(path).map_err(|e| e.to_string())?;
    Ok(build(&data))
}

/// Where a view's camera is: its own pose, or its rig's moved by its place in the rig.
pub fn camera_pose(data: &SfmData, view: &av_sfmdata::View) -> Option<Pose> {
    let pose = &data.poses.get(&view.pose?)?.pose;
    let Some(member) = view.rig.filter(|_| !view.is_pose_independent()) else {
        return Some(pose.clone());
    };
    let sub = &data
        .rigs
        .get(&member.rig)?
        .sub_poses
        .get(member.sub_pose as usize)?
        .pose;
    let rotation: Matrix3<f64> = sub.rotation * pose.rotation;
    Some(Pose {
        rotation,
        center: pose.center + pose.rotation.transpose() * sub.center,
    })
}

pub fn build(data: &SfmData) -> Scene {
    let points: Vec<Vertex> = data
        .landmarks
        .values()
        .map(|l| Vertex {
            position: up(l.position),
            color: [l.color[0], l.color[1], l.color[2], 255],
        })
        .collect();
    let poses: HashMap<i64, Pose> = data
        .views
        .values()
        .filter_map(|v| Some((i64::from(v.id), camera_pose(data, v)?)))
        .collect();

    // Around the points, or the cameras when there are none.
    let mut around: Vec<[f32; 3]> = points.iter().map(|v| v.position).collect();
    if around.is_empty() {
        around = poses.values().map(|p| up(p.center)).collect();
    }
    let (center, radius) = extent(&around);

    let size = f64::from(radius) * 0.08;
    let mut cameras: Vec<Camera> = data
        .views
        .values()
        .filter_map(|view| {
            let pose = poses.get(&i64::from(view.id))?;
            let to_world = pose.rotation.transpose();
            let aspect = view.image.width as f64 / view.image.height.max(1) as f64;
            let aspect = if aspect.is_finite() && aspect > 0.0 {
                aspect
            } else {
                1.5
            };
            let corner = |x: f64, y: f64| {
                up(pose.center + to_world * Vector3::new(x * aspect, y, 1.6) * (size * 0.5))
            };
            Some(Camera {
                view_id: i64::from(view.id),
                apex: up(pose.center),
                corners: [
                    corner(-1.0, -1.0),
                    corner(1.0, -1.0),
                    corner(1.0, 1.0),
                    corner(-1.0, 1.0),
                ],
            })
        })
        .collect();
    cameras.sort_by_key(|c| c.view_id);
    Scene {
        points,
        cameras,
        center,
        radius,
    }
}

/// The median point, and the distance from it that holds 95 % of them.
fn extent(points: &[[f32; 3]]) -> ([f32; 3], f32) {
    if points.is_empty() {
        return ([0.0; 3], 1.0);
    }
    let median = |axis: usize| {
        let mut values: Vec<f32> = points.iter().map(|p| p[axis]).collect();
        values.sort_by(f32::total_cmp);
        values[values.len() / 2]
    };
    let center = [median(0), median(1), median(2)];
    let mut distances: Vec<f32> = points
        .iter()
        .map(|p| (Vector3::from(*p) - Vector3::from(center)).norm())
        .collect();
    distances.sort_by(f32::total_cmp);
    let radius = distances[(distances.len() * 95 / 100).min(distances.len() - 1)];
    (center, radius.max(1e-3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cameras_scaled_around_their_position() {
        let camera = Camera {
            view_id: 1,
            apex: [1.0, 2.0, 3.0],
            corners: [
                [3.0, 2.0, 3.0],
                [1.0, 4.0, 3.0],
                [1.0, 2.0, 5.0],
                [-1.0, 2.0, 3.0],
            ],
        };
        let half = camera.scaled(0.5);
        assert_eq!(half.apex, camera.apex);
        assert_eq!(half.corners[0], [2.0, 2.0, 3.0]);
        assert_eq!(half.corners[3], [0.0, 2.0, 3.0]);
        assert_eq!(camera.scaled(0.0).corners, [camera.apex; 4]);
    }

    #[test]
    fn extent_of_points() {
        let (center, radius) = extent(&[[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]);
        assert_eq!(center, [1.0, 0.0, 0.0]);
        assert_eq!(radius, 1.0);
        assert_eq!(extent(&[]), ([0.0; 3], 1.0));
    }

    /// The reconstruction of the project upstream computed, when it is there.
    #[test]
    fn a_reconstruction() {
        let Some(project) = std::env::var_os("MESHROOM_REFERENCE") else {
            println!("skipped: MESHROOM_REFERENCE is not set");
            return;
        };
        let document = crate::model::Document::open(Path::new(&project)).unwrap();
        let node = document
            .default_scene_node()
            .expect("a computed reconstruction");
        let scene = load(&document.scene_file(node).unwrap()).unwrap();
        let views = document.viewpoints(document.camera_inits()[0]);
        assert_eq!(scene.cameras.len(), views.len());
        for camera in &scene.cameras {
            assert!(views.iter().any(|v| v.view_id == camera.view_id));
        }
        assert!(scene.points.len() > 1000);
    }
}
