use super::*;

#[test]
fn textures_fit_in_memory() {
    assert_eq!(texture_side(1, 16384), 16384);
    assert_eq!(texture_side(6, 16384), 8192);
    assert_eq!(texture_side(7, 16384), 4096);
    assert_eq!(texture_side(0, 8192), 8192);
}

#[test]
fn halved_images() {
    let image = image::RgbaImage::from_fn(5, 2, |x, y| image::Rgba([(x * 10 + y) as u8; 4]));
    let half = halved(&image);
    assert_eq!(half.dimensions(), (2, 1));
    // The mean of 0, 10, 1 and 11, rounded.
    assert_eq!(half.get_pixel(0, 0).0, [6; 4]);
    assert_eq!(halved(&half).dimensions(), (1, 1));
    assert_eq!(
        halved(&halved(&half)).get_pixel(0, 0),
        halved(&half).get_pixel(0, 0)
    );
}

#[test]
fn spheres_merged() {
    let a = (Point3::new(0.0, 0.0, 0.0), 1.0);
    let inside = (Point3::new(0.5, 0.0, 0.0), 0.2);
    assert_eq!(merge(a, inside), a);
    assert_eq!(merge(inside, a), a);
    let (center, radius) = merge(a, (Point3::new(4.0, 0.0, 0.0), 1.0));
    assert_eq!((center, radius), (Point3::new(2.0, 0.0, 0.0), 3.0));
}
