use super::*;

#[test]
fn reads_upstream_statistics() {
    let text = r#"{"fileVersion": 2.0, "interval": 30,
            "computer": {"cpuFreq": 4, "ramTotal": 24.0, "gpuName": "", "gpuMemoryTotal": 0,
              "curves": {"cpuUsage.0": [50.0, 30.0], "cpuUsage.1": [40.0, 10.0],
                         "ramUsage": [67.7, 70.0], "gpuUsed": [1, 2]}}}"#;
    let stats = Stats::parse(text).unwrap();
    assert_eq!(stats.cpus, [vec![50.0, 30.0], vec![40.0, 10.0]]);
    assert_eq!(stats.minutes, 0.5);
    assert_eq!(stats.average(), [45.0, 20.0]);
    assert_eq!(stats.points(&stats.ram, 1.0), [[0.0, 67.7], [0.5, 70.0]]);
    assert!(stats.gpu_temperature.is_empty());
    // One reading: a segment one interval long.
    assert_eq!(stats.points(&[3.0], 2.0), [[0.0, 6.0], [0.5, 6.0]]);
    assert!(Stats::parse("not json").is_err());
}

#[test]
fn readings_are_placed_by_their_times() {
    // Sampled every 30 s, then every 2 minutes.
    let text = r#"{"fileVersion": 2.0, "interval": 120, "times": [100, 130, 250],
            "computer": {"gpuMemoryTotal": "8192", "curves": {"ramUsage": [1, 2, 3],
              "gpuMemoryUsed": ["1024", "2048", "x"]}}}"#;
    let stats = Stats::parse(text).unwrap();
    assert_eq!(
        stats.points(&stats.ram, 1.0),
        [[0.0, 1.0], [0.5, 2.0], [2.5, 3.0]]
    );
    // As upstream's GPU readings are written.
    assert_eq!(stats.gpu_memory_total, 8192.0);
    assert_eq!(stats.gpu_memory_used, [1024.0, 2048.0, 0.0]);
}
