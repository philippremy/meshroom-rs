use super::*;

fn record(message: &str) -> LogRecord {
    LogRecord {
        // 2026-12-27T20:41:02.126991Z
        time: 1_798_404_062.126991,
        level: Level::Warning,
        message: message.into(),
    }
}

#[test]
fn records_look_as_the_file_does() {
    let sent: Vec<Line> = lines_of(&record("two\n  lines"), &TimeZone::UTC).collect();
    let file = "2026-12-27T20:41:02.126991Z  WARN two\n  lines\n";
    assert_eq!(sent, parse(file, &TimeZone::UTC));
    assert_eq!(sent[0].time, "20:41:02.126");
    assert_eq!(
        (sent[1].time.as_str(), sent[1].text.as_str()),
        ("", "  lines")
    );
}

#[test]
fn upstreams_levels_are_found() {
    let file = "[20:41:02.126991][error] no\nmore\n[20:41:02.126991][info] yes";
    let levels: Vec<_> = parse(file, &TimeZone::UTC)
        .iter()
        .map(|line| line.level.unwrap())
        .collect();
    assert_eq!(levels, [Level::Error, Level::Error, Level::Info]);
}

#[test]
fn records_are_taken_over_once() {
    let mut live = Live::default();
    let mut records = Records::default();
    assert!(!records.update("A_1", 0, &live, &TimeZone::UTC));
    (live.greeted, live.pid) = (true, 1);
    live.logs = vec![record("a"), record("b")];
    live.logged = 2;
    for _ in 0..2 {
        assert!(records.update("A_1", 0, &live, &TimeZone::UTC));
        assert_eq!(records.lines.len(), 2);
    }
    // The listener let go of its oldest.
    live.logs = vec![record("b"), record("c")];
    live.logged = 3;
    records.update("A_1", 0, &live, &TimeZone::UTC);
    let texts: Vec<_> = records.lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(texts, ["a", "b", "c"]);
    // Computed again, by another process.
    live.pid = 2;
    live.logged = 2;
    records.update("A_1", 0, &live, &TimeZone::UTC);
    assert_eq!(records.lines.len(), 2);
}
