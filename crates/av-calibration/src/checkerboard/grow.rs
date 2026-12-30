//! Boards grown from single corners.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::f64::consts::{FRAC_PI_8, PI, TAU};

use av_core::IndexT;
use nalgebra::Vector2;
use rayon::prelude::*;

use super::{Board, Corner};

/// The fewest corners of a board.
pub(super) const SMALLEST: usize = 10;
/// The energy per corner a board must stay below.
const WORST_ENERGY: f64 = -0.8;

/// The boards that grow from the corners, without their empty borders.
pub(super) fn grow(corners: &[Corner], all_seeds: bool) -> Vec<Board> {
    let seeds = 0..corners.len();
    if all_seeds {
        // Most corners of a board grow the same one.
        let boards: Vec<Board> = seeds
            .into_par_iter()
            .filter_map(|seed| grow_from(seed, corners))
            .collect();
        let mut seen = HashSet::new();
        return (boards.into_iter())
            .filter(|board| seen.insert(board.clone()))
            .collect();
    }
    let mut used = vec![false; corners.len()];
    let mut boards = Vec::new();
    for seed in seeds {
        if used[seed] {
            continue;
        }
        let Some(board) = grow_from(seed, corners) else {
            continue;
        };
        if board.corners().any(|(.., corner)| used[corner as usize]) {
            continue;
        }
        for (.., corner) in board.corners() {
            used[corner as usize] = true;
        }
        boards.push(board);
    }
    boards
}

fn grow_from(seed: usize, corners: &[Corner]) -> Option<Board> {
    let mut board = first_square(seed, corners)?;
    while let Some(larger) = grow_once(&board, corners) {
        board = larger;
    }
    let count = board.corners().count();
    let is_good = count >= SMALLEST && energy(&board, corners) / count as f64 <= WORST_ENERGY;
    is_good.then(|| upright(board.trimmed(), corners))
}

