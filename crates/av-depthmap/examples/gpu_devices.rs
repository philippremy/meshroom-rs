//! Lists the devices of every runtime the build links, as `--backend` can name them, and which
//! the default (`auto`) would compute on.
//!
//! cargo run --release -p av-depthmap --example gpu_devices

use av_depthmap::{Backend, Request};

fn main() {
    for backend in Backend::ALL {
        if *backend == Backend::Auto {
            continue;
        }
        let request = Request::Runtime {
            backend: *backend,
            only: Vec::new(),
        };
        match av_depthmap::gpus(&[request], 0) {
            Ok(selection) => selection
                .gpus
                .iter()
                .for_each(|gpu| println!("{}", gpu.describe())),
            Err(reason) => println!("{backend}: {reason}"),
        }
    }
    match av_depthmap::gpus(&[Request::Auto], 0) {
        Ok(selection) => {
            for gpu in &selection.gpus {
                println!("auto computes on {}", gpu.describe());
            }
            for skipped in &selection.skipped {
                println!("auto uses once: {skipped}");
            }
        }
        Err(reason) => println!("auto: {reason}"),
    }
}
