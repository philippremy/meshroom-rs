//! Measuring resource use: the machine's and one process's through `sysinfo`, and the GPUs'
//! through probes that the crates computing on them register.

use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::protocol::{GpuSample, Machine, ProcessSample, Sample};

/// Reads one GPU's use. A crate that computes on a GPU registers one with [`watch_gpu`]
/// for each device it uses; a reading must not wait for the work the device is running.
pub trait GpuProbe: Send + Sync {
    fn read(&self) -> GpuSample;
}

static PROBES: Mutex<Vec<Arc<dyn GpuProbe>>> = Mutex::new(Vec::new());

/// Adds a GPU to this program's samples, for as long as it runs.
pub fn watch_gpu(probe: Arc<dyn GpuProbe>) {
    if let Ok(mut probes) = PROBES.lock() {
        probes.push(probe);
    }
}

fn probes() -> Vec<Arc<dyn GpuProbe>> {
    PROBES.lock().map(|p| p.clone()).unwrap_or_default()
}

/// Seconds since the Unix epoch.
pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// Samples the machine and one process.
pub struct Sampler {
    system: Option<System>,
    pid: Pid,
    /// Whether the process is this one, whose GPU probes are read.
    own: bool,
}

impl Sampler {
    /// Samples this process, its GPUs included.
    pub fn of_this_process() -> Self {
        Self::new(std::process::id(), true)
    }

    /// Samples another process, such as a program that does not report itself. Its GPUs are
    /// not known.
    pub fn of_process(pid: u32) -> Self {
        Self::new(pid, false)
    }

    fn new(pid: u32, own: bool) -> Self {
        let mut sampler = Self {
            system: System::new().ok(),
            pid: Pid::from_u32(pid),
            own,
        };
        // CPU use is measured between two readings: this is the first.
        sampler.refresh();
        sampler
    }

    fn refresh(&mut self) {
        let Some(system) = &mut self.system else {
            return;
        };
        system.refresh_cpu_usage();
        system.refresh_memory();
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[self.pid]),
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
    }

    /// The machine, which the samples are relative to.
    pub fn machine(&mut self) -> Machine {
        let Some(system) = &mut self.system else {
            return Machine::default();
        };
        system.refresh_cpu_frequency();
        Machine {
            cores: system.cpus().len(),
            cpu_frequency: system
                .cpus()
                .iter()
                .map(|c| c.frequency())
                .max()
                .unwrap_or(0),
            memory: system.total_memory(),
            swap: system.total_swap(),
        }
    }

    /// Resource use since the last sample.
    pub fn sample(&mut self) -> Sample {
        self.refresh();
        let time = now();
        let gpus = if self.own {
            probes().iter().map(|probe| probe.read()).collect()
        } else {
            Vec::new()
        };
        let Some(system) = &self.system else {
            return Sample {
                time,
                gpus,
                ..Sample::default()
            };
        };
        let process = system
            .process(self.pid)
            .map(|p| ProcessSample {
                cpu: p.cpu_usage(),
                memory: p.memory(),
                virtual_memory: p.virtual_memory(),
            })
            .unwrap_or_default();
        Sample {
            time,
            cpu: system.cpus().iter().map(|c| c.usage()).collect(),
            memory: system.used_memory(),
            swap: system.used_swap(),
            process,
            gpus,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed;

    impl GpuProbe for Fixed {
        fn read(&self) -> GpuSample {
            GpuSample {
                name: "test".into(),
                busy: Some(50.0),
                ..GpuSample::default()
            }
        }
    }

    #[test]
    fn this_process_is_sampled_with_its_gpus() {
        watch_gpu(Arc::new(Fixed));
        let mut sampler = Sampler::of_this_process();
        let machine = sampler.machine();
        assert!(machine.cores >= 1);
        assert!(machine.memory > 0);
        let sample = sampler.sample();
        assert_eq!(sample.cpu.len(), machine.cores);
        assert!(sample.process.memory > 0);
        assert!(sample.gpus.iter().any(|g| g.name == "test"));
        assert!(sample.time > 1.7e9);
    }

    #[test]
    fn another_process_has_no_gpus() {
        let mut sampler = Sampler::of_process(std::process::id());
        let sample = sampler.sample();
        assert!(sample.process.memory > 0);
        assert!(sample.gpus.is_empty());
    }
}
