//! New coordinate systems for a reconstruction, chosen from its cameras, its landmarks, or
//! what is known of the world.

use std::f64::consts::PI;

use av_core::IndexT;
use av_features::DescriberType;
use av_matching::tracks::StoredTracks;
use av_numeric::random::Mt19937;
use av_numeric::svd::svd;
use av_sfmdata::{BadGps, Pose, SfmData, View};
use nalgebra::{Matrix3, Quaternion, Rotation3, Unit, UnitQuaternion, Vector3};

use crate::similarity::{self, Similarity};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("view {0} has no camera")]
    NotPosed(IndexT),
    #[error(transparent)]
    Gps(#[from] BadGps),
    #[error("too few views with a camera and GPS data: {0}, where 4 are needed")]
    FewGps(usize),
    #[error("no similarity takes the camera positions to the GPS positions")]
    NoFit,
    #[error("no landmark for marker {0}")]
    NoMarker(i32),
    #[error("no similarity takes the markers to their coordinates")]
    BadMarkers,
    #[error("no observation has a depth in the tracks")]
    NoDepths,
}

/// A marker's number and where it is to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    pub id: i32,
    pub position: Vector3<f64>,
}

/// The views that have a camera, each with its pose.
fn posed(sfm: &SfmData) -> impl Iterator<Item = (&View, Pose)> {
    sfm.views
        .values()
        .filter_map(|view| Some((view, sfm.camera(view)?.1)))
}

fn pose_of(sfm: &SfmData, view: IndexT) -> Result<(&View, Pose), Error> {
    let found = sfm.views.get(&view).ok_or(Error::NotPosed(view))?;
    let (_, pose) = sfm.camera(found).ok_or(Error::NotPosed(view))?;
    Ok((found, pose))
}

/// The turn about the viewing axis that the image's orientation asks for.
fn upright(view: &View) -> Matrix3<f64> {
    let degrees: f64 = match view.image.orientation() {
        Some(8) => 90.0,
        Some(6) => 270.0,
        Some(3) => 180.0,
        _ => 0.0,
    };
    about(Vector3::z_axis(), degrees.to_radians())
}

fn about(axis: Unit<Vector3<f64>>, angle: f64) -> Matrix3<f64> {
    Rotation3::from_axis_angle(&axis, angle).into_inner()
}

/// The shortest rotation that turns the direction of `from` into that of `to`, as Eigen's
/// `Quaternion::setFromTwoVectors`.
fn turn(from: Vector3<f64>, to: Vector3<f64>) -> Matrix3<f64> {
    let (from, to) = (from.normalize(), to.normalize());
    let cosine = to.dot(&from);
    let quaternion = if cosine < -1.0 + 1e-12 {
        // Opposite: half a turn about an axis at right angles to both.
        let cosine = cosine.max(-1.0);
        let rows = Matrix3::from_rows(&[
            from.transpose(),
            to.transpose(),
            Vector3::zeros().transpose(),
        ]);
        let axis = svd(&rows).map_or_else(Vector3::x, |found| found.v.column(2).into_owned());
        let half = (1.0 + cosine) * 0.5;
        Quaternion::from_parts(half.sqrt(), axis * (1.0 - half).sqrt())
    } else {
        let s = ((1.0 + cosine) * 2.0).sqrt();
        Quaternion::from_parts(s * 0.5, from.cross(&to) / s)
    };
    UnitQuaternion::new_unchecked(quaternion)
        .to_rotation_matrix()
        .into_inner()
}

/// The turn about Y that leaves `direction` without an X component.
fn without_x(direction: Vector3<f64>) -> Matrix3<f64> {
    about(-Vector3::y_axis(), direction.x.atan2(direction.z))
}

/// A rotation about `centre`, which goes to the origin, and a scale.
fn centred(scale: f64, rotation: Matrix3<f64>, centre: Vector3<f64>) -> Similarity {
    Similarity {
        scale,
        rotation,
        translation: -scale * rotation * centre,
    }
}

