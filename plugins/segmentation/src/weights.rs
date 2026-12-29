//! Loads a model's weights from Meta's own file. Where each one is there is written in a map,
//! made by `examples/map_weights.rs`: see `import/README.md`.

use std::f64::consts::TAU;

use anyhow::{Context, Result, bail, ensure};
use burn::tensor::{Bytes, DType};
use burn_store::burn_pack::Tensor;
use burn_store::{FloatCastAdapter, ModuleSnapshot, ModuleStore, SafetensorsStore};
use half::f16;
use rayon::prelude::*;

/// Fills `model` with the weights that `map` finds in `file`, as numbers of the type `float`.
pub fn load<M: ModuleSnapshot>(
    model: &mut M,
    file: &mut SafetensorsStore,
    map: &str,
    float: DType,
) -> Result<()> {
    let tensors = map
        .lines()
        .map(|line| tensor(file, line, float).with_context(|| format!("the weight '{line}'")))
        .collect::<Result<Vec<_>>>()?;
    let adapter = FloatCastAdapter::to(float);
    let result = model.apply(tensors, None, Some(Box::new(adapter)), true);
    ensure!(
        result.errors.is_empty() && result.missing.is_empty() && result.unused.is_empty(),
        "the file does not fit the model: {} errors, {} weights missing, {} not used",
        result.errors.len(),
        result.missing.len(),
        result.unused.len()
    );
    Ok(())
}

/// Fills `model` with the weights of the same names in `file`, after `prefix`. `names` has the
/// parts that are called otherwise there.
pub fn load_named<M: ModuleSnapshot>(
    model: &mut M,
    file: &mut SafetensorsStore,
    prefix: &str,
    names: &[(&str, &str)],
    float: DType,
) -> Result<()> {
    let line = |name: &str, shape: &[usize]| {
        let mut source = name.replace(".gamma", ".weight").replace(".beta", ".bias");
        for (ours, theirs) in names {
            source = source.replace(ours, theirs);
        }
        let shape_text: Vec<String> = shape.iter().map(usize::to_string).collect();
        // Only a linear layer has a `weight` with two sides, which is transposed there.
        let turned = if shape.len() == 2 && name.ends_with(".weight") {
            " T"
        } else {
            ""
        };
        format!("{name} {} {prefix}{source}{turned}", shape_text.join("x"))
    };
    let map: Vec<String> = (model.collect(None, None, true).iter())
        .map(|t| line(&t.name, &t.shape.iter().copied().collect::<Vec<_>>()))
        .collect();
    load(model, file, &map.join("\n"), float)
}

/// The numbers of a tensor as they are in the file.
pub fn numbers(file: &mut SafetensorsStore, name: &str) -> Result<Vec<f32>> {
    let found = file.get_tensor(name)?;
    let found = found.with_context(|| format!("the file does not have '{name}'"))?;
    ensure!(found.dtype == DType::F32, "'{name}' has another type");
    Ok(floats(&found.to_bytes()?))
}

/// The tensor of one line: `NAME SHAPE SOURCE`, with `T` at the end if it is transposed there,
/// `NAME SHAPE @ TABLE` for one that is worked out, or `NAME SHAPE = TYPE HEX` for a constant.
fn tensor(file: &mut SafetensorsStore, line: &str, float: DType) -> Result<Tensor> {
    let words: Vec<&str> = line.split(' ').collect();
    let [name, shape, ref rest @ ..] = words[..] else {
        bail!("not a line of a map");
    };
    let shape = (shape
        .split('x')
        .map(str::parse)
        .collect::<Result<Vec<usize>, _>>())?;
    let count: usize = shape.iter().product();
    let (kind, bytes) = match *rest {
        ["=", kind, digits] => {
            let kind = match kind {
                "f32" => DType::F32,
                "i64" => DType::I64,
                "bool" => DType::Bool(burn::tensor::BoolStore::Native),
                _ => bail!("unknown type"),
            };
            (kind, hex(digits)?)
        }
        ["@", table] => {
            let numbers = self::table(table, count)?;
            let bytes = numbers.iter().flat_map(|v| v.to_le_bytes()).collect();
            (DType::F32, bytes)
        }
        [source] | [source, "T"] => {
            let found = file
                .get_tensor(source)?
                .context("the file does not have it")?;
            ensure!(found.dtype == DType::F32, "it has another type");
            let bytes = found.to_bytes()?;
            let mut numbers: Vec<f32> = floats(&bytes);
            if rest.len() == 2 {
                // In the model, a transposed matrix has as many rows as the source has columns.
                let columns = if shape[0] == 1 { shape[1] } else { shape[0] };
                numbers = transpose(&numbers, columns);
            }
            if float == DType::F16 {
                let half = |v: &f32| f16::from_f32(*v).to_le_bytes();
                (DType::F16, numbers.par_iter().flat_map_iter(half).collect())
            } else {
                let bytes = numbers.par_iter().flat_map_iter(|v| v.to_le_bytes());
                (DType::F32, bytes.collect())
            }
        }
        _ => bail!("not a line of a map"),
    };
    ensure!(bytes.len() == count * kind.size(), "it has another size");
    let bytes = Bytes::from_bytes_vec(bytes);
    Ok(Tensor::new(name.into(), kind, shape, None, bytes))
}

