//! The file the charts are kept in, as Meshroom and upstream's programs read it.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{ChartKind, Checker};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read the color checkers '{path}': {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot write the color checkers '{path}': {source}")]
    Write { path: PathBuf, source: io::Error },
    #[error("'{path}' is not a file of color checkers: {reason}")]
    Format { path: PathBuf, reason: String },
}

pub fn write(path: &Path, checkers: &[Checker]) -> Result<(), Error> {
    // Upstream's writer makes text of all numbers.
    let text = |v: f64| Value::String(v.to_string());
    let checkers: Vec<Value> = (checkers.iter())
        .map(|c| {
            json!({
                "bodySerialNumber": c.body_serial_number,
                "lensSerialNumber": c.lens_serial_number,
                "imagePath": c.image,
                "viewId": c.view,
                "positions": c.corners.map(|[x, y]| json!({"x": text(x), "y": text(y)})),
                "transform": c.transform.map(|row| row.map(text)),
                "colors": (c.colors.iter())
                    .map(|&[r, g, b]| json!({"r": text(r), "g": text(g), "b": text(b)}))
                    .collect::<Vec<_>>(),
            })
        })
        .collect();
    let data = json!({ "checkers": checkers });
    std::fs::write(path, format!("{data:#}\n")).map_err(|source| Error::Write {
        path: path.to_owned(),
        source,
    })
}

pub fn read(path: &Path) -> Result<Vec<Checker>, Error> {
    let data = std::fs::read(path).map_err(|source| Error::Read {
        path: path.to_owned(),
        source,
    })?;
    let parse = || -> Result<Vec<Checker>, String> {
        let data: Value = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
        list(&data, "checkers")?.iter().map(checker).collect()
    };
    parse().map_err(|reason| Error::Format {
        path: path.to_owned(),
        reason,
    })
}

fn list<'a>(value: &'a Value, name: &str) -> Result<&'a [Value], String> {
    match &value[name] {
        Value::Array(values) => Ok(values),
        // Upstream's writer has no empty lists.
        Value::String(text) if text.is_empty() => Ok(&[]),
        _ => Err(format!("it has no list '{name}'")),
    }
}

fn number(value: &Value) -> Result<f64, String> {
    let number = match value {
        Value::String(text) => text.trim().parse().ok(),
        value => value.as_f64(),
    };
    (number.filter(|v: &f64| v.is_finite())).ok_or_else(|| format!("{value} is not a number"))
}

fn checker(value: &Value) -> Result<Checker, String> {
    let text = |name: &str| match &value[name] {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    let corners: Vec<[f64; 2]> = (list(value, "positions")?.iter())
        .map(|p| Ok([number(&p["x"])?, number(&p["y"])?]))
        .collect::<Result<_, String>>()?;
    let mut transform = [[0.0; 3]; 3];
    for (r, row) in transform.iter_mut().enumerate() {
        for (c, v) in row.iter_mut().enumerate() {
            *v = number(&value["transform"][r][c])?;
        }
    }
    let colors: Vec<[f64; 3]> = (list(value, "colors")?.iter())
        .map(|c| Ok([number(&c["r"])?, number(&c["g"])?, number(&c["b"])?]))
        .collect::<Result<_, String>>()?;
    if ChartKind::of_patches(colors.len()).is_none() {
        return Err(format!("no chart has {} patches", colors.len()));
    }
    Ok(Checker {
        body_serial_number: text("bodySerialNumber"),
        lens_serial_number: text("lensSerialNumber"),
        image: text("imagePath"),
        view: text("viewId"),
        corners: corners
            .try_into()
            .map_err(|_| "a chart does not have four corners".to_owned())?,
        transform,
        colors,
    })
}
