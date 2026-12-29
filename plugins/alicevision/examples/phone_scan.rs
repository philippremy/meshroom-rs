//! Turns a recording of the iPhone app Stray Scanner into laser scans, to try the programs for
//! those with: `phone_scan <recording> <output.e57> [every how many frames, 15]`.
//!
//! Each frame taken is a scan from where the phone was, with the rows and columns of its depth
//! map. The confidence is the intensity: 0, 0.5 or 1.

use std::path::Path;

use e57::{
    E57Writer, Quaternion, Record, RecordDataType, RecordName, RecordValue, Transform, Translation,
};
use nalgebra::{Matrix3, Rotation3, UnitQuaternion, Vector3};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [recording, output, rest @ ..] = arguments.as_slice() else {
        panic!("usage: phone_scan <recording> <output.e57> [every how many frames, 15]");
    };
    let every: usize = rest.first().map_or(15, |n| n.parse().expect("a number"));
    let recording = Path::new(recording);
    let odometry = std::fs::read_to_string(recording.join("odometry.csv")).unwrap();
    let mut file = E57Writer::from_file(output, "phone").unwrap();
    // From the phone's world, whose y is up, to one whose z is.
    let upright = Matrix3::new(1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 1.0, 0.0);
    for line in odometry.lines().skip(1).step_by(every) {
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        let number = |i: usize| fields[i].parse::<f64>().unwrap();
        let name = format!("{}.png", fields[1]);
        let open = |folder: &str| image::open(recording.join(folder).join(&name));
        let (Ok(depth), Ok(confidence)) = (open("depth"), open("confidence")) else {
            continue;
        };
        let (depth, confidence) = (depth.into_luma16(), confidence.into_luma8());
        // The calibration is that of the video, whose height is that of the depth map times this.
        let scale = 1440.0 / f64::from(depth.height());
        let (focal, center) = ([number(9), number(10)], [number(11), number(12)]);

        let turn = nalgebra::Quaternion::new(number(8), number(5), number(6), number(7));
        let turn = upright
            * UnitQuaternion::from_quaternion(turn)
                .to_rotation_matrix()
                .matrix();
        let q = UnitQuaternion::from_rotation_matrix(&Rotation3::from_matrix_unchecked(turn));
        let t = upright * Vector3::new(number(2), number(3), number(4));
        let index = |name, most: u32| Record {
            name,
            data_type: RecordDataType::Integer {
                min: 0,
                max: i64::from(most) - 1,
            },
        };
        let prototype = vec![
            Record::CARTESIAN_X_F32,
            Record::CARTESIAN_Y_F32,
            Record::CARTESIAN_Z_F32,
            Record::INTENSITY_UNIT_F32,
            index(RecordName::RowIndex, depth.height()),
            index(RecordName::ColumnIndex, depth.width()),
        ];
        let mut cloud = file.add_pointcloud(fields[1], prototype).unwrap();
        cloud.set_transform(Some(Transform {
            rotation: Quaternion {
                w: q.w,
                x: q.i,
                y: q.j,
                z: q.k,
            },
            translation: Translation {
                x: t.x,
                y: t.y,
                z: t.z,
            },
        }));
        for (x, y, pixel) in depth.enumerate_pixels() {
            if pixel.0[0] == 0 {
                continue;
            }
            // In millimetres, along the direction the phone looks.
            let z = f64::from(pixel.0[0]) / 1000.0;
            let along = |i: usize, at: u32| {
                ((f64::from(at) + 0.5) * scale - 0.5 - center[i]) / focal[i] * z
            };
            cloud
                .add_point(vec![
                    RecordValue::Single(along(0, x) as f32),
                    RecordValue::Single(along(1, y) as f32),
                    RecordValue::Single(z as f32),
                    RecordValue::Single(f32::from(confidence.get_pixel(x, y).0[0]) / 2.0),
                    RecordValue::Integer(i64::from(y)),
                    RecordValue::Integer(i64::from(x)),
                ])
                .unwrap();
        }
        cloud.finalize().unwrap();
    }
    file.finalize().unwrap();
}
