//! Reading laser scans: E57 files, which hold a cloud of points for each place the scanner
//! stood at.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use av_system::progress::Progress;
use e57::{CartesianCoordinate, E57Reader, PointCloud, RecordName};
use nalgebra::{Point3, Quaternion, UnitQuaternion, Vector3};

#[derive(Debug, thiserror::Error)]
#[error("cannot read the scan file '{path}': {source}")]
pub struct Error {
    path: String,
    source: e57::Error,
}

/// The points measured from one place.
#[derive(Debug, Clone, Default)]
pub struct Scan {
    /// Where the scanner stood.
    pub sensor: Vector3<f64>,
    /// Whether that can be right. Clouds that were merged from several scans are put at the
    /// origin, and have lost the rows and columns of the scanner.
    pub placed: bool,
    /// In the frame that all scans of the file share.
    pub points: Vec<Vector3<f64>>,
}

/// The scans of an E57 file, one at a time.
pub struct ScanFile {
    path: String,
    reader: E57Reader<BufReader<File>>,
    clouds: Vec<PointCloud>,
}

impl ScanFile {
    pub fn open(path: &Path) -> Result<Self, Error> {
        let path_text = path.display().to_string();
        let reader = E57Reader::from_file(path).map_err(|source| Error {
            path: path_text.clone(),
            source,
        })?;
        Ok(Self {
            path: path_text,
            clouds: reader.pointclouds(),
            reader,
        })
    }

    pub fn len(&self) -> usize {
        self.clouds.len()
    }

    pub fn is_empty(&self) -> bool {
        self.clouds.is_empty()
    }

    /// How many points a scan has, valid or not.
    pub fn records(&self, scan: usize) -> u64 {
        self.clouds[scan].records
    }

    /// The valid points of a scan that returned at least `min_intensity` of the light, from 0
    /// to 1. All valid points count if the scan has no intensities.
    pub fn read(
        &mut self,
        scan: usize,
        min_intensity: f64,
        progress: &Progress,
    ) -> Result<Scan, Error> {
        let cloud = &self.clouds[scan];
        let error = |source| Error {
            path: self.path.clone(),
            source,
        };
        let (rotation, sensor) = pose(cloud);
        let mut found = Scan {
            sensor,
            placed: cloud.has_row_column() || sensor != Vector3::zeros(),
            points: Vec::new(),
        };
        let mut reader = self.reader.pointcloud_simple(cloud).map_err(error)?;
        // The pose is applied here, as files may have rotations that are not of unit length.
        reader.apply_pose(false);
        reader.intensity_to_color(false);
        reader.normalize_color(false);
        reader.normalize_intensity(beyond_one(cloud));
        progress.set_total(cloud.records);
        for (index, point) in reader.enumerate() {
            let point = point.map_err(error)?;
            if index % 65536 == 65535 {
                progress.add(65536);
            }
            let CartesianCoordinate::Valid { x, y, z } = point.cartesian else {
                continue;
            };
            let too_dark = |i: f32| f64::from(i) < min_intensity;
            if !(x.is_finite() && y.is_finite() && z.is_finite())
                || point.intensity.is_some_and(too_dark)
            {
                continue;
            }
            found
                .points
                .push((rotation * Point3::new(x, y, z)).coords + sensor);
        }
        Ok(found)
    }
}

/// From the scanner's frame to that of the file.
fn pose(cloud: &PointCloud) -> (UnitQuaternion<f64>, Vector3<f64>) {
    let Some(transform) = &cloud.transform else {
        return (UnitQuaternion::identity(), Vector3::zeros());
    };
    let (r, t) = (&transform.rotation, &transform.translation);
    let rotation = UnitQuaternion::try_new(Quaternion::new(r.w, r.x, r.y, r.z), 1e-12)
        .unwrap_or_else(UnitQuaternion::identity);
    (rotation, Vector3::new(t.x, t.y, t.z))
}

/// Whether a scan's intensities are not from 0 to 1 but in the scanner's own unit.
fn beyond_one(cloud: &PointCloud) -> bool {
    let Some(record) = (cloud.prototype.iter()).find(|r| r.name == RecordName::Intensity) else {
        return false;
    };
    (cloud.intensity_limits.as_ref())
        .and_then(|limits| limits.intensity_max.as_ref())
        .and_then(|most| most.to_f64(&record.data_type).ok())
        .is_some_and(|most| most > 1.0)
}
