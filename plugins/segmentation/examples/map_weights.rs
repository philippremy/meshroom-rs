//! Finds where each weight of an imported model is in Meta's file, by its numbers:
//! `map_weights MODEL.bpk model.safetensors > MODEL.weights`. `src/weights.rs` says what a line
//! means. What is neither in the file nor one of the tables worked out there has to be small,
//! and is written into the map itself. See `import/README.md`.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use anyhow::anyhow;
use burn::tensor::DType;
use burn_store::{BurnpackStore, ModuleStore, SafetensorsStore};
use half::f16;
use segmentation::weights::{TABLES, floats, table, transpose};

/// Of the numbers in half precision, which is what the imported model has. Its converter rounds
/// the smallest ones differently, so those count as zero.
fn hash(values: &[f32]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for &value in values {
        let bits = f16::from_f32(value).to_bits();
        (if bits & 0x7fff <= 2 { 0 } else { bits }).hash(&mut hasher);
    }
    hasher.finish()
}

/// Equal but for the last digit in half precision: the tables come from other arithmetic.
fn close(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3)
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut file = SafetensorsStore::from_file(&args[2]);
    let mut known: HashMap<u64, String> = HashMap::new();
    for (name, tensor) in file.get_all_tensors()? {
        // The rest is for videos, and partly the same.
        if name.starts_with("detector_model.") {
            let numbers = floats(&tensor.to_bytes()?);
            known.entry(hash(&numbers)).or_insert(name.clone());
        }
    }
    let mut store = BurnpackStore::from_file(&args[1]);
    let (mut found, mut worked_out, mut constants) = (0, 0, 0);
    for (name, tensor) in store.get_all_tensors().map_err(|e| anyhow!("{e}"))? {
        let shape: Vec<usize> = tensor.shape.iter().copied().collect();
        let dimensions: Vec<String> = shape.iter().map(usize::to_string).collect();
        let dimensions = dimensions.join("x");
        let bytes = tensor.to_bytes()?;
        // A small constant, such as 0.5, could be equal to some weight by chance.
        let constant = name
            .rsplit('.')
            .next()
            .unwrap_or("")
            .starts_with("constant");
        if tensor.dtype == DType::F32 && (bytes.len() > 512 || !constant) {
            let numbers = floats(&bytes);
            if let Some(source) = known.get(&hash(&numbers)) {
                println!("{name} {dimensions} {source}");
                found += 1;
                continue;
            }
            // To the rows and columns of the file.
            let rows = if shape[0] == 1 { shape[1] } else { shape[0] };
            let turned = transpose(&numbers, numbers.len() / rows);
            if let Some(source) = known.get(&hash(&turned)) {
                println!("{name} {dimensions} {source} T");
                found += 1;
                continue;
            }
            let table = TABLES
                .iter()
                .find(|t| table(t, numbers.len()).is_ok_and(|t| close(&t, &numbers)));
            if let Some(table) = table {
                println!("{name} {dimensions} @ {table}");
                worked_out += 1;
                continue;
            }
        }
        anyhow::ensure!(bytes.len() <= 2048, "{name} {shape:?} is not in the file");
        let kind = match tensor.dtype {
            DType::F32 => "f32",
            DType::I64 => "i64",
            DType::Bool(_) => "bool",
            other => anyhow::bail!("{name} is {other:?}"),
        };
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        println!("{name} {dimensions} = {kind} {hex}");
        constants += 1;
        if bytes.len() > 512 {
            eprintln!("written into the map: {name} {dimensions}");
        }
    }
    eprintln!("{found} found, {worked_out} worked out, {constants} constants");
    Ok(())
}
