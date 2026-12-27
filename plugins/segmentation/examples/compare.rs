//! Compares the models with what ONNX Runtime makes of the same model and inputs:
//! `compare MODEL_FOLDER DATA_FOLDER CASE...`. See `import/README.md`.

use segmentation::sam3::Sam3;

fn floats(path: String) -> Vec<f32> {
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let numbers = bytes.as_chunks().0.iter();
    numbers.map(|&b| f32::from_le_bytes(b)).collect()
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

fn union<'a>(masks: impl Iterator<Item = &'a [f32]>) -> Vec<bool> {
    let mut out = Vec::new();
    for mask in masks {
        out.resize(mask.len(), false);
        out.iter_mut().zip(mask).for_each(|(on, &v)| *on |= v > 0.0);
    }
    out
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let model = Sam3::load(args[1].as_ref())?;
    for case in &args[3..] {
        let (name, prompt) = case.split_once('=').expect("CASE is NAME=PROMPT");
        let file = |what: &str| floats(format!("{}/sam_{name}_{what}.bin", args[2]));
        let prompt = model.prompt(prompt)?;
        for _ in 0..2 {
            let started = std::time::Instant::now();
            let found = model.find(&model.image(file("in")), &prompt, 0.5)?;
            let seconds = started.elapsed().as_secs_f64();
            let presence = sigmoid(file("presence")[0]);
            let (masks, scores) = (file("masks"), file("logits"));
            let kept: Vec<usize> = (0..scores.len())
                .filter(|&i| sigmoid(scores[i]) * presence > 0.5)
                .collect();
            let n = masks.len() / scores.len();
            let ours = union(found.iter().map(|i| &i.logits[..]));
            let theirs = union(kept.iter().map(|i| &masks[i * n..][..n]));
            let count = |f: fn(bool, bool) -> bool| {
                ours.iter()
                    .zip(&theirs)
                    .filter(|(a, b)| f(**a, **b))
                    .count()
            };
            println!(
                "{name}: {} and {} found, scores {:?} and {:?}, overlap {:.5}, {seconds:.2} s",
                found.len(),
                kept.len(),
                found.iter().map(|i| i.score).collect::<Vec<_>>(),
                kept.iter()
                    .map(|&i| sigmoid(scores[i]) * presence)
                    .collect::<Vec<_>>(),
                count(|a, b| a && b) as f64 / count(|a, b| a || b).max(1) as f64
            );
        }
    }
    Ok(())
}
