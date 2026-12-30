use std::time::Duration;

use super::*;
use crate::protocol::{GpuSample, ProcessSample};

fn machine() -> Machine {
    Machine {
        cores: 2,
        cpu_frequency: 3000,
        memory: 8 << 30,
        swap: 0,
    }
}

fn sample(time: f64) -> Sample {
    Sample {
        time,
        cpu: vec![10.0, 30.0],
        memory: 2 << 30,
        swap: 0,
        process: ProcessSample {
            cpu: 150.0,
            memory: 1 << 30,
            virtual_memory: 4 << 30,
        },
        gpus: Vec::new(),
    }
}

#[test]
fn a_hundred_samples_are_kept_as_upstream() {
    let mut file = StatisticsFile::new("x".into(), machine(), 0.0);
    for second in 0..=100 {
        assert!(file.push(&sample(second as f64)));
    }
    // The 101st halved them.
    assert_eq!(file.samples.len(), 51);
    assert_eq!(file.interval(), 2.0);
    assert_eq!(file.samples[1].time, 2.0);
    // Too early now.
    assert!(!file.push(&sample(101.0)));
    assert!(file.push(&sample(102.0)));
}

#[test]
fn a_fixed_interval_is_kept_up_to_the_files() {
    let mut file = StatisticsFile::new("x".into(), machine(), 0.0);
    file.set_interval(Interval::Every(Duration::from_millis(250)));
    assert_eq!(file.interval(), 1.0);
    file.set_interval(Interval::Every(Duration::from_secs(5)));
    assert_eq!(file.interval(), 5.0);
    assert!(file.push(&sample(0.0)));
    assert!(!file.push(&sample(2.0)));
    assert!(file.push(&sample(4.9)));
}

#[test]
fn the_file_has_upstreams_layout() {
    let mut file = StatisticsFile::new("x".into(), machine(), 10.0);
    let mut with_gpu = sample(11.0);
    with_gpu.gpus.push(GpuSample {
        name: "Apple M4 Pro".into(),
        busy: Some(40.0),
        allocated: Some(1 << 20),
        reserved: Some(2 << 20),
        memory: Some(1 << 30),
    });
    file.push(&with_gpu);
    let json = file.to_json(13.5);
    assert_eq!(json["fileVersion"], 2.0);
    let computer = &json["computer"];
    assert_eq!(computer["nbCores"], 2);
    assert_eq!(computer["ramTotal"], 8.0);
    assert_eq!(computer["gpuName"], "Apple M4 Pro");
    assert_eq!(computer["gpuMemoryTotal"], 1024.0);
    assert_eq!(computer["curves"]["cpuUsage.1"], json!([30.0]));
    assert_eq!(computer["curves"]["ramUsage"], json!([25.0]));
    assert_eq!(computer["curves"]["gpuUsed"], json!([40.0]));
    assert_eq!(computer["curves"]["gpuMemoryUsed"], json!([2.0]));
    assert_eq!(json["process"]["duration"], 3.5);
    assert_eq!(json["process"]["curves"]["memory_percent"], json!([12.5]));
    assert_eq!(json["times"], json!([11.0]));
    assert_eq!(json["interval"], 1.0);
    assert_eq!(json["maxPoints"], 100);
}

#[test]
fn without_a_gpu_there_are_no_gpu_curves() {
    let mut file = StatisticsFile::new("x".into(), machine(), 0.0);
    file.push(&sample(0.0));
    let json = file.to_json(0.0);
    assert!(json["computer"]["curves"].get("gpuUsed").is_none());
    assert_eq!(json["computer"]["gpuName"], "");
}

#[test]
fn the_file_is_replaced_whole() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/tests/av-telemetry")
        .join(format!("statistics-{}", std::process::id()));
    let path = folder.join("0.statistics");
    let mut file = StatisticsFile::new(path.clone(), machine(), 0.0);
    file.push(&sample(0.0));
    file.write(1.0).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("{\n    \"fileVersion\": 2.0"), "{text}");
    let names: Vec<_> = std::fs::read_dir(&folder).unwrap().collect();
    assert_eq!(names.len(), 1, "no file left from writing");
    std::fs::remove_dir_all(folder).unwrap();
}
