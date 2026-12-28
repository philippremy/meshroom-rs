//! For systems without a decoder so far.

use std::path::Path;

use crate::{Frame, Info};

const REASON: &str = "videos can only be read on macOS and Windows so far";

#[derive(Clone, Debug)]
pub enum Source {}

impl Source {
    pub fn open(_: &Path) -> Result<(Self, Info), String> {
        Err(REASON.into())
    }

    pub fn decode(&self, _: &Path, _: usize) -> Result<Decoder, String> {
        match *self {}
    }
}

pub enum Decoder {}

impl Decoder {
    pub fn read(&mut self, _: &Source, _: usize, _: bool) -> Result<Option<Frame>, String> {
        match *self {}
    }
}
