//! EXR images of four channels that are read and written a few rows at a time, for those that
//! are too large to be held in memory.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread::JoinHandle;

use exr::block::chunk::Chunk;
use exr::block::writer::ChunksWriter;
use exr::block::{BlockIndex, UncompressedBlock};
use exr::image::write::layers::WritableLayers;
use exr::math::Vec2;
use exr::meta::MetaData;
use exr::meta::attribute::SampleType;
use exr::prelude::{Compression, FlatSamples, Image, f16};
use rayon::prelude::*;

use crate::write::{layer, temporary};
use crate::{Attribute, Error, Storage};

/// How the rows of a file are compressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Packing {
    None,
    Rle,
    /// Sixteen rows together.
    #[default]
    Zip,
    /// Each row on its own, which can be read back faster in part.
    Zips,
    Piz,
    Pxr24,
    B44,
    B44a,
    /// Lossy, by a level: 0 is the usual one, 45, and higher ones lose more.
    Dwaa(u32),
    /// The same for more rows together.
    Dwab(u32),
}

impl Packing {
    pub(crate) fn compression(self) -> Compression {
        let level = |level: u32| (level > 0).then_some(level as f32);
        match self {
            Self::None => Compression::Uncompressed,
            Self::Rle => Compression::RLE,
            Self::Zip => Compression::ZIP16,
            Self::Zips => Compression::ZIP1,
            Self::Piz => Compression::PIZ,
            Self::Pxr24 => Compression::PXR24,
            Self::B44 => Compression::B44,
            Self::B44a => Compression::B44A,
            Self::Dwaa(n) => Compression::DWAA(level(n)),
            Self::Dwab(n) => Compression::DWAB(level(n)),
        }
    }
}

type Rows = Vec<[f32; 4]>;

/// Writes an image of red, green, blue and alpha from the top down. A thread of its own
/// compresses and writes, so that several files can be written side by side.
pub struct StripWriter {
    path: PathBuf,
    width: usize,
    /// How many rows are still to come.
    missing: usize,
    sender: Option<SyncSender<Rows>>,
    thread: Option<JoinHandle<exr::error::UnitResult>>,
}

impl StripWriter {
    pub fn create(
        path: &Path,
        (width, height): (usize, usize),
        storage: Storage,
        packing: Packing,
        attributes: &BTreeMap<String, Attribute>,
    ) -> Self {
        // One strip waits while another is written.
        let (sender, receiver) = sync_channel(1);
        let samples = || match storage {
            Storage::Float => FlatSamples::F32(Vec::new()),
            Storage::Half => FlatSamples::F16(Vec::new()),
        };
        let channels = ["R", "G", "B", "A"].map(|name| (name, samples()));
        let compression = packing.compression();
        let size = (width, height);
        let layer = layer(size, channels.into(), attributes, None, compression);
        let image = Image::from_layer(layer);
        let headers = image.layer_data.infer_headers(&image.attributes);
        let target = temporary(path);
        let thread = std::thread::spawn(move || {
            exr::block::write(
                BufWriter::new(File::create(target)?),
                headers,
                true,
                |meta, writer| {
                    let lines = compression.scan_lines_per_block();
                    write_all(&meta, writer, size, lines, storage, &receiver)
                },
            )
        });
        Self {
            path: path.to_owned(),
            width,
            missing: height,
            sender: Some(sender),
            thread: Some(thread),
        }
    }

    /// Adds rows below those written so far. Those past the end of the image are dropped.
    pub fn write(&mut self, mut rows: Rows) -> Result<(), Error> {
        assert_eq!(rows.len() % self.width.max(1), 0);
        rows.truncate(self.missing * self.width);
        self.missing -= rows.len() / self.width.max(1);
        let sent = (self.sender.as_ref()).is_some_and(|s| rows.is_empty() || s.send(rows).is_ok());
        // If not, the thread has stopped for a reason.
        if sent { Ok(()) } else { self.close() }
    }

    /// Completes the file, which takes its name only now.
    pub fn finish(mut self) -> Result<(), Error> {
        self.close()
    }

