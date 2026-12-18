//! The area that points spread over.

use nalgebra::Vector2;

/// The area of the convex hull of the points.
pub fn hull_area(points: &[Vector2<f64>]) -> f64 {
    let mut points = points.to_vec();
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    if points.len() < 3 {
        return 0.0;
    }
    // Andrew's monotone chain: the lower hull, then the upper one.
    let mut hull: Vec<Vector2<f64>> = Vec::with_capacity(points.len() + 1);
    let turns_right = |o: Vector2<f64>, a: Vector2<f64>, b: Vector2<f64>| (a - o).perp(&(b - o));
    let add = |hull: &mut Vec<Vector2<f64>>, start: usize, p: Vector2<f64>| {
        while hull.len() >= start + 2
            && turns_right(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0
        {
            hull.pop();
        }
        hull.push(p);
    };
    for &p in &points {
        add(&mut hull, 0, p);
    }
    let lower = hull.len() - 1;
    for &p in points.iter().rev().skip(1) {
        add(&mut hull, lower, p);
    }
    // The shoelace formula; the last point is the first again.
    hull.windows(2).map(|w| w[0].perp(&w[1])).sum::<f64>().abs() / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hull_of_a_square_and_of_a_line() {
        let p = Vector2::new;
        let square = [
            p(2.0, 2.0),
            p(0.0, 0.0),
            p(1.0, 1.0),
            p(2.0, 0.0),
            p(1.0, 0.0),
            p(0.0, 2.0),
            p(0.0, 0.0),
        ];
        assert_eq!(hull_area(&square), 4.0);
        assert_eq!(hull_area(&[p(0.0, 0.0), p(1.0, 1.0), p(3.0, 3.0)]), 0.0);
        let triangle = [p(10.0, 10.0), p(14.0, 10.0), p(10.0, 13.0)];
        assert_eq!(hull_area(&triangle), 6.0);
    }
}
