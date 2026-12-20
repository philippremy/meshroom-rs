//! The depth and similarity maps on disk: upstream's `mapIO`.

use std::collections::BTreeMap;
use std::path::Path;

use av_image::{Attribute, Storage, exr_attributes, write_exr_channel, write_exr_rgb};
use nalgebra::Matrix3;

use crate::geometry::inverse;
use crate::{Camera, TileParams};

/// The maps of one view, one value per `step` pixels of the processed image each way.
pub struct DepthSimMaps<'a> {
    pub camera: &'a Camera,
    /// The metadata of the view in the scene.
    pub metadata: &'a BTreeMap<String, String>,
    pub tiles: TileParams,
    pub step: u32,
    /// Row by row; not above zero where there is no depth.
    pub depth: &'a [f32],
    pub similarity: &'a [f32],
}

impl DepthSimMaps<'_> {
    pub fn size(&self) -> (usize, usize) {
        (
            self.camera.width.div_ceil(self.step) as usize,
            self.camera.height.div_ceil(self.step) as usize,
        )
    }

    /// Writes `<view>_depthMap<suffix>.exr` and `<view>_simMap<suffix>.exr` into `folder`.
    pub fn write(&self, folder: &Path, suffix: &str) -> Result<(), av_image::Error> {
        self.write_second(folder, suffix, "simMap", Storage::Half)
    }

    /// Writes `<view>_depthMap<suffix>.exr` and, for the second map, which `similarity` holds,
    /// `<view>_<second><suffix>.exr`.
    pub fn write_second(
        &self,
        folder: &Path,
        suffix: &str,
        second: &str,
        storage: Storage,
    ) -> Result<(), av_image::Error> {
        let view = self.camera.view;
        let mut header = self.header();
        write_exr_channel(
            &folder.join(format!("{view}_{second}{suffix}.exr")),
            self.size(),
            self.similarity,
            storage,
            &header,
        )?;
        let valid = self.depth.iter().filter(|&&d| d > 0.0).count();
        // Upstream leaves out the depths of -1 and below, which are those of no depth.
        let (min, max) = self
            .depth
            .iter()
            .filter(|&&d| d > -1.0)
            .fold((f32::MAX, -1.0f32), |(min, max), &d| {
                (min.min(d), max.max(d))
            });
        header.insert(
            "AliceVision:nbDepthValues".to_owned(),
            Attribute::Int(valid as i32),
        );
        header.insert("AliceVision:minDepth".to_owned(), Attribute::Float(min));
        header.insert("AliceVision:maxDepth".to_owned(), Attribute::Float(max));
        write_exr_channel(
            &folder.join(format!("{view}_depthMap{suffix}.exr")),
            self.size(),
            self.depth,
            Storage::Float,
            &header,
        )
    }

    /// Writes `<view>_normalMap.exr`: three values per pixel of the map, in half precision.
    pub fn write_normals(&self, folder: &Path, normals: &[f32]) -> Result<(), av_image::Error> {
        write_exr_rgb(
            &folder.join(format!("{}_normalMap.exr", self.camera.view)),
            self.size(),
            normals,
            Storage::Half,
            &self.header(),
        )
    }

    /// What both maps' headers say: the view's metadata, where the map lies and its camera.
    fn header(&self) -> BTreeMap<String, Attribute> {
        let camera = self.camera;
        let mut header = exr_attributes(self.metadata);
        let mut set = |name: &str, value| {
            header.insert(format!("AliceVision:{name}"), value);
        };
        let int = |n: u32| Attribute::Int(n as i32);
        set("ColorSpace", Attribute::Text("linear".to_owned()));
        set("downscale", int(camera.downscale * self.step));
        set("roiBeginX", int(0));
        set("roiBeginY", int(0));
        set("roiEndX", int(camera.width));
        set("roiEndY", int(camera.height));
        set("tileBufferWidth", int(self.tiles.width));
        set("tileBufferHeight", int(self.tiles.height));
        set("tilePadding", int(self.tiles.padding));

        // The projection of the image before it was made smaller.
        let factor = f64::from(camera.downscale);
        let mut projection: Vec<f64> = (0..3)
            .flat_map(|row| (0..4).map(move |column| (row, column)))
            .map(|(row, column)| {
                let value = camera.projection[(row, column)];
                if row < 2 { value * factor } else { value }
            })
            .collect();
        projection.extend([0.0, 0.0, 0.0, 1.0]);
        set("P", Attribute::Doubles(projection));

        // From a pixel of the map to the direction it sees.
        let mut calibration = camera.calibration;
        calibration
            .rows_mut(0, 2)
            .iter_mut()
            .for_each(|v| *v /= f64::from(self.step));
        let pixel_to_ray: Matrix3<f64> = match inverse(&calibration) {
            Some(inverted) => camera.inverse_rotation * inverted,
            None => camera.pixel_to_ray,
        };
        set(
            "CArr",
            Attribute::Doubles(camera.center.iter().copied().collect()),
        );
        set(
            "iCamArr",
            Attribute::Doubles(pixel_to_ray.transpose().iter().copied().collect()),
        );
        header
    }
}
