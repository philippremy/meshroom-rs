//! Ogawa, the container of Alembic's archives: a tree of groups and data blobs in one file.
//!
//! ```text
//! "Ogawa"  0xff (set once the file is complete)  u16 version  u64 position of the root group
//! group: u64 child count, then u64 for each child
//! data:  u64 size, then the bytes
//! ```
//! A child is the position of its group, or the position of its data with the top bit set. A
//! group at position 0 is empty, and data at position 0 (`EMPTY_DATA`) has no bytes.

use std::io::{Seek, SeekFrom, Write};

use crate::error::{Error, Result, format};

const DATA_FLAG: u64 = 1 << 63;
pub const EMPTY_DATA: u64 = DATA_FLAG;
pub const EMPTY_GROUP: u64 = 0;
const HEADER: [u8; 16] = [
    b'O', b'g', b'a', b'w', b'a', 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0,
];

/// A file read into memory.
pub struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Self> {
        if bytes.len() < 16 || &bytes[..5] != b"Ogawa" {
            return format("it is not an Ogawa file (HDF5 archives are not read)");
        }
        if bytes[5] != 0xff {
            return format("the file was not closed cleanly when it was written");
        }
        Ok(Self { bytes })
    }

    fn u64_at(&self, pos: u64) -> Result<u64> {
        let pos = usize::try_from(pos).or_else(|_| format("a position is beyond the file"))?;
        match self.bytes.get(pos..pos + 8) {
            Some(b) => Ok(u64::from_le_bytes(b.try_into().expect("8 bytes"))),
            None => format("a position is beyond the file"),
        }
    }

    /// The position of the root group.
    pub fn root(&self) -> Result<u64> {
        self.u64_at(8)
    }

    /// The children of the group at `pos`.
    pub fn group(&self, pos: u64) -> Result<Vec<u64>> {
        if pos == EMPTY_GROUP {
            return Ok(Vec::new());
        }
        let count = self.u64_at(pos)?;
        if count == 0 || count > self.bytes.len() as u64 / 8 {
            return Ok(Vec::new());
        }
        (0..count).map(|i| self.u64_at(pos + 8 + 8 * i)).collect()
    }

    pub fn is_data(child: u64) -> bool {
        child & DATA_FLAG != 0
    }

    /// The bytes of a data child.
    pub fn data(&self, child: u64) -> Result<&'a [u8]> {
        let pos = child & !DATA_FLAG;
        if pos == 0 {
            return Ok(&[]);
        }
        let size = self.u64_at(pos)?;
        let start = pos as usize + 8;
        match start
            .checked_add(usize::try_from(size).unwrap_or(usize::MAX))
            .and_then(|end| self.bytes.get(start..end))
        {
            Some(data) => Ok(data),
            None => format("a data block ends beyond the file"),
        }
    }
}

/// Writes a file bottom-up: each blob is written once its children have positions.
pub struct Writer<W: Write + Seek> {
    out: W,
    pos: u64,
}

impl<W: Write + Seek> Writer<W> {
    pub fn new(mut out: W) -> Result<Self> {
        out.write_all(&HEADER)?;
        Ok(Self { out, pos: 16 })
    }

    /// Writes data from `parts` as one block, and gives its child value.
    pub fn data(&mut self, parts: &[&[u8]]) -> Result<u64> {
        let size: u64 = parts.iter().map(|p| p.len() as u64).sum();
        if size == 0 {
            return Ok(EMPTY_DATA);
        }
        let pos = self.pos;
        self.out.write_all(&size.to_le_bytes())?;
        for part in parts {
            self.out.write_all(part)?;
        }
        self.pos += 8 + size;
        Ok(pos | DATA_FLAG)
    }

    /// Writes a group of `children`, and gives its child value.
    pub fn group(&mut self, children: &[u64]) -> Result<u64> {
        if children.is_empty() {
            return Ok(EMPTY_GROUP);
        }
        let pos = self.pos;
        self.out.write_all(&(children.len() as u64).to_le_bytes())?;
        for child in children {
            self.out.write_all(&child.to_le_bytes())?;
        }
        self.pos += 8 + 8 * children.len() as u64;
        Ok(pos)
    }

    /// Makes `root` the root group and marks the file complete.
    pub fn finish(mut self, root: u64) -> Result<W> {
        if root == EMPTY_GROUP {
            return Err(Error::Unsupported("the root group is empty".into()));
        }
        self.out.seek(SeekFrom::Start(8))?;
        self.out.write_all(&root.to_le_bytes())?;
        self.out.seek(SeekFrom::Start(5))?;
        self.out.write_all(&[0xff])?;
        self.out.flush()?;
        Ok(self.out)
    }
}
