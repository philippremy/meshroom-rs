use super::*;

fn round_trip<T: Serialize + for<'de> Deserialize<'de>>(value: &T) -> (String, T) {
    let text = serde_json::to_string(value).unwrap();
    let back = serde_json::from_str(&text).unwrap();
    (text, back)
}

#[test]
fn reports_are_tagged_lines() {
    let report = Report::Log {
        time: 1.5,
        level: Level::Warning,
        message: "careful".into(),
    };
    let (text, back) = round_trip(&report);
    assert_eq!(
        text,
        r#"{"type":"log","time":1.5,"level":"warning","message":"careful"}"#
    );
    assert_eq!(back, report);
}

#[test]
fn intervals_are_auto_or_seconds() {
    let (text, back) = round_trip(&Command::Interval {
        interval: Interval::Auto,
    });
    assert_eq!(text, r#"{"type":"interval","interval":"auto"}"#);
    assert_eq!(
        back,
        Command::Interval {
            interval: Interval::Auto
        }
    );
    let every = Interval::Every(Duration::from_secs(2));
    assert_eq!(round_trip(&every).0, "2.0");
    assert_eq!(Interval::parse(" 2 "), Some(every));
    assert_eq!(Interval::parse("AUTO"), Some(Interval::Auto));
    assert_eq!(
        Interval::parse("0.01"),
        Some(Interval::Every(Interval::SHORTEST))
    );
    assert_eq!(Interval::parse("-1"), None);
    assert_eq!(Interval::parse("often"), None);
    assert!(serde_json::from_str::<Interval>("0").is_err());
}

#[test]
fn unknown_fields_are_ignored() {
    let text = r#"{"type":"sample","sample":{"time":1,"cpu":[1],"memory":2,"swap":0,
            "process":{"cpu":1,"memory":3,"virtualMemory":4},"future":true}}"#;
    let report: Report = serde_json::from_str(text).unwrap();
    let Report::Sample { sample } = report else {
        panic!("a sample")
    };
    assert_eq!(sample.process.memory, 3);
    assert!(sample.gpus.is_empty());
}

#[test]
fn the_running_steps_are_found() {
    let progress = av_system::progress::Progress::new("p");
    let [a, b] = progress.steps([("a", 1.0), ("b", 1.0)]);
    a.finish();
    b.start();
    let [_x, y] = b.steps([("x", 1.0), ("y", 1.0)]);
    y.start();
    let task = Task::from(&progress.snapshot());
    let names: Vec<_> = task.running().iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["b", "y"]);
    assert_eq!(round_trip(&task).1, task);
}
