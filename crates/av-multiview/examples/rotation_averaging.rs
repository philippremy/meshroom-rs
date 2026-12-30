//! The rotations of cameras from those between them, for baseline/compare_rotation_averaging.py:
//! reads the relations (first, second, weight and nine numbers by rows, a line each) from a file
//! and prints each camera's rotation from that of the first.

use av_multiview::rotation_averaging::{Method, Relation, average_until};
use av_solver::Options;
use nalgebra::Matrix3;

fn main() {
    let path = std::env::args().nth(1).expect("the relations' file");
    let text = std::fs::read_to_string(path).unwrap();
    let relations: Vec<Relation> = text
        .lines()
        .map(|line| {
            let numbers: Vec<f64> = line.split(' ').map(|v| v.parse().unwrap()).collect();
            Relation {
                first: numbers[0] as u32,
                second: numbers[1] as u32,
                weight: numbers[2],
                second_from_first: Matrix3::from_row_slice(&numbers[3..]),
            }
        })
        .collect();
    // Until nothing moves, so that only the solution matters and not the way to it.
    let options = Options {
        max_iterations: 2000,
        function_tolerance: 0.0,
        gradient_tolerance: 0.0,
        parameter_tolerance: 0.0,
        ..Options::default()
    };
    let rotations = average_until(&relations, Method::L2, &options).expect("rotations");
    let first = rotations[&0].transpose();
    for (id, rotation) in rotations {
        let numbers = (rotation * first).transpose();
        let numbers: Vec<String> = numbers.iter().map(|v| format!("{v:e}")).collect();
        println!("{id} {}", numbers.join(" "));
    }
}
