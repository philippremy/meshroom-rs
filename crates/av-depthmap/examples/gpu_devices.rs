//! Lists the devices of every runtime the build links, and which of the backends can be used.
//!
//! cargo run --release -p av-depthmap --example gpu_devices

use av_depthmap::Backend;
use cubecl::Device;

fn main() {
    for device in Device::enumerate_all() {
        println!("device: {device:?}");
    }
    for backend in Backend::ALL {
        match av_depthmap::client(*backend) {
            Ok(client) => {
                let all = av_depthmap::clients(*backend, 0).map_or(0, |all| all.len());
                println!("{backend}: {} ({all} to compute on)", client.name());
            }
            Err(reason) => println!("{backend}: {reason}"),
        }
    }
}
