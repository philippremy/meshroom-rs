//! Which GPUs to compute on, from every runtime this build links.
//!
//! A card can be reached through more than one runtime (an NVIDIA GPU through CUDA and through
//! Vulkan), and using it twice would only make two threads fight over it. Each device says who
//! it is (CubeCL's `DeviceIdentity`): its PCI address, which every runtime reports alike on
//! Linux and which survives a restart, its adapter LUID on Windows and its registry id on
//! macOS. Cards are told apart by those. Where two runtimes have no key in common (KosmicKrisp
//! reports none, where Metal reports the registry id), the same name has to do.

use crate::backend::Backend;
use cubecl::ir::{DeviceIdentity, PciAddress};
use cubecl::prelude::Client;

/// What `--backend` names: the runtime to compute on, and optionally which of its devices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Every runtime the build links, the vendors' own first, each card once.
    Auto,
    /// One runtime: all its devices, or the ones `only` names, each as a PCI address (stable,
    /// `0000:03:00.0`), the index the runtime lists it at, or a part of its name.
    Runtime { backend: Backend, only: Vec<String> },
}

impl Request {
    /// `auto`, a runtime's name (or upstream's `0` for CUDA and `1` for auto), or a runtime and
    /// its devices: `vulkan:0000:03:00.0,0000:04:00.0`, `rocm:1`, `vulkan:Arc`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let (name, devices) = match text.split_once(':') {
            Some((name, devices)) => (name, Some(devices)),
            None => (text, None),
        };
        match (Backend::parse(name)?, devices) {
            (Backend::Auto, None) => Ok(Self::Auto),
            (Backend::Auto, Some(_)) => Err("auto picks its devices by itself".into()),
            (backend, None) => Ok(Self::Runtime {
                backend,
                only: Vec::new(),
            }),
            (backend, Some(devices)) => {
                let only: Vec<String> = devices
                    .split(',')
                    .map(|device| device.trim().to_string())
                    .collect();
                if only.iter().any(String::is_empty) {
                    return Err(format!("'{text}' names an empty device"));
                }
                Ok(Self::Runtime { backend, only })
            }
        }
    }
}

/// A device to compute on.
pub struct Gpu {
    /// The runtime it is reached through.
    pub backend: Backend,
    /// Where that runtime lists it.
    pub index: usize,
    pub client: Client,
    /// The device itself, for the program's statistics.
    device: cubecl::Device,
}

impl Gpu {
    fn identity(&self) -> &DeviceIdentity {
        &self.client.properties().identity
    }

    /// Its PCI address, where the runtime says it.
    pub fn pci_address(&self) -> Option<PciAddress> {
        self.identity().physical.as_ref()?.pci_address
    }

    /// `AMD Radeon RX 7900 XT (rocm 1, PCI 0000:03:00.0)`
    pub fn describe(&self) -> String {
        let pci = self
            .pci_address()
            .map(|address| format!(", PCI {address}"))
            .unwrap_or_default();
        format!(
            "{} ({} {}{pci})",
            self.identity().name,
            self.backend,
            self.index
        )
    }

    /// Whether `other` is the same card, reached through another runtime or this one.
    fn same_card(&self, other: &Gpu) -> bool {
        let (mine, theirs) = (self.identity(), other.identity());
        match (&mine.physical, &theirs.physical) {
            (Some(a), Some(b)) => {
                let key = |a: &cubecl::ir::PhysicalDevice, b: &cubecl::ir::PhysicalDevice| {
                    (a.pci_address.is_some() && b.pci_address.is_some())
                        || (a.luid.is_some() && b.luid.is_some())
                        || (a.registry_entry_id.is_some() && b.registry_entry_id.is_some())
                };
                if key(a, b) {
                    a.is_same_card(b)
                } else {
                    mine.name == theirs.name
                }
            }
            _ => false,
        }
    }

    /// Whether `selector` names this device.
    fn matches(&self, selector: &str) -> bool {
        if let Ok(index) = selector.parse::<usize>() {
            return index == self.index;
        }
        if let Ok(address) = selector.parse::<PciAddress>() {
            return self.pci_address() == Some(address);
        }
        self.identity()
            .name
            .to_lowercase()
            .contains(&selector.to_lowercase())
    }
}

