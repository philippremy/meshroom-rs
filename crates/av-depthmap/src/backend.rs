//! Which GPU runtime the kernels run on.
//!
//! Every runtime a build links is loaded when it is first used, so one executable carries
//! them all: a machine without NVIDIA's driver simply has no CUDA device. The runtimes are
//! picked by the target (see the manifest): Metal on macOS, CUDA, ROCm and Vulkan on Linux and
//! Windows.

use cubecl::Device;
use cubecl::device::{DeviceUnavailable, MetalDevice, WgpuDeviceKind};
use cubecl::prelude::Client;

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
    resolve(backend).map(|(_, device)| device.client())
}

/// One client per device of the runtime `backend` means, at most `count` of them (`0` is all).
/// With `count` of 1 it is the one [`client`] gives.
///
/// CUDA and ROCm count every GPU they report. Metal counts what Metal lists. Vulkan counts the
/// discrete GPUs if there are any, so that a laptop's integrated one does not take work from the
/// fast one; else the first of the others.
pub fn clients(backend: Backend, count: usize) -> Result<Vec<Client>, String> {
    let (chosen, first) = resolve(backend)?;
    // One device is the one `client` gives. With more, the runtime's own list replaces it: the
    // default Vulkan device is one of that list, under another name.
    let mut devices = Vec::new();
    if count != 1 {
        let listed = chosen.listed();
        devices = (0..listed.len())
            .filter(|&index| chosen.preferred(&listed, index))
            .map(|index| listed[index].clone())
            .collect();
    }
    if devices.is_empty() {
        devices.push(first);
    }
    if count > 0 {
        devices.truncate(count);
    }
    Ok(devices.iter().map(Device::client).collect())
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
    fn a_count_limits_the_devices_and_zero_takes_them_all() {
        let all = clients(Backend::Auto, 0).expect("these tests need a GPU");
        assert!(!all.is_empty());
        assert_eq!(clients(Backend::Auto, 1).expect("one").len(), 1);
        assert_eq!(clients(Backend::Auto, 1000).expect("many").len(), all.len());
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
