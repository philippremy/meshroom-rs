use std::f64::consts::PI;

use nalgebra::Rotation2;
use rayon::prelude::*;

use super::*;

/// A flat board as a sensor with pixels `aspect` times as wide as high sees it.
struct Scene {
    size: (usize, usize),
    aspect: f64,
    squares: (usize, usize),
    square: f64,
    angle: f64,
}

impl Scene {
    fn center(&self) -> Vector2<f64> {
        Vector2::new(self.size.0 as f64 * self.aspect, self.size.1 as f64) * 0.5
    }

    fn middle(&self) -> Vector2<f64> {
        Vector2::new(self.squares.0 as f64, self.squares.1 as f64) * 0.5
    }

    fn intensity(&self, p: Vector2<f64>) -> f64 {
        let turned = Rotation2::new(-self.angle) * (p - self.center());
        let b = turned / self.square + self.middle();
        let inside =
            b.x >= 0.0 && b.y >= 0.0 && b.x < self.squares.0 as f64 && b.y < self.squares.1 as f64;
        if inside && (b.x as usize + b.y as usize).is_multiple_of(2) {
            0.0
        } else {
            1.0
        }
    }

    fn render(&self) -> RgbImage {
        const SAMPLES: usize = 8;
        let (width, height) = self.size;
        let pixel = |i: usize| {
            let (x, y) = ((i % width) as f64, (i / width) as f64);
            let sum: f64 = (0..SAMPLES * SAMPLES)
                .map(|s| {
                    let inside = |n: usize| (n as f64 + 0.5) / SAMPLES as f64;
                    let x = (x + inside(s % SAMPLES)) * self.aspect;
                    self.intensity(Vector2::new(x, y + inside(s / SAMPLES)))
                })
                .sum();
            [(255.0 * sum / (SAMPLES * SAMPLES) as f64).round() as u8; 3]
        };
        RgbImage {
            width,
            height,
            pixels: (0..width * height).map(pixel).collect(),
        }
    }

    fn corners(&self) -> Vec<Vector2<f64>> {
        let mut corners = Vec::new();
        for y in 1..self.squares.1 {
            for x in 1..self.squares.0 {
                let local = (Vector2::new(x as f64, y as f64) - self.middle()) * self.square;
                let p = self.center() + Rotation2::new(self.angle) * local;
                corners.push(Vector2::new(p.x / self.aspect, p.y));
            }
        }
        corners
    }

    /// Checks that the one board is found, each corner within `tolerance` pixels.
    fn check(&self, settings: &Settings, tolerance: f64) {
        let found = Checkerboards::detect(&self.render(), self.aspect, settings);
        assert_eq!(found.boards.len(), 1, "{:?}", found.boards);
        let board = &found.boards[0];
        assert_eq!(
            (
                board.rows().min(board.columns()),
                board.rows().max(board.columns())
            ),
            (self.squares.1 - 1, self.squares.0 - 1),
        );
        let positions: Vec<_> = (board.corners())
            .map(|(.., corner)| found.corners[corner as usize].position)
            .collect();
        let expected = self.corners();
        assert_eq!(positions.len(), expected.len());
        let worst = (expected.iter())
            .map(|e| {
                (positions.iter())
                    .map(|p| (p - e).norm())
                    .fold(f64::MAX, f64::min)
            })
            .fold(0.0, f64::max);
        assert!(worst < tolerance, "{worst} pixels at {}", self.angle);
    }
}

const PLAIN: Scene = Scene {
    size: (640, 480),
    aspect: 1.0,
    squares: (9, 7),
    square: 40.0,
    angle: 5.0 * PI / 180.0,
};

#[test]
fn a_board_is_found_at_any_angle() {
    let angles = [
        -170.0, -90.0, -45.0, -44.0, 0.0, 5.0, 30.0, 45.0, 90.0, 180.0f64,
    ];
    angles.into_par_iter().for_each(|degrees| {
        for all_seeds in [false, true] {
            let settings = Settings {
                all_seeds,
                ..Settings::default()
            };
            let scene = Scene {
                size: (480, 480),
                angle: degrees.to_radians(),
                ..PLAIN
            };
            scene.check(&settings, 0.05);
        }
    });
}

#[test]
fn positions_are_those_of_the_image_with_its_own_pixels() {
    let settings = Settings::default();
    let twice = Scene {
        aspect: 2.0,
        squares: (8, 6),
        square: 56.0,
        ..PLAIN
    };
    twice.check(&settings, 0.1);
    // The height is not a whole number then.
    let third = Scene {
        aspect: 1.33,
        square: 44.0,
        ..PLAIN
    };
    third.check(&settings, 0.1);
}

