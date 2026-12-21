//! Which GPU runtime the kernels run on.
//!
//! Every runtime a build links is loaded when it is first used, so one executable carries
//! them all: a machine without NVIDIA's driver simply has no CUDA device. The runtimes are
//! picked by the target (see the manifest): Metal on macOS, CUDA, ROCm and Vulkan on Linux and
//! Windows.

use std::sync::{Arc, Mutex};

use av_telemetry::{GpuProbe, GpuSample};
use cubecl::device::{DeviceUnavailable, MetalDevice, WgpuDeviceKind};
use cubecl::prelude::Client;
use cubecl::{Device, MemoryScope};

av_core::named_enum! {
    /// A GPU runtime to compute on.
    Backend as "backend" {
        Auto = "auto",
        Cuda = "cuda",
        Rocm = "rocm",
        Vulkan = "vulkan",
        Metal = "metal",
    }
}

impl Backend {
    /// What `--backend` takes: a name, or one of upstream's numbers. Upstream has 0 for CUDA
    /// and 1 for SYCL, which has no counterpart here: 1 is the best this machine has.
    pub fn parse(text: &str) -> Result<Self, String> {
        match text.trim() {
            "0" => Ok(Self::Cuda),
            "1" => Ok(Self::Auto),
            "hip" | "HIP" => Ok(Self::Rocm),
            name => name.parse().map_err(|_| {
                let names: Vec<_> = Self::ALL.iter().map(|b| b.name()).collect();
                format!("'{name}' is not a backend; use one of {}", names.join(", "))
            }),
        }
    }

    /// What `Auto` tries, native runtimes first and the portable one last.
    pub(crate) const AUTO: [Self; 4] = [Self::Cuda, Self::Rocm, Self::Metal, Self::Vulkan];

    /// What to do about a runtime that this build does not link.
    pub(crate) fn hint(self, reason: &DeviceUnavailable) -> &'static str {
        match (reason, self) {
            (DeviceUnavailable::NotLinked(_), Self::Cuda) => " (build with --features cuda)",
            (DeviceUnavailable::NotLinked(_), Self::Rocm) => " (build with --features rocm)",
            (DeviceUnavailable::NotLinked(_), Self::Vulkan) => " (build with --features vulkan)",
            _ => "",
        }
    }

    /// Every device of this runtime, in the order it lists them: what `--backend rocm:1` counts
    /// in. Empty if the runtime is not linked or has no device.
    pub(crate) fn listed(self) -> Vec<Device> {
        match self {
            Self::Cuda | Self::Rocm => (0..256)
                .map_while(|index| match self {
                    Self::Cuda => Device::cuda(index).ok(),
                    _ => Device::rocm(index).ok(),
                })
                .collect(),
            Self::Metal => Device::enumerate_all()
                .into_iter()
                .filter(|device| matches!(device, Device::Metal(_)))
                .collect(),
            Self::Vulkan => Device::enumerate_all()
                .into_iter()
                .filter_map(|device| match device {
                    Device::Wgpu(device) => Device::vulkan(device.kind).ok(),
                    _ => None,
                })
                .collect(),
            Self::Auto => unreachable!("`Auto` is a list of the others"),
        }
    }

    /// Whether `device` of this runtime is one that compute should use without being asked for:
    /// every device, except that Vulkan leaves integrated GPUs and software rasterizers to the
    /// machine that has nothing better, so that a laptop's does not take work from the fast one.
    pub(crate) fn preferred(self, devices: &[Device], index: usize) -> bool {
        if self != Self::Vulkan {
            return true;
        }
        let discrete = |device: &Device| matches!(device, Device::Wgpu(device) if matches!(device.kind, WgpuDeviceKind::DiscreteGpu(_)));
        discrete(&devices[index]) || !devices.iter().any(discrete)
    }

    pub(crate) fn device(self) -> Result<Device, cubecl::device::DeviceUnavailable> {
        match self {
            Self::Cuda => Device::cuda(0),
            Self::Rocm => Device::rocm(0),
            Self::Metal => Device::metal(MetalDevice::default()),
            Self::Vulkan => Device::vulkan(WgpuDeviceKind::default()),
            Self::Auto => unreachable!("`Auto` is a list of the others"),
        }
    }
}