/// Turns the axis `axis` to the Y axis, then about it by `degrees`.
pub fn axis_up(axis: Vector3<f64>, degrees: f64, scale: f64) -> Similarity {
    Similarity {
        scale,
        rotation: about(Vector3::y_axis(), degrees.to_radians()) * turn(axis, Vector3::y()),
        translation: Vector3::zeros(),
    }
}

/// The transformation of Meshroom's gizmo: a translation, Euler angles in degrees applied in
/// the order Z, X, Y, and a scale, in a frame whose Y and Z point the other way.
pub fn gizmo(translation: Vector3<f64>, angles: Vector3<f64>, scale: f64) -> Similarity {
    let [pitch, yaw, roll] = [angles.x, angles.y, angles.z].map(|a| a.to_radians() * 0.5);
    let ((sp, cp), (sy, cy), (sr, cr)) = (pitch.sin_cos(), yaw.sin_cos(), roll.sin_cos());
    let (cycr, sysr) = (cy * cr, sy * sr);
    let quaternion = Quaternion::new(
        cycr * cp + sysr * sp,
        cycr * sp + sysr * cp,
        sy * cr * cp - cy * sr * sp,
        cy * sr * cp - sy * cr * sp,
    );
    let rotation = UnitQuaternion::new_unchecked(quaternion)
        .to_rotation_matrix()
        .into_inner();
    let flip = Matrix3::from_diagonal(&Vector3::new(1.0, -1.0, -1.0));
    Similarity {
        scale,
        rotation: flip * rotation * flip,
        translation: flip * translation,
    }
}

/// The cameras' centres at the origin with unit spread, and the plane that fits them best
/// horizontal.
pub fn from_cameras(sfm: &SfmData) -> Similarity {
    let centres: Vec<Vector3<f64>> = sfm.poses.values().map(|p| p.pose.center).collect();
    if centres.is_empty() {
        return Similarity::default();
    }
    let n = centres.len() as f64;
    let mean = centres.iter().sum::<Vector3<f64>>() / n;
    let mut variance = centres
        .iter()
        .map(|c| (c - mean).norm_squared())
        .sum::<f64>()
        / n;
    // Without any movement there is no spread to scale by.
    if variance < 1e-12 {
        variance = 1.0;
    }
    let rows = nalgebra::DMatrix::from_fn(centres.len(), 3, |i, j| {
        (centres[i][j] - mean[j]) / variance
    });
    let Some(found) = svd(&rows) else {
        return Similarity::default();
    };
    let mut normal: Vector3<f64> = Vector3::from_fn(|i, _| found.v[(i, 2)]);
    // The sign of a plane's normal cannot be known: take the one towards positive Y.
    if normal.y < 0.0 {
        normal = -normal;
    }
    centred(1.0 / variance.sqrt(), turn(normal, Vector3::y()), mean)
}

