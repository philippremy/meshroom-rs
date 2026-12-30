//! Boards nested in each other, the squares of each twice as large as those of the one inside,
//! joined to a single one around the middle of the image.

use std::collections::BTreeMap;

use av_core::IndexT;
use nalgebra::Vector2;

use super::grow::{SIDES, energy, grow_up};
use super::{Board, Corner};

/// The fewest corners of a board that counts.
const SMALLEST: usize = 30;

/// The first board is the joined one, with the middle of the innermost in its middle.
pub(super) fn group(
    boards: Vec<Board>,
    corners: &[Corner],
    size: Vector2<f64>,
    consensus: usize,
) -> Vec<Board> {
    let mut boards = filter(sorted(boards, corners, size), corners, size);
    for board in &mut boards {
        connect(board, corners);
    }
    let Some(first) = boards.first() else {
        return boards;
    };
    let mut center = (first.rows() / 2, first.columns() / 2);
    let mut scale = 1;
    loop {
        // Another part of the same board, or else the next one around.
        let joined = join_any(&mut boards, &mut center, scale, consensus);
        if joined {
            continue;
        }
        scale *= 2;
        if !join_any(&mut boards, &mut center, scale, consensus) {
            break;
        }
    }

    let first = &boards[0];
    let half = (
        center.0.max(first.rows() - 1 - center.0),
        center.1.max(first.columns() - 1 - center.1),
    );
    let mut centered = Board::empty(2 * half.0 + 1, 2 * half.1 + 1);
    centered.paste(first, half.0 - center.0, half.1 - center.1);
    boards[0] = centered;
    boards
}

/// The boards by how close they come to the image's middle.
fn sorted(boards: Vec<Board>, corners: &[Corner], size: Vector2<f64>) -> Vec<Board> {
    let distance = |board: &Board| {
        (board.corners())
            .map(|(.., corner)| (corners[corner as usize].position - size * 0.5).norm())
            .fold(f64::MAX, f64::min)
    };
    let mut boards: Vec<(f64, Board)> = boards.into_iter().map(|b| (distance(&b), b)).collect();
    boards.sort_by(|a, b| a.0.total_cmp(&b.0));
    boards.into_iter().map(|(_, board)| board).collect()
}

/// The boards whose squares do not become smaller from the middle, or none if there is no board
/// in the middle.
fn filter(boards: Vec<Board>, corners: &[Corner], size: Vector2<f64>) -> Vec<Board> {
    let at = |corner: IndexT| corners[corner as usize].position;
    let mut kept: Vec<Board> = Vec::new();
    let mut previous = 0.0;
    for board in boards {
        let count = board.corners().count();
        if count < SMALLEST {
            continue;
        }
        if kept.is_empty() {
            let mean = board.corners().map(|(.., c)| at(c).x).sum::<f64>() / count as f64;
            if (mean / size.x - 0.5).abs() > 0.1 {
                return Vec::new();
            }
        }
        let areas: Vec<f64> = (board.squares())
            .map(|square| {
                let [a, b, c, d] = square.map(at);
                0.5 * (c - a).perp(&(d - b)).abs()
            })
            .collect();
        let mean = areas.iter().sum::<f64>() / areas.len() as f64;
        if mean < previous * 0.5 {
            continue;
        }
        previous = mean;
        kept.push(board);
    }
    kept
}

/// Adds the corners a board shares with its neighbours.
fn connect(board: &mut Board, corners: &[Corner]) {
    for (turn, back) in SIDES {
        if let Some(larger) = grow_up(&turn(board), corners, true)
            && energy(&larger, corners) < energy(board, corners)
        {
            *board = back(&larger);
        }
    }
}

/// Joins the first board and one of the others, whose squares are `scale` of its own.
fn join_any(
    boards: &mut Vec<Board>,
    center: &mut (usize, usize),
    scale: usize,
    consensus: usize,
) -> bool {
    for other in 1..boards.len() {
        if let Some((joined, shift)) = join(&boards[0], &boards[other], scale, consensus) {
            boards[0] = joined;
            boards.remove(other);
            *center = (center.0 + shift.0, center.1 + shift.1);
            return true;
        }
    }
    false
}

/// Both boards in one, and where the first one is in it.
fn join(
    base: &Board,
    other: &Board,
    scale: usize,
    consensus: usize,
) -> Option<(Board, (usize, usize))> {
    // Each corner they share says where the other one is.
    let places: BTreeMap<IndexT, (usize, usize)> = (other.corners())
        .map(|(row, column, corner)| (corner, (row, column)))
        .collect();
    let mut votes: BTreeMap<(isize, isize), usize> = BTreeMap::new();
    for (row, column, corner) in base.corners() {
        if let Some(&(r, c)) = places.get(&corner) {
            let offset = (
                column as isize - (c * scale) as isize,
                row as isize - (r * scale) as isize,
            );
            *votes.entry(offset).or_default() += 1;
        }
    }
    // Of equals the first.
    let (&(left, top), &count) = votes.iter().rev().max_by_key(|(_, count)| **count)?;
    if count < consensus {
        return None;
    }
    let mut spread = Board::empty(other.rows() * scale, other.columns() * scale);
    for (row, column, corner) in other.corners() {
        spread.set(row * scale, column * scale, Some(corner));
    }
    let split = |offset: isize| (offset.min(0).unsigned_abs(), offset.max(0) as usize);
    let (base_left, other_left) = split(left);
    let (base_top, other_top) = split(top);
    let mut out = Board::empty(
        (base_top + base.rows()).max(other_top + spread.rows()),
        (base_left + base.columns()).max(other_left + spread.columns()),
    );
    out.paste(base, base_top, base_left);
    out.paste(&spread, other_top, other_left);
    Some((out, (base_top, base_left)))
}
