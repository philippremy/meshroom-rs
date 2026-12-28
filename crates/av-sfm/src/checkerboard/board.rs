//! A checkerboard as a grid of corners.

use av_core::{IndexT, UNDEFINED_INDEX};

/// A grid of which corner is where, some of them missing.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Board {
    rows: usize,
    columns: usize,
    /// Row by row.
    cells: Vec<IndexT>,
}

impl Board {
    pub fn empty(rows: usize, columns: usize) -> Self {
        Self::from_cells(rows, columns, vec![UNDEFINED_INDEX; rows * columns])
    }

    /// Cells row by row, `UNDEFINED_INDEX` where there is no corner.
    pub fn from_cells(rows: usize, columns: usize, cells: Vec<IndexT>) -> Self {
        assert_eq!(cells.len(), rows * columns);
        Self {
            rows,
            columns,
            cells,
        }
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub(super) fn cells(&self) -> &[IndexT] {
        &self.cells
    }

    /// The corner at a place, also `None` beyond the last row or column.
    pub fn get(&self, row: usize, column: usize) -> Option<IndexT> {
        if row >= self.rows || column >= self.columns {
            return None;
        }
        Some(self.cells[row * self.columns + column]).filter(|&c| c != UNDEFINED_INDEX)
    }

    pub(super) fn set(&mut self, row: usize, column: usize, corner: Option<IndexT>) {
        self.cells[row * self.columns + column] = corner.unwrap_or(UNDEFINED_INDEX);
    }

    /// Row, column and corner of each place that has one.
    pub fn corners(&self) -> impl Iterator<Item = (usize, usize, IndexT)> + '_ {
        (self.cells.iter().enumerate())
            .filter(|&(_, &corner)| corner != UNDEFINED_INDEX)
            .map(|(i, &corner)| (i / self.columns, i % self.columns, corner))
    }

    /// Row and column of the first of each square of which all four corners are known, with the
    /// corners: that one, the next in the row, the one across and the next in the column.
    pub(super) fn squares(&self) -> impl Iterator<Item = [IndexT; 4]> + '_ {
        self.corners().filter_map(|(row, column, corner)| {
            Some([
                corner,
                self.get(row, column + 1)?,
                self.get(row + 1, column + 1)?,
                self.get(row + 1, column)?,
            ])
        })
    }

    /// `other` written over this board, its first cell at a place. It must fit.
    pub(super) fn paste(&mut self, other: &Self, row: usize, column: usize) {
        for (r, c, corner) in other.corners() {
            self.set(row + r, column + c, Some(corner));
        }
    }

    pub(super) fn transposed(&self) -> Self {
        let mut out = Self::empty(self.columns, self.rows);
        for (row, column, corner) in self.corners() {
            out.set(column, row, Some(corner));
        }
        out
    }

    /// The rows in the opposite order.
    pub(super) fn flipped(&self) -> Self {
        let mut out = Self::empty(self.rows, self.columns);
        for (row, column, corner) in self.corners() {
            out.set(self.rows - 1 - row, column, Some(corner));
        }
        out
    }

    /// Without the empty rows and columns around it.
    pub(super) fn trimmed(&self) -> Self {
        let mut first = (usize::MAX, usize::MAX);
        let mut last = (0, 0);
        for (row, column, _) in self.corners() {
            first = (first.0.min(row), first.1.min(column));
            last = (last.0.max(row), last.1.max(column));
        }
        if first.0 == usize::MAX {
            return Self::empty(0, 0);
        }
        let mut out = Self::empty(last.0 - first.0 + 1, last.1 - first.1 + 1);
        for (row, column, corner) in self.corners() {
            out.set(row - first.0, column - first.1, Some(corner));
        }
        out
    }
}