pub fn client(backend: Backend) -> Result<Client, String> {
    let (_, device) = resolve(backend)?;
    let client = device.clone().client();
    watch(device, client.clone());
    Ok(client)
}

/// The runtime `backend` means on this machine, and its first device.
fn resolve(backend: Backend) -> Result<(Backend, Device), String> {
    let one = [backend];
    let candidates: &[Backend] = match backend {
        Backend::Auto => &Backend::AUTO,
        _ => &one,
    };
    let mut reasons = Vec::new();
    for candidate in candidates {
        match candidate.device() {
            Ok(device) => return Ok((*candidate, device)),
            Err(reason) => {
                reasons.push(format!("{candidate}: {reason}{}", candidate.hint(&reason)))
            }
        }
    }
    Err(format!("no usable GPU ({})", reasons.join("; ")))
}

/// Reads how busy the device is and what this program holds on it, for the statistics.
struct Probe {
    device: Device,
    client: Client,
    name: String,
}

impl GpuProbe for Probe {
    fn read(&self) -> GpuSample {
        // Waits for the device's server to take the request, not for the work it runs.
        let usage = self.client.memory_report(MemoryScope::Device).usage();
        GpuSample {
            name: self.name.clone(),
            busy: self.device.utilization().ok().map(|u| u.busy_percent),
            allocated: Some(usage.bytes_in_use),
            reserved: Some(usage.bytes_reserved),
            // CubeCL does not say how much memory the device has.
            memory: None,
        }
    }
}

/// Adds a GPU the program computes on to its statistics, each device once however many times
/// it is asked for.
pub(crate) fn watch(device: Device, client: Client) {
    static WATCHED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let key = format!("{device:?}");
    let Ok(mut watched) = WATCHED.lock() else {
        return;
    };
    if watched.contains(&key) {
        return;
    }
    watched.push(key);
    let name = client.properties().identity.name.clone();
    av_telemetry::watch_gpu(Arc::new(Probe {
        device,
        client,
        name,
    }));
}

#[cfg(test)]
pub(crate) fn test_client() -> Client {
    // `AV_TEST_BACKEND=vulkan cargo test` runs them on another runtime.
    let backend = std::env::var("AV_TEST_BACKEND")
        .map(|name| Backend::parse(&name).expect("AV_TEST_BACKEND names a backend"))
        .unwrap_or(Backend::Auto);
    client(backend).expect("these tests need a GPU")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_upstreams_numbers_are_taken() {
        assert_eq!(Backend::parse("CUDA"), Ok(Backend::Cuda));
        assert_eq!(Backend::parse("rocm"), Ok(Backend::Rocm));
        assert_eq!(Backend::parse("hip"), Ok(Backend::Rocm));
        assert_eq!(Backend::parse("0"), Ok(Backend::Cuda));
        assert_eq!(Backend::parse("1"), Ok(Backend::Auto));
        assert!(Backend::parse("opencl").unwrap_err().contains("vulkan"));
    }

    #[test]
    fn the_gpu_is_in_the_samples() {
        let client = test_client();
        let _buffer = client.empty(64 << 20);
        let mut sampler = av_telemetry::sample::Sampler::of_this_process();
        std::thread::sleep(std::time::Duration::from_millis(250));
        let sample = sampler.sample();
        let gpu = sample.gpus.first().expect("the GPU is watched");
        eprintln!("{gpu:?}");
        assert!(!gpu.name.is_empty());
        assert!(gpu.reserved.unwrap() >= 64 << 20);
        assert!(gpu.allocated.unwrap() >= 64 << 20);
    }

    #[test]
    fn a_runtime_this_build_does_not_link_is_an_error_not_a_panic() {
        // No target links all of them: the others say so.
        let failures = Backend::AUTO.iter().filter(|b| b.device().is_err()).count();
        assert!(failures >= 1);
        #[cfg(target_os = "macos")]
        {
            let reason = client(Backend::Cuda).err().expect("not linked");
            assert!(reason.contains("does not link"), "{reason}");
            assert!(client(Backend::Metal).is_ok());
        }
    }
}