/// The corner nearest to a position in a direction, give or take an eighth of a half turn.
fn nearest(from: Vector2<f64>, direction: Vector2<f64>, corners: &[Corner]) -> Option<usize> {
    if direction == Vector2::zeros() {
        return None;
    }
    let angle = direction.y.atan2(direction.x);
    (corners.iter().enumerate())
        .filter_map(|(i, corner)| {
            let way = corner.position - from;
            let distance = way.norm();
            let turn = (way.y.atan2(way.x) - angle + PI).rem_euclid(TAU) - PI;
            (distance >= 5.0 && turn.abs() <= FRAC_PI_8).then_some((i, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The square that has the seed as its first corner. The colours change from one corner to the
/// next, and with them which of the directions is the first.
fn first_square(seed: usize, corners: &[Corner]) -> Option<Board> {
    let start = &corners[seed];
    let right = nearest(start.position, start.directions[0], corners)?;
    let below = nearest(start.position, start.directions[1], corners)?;
    let (from_right, from_below) = (&corners[right], &corners[below]);
    let across = nearest(from_below.position, from_below.directions[1], corners)?;
    let same = nearest(from_right.position, -from_right.directions[0], corners)?;
    (across == same).then(|| {
        let cells = [seed, right, below, across].map(|i| i as IndexT);
        Board::from_cells(2, 2, cells.to_vec())
    })
}

/// How far three corners in a row are from evenly spaced: 0 if they are.
fn unevenness(corners: &[Corner], [a, b, c]: [IndexT; 3]) -> f64 {
    let [a, b, c] = [a, b, c].map(|i| corners[i as usize].position);
    ((a - b) + (c - b)).norm() / (c - a).norm()
}

/// The lower, the better a board: it gains by each corner, and loses by its most uneven place.
pub(super) fn energy(board: &Board, corners: &[Corner]) -> f64 {
    let mut count = 0usize;
    let mut worst = 0.0f64;
    for (row, column, corner) in board.corners() {
        count += 1;
        let along = [(0, 1), (1, 0)].into_iter().filter_map(|(down, right)| {
            Some([
                corner,
                board.get(row + down, column + right)?,
                board.get(row + 2 * down, column + 2 * right)?,
            ])
        });
        for three in along {
            worst = worst.max(unevenness(corners, three));
        }
    }
    count as f64 * (worst - 1.0)
}

/// A cell that may get a corner.
struct Candidate {
    row: usize,
    column: usize,
    unevenness: f64,
}

fn by_unevenness(a: &Candidate, b: &Candidate) -> Ordering {
    a.unevenness.total_cmp(&b.unevenness)
}

/// The empty cells with two corners below them: the lowest above each column, or with `inside`
/// all of them.
fn candidates(board: &Board, inside: bool) -> Vec<Candidate> {
    let mut found = Vec::new();
    for column in 0..board.columns() {
        let is_candidate = |&row: &usize| {
            board.get(row, column).is_none()
                && board.get(row + 1, column).is_some()
                && board.get(row + 2, column).is_some()
        };
        let candidate = |row| Candidate {
            row,
            column,
            unevenness: f64::MAX,
        };
        let rows = 0..board.rows().saturating_sub(2);
        if inside {
            found.extend(rows.rev().filter(is_candidate).map(candidate));
        } else {
            let empty = rows.take_while(|&row| board.get(row, column).is_none());
            found.extend(empty.last().filter(is_candidate).map(candidate));
        }
    }
    found
}

/// The board with another row on top, if that makes it better. With `inside` its empty cells are
/// filled too.
pub(super) fn grow_up(board: &Board, corners: &[Corner], inside: bool) -> Option<Board> {
    let energy_before = energy(board, corners);
    let mut larger = Board::empty(board.rows() + 1, board.columns());
    larger.paste(board, 1, 0);
    let mut used = vec![false; corners.len()];
    for (.., corner) in board.corners() {
        used[corner as usize] = true;
    }
    let mut candidates = candidates(&larger, inside);

    for i in 0..candidates.len() {
        let (row, column) = (candidates[i].row, candidates[i].column);
        let (Some(second), Some(first)) =
            (larger.get(row + 1, column), larger.get(row + 2, column))
        else {
            continue;
        };
        let best = (0..corners.len() as IndexT)
            .filter(|&corner| !used[corner as usize])
            .map(|corner| (corner, unevenness(corners, [first, second, corner])))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((corner, unevenness)) = best else {
            continue;
        };
        // A corner two cells want goes to the one it suits better.
        let rival = candidates
            .iter()
            .position(|other| larger.get(other.row, other.column) == Some(corner));
        if let Some(rival) = rival {
            let rival = &mut candidates[rival];
            if rival.unevenness < unevenness {
                continue;
            }
            larger.set(rival.row, rival.column, None);
            rival.unevenness = f64::MAX;
        }
        larger.set(row, column, Some(corner));
        candidates[i].unevenness = unevenness;
    }

    if energy(&larger, corners) < energy_before {
        return Some(larger);
    }

    // Without the worst of the new corners it may be better.
    candidates.sort_by(by_unevenness);
    while let Some(worst) = candidates.pop() {
        larger.set(worst.row, worst.column, None);
        if worst.unevenness == f64::MAX {
            continue;
        }
        if !inside {
            // Those now without a neighbour go next.
            let mut lonely = false;
            for candidate in &mut candidates {
                let (row, column) = (candidate.row, candidate.column);
                let left = column.checked_sub(1).and_then(|left| larger.get(row, left));
                if left.is_none() && larger.get(row, column + 1).is_none() {
                    candidate.unevenness = f64::MAX;
                    lonely = true;
                }
            }
            if lonely {
                candidates.sort_by(by_unevenness);
                continue;
            }
        }
        if energy(&larger, corners) < energy_before {
            return Some(larger);
        }
    }
    None
}

type Turn = fn(&Board) -> Board;

/// The four sides of a board, each as how to turn it to the top and back.
pub(super) const SIDES: [(Turn, Turn); 4] = [
    (Board::clone, Board::clone),
    (Board::flipped, Board::flipped),
    (|b| b.transposed().flipped(), |b| b.flipped().transposed()),
    (Board::transposed, Board::transposed),
];

/// The board grown on the side where that is best, if it is better than before.
fn grow_once(board: &Board, corners: &[Corner]) -> Option<Board> {
    SIDES
        .iter()
        .filter_map(|(turn, back)| {
            let larger = grow_up(&turn(board), corners, false)?;
            Some((energy(&larger, corners), back(&larger)))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, board)| board)
}

/// The board turned so that its rows run to the right as far as they can. Which way a board
/// comes out depends on the corner it was grown from, and only boards that lie the same way can be
/// merged.
fn upright(board: Board, corners: &[Corner]) -> Board {
    let direction = |board: &Board| {
        (board.corners())
            .filter_map(|(row, column, corner)| {
                let next = board.get(row, column + 1)?;
                Some(corners[next as usize].position - corners[corner as usize].position)
            })
            .sum::<Vector2<f64>>()
    };
    let mut best = board;
    let mut rightward = direction(&best).normalize().x;
    let mut turned = best.clone();
    for _ in 0..3 {
        turned = turned.transposed().flipped();
        let x = direction(&turned).normalize().x;
        if x > rightward {
            (best, rightward) = (turned.clone(), x);
        }
    }
    best
}
