//! Compares the tracker with what PyTorch makes of the same features and mask, step by step:
//! `compare_tracker MODEL_FOLDER DATA_FOLDER`. See `import/README.md`.

use std::path::Path;

use burn::prelude::*;
use burn::tensor::TensorData;
use segmentation::sam3::Sam3;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let model = Sam3::load(args[1].as_ref())?;
    let tracker = model.tracker()?;
    let read = |name: &str| -> Vec<f32> {
        let path = Path::new(&args[2]).join(format!("{name}.bin"));
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        segmentation::weights::floats(&bytes)
    };
    let compare = |name: &str, ours: Vec<f32>| {
        let theirs = read(name);
        assert_eq!(ours.len(), theirs.len(), "{name}");
        let square = |v: &mut dyn Iterator<Item = f32>| v.map(|v| f64::from(v * v)).sum::<f64>();
        let off = square(&mut ours.iter().zip(&theirs).map(|(a, b)| a - b));
        let size = square(&mut theirs.iter().copied());
        let part = (off / size).sqrt();
        if name.starts_with("logits") {
            let both = |f: fn(bool, bool) -> bool| {
                let pairs = ours.iter().zip(&theirs);
                pairs.filter(|(a, b)| f(**a > 0.0, **b > 0.0)).count() as f64
            };
            let overlap = both(|a, b| a && b) / both(|a, b| a || b).max(1.0);
            println!("{name}: {part:.5} off, the masks overlap by {overlap:.5}");
        } else {
            println!("{name}: {part:.5} off");
        }
    };
    let frames: Vec<_> = (0..3)
        .map(|i| {
            let data = TensorData::new(read(&format!("features{i}")), [1, 1024, 72, 72]);
            tracker.frame(&Tensor::from_data(data, model.device()))
        })
        .collect();
    let mask = read("mask");
    let mut pointers = vec![tracker.describe(&frames[0], &mask)?];
    compare("pointer0", pointers[0].numbers()?);
    let mut memories = vec![tracker.remember(&frames[0], &mask, true)];
    compare("memory0", memories[0].numbers()?);
    for (i, frame) in frames.iter().enumerate().skip(1) {
        let seen: Vec<_> = (0..i)
            .map(|j| (if j == 0 { 0 } else { i - j }, &memories[j]))
            .collect();
        let known: Vec<_> = (0..i)
            .map(|j| ((i - j) as f64 / 15.0, &pointers[j]))
            .collect();
        let started = std::time::Instant::now();
        let found = tracker.follow(frame, &seen, &known)?;
        println!(
            "frame {i}: score {}, {:.2} s",
            found.score,
            started.elapsed().as_secs_f64()
        );
        compare(&format!("score{i}"), vec![found.score]);
        compare(&format!("logits{i}"), found.logits.clone());
        compare(&format!("pointer{i}"), found.pointer.numbers()?);
        let memory = tracker.remember(frame, &found.logits, false);
        compare(&format!("memory{i}"), memory.numbers()?);
        memories.push(memory);
        pointers.push(found.pointer);
    }
    Ok(())
}
