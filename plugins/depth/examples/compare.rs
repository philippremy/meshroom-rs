//! Compares the network with what PyTorch makes of the same images, as `reference.py` wrote it:
//! `compare MODEL_FOLDER DATA_FOLDER NAME...`.

use depth::network::Network;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let network = Network::load(args[1].as_ref())?;
    for name in &args[3..] {
        let file = |what: &str| format!("{}/{name}.{what}", args[2]);
        let floats = |what: &str| -> anyhow::Result<Vec<f32>> {
            let bytes = std::fs::read(file(what))?;
            Ok(bytes
                .as_chunks()
                .0
                .iter()
                .map(|&b| f32::from_le_bytes(b))
                .collect())
        };
        let size = std::fs::read_to_string(file("size"))?;
        let (height, width) = size.trim().split_once(' ').expect("HEIGHT WIDTH");
        let got = network.run(floats("in")?, (width.parse()?, height.parse()?))?;
        for (what, got) in ["depth", "sky"].iter().zip(got) {
            let want = floats(what)?;
            assert_eq!(got.len(), want.len());
            let off = got.iter().zip(&want).map(|(a, b)| f64::from((a - b).abs()));
            let (sum, most) = off.fold((0.0, 0.0), |(sum, most), d| (sum + d, d.max(most)));
            let mean = want.iter().map(|&v| f64::from(v)).sum::<f64>() / want.len() as f64;
            println!(
                "{name} {what}: mean {mean:.3}, off by {:.1e}, at most {most:.1e}",
                sum / want.len() as f64
            );
        }
    }
    Ok(())
}