#[test]
fn small_squares_are_found_at_twice_the_size() {
    let small = Scene {
        size: (320, 240),
        square: 20.0,
        ..PLAIN
    };
    let settings = Settings {
        double_size: true,
        ..Settings::default()
    };
    small.check(&settings, 0.05);
}

#[test]
fn nothing_is_found_in_nothing() {
    let blank = RgbImage {
        width: 320,
        height: 240,
        pixels: vec![[128; 3]; 320 * 240],
    };
    assert_eq!(
        Checkerboards::detect(&blank, 1.0, &Settings::default()),
        Checkerboards::default()
    );
}

/// Two boards, the squares of the outer one twice as large, around the same middle.
#[test]
fn nested_boards_become_one() {
    let size = (1200usize, 1000usize);
    // Of the corners where they meet, the colours are right at every second.
    let intensity = |x: f64, y: f64| {
        let (x, y) = (x - 600.0, y - 500.0);
        let small = x.abs() < 240.0 && y.abs() < 240.0;
        let square = if small { 30.0 } else { 60.0 };
        let cell = |v: f64| (v / square).floor() as i64;
        if (cell(x) + cell(y)).rem_euclid(2) == 0 {
            0.0
        } else {
            1.0
        }
    };
    let pixels = (0..size.0 * size.1)
        .map(|i| {
            let (x, y) = ((i % size.0) as f64, (i / size.0) as f64);
            let sum: f64 = (0..16)
                .map(|s| {
                    let inside = |n: usize| (n as f64 + 0.5) / 4.0;
                    intensity(x + inside(s % 4), y + inside(s / 4))
                })
                .sum();
            [(sum * 255.0 / 16.0) as u8; 3]
        })
        .collect();
    let image = RgbImage {
        width: size.0,
        height: size.1,
        pixels,
    };
    let settings = Settings {
        nested: true,
        ..Settings::default()
    };
    let found = Checkerboards::detect(&image, 1.0, &settings);
    let board = &found.boards[0];
    let (rows, columns) = (board.rows(), board.columns());
    assert!(rows % 2 == 1 && columns % 2 == 1);
    // Cells of the small squares, wherever the corner is.
    let mut count = 0;
    for (row, column, corner) in board.corners() {
        let expected = Vector2::new(
            600.0 + (column as f64 - (columns / 2) as f64) * 30.0,
            500.0 + (row as f64 - (rows / 2) as f64) * 30.0,
        );
        let position = found.corners[corner as usize].position;
        assert!(
            (position - expected).norm() < 1.0,
            "{position} at {row}, {column}"
        );
        count += 1;
    }
    assert!(count > 350, "{count} corners in {rows} by {columns}");
}

#[test]
fn files_are_read_back() {
    let found = Checkerboards::detect(&PLAIN.render(), 1.0, &Settings::default());
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/tests");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("checkers_1.json");
    found.write(&path).unwrap();
    assert_eq!(Checkerboards::read(&path).unwrap(), found);
    std::fs::write(
        &path,
        r#"{"corners":[],"boards":[{"rows":1,"cols":1,"data":[3]}]}"#,
    )
    .unwrap();
    assert!(Checkerboards::read(&path).is_err());
}

/// A corner next to a board, evenly spaced but with edges across the board's squares.
#[test]
fn a_stranger_is_dropped() {
    let (rows, columns) = (4, 5);
    let mut corners: Vec<Corner> = (0..rows * columns)
        .map(|i| {
            let (row, column) = (i / columns, i % columns);
            let mut directions = [Vector2::x(), Vector2::y()];
            if (row + column) % 2 == 1 {
                directions.reverse();
            }
            Corner {
                position: Vector2::new(column as f64, row as f64) * 30.0,
                directions,
                scale: 1.0,
            }
        })
        .collect();
    let cells = (0..rows * columns).map(|i| i as u32).collect();
    let board = Board::from_cells(rows, columns, cells);
    assert_eq!(merge::without_strangers(&board, &corners), board);

    let mut wider = Board::empty(rows, columns + 1);
    wider.paste(&board, 0, 0);
    for row in [1, 2] {
        // Of the two, the colours alternate as well.
        let turn = Rotation2::new(1.0);
        let mut directions = [turn * Vector2::x(), turn * Vector2::y()];
        if (row + columns) % 2 == 1 {
            directions.reverse();
        }
        wider.set(row, columns, Some(corners.len() as u32));
        corners.push(Corner {
            position: Vector2::new(columns as f64, row as f64) * 30.0,
            directions,
            scale: 1.0,
        });
    }
    assert_eq!(merge::without_strangers(&wider, &corners), board);
}