/// The cameras' centres at the origin, and Y at right angles to the X axes of the upright
/// images.
pub fn from_cameras_x_axis(sfm: &SfmData) -> Similarity {
    let cameras: Vec<(Pose, Matrix3<f64>)> = posed(sfm)
        .map(|(view, pose)| (pose, upright(view)))
        .collect();
    if cameras.is_empty() {
        return Similarity::default();
    }
    let n = cameras.len() as f64;
    let in_world = |(pose, upright): &(Pose, Matrix3<f64>), axis: Vector3<f64>| {
        pose.rotation.transpose() * (upright * axis)
    };
    let mean_x = cameras
        .iter()
        .map(|c| in_world(c, Vector3::x()))
        .sum::<Vector3<f64>>()
        / n;
    let mean_y = cameras
        .iter()
        .map(|c| in_world(c, Vector3::y()))
        .sum::<Vector3<f64>>()
        / n;
    let centre = cameras
        .iter()
        .map(|(pose, _)| pose.center)
        .sum::<Vector3<f64>>()
        / n;

    let mut covariance = Matrix3::zeros();
    for camera in &cameras {
        let offset = in_world(camera, Vector3::x()) - mean_x;
        covariance += offset * offset.transpose();
    }
    if cameras.len() > 1 {
        covariance /= n - 1.0;
    }
    // Of a covariance, the singular vectors are the eigenvectors.
    let Some(found) = svd(&covariance) else {
        return Similarity::default();
    };
    let [largest, middle, smallest] = [0, 1, 2].map(|k| found.singular_values[k]);
    let unicity = (largest / smallest) / (largest / middle);
    // With the X axes all in a plane, its normal is up. Without a clear one, the images' Y.
    let mut up: Vector3<f64> = found.v.column(2).into_owned();
    if unicity.abs() < 10.0 || largest < 1e-2 {
        up = mean_y;
    }
    let mut rotation = turn(up, Vector3::y());
    if (rotation * mean_y).normalize().y < 0.0 {
        rotation = turn(-up, Vector3::y());
    }
    centred(1.0, rotation, centre)
}

/// [`from_cameras_x_axis`], then turned about Y until the camera of `reference` looks along
/// no X.
pub fn from_cameras_x_axis_facing(sfm: &SfmData, reference: IndexT) -> Result<Similarity, Error> {
    let found = from_cameras_x_axis(sfm);
    let (_, pose) = pose_of(sfm, reference)?;
    let view_direction = (pose.rotation * found.rotation.transpose()).transpose() * Vector3::z();
    let facing = without_x(view_direction);
    // Upstream leaves the translation as it was, so the cameras leave the origin.
    Ok(Similarity {
        scale: found.scale,
        rotation: facing * found.rotation,
        translation: facing * found.translation,
    })
}

/// The view in the middle of the sequence, by the time the images were taken.
pub fn middle_view(sfm: &SfmData) -> Option<IndexT> {
    let mut sorted: Vec<(i64, IndexT)> = posed(sfm)
        .map(|(view, _)| (view.image.timestamp().unwrap_or(-1), view.id))
        .collect();
    sorted.sort_unstable();
    sorted.get(sorted.len() / 2).map(|&(_, view)| view)
}

/// The view whose camera is closest to the mean of all.
pub fn center_view(sfm: &SfmData) -> Option<IndexT> {
    let n = sfm.poses.len() as f64;
    let mean = sfm
        .poses
        .values()
        .map(|p| p.pose.center)
        .sum::<Vector3<f64>>()
        / n;
    posed(sfm)
        .map(|(view, pose)| ((pose.center - mean).norm(), view.id))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, view)| view)
}

/// The camera of `view`, held upright, at the origin and looking along Z.
pub fn from_view(sfm: &SfmData, view: IndexT) -> Result<Similarity, Error> {
    let (view, pose) = pose_of(sfm, view)?;
    let rotation = upright(view).transpose() * pose.rotation;
    Ok(centred(1.0, rotation, pose.center))
}

