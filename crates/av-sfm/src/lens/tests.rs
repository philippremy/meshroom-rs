use nalgebra::{Rotation3, Vector3};

use super::*;
use crate::checkerboard::{Board, Corner};

const SIZE: (u32, u32) = (1600, 1200);

struct Lens {
    kind: UndistortionKind,
    params: Vec<f64>,
    aspect: f64,
    desqueezed: bool,
    offset: Vector2<f64>,
}

impl Lens {
    fn new(kind: UndistortionKind, params: &[f64], aspect: f64, desqueezed: bool) -> Self {
        Self {
            kind,
            params: params.to_vec(),
            aspect,
            desqueezed,
            offset: Vector2::zeros(),
        }
    }

    fn model(&self) -> Undistortion {
        let mut model = Undistortion::new(self.kind, SIZE.0, SIZE.1);
        model.set_pixel_aspect_ratio(self.aspect);
        model.set_desqueezed(self.desqueezed);
        model.params.copy_from_slice(&self.params);
        model.offset = self.offset;
        model
    }

    /// A board of 21 by 17 corners as this lens shows it, each corner off by up to `noise` pixels.
    fn see(&self, turn: [f64; 3], position: [f64; 3], noise: f64) -> Checkerboards {
        let model = self.model();
        let ratio = if self.desqueezed { 1.0 } else { self.aspect };
        let focal = 0.8 * (f64::from(SIZE.0) * ratio).min(f64::from(SIZE.1));
        let turn = Rotation3::new(Vector3::from(turn));
        let mut found = Checkerboards::default();
        let mut board = Vec::new();
        for i in 0..17 * 21 {
            let (row, column) = (i / 21, i % 21);
            let on_board = Vector3::new(column as f64 - 10.0, row as f64 - 8.0, 0.0) / 20.0;
            let p = turn * on_board + Vector3::from(position);
            // The squeeze narrows the image, or an image already widened is made as high.
            let ideal = Vector2::new(p.x / p.z / ratio, p.y / p.z) * focal
                + Vector2::new(f64::from(SIZE.0), f64::from(SIZE.1)) * 0.5;
            let mut position = model.distort(ideal);
            // Some numbers without a pattern.
            let random = |k: f64| (((i as f64 + 1.0) * k).sin() * 43758.5453).fract() * noise;
            position += Vector2::new(random(12.9898), random(78.233));
            let inside = position.x > 0.0
                && position.y > 0.0
                && position.x < f64::from(SIZE.0)
                && position.y < f64::from(SIZE.1);
            if inside {
                board.push(found.corners.len() as u32);
                found.corners.push(Corner {
                    position,
                    directions: Default::default(),
                    scale: 1.0,
                });
            } else {
                board.push(u32::MAX);
            }
        }
        found.boards.push(Board::from_cells(17, 21, board));
        found
    }

    fn views(&self, noise: f64) -> Vec<Checkerboards> {
        [
            ([0.05, -0.08, 0.02], [0.02, -0.01, 1.0]),
            ([-0.3, 0.1, -0.05], [-0.03, 0.02, 1.05]),
            ([0.1, 0.35, 0.1], [0.01, 0.03, 0.95]),
            ([0.25, -0.2, 1.5], [0.0, 0.0, 0.8]),
        ]
        .map(|(turn, position)| self.see(turn, position, noise))
        .to_vec()
    }

    fn calibrate(
        &self,
        views: &[Checkerboards],
        squeeze: bool,
    ) -> Result<(Undistortion, Statistics), Error> {
        let camera = Intrinsic::new(av_camera::CameraModel::Pinhole, None, None, SIZE.0, SIZE.1);
        let settings = Settings {
            kind: self.kind,
            pixel_aspect: self.aspect,
            desqueezed: self.desqueezed,
            squeeze,
            lock_center: self.offset == Vector2::zeros(),
        };
        let views: Vec<&Checkerboards> = views.iter().collect();
        let (camera, statistics) = calibrate(&camera, &views, &settings)?;
        Ok((camera.undistortion.unwrap(), statistics))
    }
}

const ANAMORPHIC: [f64; 13] = [
    -0.08, -0.07, 0.01, -0.01, 0.01, 0.012, 0.002, -0.002, 0.001, 0.001, 0.01, 1.0, 1.0,
];
const SENSORS: [(f64, bool); 5] = [
    (1.0, false),
    (1.33, false),
    (2.0, false),
    (1.33, true),
    (2.0, true),
];

#[test]
fn lines_give_the_distortion_back() {
    let lenses: [(UndistortionKind, &[f64]); 3] = [
        (UndistortionKind::Anamorphic4, &ANAMORPHIC),
        (
            UndistortionKind::ClassicLd,
            &[-0.08, 1.02, 0.01, -0.015, 0.01],
        ),
        (
            UndistortionKind::Radial4,
            &[-0.08, 0.002, -0.003, 0.01, 0.001, -0.001, 0.0, 0.0],
        ),
    ];
    for (kind, params) in lenses {
        for (aspect, desqueezed) in SENSORS {
            let lens = Lens::new(kind, params, aspect, desqueezed);
            let (found, statistics) = lens.calibrate(&lens.views(0.0), false).unwrap();
            assert!(statistics.max < 1e-3, "{kind} {aspect}: {statistics:?}");
            for (i, (found, expected)) in found.params.iter().zip(params).enumerate() {
                let error = (found - expected).abs();
                assert!(error < 1e-3, "{kind} {aspect} {desqueezed}: {i} is {found}");
            }
        }
    }
}

#[test]
fn the_center_is_found_if_asked_for() {
    let mut lens = Lens::new(UndistortionKind::Anamorphic4, &ANAMORPHIC, 2.0, false);
    lens.offset = Vector2::new(9.0, -14.0);
    let (found, statistics) = lens.calibrate(&lens.views(0.0), false).unwrap();
    assert!(statistics.max < 1e-3, "{statistics:?}");
    assert!(
        (found.offset - lens.offset).norm() < 0.05,
        "{}",
        found.offset
    );
}

#[test]
fn boards_give_the_squeeze() {
    for (aspect, desqueezed) in SENSORS {
        let mut params = ANAMORPHIC;
        params[11] = 1.03;
        let lens = Lens::new(UndistortionKind::Anamorphic4, &params, aspect, desqueezed);
        for noise in [0.0, 0.1] {
            let (found, _) = lens.calibrate(&lens.views(noise), true).unwrap();
            assert!(
                (found.params[11] - 1.03).abs() < 1e-3 + 0.05 * noise,
                "{:?}",
                found.params
            );
        }
    }
}

#[test]
fn a_fisheye_is_fitted() {
    let mut params = ANAMORPHIC.to_vec();
    params.push(1.0);
    for (aspect, desqueezed) in SENSORS {
        let kind = UndistortionKind::Anamorphic4Fisheye;
        let lens = Lens::new(kind, &params, aspect, desqueezed);
        for squeeze in [false, true] {
            // The focal length and the polynomial can stand in for each other.
            let (_, statistics) = lens.calibrate(&lens.views(0.0), squeeze).unwrap();
            assert!(statistics.max < 0.02, "{aspect} {squeeze}: {statistics:?}");
        }
    }
}

#[test]
fn nothing_comes_of_nothing() {
    let lens = Lens::new(UndistortionKind::Anamorphic4, &ANAMORPHIC, 1.0, false);
    let result = lens.calibrate(&[Checkerboards::default()], true);
    assert!(matches!(result, Err(Error::NoLines)));
}
