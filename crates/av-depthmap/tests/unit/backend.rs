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