/// The principal axes of the landmarks of the given types, or of all if none are given: the
/// flattest one upright, and most landmarks within a distance of 1 of their mean.
pub fn from_landmarks(sfm: &SfmData, kinds: &[DescriberType]) -> Similarity {
    let points: Vec<Vector3<f64>> = sfm
        .landmarks
        .values()
        .filter(|l| kinds.is_empty() || kinds.contains(&l.describer))
        .map(|l| l.position)
        .collect();
    if points.is_empty() {
        return Similarity::default();
    }
    let mean = points.iter().sum::<Vector3<f64>>() / points.len() as f64;
    // Upstream takes the covariance of none of them, and so turns by nothing but the 90°.
    let mut covariance = Matrix3::zeros();
    for point in &points {
        covariance += (point - mean) * (point - mean).transpose();
    }
    let Some(found) = svd(&covariance) else {
        return Similarity::default();
    };
    // An axis may point either way: the flattest so that the images' down stays down, the
    // widest so that the images' right stays right.
    let towards = |axis: Vector3<f64>, image: Vector3<f64>| {
        let along: Vector3<f64> = posed(sfm)
            .map(|(view, pose)| pose.rotation.transpose() * (upright(view) * image))
            .sum();
        if axis.dot(&along) < 0.0 { -axis } else { axis }
    };
    let widest = towards(found.v.column(0).into_owned(), Vector3::x());
    // The turn by 90° below takes the third axis to -Y, which is up.
    let flattest = -towards(found.v.column(2).into_owned(), Vector3::y());
    let second = flattest.cross(&widest);
    let axes = Matrix3::from_rows(&[widest.transpose(), second.transpose(), flattest.transpose()]);
    let rotation = about(Vector3::x_axis(), 90.0_f64.to_radians()) * axes;

    let mut distances: Vec<f64> = points.iter().map(|p| (p - mean).norm()).collect();
    // The 99th percentile: the farthest hundredth is left out.
    let rank = (distances.len() as f64 * (1.0 - 0.99)).ceil() as usize;
    let at = rank.clamp(1, distances.len()) - 1;
    let (_, &mut far, _) = distances.select_nth_unstable_by(at, |a, b| b.total_cmp(a));
    let scale = if far > 0.00001 { 1.0 / far } else { 1.0 };
    centred(scale, rotation, mean)
}

/// The similarity that takes the landmarks of the markers to where the markers are to be.
/// Markers are landmarks of type `kind`, whose number is in their color.
pub fn from_markers(
    sfm: &SfmData,
    kind: DescriberType,
    markers: &[Marker],
    with_scaling: bool,
) -> Result<Similarity, Error> {
    let mut from = Vec::new();
    let mut to = Vec::new();
    for marker in markers {
        let landmark = sfm
            .landmarks
            .values()
            .rev()
            .find(|l| l.describer == kind && i32::from(l.color[0]) == marker.id)
            .ok_or(Error::NoMarker(marker.id))?;
        from.push(landmark.position);
        to.push(marker.position);
    }
    if let ([from], [to]) = (from.as_slice(), to.as_slice()) {
        return Ok(Similarity {
            translation: to - from,
            ..Similarity::default()
        });
    }
    similarity::fit(&from, &to, with_scaling).ok_or(Error::BadMarkers)
}

/// The place of a latitude, longitude and altitude in the Earth-centred frame of WGS84.
fn cartesian([latitude, longitude, altitude]: [f64; 3]) -> Vector3<f64> {
    let radius = 6_378_137.0;
    let flattening = 1.0 / 298.257_222_101;
    let eccentricity_squared = flattening * (2.0 - flattening);
    let radians = |degrees: f64| degrees * PI / 180.0;
    let (latitude, longitude) = (radians(latitude), radians(longitude));
    let (sin_lat, cos_lat) = (latitude.sin(), latitude.cos());
    let (sin_lon, cos_lon) = (longitude.sin(), longitude.cos());
    let normal = radius
        / (-eccentricity_squared * sin_lat)
            .mul_add(sin_lat, 1.0)
            .sqrt();
    Vector3::new(
        (normal + altitude) * cos_lat * cos_lon,
        (normal + altitude) * cos_lat * sin_lon,
        normal.mul_add(1.0 - eccentricity_squared, altitude) * sin_lat,
    )
}

type Points = Vec<Vector3<f64>>;

/// The camera centres and GPS positions of the views that have both.
fn gps_pairs(sfm: &SfmData) -> Result<(Points, Points), Error> {
    let mut centres = Vec::new();
    let mut positions = Vec::new();
    for (view, pose) in posed(sfm) {
        if let Some(gps) = view.image.gps_position()? {
            centres.push(pose.center);
            positions.push(cartesian(gps));
        }
    }
    Ok((centres, positions))
}

