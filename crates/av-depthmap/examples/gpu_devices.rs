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
            Ok(client) => println!("{backend}: {}", client.name()),
            Err(reason) => println!("{backend}: {reason}"),
        }
    }
}
