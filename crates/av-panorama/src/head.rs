//! Where the pictures of a panorama were taken towards, from what is known of the shoot: the
//! file of a motorised head, or how many pictures make a row.

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI};
use std::path::{Path, PathBuf};

use nalgebra::{Matrix3, Rotation3, Vector3};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read '{path}': {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("'{path}' is not an XML file: {source}")]
    Xml {
        path: PathBuf,
        source: roxmltree::Error,
    },
    #[error("'{path}' is not a Papywizard file: {what}")]
    Papywizard { path: PathBuf, what: String },
    #[error("'{0}' is neither a number of views nor *")]
    Count(String),
    #[error("the rows have {counted} views, but there are {views}")]
    Views { counted: usize, views: usize },
}

/// Where a picture was taken towards, in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
}

fn about(axis: Vector3<f64>, angle: f64) -> Matrix3<f64> {
    Rotation3::new(axis * angle).into_inner()
}

impl Shot {
    /// The rotation from the world to the camera. `angle` is how the camera is turned about
    /// its axis on the head, in radians.
    pub fn rotation(&self, angle: f64) -> Matrix3<f64> {
        let world_from_camera = about(Vector3::y(), self.yaw.to_radians())
            * about(Vector3::x(), self.pitch.to_radians())
            * about(Vector3::z(), self.roll.to_radians())
            // Heads hold the camera upright.
            * about(Vector3::z(), angle - FRAC_PI_2);
        world_from_camera.transpose()
    }
}

/// Reads a Papywizard file: the positions, by the numbers they have there. The pictures of a
/// bracket share one.
pub fn read_papywizard(path: &Path) -> Result<Vec<Shot>, Error> {
    let text = std::fs::read_to_string(path).map_err(|source| Error::Io {
        path: path.to_owned(),
        source,
    })?;
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let document =
        roxmltree::Document::parse_with_options(&text, options).map_err(|source| Error::Xml {
            path: path.to_owned(),
            source,
        })?;
    let failed = |what: String| Error::Papywizard {
        path: path.to_owned(),
        what,
    };
    let root = document.root_element();
    let shoot = root
        .children()
        .find(|n| n.has_tag_name("shoot"))
        .filter(|_| root.has_tag_name("papywizard"))
        .ok_or_else(|| failed("it has no shoot".to_owned()))?;

    let mut shots: BTreeMap<i64, (i64, Shot)> = BTreeMap::new();
    for picture in shoot.children().filter(roxmltree::Node::is_element) {
        let number = |node: roxmltree::Node, name: &str| -> Result<f64, Error> {
            node.attribute(name)
                .and_then(|text| text.trim().parse().ok())
                .ok_or_else(|| failed(format!("a picture has no {name}")))
        };
        let id = number(picture, "id")? as i64;
        let bracket = number(picture, "bracket")? as i64;
        let position = picture
            .children()
            .find(|n| n.has_tag_name("position"))
            .ok_or_else(|| failed(format!("picture {id} has no position")))?;
        let shot = Shot {
            yaw: number(position, "yaw")?,
            pitch: number(position, "pitch")?,
            roll: number(position, "roll")?,
        };
        match shots.get(&id) {
            Some(&(other, _)) if other == bracket => {
                return Err(failed(format!("two pictures have the id {id}")));
            }
            Some(_) => {}
            None => {
                shots.insert(id, (bracket, shot));
            }
        }
    }
    Ok(shots.into_values().map(|(_, shot)| shot).collect())
}

/// The turn about the vertical axis of picture `x` of a full circle.
fn yaw(x: usize, count: usize, clockwise: bool) -> f64 {
    let turn = x as f64 * 2.0 * PI / count as f64;
    if clockwise { turn } else { -turn }
}

/// Which end of a row of pictures the one of the zenith is at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zenith {
    None,
    First,
    Last,
}

/// The rotations from the world to the cameras of `views` pictures along the horizon, one of
/// which may be of the zenith instead.
pub fn horizontal(views: usize, zenith: Zenith, clockwise: bool, angle: f64) -> Vec<Matrix3<f64>> {
    let up = (about(Vector3::x(), FRAC_PI_2) * about(Vector3::z(), angle)).transpose();
    let count = views.saturating_sub(usize::from(zenith != Zenith::None));
    let mut rotations: Vec<_> = (0..count)
        .map(|x| {
            let turn = about(Vector3::y(), yaw(x, count, clockwise));
            (turn * about(Vector3::z(), angle)).transpose()
        })
        .collect();
    match zenith {
        Zenith::None => {}
        Zenith::First => rotations.insert(0, up),
        Zenith::Last => rotations.push(up),
    }
    rotations
}

