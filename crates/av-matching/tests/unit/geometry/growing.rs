use super::*;

#[test]
fn finds_two_planes() {
    let feature = |x: f32, y: f32, scale: f32| PointFeature {
        x,
        y,
        scale,
        orientation: 0.0,
    };
    let mut first = Vec::new();
    let mut second = Vec::new();
    // One plane is shifted, the other shifted and twice as large; then outliers.
    for k in 0..100u32 {
        let (x, y) = ((k % 10) as f32 * 20.0, (k / 10) as f32 * 20.0);
        first.push(feature(x, y, 2.0));
        second.push(feature(x + 30.0, y + 5.0, 2.0));
    }
    for k in 0..60u32 {
        let (x, y) = (500.0 + (k % 10) as f32 * 20.0, (k / 10) as f32 * 20.0);
        first.push(feature(x, y, 2.0));
        second.push(feature(2.0 * x, 2.0 * y + 300.0, 4.0));
    }
    for k in 0..40u32 {
        first.push(feature((k * 37 % 400) as f32, (k * 91 % 400) as f32, 2.0));
        second.push(feature((k * 53 % 397) as f32, (k * 17 % 389) as f32, 2.0));
    }
    let matches: Vec<IndMatch> = (0..200)
        .map(|k| IndMatch {
            i: k,
            j: k,
            ratio: 0.5,
        })
        .collect();
    let mut found: Vec<u32> = planes(&first, &second, &matches)
        .iter()
        .map(|m| m.i)
        .collect();
    found.sort_unstable();
    assert!(found.iter().filter(|&&i| i < 160).count() == 160);
    assert!(found.len() <= 162, "{}", found.len());
}
