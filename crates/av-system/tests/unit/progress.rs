use super::*;

#[test]
fn steps_count_by_their_weights() {
    let progress = Progress::new("p");
    let [a, b] = progress.steps([("a", 1.0), ("b", 3.0)]);
    assert_eq!(progress.fraction(), 0.0);
    a.start().finish();
    assert_eq!(progress.fraction(), 0.25);
    b.start().set_total(10);
    b.add(4);
    assert!((progress.fraction() - (0.25 + 0.75 * 0.4)).abs() < 1e-12);
    b.finish();
    assert_eq!(progress.fraction(), 1.0);
}

#[test]
fn nested_steps_move_the_whole() {
    let progress = Progress::new("p");
    let [load, work] = progress.steps([("load", 1.0), ("work", 1.0)]);
    load.finish();
    let [x, y] = work.steps([("x", 1.0), ("y", 1.0)]);
    x.set_total(2);
    x.add(1);
    assert_eq!(progress.fraction(), 0.5 + 0.5 * 0.25);
    y.finish();
    assert_eq!(progress.fraction(), 0.5 + 0.5 * 0.75);
}

#[test]
fn one_step_follows_another() {
    let progress = Progress::new("p");
    let [a, b] = progress.steps([("a", 1.0), ("b", 1.0)]);
    a.start().then(&b);
    let steps = progress.snapshot().steps;
    assert!(steps[0].started <= steps[0].finished && steps[0].started.is_some());
    assert!(steps[1].started.is_some() && steps[1].finished.is_none());
    assert_eq!((a.state(), b.state()), (State::Finished, State::Running));
    assert_eq!(progress.fraction(), 0.5);
}

#[test]
fn finishing_finishes_the_steps() {
    let progress = Progress::new("p");
    let [a] = progress.steps([("a", 1.0)]);
    a.start();
    progress.finish();
    assert_eq!(a.state(), State::Finished);
    // A finished task is not restarted.
    a.start();
    assert_eq!(a.state(), State::Finished);
}

#[test]
fn counting_is_never_more_than_all() {
    let progress = Progress::new("p");
    progress.set_total(2);
    progress.add(5);
    assert_eq!(progress.fraction(), 1.0);
    let none = Progress::new("q");
    assert_eq!(none.fraction(), 0.0);
}

#[test]
fn steps_without_weight_count_alike() {
    let progress = Progress::new("p");
    let [a, _b] = progress.steps([("a", 0.0), ("b", f64::NAN)]);
    a.finish();
    assert_eq!(progress.fraction(), 0.5);
}

#[test]
fn snapshots_hold_the_tree() {
    let progress = Progress::new("p");
    let [a, b] = progress.steps([("a", 2.0), ("b", 1.0)]);
    a.start().set_total(3);
    a.add(3);
    let snapshot = progress.snapshot();
    assert_eq!(snapshot.steps.len(), 2);
    assert_eq!(snapshot.steps[0].state, State::Running);
    assert_eq!(snapshot.steps[0].fraction, 1.0);
    assert_eq!(snapshot.steps[1].name, "b");
    assert!((snapshot.fraction - 2.0 / 3.0).abs() < 1e-12);
    drop(b);
}

#[test]
fn counting_from_many_threads() {
    let progress = Progress::new("p");
    progress.set_total(8000);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            let progress = progress.clone();
            scope.spawn(move || (0..1000).for_each(|_| progress.add(1)));
        }
    });
    assert_eq!(progress.fraction(), 1.0);
}
