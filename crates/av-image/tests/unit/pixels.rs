use image::{GrayAlphaImage, GrayImage as Luma, Rgb, Rgba, RgbaImage};

use super::*;
use image::RgbImage;

fn first(image: impl Into<DynamicImage>, alpha: Alpha) -> f32 {
    gray(image.into(), alpha).unwrap().pixels[0]
}

#[test]
fn weighs_colors_and_keeps_gray() {
    let red = RgbImage::from_pixel(1, 1, Rgb([255, 0, 0]));
    assert_eq!(first(red, Alpha::Associated), WEIGHTS[0]);
    let level = Luma::from_pixel(1, 1, image::Luma([51]));
    assert_eq!(first(level, Alpha::Associated), 51.0 * (1.0 / 255.0));
}

#[test]
fn multiplies_colors_by_alpha_as_the_format_requires() {
    let pixel = || RgbaImage::from_pixel(1, 1, Rgba([101, 101, 101, 100]));
    let unit = 1.0f32 / 255.0;
    let level = |value: f32| weigh([value; 3]);
    assert_eq!(first(pixel(), Alpha::Associated), level(101.0 * unit));
    // 101 * 100 / 255 = 39.6, which the stored integers round to 40.
    assert_eq!(first(pixel(), Alpha::Stored), level(40.0 * unit));
    assert_eq!(
        first(pixel(), Alpha::Converted),
        level((101.0 * unit) * (100.0 * unit))
    );
}

#[test]
fn colors_are_read_in_8_bits() {
    let colors = |image: DynamicImage, alpha| rgb_bytes(image, alpha).unwrap().pixels[0];
    let pixel = RgbImage::from_pixel(1, 1, Rgb([1, 2, 3]));
    assert_eq!(colors(pixel.into(), Alpha::Associated), [1, 2, 3]);
    let level = Luma::from_pixel(1, 1, image::Luma([51]));
    assert_eq!(colors(level.into(), Alpha::Associated), [51; 3]);
    // 101 * 100 / 255 = 39.6.
    let pixel = RgbaImage::from_pixel(1, 1, Rgba([101, 101, 101, 100]));
    assert_eq!(colors(pixel.into(), Alpha::Stored), [40; 3]);
    assert!(rgb_bytes(GrayAlphaImage::new(1, 1).into(), Alpha::Associated).is_none());
}

#[test]
fn refuses_gray_with_alpha() {
    let image = DynamicImage::from(GrayAlphaImage::new(1, 1));
    assert_eq!(gray(image, Alpha::Associated), None);
}
