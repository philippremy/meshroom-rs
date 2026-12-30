//! The file a detection is kept in.

use std::io;
use std::path::{Path, PathBuf};

use av_core::IndexT;
use nalgebra::Vector2;
use serde::{Deserialize, Serialize};

use super::{Board, Checkerboards, Corner};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read the checkerboards '{path}': {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot write the checkerboards '{path}': {source}")]
    Write { path: PathBuf, source: io::Error },
    #[error("'{path}' is not a file of checkerboards: {reason}")]
    Format { path: PathBuf, reason: String },
}

#[derive(Serialize, Deserialize)]
struct CornerData {
    center_x: f64,
    center_y: f64,
    dir1_x: f64,
    dir1_y: f64,
    dir2_x: f64,
    dir2_y: f64,
    scale: f64,
}

#[derive(Serialize, Deserialize)]
struct BoardData {
    rows: usize,
    cols: usize,
    data: Vec<IndexT>,
}

#[derive(Serialize, Deserialize)]
struct FileData {
    corners: Vec<CornerData>,
    boards: Vec<BoardData>,
}

impl Checkerboards {
    pub fn write(&self, path: &Path) -> Result<(), Error> {
        let corner = |c: &Corner| CornerData {
            center_x: c.position.x,
            center_y: c.position.y,
            dir1_x: c.directions[0].x,
            dir1_y: c.directions[0].y,
            dir2_x: c.directions[1].x,
            dir2_y: c.directions[1].y,
            scale: c.scale,
        };
        let board = |b: &Board| BoardData {
            rows: b.rows(),
            cols: b.columns(),
            data: b.cells().to_vec(),
        };
        let data = FileData {
            corners: self.corners.iter().map(corner).collect(),
            boards: self.boards.iter().map(board).collect(),
        };
        let failed = |source| Error::Write {
            path: path.to_owned(),
            source,
        };
        let text = serde_json::to_string(&data).map_err(|e| failed(e.into()))?;
        std::fs::write(path, text).map_err(failed)
    }

    pub fn read(path: &Path) -> Result<Self, Error> {
        let text = std::fs::read_to_string(path).map_err(|source| Error::Read {
            path: path.to_owned(),
            source,
        })?;
        let wrong = |reason: String| Error::Format {
            path: path.to_owned(),
            reason,
        };
        let data: FileData = serde_json::from_str(&text).map_err(|e| wrong(e.to_string()))?;
        let corners: Vec<Corner> = (data.corners.iter())
            .map(|c| Corner {
                position: Vector2::new(c.center_x, c.center_y),
                directions: [
                    Vector2::new(c.dir1_x, c.dir1_y),
                    Vector2::new(c.dir2_x, c.dir2_y),
                ],
                scale: c.scale,
            })
            .collect();
        let mut boards = Vec::with_capacity(data.boards.len());
        for board in data.boards {
            if board.rows.checked_mul(board.cols) != Some(board.data.len()) {
                return Err(wrong("a board does not have the size it says".to_owned()));
            }
            let board = Board::from_cells(board.rows, board.cols, board.data);
            if (board.corners()).any(|(.., corner)| corner as usize >= corners.len()) {
                return Err(wrong("a board has a corner that is not listed".to_owned()));
            }
            boards.push(board);
        }
        Ok(Self { corners, boards })
    }
}