/// Reads how many views each row has, separated by commas or spaces. `*` or -1 stands for an
/// even share of the views that the others leave.
pub fn views_per_row(text: &str, views: usize) -> Result<Vec<usize>, Error> {
    let rows: Vec<Option<usize>> = text
        .split([',', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| match word {
            "*" | "-1" => Ok(None),
            _ => word
                .parse()
                .map(Some)
                .map_err(|_| Error::Count(word.to_owned())),
        })
        .collect::<Result<_, _>>()?;
    if rows.is_empty() {
        return Ok(vec![views]);
    }
    let given: usize = rows.iter().flatten().sum();
    let open = rows.iter().filter(|row| row.is_none()).count();
    let share = views.saturating_sub(given).checked_div(open).unwrap_or(0);
    let rows: Vec<usize> = rows.into_iter().map(|row| row.unwrap_or(share)).collect();
    let counted = rows.iter().sum();
    if counted == views {
        Ok(rows)
    } else {
        Err(Error::Views { counted, views })
    }
}

/// The rotations from the world to the cameras of rows of pictures, one above the other.
pub fn spherical(rows: &[usize], clockwise: bool, angle: f64) -> Vec<Matrix3<f64>> {
    let mut rotations = Vec::new();
    for (y, &count) in rows.iter().enumerate() {
        // As upstream spreads them: the first is a pole and the last short of the other.
        let pitch = if rows.len() > 1 {
            -FRAC_PI_2 + y as f64 * PI / rows.len() as f64
        } else {
            0.0
        };
        for x in 0..count {
            let world_from_camera = about(Vector3::y(), yaw(x, count, clockwise))
                * about(Vector3::x(), pitch)
                * about(Vector3::z(), angle);
            rotations.push(world_from_camera.transpose());
        }
    }
    rotations
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_papywizard_file_is_read() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test-papywizard");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("head.xml");
        let picture = |id: &str, bracket: u32, yaw: f64| {
            format!(
                "<pict id=\"{id}\" bracket=\"{bracket}\"><time>12:00</time>\
                 <position pitch=\"-30.5\" roll=\"0.0\" yaw=\"{yaw}\"/></pict>"
            )
        };
        let write = |pictures: &[String]| {
            let text = format!(
                "<?xml version='1.0' encoding=\"utf-8\"?>\n<!DOCTYPE papywizard>\n\
                 <papywizard version=\"c\"><header/><shoot>\n<!-- one -->{}</shoot></papywizard>",
                pictures.join("\n")
            );
            std::fs::write(&path, text).unwrap();
            read_papywizard(&path)
        };
        let shots = write(&[
            picture("10", 1, 60.0),
            picture("2", 1, 0.0),
            picture("2", 2, 0.0),
        ])
        .unwrap();
        let yaws: Vec<f64> = shots.iter().map(|s| s.yaw).collect();
        assert_eq!(yaws, [0.0, 60.0]);
        assert_eq!(shots[0].pitch, -30.5);
        assert!(write(&[picture("2", 1, 0.0), picture("2", 1, 5.0)]).is_err());
        assert!(write(&["<pict id=\"1\"/>".to_owned()]).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn rows_are_spread_over_the_sphere() {
        assert_eq!(views_per_row("2, 4,*,*,2", 20).unwrap(), [2, 4, 6, 6, 2]);
        assert_eq!(views_per_row("2 -1", 5).unwrap(), [2, 3]);
        assert_eq!(views_per_row("", 5).unwrap(), [5]);
        assert!(views_per_row("2,*,*", 5).is_err());
        assert!(views_per_row("9", 5).is_err());
        assert!(views_per_row("a", 5).is_err());

        let axis = |r: &Matrix3<f64>| r.transpose() * Vector3::z();
        let row = horizontal(5, Zenith::Last, true, 0.0);
        assert_eq!(row.len(), 5);
        assert!((axis(&row[0]) - Vector3::z()).norm() < 1e-12);
        assert!((axis(&row[1]) - Vector3::x()).norm() < 1e-12);
        // Y points down.
        assert!((axis(&row[4]) + Vector3::y()).norm() < 1e-12);
        assert_eq!(horizontal(5, Zenith::First, true, 0.0)[0], row[4]);
        assert!((axis(&horizontal(4, Zenith::None, false, 0.0)[1]) + Vector3::x()).norm() < 1e-12);

        let rows = spherical(&[1, 4], true, 0.3);
        assert_eq!(rows.len(), 5);
        assert!((axis(&rows[0]) - Vector3::y()).norm() < 1e-12);
        assert!(axis(&rows[2]).y.abs() < 1e-12);
    }
}
