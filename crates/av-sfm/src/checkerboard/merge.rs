//! Boards that are parts of the same one, and those that are none.

use std::collections::{HashMap, HashSet};
use std::f64::consts::{FRAC_PI_4, PI};

use av_core::IndexT;
use nalgebra::Vector2;

use super::grow::energy;
use super::{Board, Corner};

struct Scored {
    board: Board,
    energy: f64,
}

/// Joins boards that share a corner and do not contradict each other, if that makes them better,
/// and drops those that others contain.
pub(super) fn merge(boards: Vec<Board>, corners: &[Corner]) -> Vec<Board> {
    let mut boards: Vec<Scored> = (boards.into_iter())
        .map(|board| Scored {
            energy: energy(&board, corners),
            board,
        })
        .collect();
    loop {
        boards.sort_by(|a, b| a.energy.total_cmp(&b.energy));
        let Some((first, second, merged)) = next_merge(&boards, corners) else {
            break;
        };
        boards[first] = merged;
        boards.remove(second);
    }

    let used: Vec<HashSet<IndexT>> = (boards.iter())
        .map(|b| b.board.corners().map(|(.., corner)| corner).collect())
        .collect();
    let is_contained = |i: usize| {
        (0..boards.len()).any(|other| {
            // They are sorted, the better ones first. Of equals one stays.
            other < i && {
                let shared = used[i].intersection(&used[other]).count();
                shared as f64 / used[i].len() as f64 > 0.8
            }
        })
    };
    let keep: Vec<bool> = (0..boards.len()).map(|i| !is_contained(i)).collect();
    (boards.into_iter().zip(keep))
        .filter_map(|(scored, keep)| keep.then_some(scored.board))
        .collect()
}

fn next_merge(boards: &[Scored], corners: &[Corner]) -> Option<(usize, usize, Scored)> {
    for (first, base) in boards.iter().enumerate() {
        let places: HashMap<IndexT, (usize, usize)> = (base.board.corners())
            .map(|(row, column, corner)| (corner, (row, column)))
            .collect();
        for (second, other) in boards.iter().enumerate().skip(first + 1) {
            let shared = (other.board.corners())
                .find_map(|(row, column, c)| Some((*places.get(&c)?, (row, column))));
            let Some((in_base, in_other)) = shared else {
                continue;
            };
            let Some(board) = join(&base.board, &other.board, in_base, in_other) else {
                continue;
            };
            let energy = energy(&board, corners);
            // The margin lets boards that add nothing disappear.
            if energy < base.energy + 1e-6 {
                return Some((first, second, Scored { board, energy }));
            }
        }
    }
    None
}

/// Both boards in one, the same corner at a place of each, unless they contradict each other.
fn join(
    base: &Board,
    other: &Board,
    in_base: (usize, usize),
    in_other: (usize, usize),
) -> Option<Board> {
    let base_at = (
        in_other.0.saturating_sub(in_base.0),
        in_other.1.saturating_sub(in_base.1),
    );
    let other_at = (
        in_base.0.saturating_sub(in_other.0),
        in_base.1.saturating_sub(in_other.1),
    );
    let mut out = Board::empty(
        (base_at.0 + base.rows()).max(other_at.0 + other.rows()),
        (base_at.1 + base.columns()).max(other_at.1 + other.columns()),
    );
    out.paste(base, base_at.0, base_at.1);
    for (row, column, corner) in other.corners() {
        let there = out.get(other_at.0 + row, other_at.1 + column);
        if there.is_some_and(|there| there != corner) {
            return None;
        }
    }
    out.paste(other, other_at.0, other_at.1);
    Some(out)
}

/// The board without the corners whose edges do not run along its own. Where a black square touches
/// the edge of what the board is printed on there may be one that is as evenly spaced as the rest.
pub(super) fn without_strangers(board: &Board, corners: &[Corner]) -> Board {
    let at = |corner: IndexT| corners[corner as usize].position;
    // How far the edges are off, if the first direction is that along the row, or the other one.
    let off = |(row, column, corner): (usize, usize, IndexT)| {
        let edge = |down: usize, right: usize| {
            let next = board.get(row + down, column + right);
            let before = (row.checked_sub(down).zip(column.checked_sub(right)))
                .and_then(|(row, column)| board.get(row, column));
            (next.is_some() || before.is_some())
                .then(|| at(next.unwrap_or(corner)) - at(before.unwrap_or(corner)))
        };
        let edges = [edge(0, 1), edge(1, 0)];
        let directions = corners[corner as usize].directions;
        [0, 1].map(|first| {
            (edges.iter().enumerate())
                .filter_map(|(i, edge)| {
                    let direction = directions[(i + first) % 2];
                    Some(edge.as_ref()?.angle(&direction))
                })
                // A direction has no sign.
                .map(|angle| angle.min(PI - angle))
                .fold(0.0, f64::max)
        })
    };
    // Which direction is which changes from one corner to the next.
    let found: Vec<(usize, usize, [f64; 2])> = (board.corners())
        .map(|(row, column, corner)| {
            let mut off = off((row, column, corner));
            if (row + column) % 2 == 1 {
                off.reverse();
            }
            (row, column, off)
        })
        .collect();
    let strangers = |way: usize| {
        (found.iter())
            .filter(|(.., off)| off[way] > FRAC_PI_4)
            .map(|&(row, column, _)| (row, column))
            .collect::<Vec<_>>()
    };
    let (even, odd) = (strangers(0), strangers(1));
    let strangers = if even.len() <= odd.len() { even } else { odd };
    let mut board = board.clone();
    for (row, column) in strangers {
        board.set(row, column, None);
    }
    board.trimmed()
}

/// Whether the squares' angles and the lines' bends are those of a real board.
pub(super) fn is_plausible(board: &Board, corners: &[Corner]) -> bool {
    let at = |corner: IndexT| corners[corner as usize].position;
    let angle = |a: Vector2<f64>, b: Vector2<f64>| a.dot(&b).clamp(-1.0, 1.0).acos();
    let is_square = |[corner, right, _, below]: [IndexT; 4]| {
        let opening = angle(
            (at(right) - at(corner)).normalize(),
            (at(below) - at(corner)).normalize(),
        );
        (FRAC_PI_4..=3.0 * FRAC_PI_4).contains(&opening)
    };
    board.squares().all(is_square)
        && are_parallel(board, corners, (0, 1))
        && are_parallel(board, corners, (1, 0))
}

/// Whether the edges in a direction, over a third of each row, are within an eighth of a turn.
fn are_parallel(board: &Board, corners: &[Corner], (down, right): (usize, usize)) -> bool {
    let rows = board.rows() - down;
    let columns = board.columns() - right;
    if rows == 0 || columns == 0 {
        return true;
    }
    let width = ((columns as f64 / 3.0).round() as usize).clamp(columns.min(2), columns);
    let step = (width / 2).max(1);
    let last = columns - width;
    let starts = || (0..last).step_by(step).chain([last]);
    (0..rows).all(|row| {
        starts().all(|start| {
            let edges: Vec<Vector2<f64>> = (start..start + width)
                .filter_map(|column| {
                    let from = board.get(row, column)?;
                    let to = board.get(row + down, column + right)?;
                    let edge = corners[to as usize].position - corners[from as usize].position;
                    Some(edge.normalize())
                })
                .collect();
            (edges.iter().enumerate()).all(|(i, a)| {
                (edges[i + 1..].iter()).all(|b| a.dot(b).clamp(-1.0, 1.0).acos() <= FRAC_PI_4)
            })
        })
    })
}
