//! The GPU, and where its compiled programs are kept.

use std::path::PathBuf;
use std::time::UNIX_EPOCH;

use anyhow::{Result, anyhow};
use burn::cubecl::config::cache::CacheConfig;
use burn::cubecl::config::{CubeClRuntimeConfig, RuntimeConfig};
use burn::prelude::*;
use burn::tensor::{DType, DeviceKind, FloatDType, IntDType};

/// Where the GPU programs are kept once compiled, and which of them are fastest: finding that
/// out takes about a minute. Each plugin has a folder of its own, called `name`, or the one
/// that `MESHROOM_<NAME>_CACHE` says.
fn cache_folder(name: &str) -> Option<PathBuf> {
    let some = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if let Some(folder) = some(&format!("MESHROOM_{}_CACHE", name.to_uppercase())) {
        return Some(folder);
    }
    let caches = if cfg!(target_os = "macos") {
        some("HOME")?.join("Library/Caches")
    } else if cfg!(windows) {
        some("LOCALAPPDATA")?
    } else {
        some("XDG_CACHE_HOME").or_else(|| some("HOME").map(|h| h.join(".cache")))?
    };
    let folder = caches.join("AliceVision/Meshroom").join(name);
    Some(match build() {
        Some(build) if cfg!(windows) => folder.join(build),
        _ => folder,
    })
}

/// What tells this build of the library from others. CubeCL keeps compiled programs by the
/// build that made them, but on Windows it asks the executable, which is Meshroom's worker.
fn build() -> Option<String> {
    let library = std::env::var_os(meshroom_plugin::LIBRARY_VARIABLE)?;
    let file = std::fs::metadata(library).ok()?;
    let time = file.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(format!("{:x}-{:x}", file.len(), time.as_nanos()))
}

/// The GPU, and the type of the numbers it is set to calculate with: `half` ones, if asked for
/// and it has them. `cache` is the name of the folder for its programs.
pub fn open(cache: &str, half: bool) -> Result<(Device, DType)> {
    let mut config = CubeClRuntimeConfig::default();
    if let Some(folder) = cache_folder(cache) {
        config.environment.path = CacheConfig::Directory(folder);
        config.compilation.cache = true;
    }
    CubeClRuntimeConfig::set(config);
    #[cfg(target_os = "macos")]
    let mut device = Device::metal(DeviceKind::DefaultDevice);
    #[cfg(not(target_os = "macos"))]
    let mut device = Device::vulkan(DeviceKind::DefaultDevice);
    let halved = half && {
        let set = device.configure((FloatDType::F16, IntDType::I32));
        if let Err(error) = &set {
            tracing::debug!("no half precision: {error}");
        }
        set.is_ok()
    };
    let float = if halved {
        DType::F16
    } else {
        (device.configure((FloatDType::F32, IntDType::I32)))
            .map_err(|e| anyhow!("the GPU cannot be used: {e}"))?;
        DType::F32
    };
    tracing::info!("GPU: {device:?}, {float:?}");
    Ok((device, float))
}