/// A device that is listed but not yet opened. Opening it (making its client) starts the
/// driver's device: on a machine with a slow or broken integrated GPU next to a fast card, that
/// must not happen to a device that nothing asked for.
struct Candidate {
    backend: Backend,
    index: usize,
    device: cubecl::device::Device,
}

impl Candidate {
    fn open(self) -> Gpu {
        Gpu {
            backend: self.backend,
            index: self.index,
            client: self.device.clone().client(),
            device: self.device,
        }
    }
}

/// A listed device that has been opened, has not yet, or has been taken.
enum Slot {
    Closed(Candidate),
    Open(Gpu),
    Taken,
}

impl Slot {
    fn index(&self) -> Option<usize> {
        match self {
            Self::Closed(candidate) => Some(candidate.index),
            Self::Open(gpu) => Some(gpu.index),
            Self::Taken => None,
        }
    }

    /// The device, opened if it was not.
    fn opened(&mut self) -> Option<&Gpu> {
        if let Self::Closed(_) = self {
            let Self::Closed(candidate) = std::mem::replace(self, Self::Taken) else {
                unreachable!()
            };
            *self = Self::Open(candidate.open());
        }
        match self {
            Self::Open(gpu) => Some(gpu),
            _ => None,
        }
    }

    fn matches(&mut self, selector: &str) -> bool {
        if let Ok(index) = selector.parse::<usize>() {
            return self.index() == Some(index);
        }
        self.opened().is_some_and(|gpu| gpu.matches(selector))
    }

    fn take(&mut self) -> Option<Gpu> {
        match std::mem::replace(self, Self::Taken) {
            Self::Closed(candidate) => Some(candidate.open()),
            Self::Open(gpu) => Some(gpu),
            Self::Taken => None,
        }
    }
}

/// Every device of `backend`, and whether compute uses it without being asked for.
fn listed(backend: Backend) -> Vec<(Candidate, bool)> {
    let devices = backend.listed();
    (0..devices.len())
        .map(|index| {
            let preferred = backend.preferred(&devices, index);
            let candidate = Candidate {
                backend,
                index,
                device: devices[index].clone(),
            };
            (candidate, preferred)
        })
        .collect()
}

/// The GPUs `requests` ask for, each card once, at most `count` of them (`0` is all). An empty
/// list is `auto`. A card asked for twice, or reachable through a runtime that came first, is
/// left to the first: the other is in `skipped`.
pub fn gpus(requests: &[Request], count: usize) -> Result<Selection, String> {
    let requests = if requests.is_empty() {
        &[Request::Auto]
    } else {
        requests
    };
    let mut chosen: Vec<Gpu> = Vec::new();
    let mut skipped = Vec::new();
    let mut take = |gpu: Gpu, chosen: &mut Vec<Gpu>| {
        if let Some(first) = chosen.iter().find(|first| first.same_card(&gpu)) {
            skipped.push(format!(
                "{} is the same card as {}",
                gpu.describe(),
                first.describe()
            ));
        } else {
            chosen.push(gpu);
        }
    };
    let mut problems = Vec::new();
    for request in requests {
        match request {
            Request::Auto => {
                for backend in Backend::AUTO {
                    for (gpu, preferred) in listed(backend) {
                        if preferred {
                            take(gpu.open(), &mut chosen);
                        }
                    }
                }
            }
            Request::Runtime { backend, only } => {
                let all = listed(*backend);
                if all.is_empty() {
                    problems.push(match backend.device() {
                        Err(reason) => format!("{backend}: {reason}{}", backend.hint(&reason)),
                        Ok(_) => format!("{backend}: no device"),
                    });
                    continue;
                }
                if only.is_empty() {
                    for (gpu, preferred) in all {
                        if preferred {
                            take(gpu.open(), &mut chosen);
                        }
                    }
                    continue;
                }
                // A number is the runtime's index and needs no open device; a name or an
                // address has to ask each device who it is.
                let mut all: Vec<Slot> =
                    all.into_iter().map(|(gpu, _)| Slot::Closed(gpu)).collect();
                for selector in only {
                    let hits: Vec<usize> = (0..all.len())
                        .filter(|&at| all[at].matches(selector))
                        .collect();
                    if hits.is_empty() {
                        let inventory: Vec<String> = all
                            .iter_mut()
                            .filter_map(|slot| slot.opened().map(|gpu| gpu.describe()))
                            .collect();
                        problems.push(format!(
                            "{backend}: no device matches '{selector}'; it lists {}",
                            inventory.join("; ")
                        ));
                    }
                    for at in hits {
                        if let Some(gpu) = all[at].take() {
                            take(gpu, &mut chosen);
                        }
                    }
                }
            }
        }
    }
    if chosen.is_empty() || (!problems.is_empty() && !requests.contains(&Request::Auto)) {
        // Something asked for is missing: say so rather than compute on less than was meant.
        let reason = if problems.is_empty() {
            "none found".to_string()
        } else {
            problems.join("; ")
        };
        return Err(format!("no usable GPU ({reason})"));
    }
    if count > 0 {
        chosen.truncate(count);
    }
    for gpu in &chosen {
        crate::backend::watch(gpu.device.clone(), gpu.client.clone());
    }
    Ok(Selection {
        gpus: chosen,
        skipped,
    })
}