    fn close(&mut self) -> Result<(), Error> {
        self.sender = None;
        let unfinished = temporary(&self.path);
        let written = match self.thread.take().map(JoinHandle::join) {
            Some(Ok(result)) => result,
            _ => Err(invalid("the writer has failed")),
        };
        written
            .and_then(|()| Ok(fs::rename(&unfinished, &self.path)?))
            .map_err(|source| {
                let _ = fs::remove_file(&unfinished);
                Error::Write {
                    path: self.path.clone(),
                    source,
                }
            })
    }
}

fn invalid(what: &'static str) -> exr::error::Error {
    exr::error::Error::Invalid(what.into())
}

fn write_all(
    meta: &MetaData,
    writer: &mut impl ChunksWriter,
    (width, height): (usize, usize),
    lines: usize,
    storage: Storage,
    receiver: &Receiver<Rows>,
) -> exr::error::UnitResult {
    let mut waiting: Rows = Vec::new();
    let mut top = 0;
    while top < height {
        match receiver.recv() {
            Ok(rows) => waiting.extend(rows),
            Err(_) => return Err(invalid("rows are missing")),
        }
        let held = top + waiting.len() / width;
        // Blocks are as many rows, but for the last.
        let end = if held >= height {
            height
        } else {
            held / lines * lines
        };
        let starts: Vec<usize> = (top..end).step_by(lines).collect();
        let chunks: Vec<Chunk> = starts
            .par_iter()
            .map(|&first| {
                let rows = lines.min(height - first);
                let pixels = &waiting[(first - top) * width..][..rows * width];
                UncompressedBlock {
                    index: BlockIndex {
                        layer: 0,
                        pixel_position: Vec2(0, first),
                        pixel_size: Vec2(width, rows),
                        level: Vec2(0, 0),
                    },
                    data: bytes(pixels, width, storage),
                }
                .compress_to_chunk(&meta.headers)
            })
            .collect::<exr::error::Result<_>>()?;
        for (first, chunk) in starts.iter().zip(chunks) {
            writer.write_chunk(first / lines, chunk)?;
        }
        waiting.drain(..(end - top) * width);
        top = end;
    }
    Ok(())
}

/// The samples as a block holds them: in each row those of alpha, blue, green and red.
fn bytes(pixels: &[[f32; 4]], width: usize, storage: Storage) -> Vec<u8> {
    let mut data = Vec::new();
    for row in pixels.chunks(width) {
        for k in [3, 2, 1, 0] {
            match storage {
                Storage::Float => data.extend(row.iter().flat_map(|p| p[k].to_ne_bytes())),
                Storage::Half => {
                    data.extend(row.iter().flat_map(|p| f16::from_f32(p[k]).to_ne_bytes()));
                }
            }
        }
    }
    data
}

/// Reads rows of an image of red, green, blue and, if it has one, alpha, as they are stored.
pub struct StripReader {
    path: PathBuf,
    pub width: usize,
    pub height: usize,
    /// Of each channel of the file, what of a pixel it is and how it is stored.
    channels: Vec<(Option<usize>, SampleType)>,
    opaque: bool,
}

impl StripReader {
    pub fn open(path: &Path) -> Result<Self, Error> {
        let meta = MetaData::read_from_file(path, false).map_err(|source| Error::Exr {
            path: path.to_owned(),
            source,
        })?;
        let unsupported = || Error::Channels(path.to_owned());
        let header = meta.headers.first().ok_or_else(unsupported)?;
        let mut channels = Vec::new();
        for channel in &header.channels.list {
            if channel.sampling != Vec2(1, 1) {
                return Err(unsupported());
            }
            let name = channel.name.to_string();
            let place = ["R", "G", "B", "A"].iter().position(|&n| n == name);
            channels.push((place, channel.sample_type));
        }
        let has = |place| channels.iter().any(|c| c.0 == Some(place));
        if header.deep || !(has(0) && has(1) && has(2)) {
            return Err(unsupported());
        }
        Ok(Self {
            path: path.to_owned(),
            width: header.layer_size.width(),
            height: header.layer_size.height(),
            opaque: !has(3),
            channels,
        })
    }

    pub fn read(&self, rows: Range<usize>) -> Result<Rows, Error> {
        self.read_rows(rows).map_err(|source| Error::Exr {
            path: self.path.clone(),
            source,
        })
    }