/// Numbers from their bytes, little endian.
pub fn floats(bytes: &[u8]) -> Vec<f32> {
    let numbers = bytes.as_chunks().0.par_iter();
    numbers.map(|&b| f32::from_le_bytes(b)).collect()
}

/// A matrix with its rows and columns swapped.
pub fn transpose(matrix: &[f32], columns: usize) -> Vec<f32> {
    let rows = matrix.len() / columns.max(1);
    (0..columns)
        .into_par_iter()
        .flat_map_iter(|column| (0..rows).map(move |row| matrix[row * columns + column]))
        .collect()
}

/// The tables that the model does not store: where things are in the image, as waves.
pub const TABLES: [&str; 3] = ["cos", "sin", "position"];

/// One of the `TABLES`, with `count` numbers.
pub fn table(name: &str, count: usize) -> Result<Vec<f32>> {
    ensure!(count >= 1024, "a table is larger");
    match name {
        "cos" => Ok(rotary(count, f64::cos)),
        "sin" => Ok(rotary(count, f64::sin)),
        "position" => Ok(position(256, (count / 256).isqrt())),
        _ => bail!("unknown table"),
    }
}

/// `Sam3ViTRotaryEmbedding` in Hugging Face's `transformers`: 64 numbers for each patch of a
/// square, the first half of them for its column and the second for its row.
fn rotary(count: usize, wave: fn(f64) -> f64) -> Vec<f32> {
    const SIZE: usize = 64;
    let side = (count / SIZE).isqrt();
    // Positions count as in the windows, which are 24 patches wide.
    let scale = 24.0 / side as f64;
    let value = |i: usize| {
        let (patch, k) = (i / SIZE, i % SIZE);
        let at = if k < SIZE / 2 {
            patch % side
        } else {
            patch / side
        };
        let frequency = 10_000_f64.powf(-((k % (SIZE / 2) / 2 * 4) as f64) / SIZE as f64);
        wave(at as f64 * scale * frequency) as f32
    };
    (0..count).map(value).collect()
}

/// `Sam3SinePositionEmbedding`: planes of a square, the first half of them for the row and the
/// second for the column.
pub fn position(planes: usize, side: usize) -> Vec<f32> {
    let area = side * side;
    let value = |i: usize| {
        let (plane, row, column) = (i / area, i % area / side, i % side);
        let at = if plane < planes / 2 { row } else { column };
        let k = plane % (planes / 2);
        let angle = (at + 1) as f64 / (side as f64 + 1e-6) * TAU;
        let angle = angle / 10_000_f64.powf((k / 2 * 2) as f64 / (planes / 2) as f64);
        (if k.is_multiple_of(2) {
            angle.sin()
        } else {
            angle.cos()
        }) as f32
    };
    (0..planes * area).map(value).collect()
}

fn hex(digits: &str) -> Result<Vec<u8>> {
    ensure!(
        digits.len().is_multiple_of(2) && digits.is_ascii(),
        "not a number"
    );
    let byte = |i| u8::from_str_radix(&digits[i..i + 2], 16);
    Ok((0..digits.len())
        .step_by(2)
        .map(byte)
        .collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrices_are_transposed() {
        // 2 rows of 3.
        let matrix = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        let turned = [1.0, 4.0, 2.0, 5.0, 3.0, 6.0];
        assert_eq!(transpose(&matrix, 3), turned);
        assert_eq!(transpose(&turned, 2), matrix);
    }

    /// Some of the numbers in PyTorch's export of the model, which has half precision.
    #[test]
    fn tables_are_the_references() {
        let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-3, "{a} is not {b}");
        let sides = [(576, 1.0_f32), (5184, 1.0 / 3.0)];
        for (patches, scale) in sides {
            let [cos, sin] = ["cos", "sin"].map(|t| table(t, patches * 64).unwrap());
            assert_eq!((cos[0], sin[0]), (1.0, 0.0));
            // The second patch is a column further, in the same row.
            near(cos[64], scale.cos());
            near(sin[65], scale.sin());
            assert_eq!(sin[64 + 32], 0.0);
        }
        near(table("position", 256 * 5184).unwrap()[0], 0.08716);
    }
}