/// The similarity that takes the camera centres to where their GPS puts them.
pub fn from_gps(sfm: &SfmData, generator: &mut Mt19937) -> Result<Similarity, Error> {
    let (centres, positions) = gps_pairs(sfm)?;
    if centres.len() < 4 {
        return Err(Error::FewGps(centres.len()));
    }
    similarity::estimate(&centres, &positions, generator).ok_or(Error::NoFit)
}

/// [`from_cameras_x_axis`] with unit spread of the cameras; with enough GPS data, in metres
/// and with north along Z. Ground is not looked for: see [`ground`].
pub fn automatic(sfm: &SfmData) -> Result<Similarity, Error> {
    let rotation = from_cameras_x_axis(sfm).rotation;
    let centres: Vec<Vector3<f64>> = posed(sfm)
        .filter_map(|(view, _)| Some(sfm.poses.get(&view.pose?)?.pose.center))
        .collect();
    let n = centres.len() as f64;
    let mean = centres.iter().sum::<Vector3<f64>>() / n;
    let spread = (centres
        .iter()
        .map(|c| (c - mean).norm_squared())
        .sum::<f64>()
        / n)
        .sqrt();
    let scale = if spread < 1e-12 { 1.0 } else { 1.0 / spread };
    let mut found = centred(scale, rotation, mean);

    let (with_gps, positions) = gps_pairs(sfm)?;
    if with_gps.len() < 10 {
        tracing::info!(
            "{} views have GPS data, where 10 are needed to use it",
            with_gps.len()
        );
        return Ok(found);
    }
    let total = |points: &[Vector3<f64>]| {
        let mean = points.iter().sum::<Vector3<f64>>() / points.len() as f64;
        points
            .iter()
            .map(|p| (p - mean).norm_squared())
            .sum::<f64>()
    };
    let moved = total(&positions);
    // GPS is good to a few metres: a smaller scene says nothing.
    if moved < 8.0 {
        tracing::info!("the cameras' GPS positions are too close together to be used");
        return Ok(found);
    }
    found = centred((moved / total(&with_gps)).sqrt(), rotation, mean);
    let mut generator = Mt19937::new(Mt19937::DEFAULT_SEED);
    let Ok(gps) = from_gps(sfm, &mut generator) else {
        return Ok(found);
    };
    let pole = cartesian([90.0, 0.0, 0.0]);
    let mut north = rotation * (gps.rotation.transpose() * (pole - gps.translation) / gps.scale);
    north.y = 0.0;
    let facing = without_x(north.normalize());
    Ok(centred(found.scale, facing * rotation, mean))
}

/// The translation that puts the ground, the lowest landmarks seen from above, at Y = 0.
/// Y points down.
pub fn ground(sfm: &SfmData) -> Vector3<f64> {
    let mut heights: Vec<f64> = sfm
        .landmarks
        .values()
        .filter(|landmark| {
            landmark.observations.len() >= 3
                && landmark.observations.keys().any(|view| {
                    pose_of(sfm, *view).is_ok_and(|(_, pose)| landmark.position.y > pose.center.y)
                })
        })
        .map(|landmark| landmark.position.y)
        .collect();
    if heights.is_empty() {
        tracing::warn!("no landmark lies below a camera: the ground is not found");
        return Vector3::zeros();
    }
    // The lowest ten thousandth are taken for noise.
    let at = (heights.len() as f64 * 1e-4) as usize;
    let (_, &mut height, _) = heights.select_nth_unstable_by(at, |a, b| b.total_cmp(a));
    Vector3::new(0.0, -height, 0.0)
}

