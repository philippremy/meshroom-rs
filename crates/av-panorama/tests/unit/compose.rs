use super::*;
use std::convert::Infallible;

const SIZE: (usize, usize) = (320, 160);

/// Images of a scene that goes round, each brighter than the last by a factor.
struct Scene {
    regions: Vec<Region>,
    gain: f32,
}

fn scene(x: i64, y: i64) -> Rgb {
    let turn = x as f32 / 320.0 * std::f32::consts::TAU;
    let light = 1.5 + turn.sin() * (y as f32 / 25.0).cos();
    [light, 0.5 * light, 0.2 + 0.1 * (2.0 * turn).cos()]
}

impl Images for Scene {
    type Error = Infallible;
    fn colors(&self, id: u32) -> Result<Raster<Rgb>, Infallible> {
        let region = self.regions[id as usize];
        let gain = self.gain.powi(id as i32);
        Ok(Raster::from_fn(
            region.width as usize,
            region.height as usize,
            |x, y| {
                if x < 3 {
                    return [1.0, 0.0, 0.0];
                }
                scene(x as i64 + region.left, y as i64 + region.top).map(|v| v * gain)
            },
        ))
    }
    fn mask(&self, id: u32) -> Result<Raster<bool>, Infallible> {
        let region = self.regions[id as usize];
        Ok(Raster::from_fn(
            region.width as usize,
            region.height as usize,
            |x, _| x >= 3,
        ))
    }
    fn weights(&self, id: u32) -> Result<Raster<f32>, Infallible> {
        let region = self.regions[id as usize];
        Ok(Raster::filled(
            region.width as usize,
            region.height as usize,
            1.0,
        ))
    }
}

fn images(gain: f32) -> Scene {
    let regions = (0..4)
        .map(|k| Region {
            left: k * 80,
            top: 0,
            width: 120,
            height: 160,
        })
        .collect();
    Scene { regions, gain }
}

/// Half as large as the panorama, with the borders in the middle of the overlaps.
fn labels() -> Raster<u32> {
    Raster::from_fn(160, 80, |x, _| (x as u32 * 2 + 300) % 320 / 80)
}

fn composed(scene: &Scene, method: Method) -> Vec<(Region, Raster<[f32; 4]>)> {
    let images = scene.regions.iter().copied().enumerate();
    let layout = Layout::new(SIZE, images.map(|(k, r)| (k as u32, r)), method, 0);
    (0..4)
        .map(|id| {
            let region = layout.region(id).unwrap();
            let part = compose(
                &layout,
                &region,
                method,
                &labels(),
                scene,
                Overlay::default(),
            );
            (region, part.unwrap())
        })
        .collect()
}

#[test]
fn images_that_agree_are_not_changed() {
    let scene_images = images(1.0);
    for method in [Method::Replace, Method::Alpha, Method::Multiband] {
        for (region, part) in composed(&scene_images, method) {
            for y in 0..160 {
                // The coarser scales are mirrored at the panorama's borders, where the
                // images are not.
                let near = if (8..152).contains(&y) { 0.02 } else { 0.05 };
                for x in 0..120 {
                    let [r, g, b, a] = part.at(x, y);
                    let shown = scene(x as i64 + region.left, y as i64);
                    assert_eq!(a, 1.0, "{method:?} {x} {y}");
                    for (got, wanted) in [r, g, b].into_iter().zip(shown) {
                        assert!(
                            (got / wanted - 1.0).abs() < near,
                            "{method:?} {x} {y}: {got}, not {wanted}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn parts_agree_where_they_overlap_and_borders_are_smooth() {
    let parts = composed(&images(1.3), Method::Multiband);
    for k in 0..4 {
        let ((_, here), (_, next)) = (&parts[k], &parts[(k + 1) % 4]);
        for y in 0..160 {
            for x in 0..40 {
                let (a, b) = (here.at(80 + x, y), next.at(x, y));
                assert!((a[0] / b[0] - 1.0).abs() < 0.05, "{k} {x} {y}: {a:?} {b:?}");
            }
            for x in 1..120 {
                // The images differ by 30 % and more.
                let step = here.at(x, y)[2] / here.at(x - 1, y)[2];
                assert!((step - 1.0).abs() < 0.1, "{k} {x} {y}: {step}");
            }
        }
    }
    // Without blending they do show.
    let hard = composed(&images(1.3), Method::Replace);
    let row = hard[0].1.row(80);
    assert!((1..120).any(|x| (row[x][2] / row[x - 1][2] - 1.0).abs() > 0.2));
}

#[test]
fn work_is_shared_out() {
    let scene = images(1.0);
    let images = scene.regions.iter().copied().enumerate();
    let layout = Layout::new(SIZE, images.map(|(k, r)| (k as u32, r)), Method::Alpha, 0);
    assert_eq!(layout.shares(2), [[0, 2], [1, 3]]);
    assert_eq!(layout.shares(5)[4], [0u32; 0]);
}
