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