/// The scale that brings the depths of the reconstruction to those the tracks hold, their
/// median ratio. The landmarks are numbered as the tracks first.
pub fn scale_from_depths(sfm: &mut SfmData, tracks: &StoredTracks) -> Result<f64, Error> {
    crate::expand::number_as_tracks(sfm, tracks);
    let mut ratios = Vec::new();
    for (&number, landmark) in &sfm.landmarks {
        let Some(track) = tracks.get(&(number as usize)) else {
            continue;
        };
        for &view in landmark.observations.keys() {
            let (Ok((_, pose)), Some(observation)) = (pose_of(sfm, view), track.observation(view))
            else {
                continue;
            };
            let depth = pose.to_camera(landmark.position).z;
            if depth >= 1e-12 && observation.depth >= 1e-12 {
                ratios.push(observation.depth / depth);
            }
        }
    }
    if ratios.is_empty() {
        return Err(Error::NoDepths);
    }
    let at = (ratios.len() - 1) / 2;
    let (_, &mut median, _) = ratios.select_nth_unstable_by(at, f64::total_cmp);
    Ok(median)
}

/// Moves the whole scene by the similarity.
pub fn apply(sfm: &mut SfmData, by: &Similarity) {
    for camera in sfm.poses.values_mut() {
        camera.pose.center = by.apply(camera.pose.center);
        camera.pose.rotation *= by.rotation.transpose();
    }
    for rig in sfm.rigs.values_mut() {
        for sub_pose in &mut rig.sub_poses {
            sub_pose.pose.center *= by.scale;
        }
    }
    for landmark in sfm.landmarks.values_mut() {
        landmark.position = by.apply(landmark.position);
    }
}

#[cfg(test)]
mod tests {
    use av_sfmdata::Landmark;

    use super::*;

    #[test]
    fn one_direction_is_turned_into_another() {
        let pairs = [
            (Vector3::new(1.0, 2.0, 0.5), Vector3::new(-0.3, 0.1, 4.0)),
            (Vector3::new(1.0, 2.0, 0.5), Vector3::new(1.0, 2.0, 0.5)),
            // Opposite ones, which have no axis of their own.
            (Vector3::new(1.0, 2.0, 0.5), Vector3::new(-2.0, -4.0, -1.0)),
        ];
        for (from, to) in pairs {
            let rotation = turn(from, to);
            assert!((rotation * from.normalize() - to.normalize()).norm() < 1e-7);
            assert!((rotation.transpose() * rotation - Matrix3::identity()).norm() < 1e-7);
        }
    }

    #[test]
    fn a_gizmo_at_rest_changes_nothing() {
        let found = gizmo(Vector3::zeros(), Vector3::zeros(), 1.0);
        assert_eq!(found, Similarity::default());
    }

    /// Points on a tilted sheet, twice as long as wide, are laid flat.
    #[test]
    fn the_landmarks_principal_axes_become_the_coordinate_axes() {
        let tilt = Rotation3::from_euler_angles(0.4, -0.7, 0.2);
        let mut sfm = SfmData::default();
        for k in 0..400 {
            let (x, z) = (f64::from(k % 20) - 9.5, f64::from(k / 20) - 9.5);
            let landmark = Landmark {
                describer: DescriberType::Sift,
                parallax_robust: false,
                locked: false,
                reference_view: None,
                color: [0; 3],
                position: tilt * Vector3::new(2.0 * x, 0.0, z) + Vector3::new(5.0, 1.0, -2.0),
                observations: Default::default(),
            };
            sfm.landmarks.insert(k as IndexT, landmark);
        }
        let found = from_landmarks(&sfm, &[]);
        apply(&mut sfm, &found);
        let mut farthest = [0.0_f64; 3];
        for landmark in sfm.landmarks.values() {
            for (far, value) in farthest.iter_mut().zip(landmark.position.iter()) {
                *far = far.max(value.abs());
            }
        }
        // The widest axis is X, the flattest Y, and nearly all points are within 1.
        assert!(farthest[1] < 1e-12, "{farthest:?}");
        assert!(farthest[0] > 1.5 * farthest[2], "{farthest:?}");
        assert!(farthest[0] <= 1.0 + 1e-2, "{farthest:?}");
    }
}