/// The GPUs [`gpus`] chose, and the devices it left out as the same card as one of them.
pub struct Selection {
    pub gpus: Vec<Gpu>,
    pub skipped: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_parsed() {
        assert_eq!(Request::parse("auto"), Ok(Request::Auto));
        assert_eq!(Request::parse("1"), Ok(Request::Auto));
        assert_eq!(
            Request::parse("0"),
            Ok(Request::Runtime {
                backend: Backend::Cuda,
                only: vec![]
            })
        );
        assert_eq!(
            Request::parse("vulkan:0000:03:00.0, 1,Arc"),
            Ok(Request::Runtime {
                backend: Backend::Vulkan,
                only: vec!["0000:03:00.0".into(), "1".into(), "Arc".into()]
            })
        );
        assert!(Request::parse("auto:0").is_err());
        assert!(Request::parse("rocm:0,").is_err());
        assert!(Request::parse("opencl").is_err());
    }

    #[test]
    fn a_card_reached_twice_is_used_once() {
        let selection = gpus(&[Request::Auto], 0).expect("these tests need a GPU");
        let gpus = &selection.gpus;
        for (at, one) in gpus.iter().enumerate() {
            for other in &gpus[at + 1..] {
                assert!(!one.same_card(other), "{} twice", one.describe());
            }
        }
        // Metal and Vulkan name the same card here, or the other has none: asking for both
        // gives the first's.
        let both = gpus_for(&["metal", "vulkan"]);
        if let Ok(both) = both {
            assert!(both.gpus.len() <= selection.gpus.len().max(1) + both.skipped.len());
        }
    }

    fn gpus_for(names: &[&str]) -> Result<Selection, String> {
        let requests: Vec<Request> = names
            .iter()
            .map(|name| Request::parse(name).unwrap())
            .collect();
        gpus(&requests, 0)
    }

    #[test]
    fn a_count_limits_the_devices() {
        let all = gpus(&[Request::Auto], 0).expect("these tests need a GPU");
        assert_eq!(gpus(&[Request::Auto], 1).unwrap().gpus.len(), 1);
        assert_eq!(
            gpus(&[Request::Auto], 1000).unwrap().gpus.len(),
            all.gpus.len()
        );
    }

    #[test]
    fn a_device_that_is_not_there_is_an_error_naming_what_is() {
        let backend = if cfg!(target_os = "macos") {
            "metal"
        } else {
            "vulkan"
        };
        let error = gpus_for(&[&format!("{backend}:no-such-gpu")])
            .err()
            .expect("no match");
        assert!(error.contains("no device matches 'no-such-gpu'"), "{error}");
        assert!(error.contains(&format!("{backend} 0")), "{error}");
        let by_index = gpus_for(&[&format!("{backend}:0")]).expect("the first device");
        assert_eq!(by_index.gpus.len(), 1);
        let by_name = gpus_for(&[&format!("{backend}:{}", by_index.gpus[0].identity().name)])
            .expect("its own name");
        assert_eq!(by_name.gpus.len(), 1);
    }
}
