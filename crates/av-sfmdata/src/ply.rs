//! Point clouds in PLY files.
//!
//! Writing gives the camera centres, in green, and then the landmarks, in the scene's own
//! coordinates. Reading takes the vertices as landmarks and, as upstream does, flips the sign
//! of y and z, which writing does not: a scene written and read again is turned by half a turn
//! about the x axis.

use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;

use av_features::DescriberType;
use nalgebra::Vector3;
use ply_rs_bw::parser::{Parser, Reader};
use ply_rs_bw::ply::{
    Addable, ElementDef, Encoding, Header, Property, PropertyAccess, PropertyAccessResult,
    PropertyDef, PropertyType, ScalarType,
};
use ply_rs_bw::writer::Writer;

use crate::{Error, Landmark, Parts, SfmData};

/// The signs that turn the coordinates of a file into those of the scene.
const READ_AXES: [f64; 3] = [1.0, -1.0, -1.0];

const CAMERA_COLOR: [u8; 3] = [0, 255, 0];
const COORDINATES: [&str; 3] = ["x", "y", "z"];
const CHANNELS: [&str; 3] = ["red", "green", "blue"];

fn failure(error: impl std::fmt::Display) -> Error {
    Error::Ply(error.to_string())
}

/// A vertex being written.
struct Vertex {
    position: [f32; 3],
    color: [u8; 3],
}

impl PropertyAccess for Vertex {
    fn new() -> Self {
        Vertex {
            position: [0.0; 3],
            color: [0; 3],
        }
    }

    fn get_float(&self, name: &str) -> Option<f32> {
        let axis = COORDINATES.iter().position(|&c| c == name)?;
        Some(self.position[axis])
    }

    fn get_uchar(&self, name: &str) -> Option<u8> {
        let channel = CHANNELS.iter().position(|&c| c == name)?;
        Some(self.color[channel])
    }
}

pub fn write(data: &SfmData, parts: Parts, path: &Path, binary: bool) -> Result<(), Error> {
    if !(parts.structure || parts.extrinsics) {
        return Err(failure(
            "there is nothing to write without structure or extrinsics",
        ));
    }
    let narrow = |p: Vector3<f64>| [p.x as f32, p.y as f32, p.z as f32];
    let cameras: Vec<Vertex> = data
        .views
        .values()
        .filter(|_| parts.extrinsics)
        .filter_map(|view| data.camera(view))
        .map(|(_, pose)| Vertex {
            position: narrow(pose.center),
            color: CAMERA_COLOR,
        })
        .collect();
    let landmarks = data
        .landmarks
        .values()
        .filter(|_| parts.structure)
        .map(|landmark| Vertex {
            position: narrow(landmark.position),
            color: landmark.color,
        });

    let mut element = ElementDef::new("vertex".to_owned());
    for (names, kind) in [
        (COORDINATES, ScalarType::Float),
        (CHANNELS, ScalarType::UChar),
    ] {
        for name in names {
            let property = PropertyDef::new(name.to_owned(), PropertyType::Scalar(kind.clone()));
            element.properties.add(property);
        }
    }
    element.count = cameras.len()
        + if parts.structure {
            data.landmarks.len()
        } else {
            0
        };
    let mut header = Header::new();
    header.encoding = if binary {
        Encoding::BinaryLittleEndian
    } else {
        Encoding::Ascii
    };
    header.elements.add(element.clone());

    let writer = Writer::<Vertex>::new();
    let mut out = BufWriter::new(File::create(path).map_err(Error::io(path))?);
    writer
        .write_header(&mut out, &header)
        .map_err(Error::io(path))?;
    for vertex in cameras.into_iter().chain(landmarks) {
        let written = if binary {
            writer.write_little_endian_element(&mut out, &vertex, &element)
        } else {
            writer.write_ascii_element(&mut out, &vertex, &element)
        };
        written.map_err(Error::io(path))?;
    }
    out.flush().map_err(Error::io(path))
}

/// What is read of a vertex, or ignored of any other element.
struct Point {
    position: [f64; 3],
    color: [Option<u8>; 3],
}

/// A colour channel as upstream's reader (Assimp) scales each type, except that values out of
/// range are clamped where it lets them wrap around.
fn channel(value: &Property) -> Option<u8> {
    let unit = match *value {
        Property::UChar(v) => f32::from(v) / 255.0,
        Property::Char(v) => (f32::from(v) + 127.0) / 255.0,
        Property::UShort(v) => f32::from(v) / 65535.0,
        Property::UInt(v) => v as f32 / 65535.0,
        Property::Short(v) => (f32::from(v) + 32767.0) / 65535.0,
        Property::Int(v) => v as f32 / 255.0 + 0.5,
        Property::Float(v) => v,
        Property::Double(v) => v as f32,
        _ => return None,
    };
    Some((f64::from(unit) * 255.0) as u8)
}

fn coordinate(value: &Property) -> Option<f64> {
    Some(match *value {
        Property::Char(v) => v.into(),
        Property::UChar(v) => v.into(),
        Property::Short(v) => v.into(),
        Property::UShort(v) => v.into(),
        Property::Int(v) => v.into(),
        Property::UInt(v) => v.into(),
        Property::Float(v) => v.into(),
        Property::Double(v) => v,
        _ => return None,
    })
}

impl PropertyAccess for Point {
    fn new() -> Self {
        Point {
            position: [0.0; 3],
            color: [None; 3],
        }
    }

    fn set_property(&mut self, name: &str, value: Property) -> PropertyAccessResult {
        if let Some(axis) = COORDINATES.iter().position(|&c| c == name) {
            if let Some(value) = coordinate(&value) {
                self.position[axis] = value;
                return PropertyAccessResult::Set;
            }
        } else if let Some(index) = CHANNELS.iter().position(|&c| c == name || &c[..1] == name) {
            self.color[index] = channel(&value);
            return PropertyAccessResult::Set;
        }
        PropertyAccessResult::Ignored
    }
}

/// Reads the vertices of a PLY file as landmarks, numbered from zero.
///
/// The file does not say how the points were found, so their describer type is unknown.
pub fn read(path: &Path) -> Result<SfmData, Error> {
    let file = File::open(path).map_err(Error::io(path))?;
    let mut reader = Reader::new(BufReader::new(file));
    let parser = Parser::<Point>::new();
    let header = parser.read_header(&mut reader).map_err(failure)?;

    let mut data = SfmData::default();
    let mut found = false;
    for (name, element) in &header.elements {
        let is_vertex = name == "vertex";
        if is_vertex
            && !COORDINATES
                .iter()
                .all(|&c| element.properties.contains_key(c))
        {
            return Err(failure("the vertices have no x, y and z"));
        }
        let points = parser
            .read_payload_for_element(&mut reader, element, &header)
            .map_err(failure)?;
        if !is_vertex {
            continue;
        }
        found = true;
        for point in points {
            let id = u32::try_from(data.landmarks.len()).map_err(failure)?;
            let color = if point.color == [None; 3] {
                [255; 3]
            } else {
                point.color.map(Option::unwrap_or_default)
            };
            let landmark = Landmark {
                describer: DescriberType::Unknown,
                parallax_robust: false,
                locked: false,
                reference_view: None,
                color,
                position: Vector3::from_fn(|i, _| READ_AXES[i] * point.position[i]),
                observations: Default::default(),
            };
            data.landmarks.insert(id, landmark);
        }
        // Nothing after the vertices is wanted.
        break;
    }
    if !found {
        return Err(failure("there are no vertices"));
    }
    Ok(data)
}