    fn read_rows(&self, rows: Range<usize>) -> exr::error::Result<Rows> {
        let alpha = if self.opaque { 1.0 } else { 0.0 };
        let mut pixels = vec![[0.0, 0.0, 0.0, alpha]; rows.len() * self.width];
        let reader = exr::block::read(BufReader::new(File::open(&self.path)?), false)?;
        let mut chunks = reader.filter_chunks(false, |_, _, block| {
            let top = block.pixel_position.y();
            block.layer == 0
                && block.level == Vec2(0, 0)
                && top < rows.end
                && top + block.pixel_size.y() > rows.start
        })?;
        use exr::block::reader::ChunksReader;
        let meta = chunks.meta_data().clone();
        let chunks: Vec<Chunk> = chunks.by_ref().collect::<exr::error::Result<_>>()?;
        let blocks: Vec<UncompressedBlock> = chunks
            .into_par_iter()
            .map(|chunk| UncompressedBlock::decompress_chunk(chunk, &meta, false))
            .collect::<exr::error::Result<_>>()?;
        for block in &blocks {
            for line in block.lines(&meta.headers[0].channels) {
                let at = line.location;
                let (Some(place), kind) = self.channels[at.channel] else {
                    continue;
                };
                if !rows.contains(&at.position.y()) {
                    continue;
                }
                let first = (at.position.y() - rows.start) * self.width + at.position.x();
                let target = pixels[first..first + at.sample_count].iter_mut();
                match kind {
                    SampleType::F16 => {
                        for (pixel, value) in target.zip(line.read_samples::<f16>()) {
                            pixel[place] = value?.to_f32();
                        }
                    }
                    SampleType::F32 => {
                        for (pixel, value) in target.zip(line.read_samples::<f32>()) {
                            pixel[place] = value?;
                        }
                    }
                    SampleType::U32 => {
                        for (pixel, value) in target.zip(line.read_samples::<u32>()) {
                            pixel[place] = value? as f32 / u32::MAX as f32;
                        }
                    }
                }
            }
        }
        Ok(pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read_exr_labels, read_linear, read_spec, write_exr_labels};

    fn folder(name: &str) -> PathBuf {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp")
            .join(name);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn rows_are_written_and_read_in_strips() {
        let folder = folder("test-strips");
        let (width, height) = (37, 70);
        let pixels: Rows = (0..width * height)
            .map(|k| [k as f32, 0.5, -(k as f32), (k % 2) as f32])
            .collect();
        let attributes = BTreeMap::from([("AliceVision:offsetX".to_owned(), Attribute::Int(-3))]);
        for packing in [Packing::None, Packing::Zip, Packing::Zips, Packing::Piz] {
            let path = folder.join("strips.exr");
            let size = (width, height);
            let mut writer = StripWriter::create(&path, size, Storage::Float, packing, &attributes);
            for strip in pixels.chunks(9 * width) {
                writer.write(strip.to_vec()).unwrap();
            }
            // Past the end.
            writer.write(vec![[7.0; 4]; width]).unwrap();
            writer.finish().unwrap();

            let whole = read_linear(&path).unwrap();
            assert_eq!(whole.pixels, pixels.as_flattened(), "{packing:?}");
            assert_eq!(
                read_spec(&path).unwrap().metadata["AliceVision:offsetX"],
                "-3"
            );
            let reader = StripReader::open(&path).unwrap();
            assert_eq!((reader.width, reader.height), size);
            assert!(reader.read(10..45).unwrap() == pixels[10 * width..45 * width]);
        }
        // One that lacks rows leaves no file behind.
        let path = folder.join("short.exr");
        let size = (width, height);
        let writer = StripWriter::create(&path, size, Storage::Half, Packing::Zip, &attributes);
        assert!(writer.finish().is_err());
        assert!(!path.exists() && !temporary(&path).exists());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn labels_keep_every_number() {
        let folder = folder("test-labels");
        let path = folder.join("labels.exr");
        let labels = vec![0, 1, u32::MAX, 16_777_217, 5, 6];
        write_exr_labels(&path, (3, 2), labels.clone()).unwrap();
        assert_eq!(read_exr_labels(&path).unwrap(), (3, 2, labels));
        fs::remove_dir_all(&folder).unwrap();
    }
}
