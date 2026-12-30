//! The solvers on images of known points.

use av_numeric::random::Mt19937;
use nalgebra::{Matrix3, Rotation3, Vector2, Vector3};

use crate::*;

struct Scene {
    random: Mt19937,
    rotation: Matrix3<f64>,
    translation: Vector3<f64>,
}

impl Scene {
    fn new(seed: u32) -> Self {
        let mut random = Mt19937::new(seed);
        let mut next = |low: f64, high: f64| uniform(&mut random, low, high);
        let rotation =
            Rotation3::from_euler_angles(next(-0.2, 0.2), next(-0.3, 0.3), next(-0.2, 0.2));
        let translation = Vector3::new(next(0.5, 1.0), next(-0.3, 0.3), next(-0.3, 0.3));
        Self {
            random,
            rotation: rotation.into_inner(),
            translation,
        }
    }

    /// The projections of random points into both cameras.
    fn views(&mut self, count: usize) -> (Vec<Vector2<f64>>, Vec<Vector2<f64>>) {
        (0..count)
            .map(|_| {
                let point = Vector3::new(
                    uniform(&mut self.random, -2.0, 2.0),
                    uniform(&mut self.random, -2.0, 2.0),
                    uniform(&mut self.random, 4.0, 8.0),
                );
                self.project(point)
            })
            .unzip()
    }

    /// The projections of points of a plane.
    fn planar_views(&mut self, count: usize) -> (Vec<Vector2<f64>>, Vec<Vector2<f64>>) {
        (0..count)
            .map(|_| {
                let x = uniform(&mut self.random, -2.0, 2.0);
                let y = uniform(&mut self.random, -2.0, 2.0);
                self.project(Vector3::new(x, y, 5.0 + 0.3 * x - 0.2 * y))
            })
            .unzip()
    }

    fn project(&self, point: Vector3<f64>) -> (Vector2<f64>, Vector2<f64>) {
        let other = self.rotation * point + self.translation;
        (point.xy() / point.z, other.xy() / other.z)
    }

    fn essential(&self) -> Matrix3<f64> {
        let t = self.translation;
        let cross = Matrix3::new(0.0, -t.z, t.y, t.z, 0.0, -t.x, -t.y, t.x, 0.0);
        cross * self.rotation
    }
}

fn uniform(random: &mut Mt19937, low: f64, high: f64) -> f64 {
    low + (high - low) * f64::from(random.next_u32()) / f64::from(u32::MAX)
}

/// The largest `y' F x` over the correspondences, for `F` of norm one.
fn residual(f: &Matrix3<f64>, x: &[Vector2<f64>], y: &[Vector2<f64>]) -> f64 {
    let f = f / f.norm();
    x.iter()
        .zip(y)
        .map(|(x, y)| (y.push(1.0).transpose() * f * x.push(1.0))[0].abs())
        .fold(0.0, f64::max)
}

/// The distance between two matrices of norm one, up to sign.
fn difference(a: &Matrix3<f64>, b: &Matrix3<f64>) -> f64 {
    let (a, b) = (a / a.norm(), b / b.norm());
    (a - b).norm().min((a + b).norm())
}

fn closest(models: &[Matrix3<f64>], truth: &Matrix3<f64>) -> f64 {
    models
        .iter()
        .map(|m| difference(m, truth))
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn seven_points_contain_the_true_matrix() {
    for seed in 0..20 {
        let mut scene = Scene::new(seed);
        let (x, y) = scene.views(7);
        let mut models = Vec::new();
        seven_points(&x, &y, &mut models);
        assert!(!models.is_empty());
        for f in &models {
            assert!(residual(f, &x, &y) < 1e-9);
            assert!((f / f.norm()).determinant().abs() < 1e-9);
        }
        assert!(closest(&models, &scene.essential()) < 1e-7);

        let rays = |p: &[Vector2<f64>]| -> Vec<Vector3<f64>> {
            p.iter().map(|p| p.push(1.0).normalize()).collect()
        };
        let mut spherical = Vec::new();
        seven_points_spherical(&rays(&x), &rays(&y), &mut spherical);
        assert!(closest(&spherical, &scene.essential()) < 1e-7);
    }
}

#[test]
fn eight_points_find_the_matrix() {
    for count in [8, 30] {
        let mut scene = Scene::new(3);
        let (x, y) = scene.views(count);
        let mut models = Vec::new();
        eight_points(&x, &y, None, &mut models);
        assert!(closest(&models, &scene.essential()) < 1e-7);
        models.clear();
        eight_points(&x, &y, Some(&vec![2.0; count]), &mut models);
        assert!(closest(&models, &scene.essential()) < 1e-7);
    }
}

#[test]
fn five_points_contain_the_essential_matrix() {
    for seed in 0..50 {
        let mut scene = Scene::new(seed);
        for count in [5, 12] {
            let (x, y) = scene.views(count);
            let mut models = Vec::new();
            five_points(&x, &y, &mut models);
            let truth = scene.essential();
            // With more than five points the basis keeps only four of the null vectors.
            if count == 5 {
                let error = closest(&models, &truth);
                assert!(error < 1e-6, "seed {seed}: {error:e}");
                for e in &models {
                    assert!(residual(e, &x, &y) < 1e-6, "seed {seed}");
                    let values = (e / e.norm()).svd(false, false).singular_values;
                    assert!((values[0] - values[1]).abs() < 1e-6, "seed {seed}");
                    assert!(values[2] < 1e-6, "seed {seed}");
                }
            }
        }
    }
}

#[test]
fn four_points_find_the_homography() {
    for count in [4, 20] {
        let mut scene = Scene::new(7);
        let (x, y) = scene.planar_views(count);
        let mut models = Vec::new();
        four_points(&x, &y, &mut models);
        assert_eq!(models.len(), 1);
        for (x, y) in x.iter().zip(&y) {
            let mapped = models[0] * x.push(1.0);
            assert!((mapped.xy() / mapped.z - y).norm() < 1e-9);
        }
    }
}

/// Where a point is seen through a lens with the division model `u = p / (1 + l |p|²)`.
fn distort(u: Vector2<f64>, l: f64) -> Vector2<f64> {
    let r = u.norm();
    if l == 0.0 || r == 0.0 {
        return u;
    }
    let distorted = (1.0 - (1.0 - 4.0 * l * r * r).sqrt()) / (2.0 * l * r);
    u * (distorted / r)
}

#[test]
fn ten_points_contain_the_matrix() {
    let mut solved = 0;
    for seed in 0..20 {
        let mut scene = Scene::new(seed);
        let (x, y) = scene.views(40);
        let (l1, l2) = (-0.2, -0.15);
        let x: Vec<_> = x.iter().map(|&p| distort(p, l1)).collect();
        let y: Vec<_> = y.iter().map(|&p| distort(p, l2)).collect();
        let mut models = Vec::new();
        ten_points(&x[..10], &y[..10], &mut models);
        let lift = |p: &Vector2<f64>, l: f64| Vector3::new(p.x, p.y, 1.0 + l * p.norm_squared());
        let error = |f: &Matrix3<f64>| {
            let f = f / f.norm();
            x.iter()
                .zip(&y)
                .map(|(x, y)| (lift(y, l2).transpose() * f * lift(x, l1))[0].abs())
                .fold(0.0, f64::max)
        };
        if models.iter().any(|f| error(f) < 1e-6) {
            solved += 1;
        }
    }
    assert!(solved >= 18);
}
