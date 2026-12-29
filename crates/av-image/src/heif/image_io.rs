//! ImageIO, which every macOS has.

use std::ffi::c_void;
use std::path::Path;

use image::DynamicImage;
use objc2_core_foundation::{CFURL, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGColorSpaceModel, CGContext, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, kCGColorSpaceSRGB,
};
use objc2_image_io::CGImageSource;

use super::{Header, from_rgba};

pub fn decode(path: &Path, _: &Header) -> Result<DynamicImage, String> {
    let unreadable = "macOS cannot read it";
    let url = CFURL::from_file_path(path).ok_or("its path cannot be used")?;
    // SAFETY: There are no options, whose types would matter.
    let image = unsafe {
        let source = CGImageSource::with_url(&url, None).ok_or(unreadable)?;
        source
            .image_at_index(source.primary_image_index(), None)
            .ok_or(unreadable)?
    };
    let size = (
        CGImage::width(Some(&image)) as u32,
        CGImage::height(Some(&image)) as u32,
    );
    if CGImage::bits_per_component(Some(&image)) <= 8 {
        let samples = draw(&image, size, 8, CGImageByteOrderInfo::OrderDefault)?;
        from_rgba(size, samples, u8::MAX)
    } else {
        let samples = draw(&image, size, 16, CGImageByteOrderInfo::Order16Little)?;
        from_rgba(size, samples, u16::MAX)
    }
    .ok_or_else(|| unreadable.into())
}

/// The pixels as red, green, blue and alpha of `bits` each, in the image's own colors, which
/// are multiplied by the alpha.
fn draw<T: Clone + Default>(
    image: &CGImage,
    (width, height): (u32, u32),
    bits: usize,
    order: CGImageByteOrderInfo,
) -> Result<Vec<T>, String> {
    assert_eq!(size_of::<T>() * 8, bits);
    // Drawn into the same colors, values stay as they are. Gray is repeated.
    let own = CGImage::color_space(Some(image))
        .filter(|space| CGColorSpace::model(Some(space)) == CGColorSpaceModel::RGB);
    // SAFETY: The name is a constant.
    let space = own.or_else(|| CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })));
    let row = width as usize * 4;
    let mut samples = vec![T::default(); row * height as usize];
    // SAFETY: The samples are as many as is said, and outlive the context.
    let context = unsafe {
        CGBitmapContextCreate(
            samples.as_mut_ptr().cast::<c_void>(),
            width as usize,
            height as usize,
            bits,
            row * size_of::<T>(),
            space.as_deref(),
            CGImageAlphaInfo::PremultipliedLast.0 | order.0,
        )
    }
    .ok_or("macOS cannot give its pixels")?;
    let whole = CGRect::new(
        CGPoint::ZERO,
        CGSize::new(f64::from(width), f64::from(height)),
    );
    CGContext::draw_image(Some(&context), whole, Some(image));
    drop(context);
    Ok(samples)
}
