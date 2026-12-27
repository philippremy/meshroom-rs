//! Writing the model as an archive, laid out as `AbcCoreOgawa` does.

use std::collections::HashMap;
use std::io::{Seek, Write};
use std::path::Path;

use crate::error::{Error, Result};
use crate::model::*;
use crate::murmur::murmur3_x64_128;
use crate::ogawa::{EMPTY_DATA, Writer};

/// The Alembic release the files claim to come from, as `major * 10000 + minor * 100 + patch`.
const LIBRARY_VERSION: i32 = 10_800;

/// The 1-, 2- or 4-byte size that holds the largest of the numbers a header writes.
fn hint(largest: usize) -> u32 {
    match largest {
        0..=255 => 0,
        256..=65535 => 1,
        _ => 2,
    }
}

fn push_hinted(out: &mut Vec<u8>, value: u32, hint: u32) {
    let bytes = value.to_le_bytes();
    out.extend_from_slice(&bytes[..[1, 2, 4][hint as usize]]);
}

/// The metadata strings of an archive that have an index, which a header writes in one byte.
#[derive(Default)]
struct MetaDataMap {
    map: HashMap<String, usize>,
    list: Vec<String>,
}

impl MetaDataMap {
    /// 0 for no metadata, 255 for metadata that is written out in full.
    fn index(&mut self, text: &str) -> u32 {
        if text.is_empty() {
            return 0;
        }
        if text.len() < 256 {
            if let Some(&i) = self.map.get(text) {
                return i as u32 + 1;
            }
            if self.list.len() < 254 {
                self.map.insert(text.to_string(), self.list.len());
                self.list.push(text.to_string());
                return self.list.len() as u32;
            }
        }
        255
    }

    fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for text in &self.list {
            out.push(text.len() as u8);
            out.extend_from_slice(text.as_bytes());
        }
        out
    }
}

struct Archiver<W: Write + Seek> {
    out: Writer<W>,
    metadata: MetaDataMap,
    /// Data already written, by digest and size: equal samples are stored once.
    written: HashMap<([u8; 16], usize), u64>,
    /// The most samples written for each time sampling.
    max_samples: Vec<u32>,
    time_samplings: usize,
}

/// A sample ready to be written.
struct Prepared {
    key: ([u8; 16], usize),
    dims: Vec<u64>,
}

impl<W: Write + Seek> Archiver<W> {
    fn sample_data(&mut self, sample: &Sample, digest: [u8; 16]) -> Result<u64> {
        if sample.data.is_empty() {
            return Ok(EMPTY_DATA);
        }
        let key = (digest, sample.data.len());
        if let Some(&child) = self.written.get(&key) {
            return Ok(child);
        }
        let child = self.out.data(&[&digest, &sample.data])?;
        self.written.insert(key, child);
        Ok(child)
    }

    fn dimensions(&mut self, dims: &[u64], pod: Pod) -> Result<u64> {
        if !matches!(pod, Pod::String | Pod::WString) && dims.len() <= 1 {
            return Ok(EMPTY_DATA);
        }
        let bytes: Vec<u8> = dims.iter().flat_map(|d| d.to_le_bytes()).collect();
        self.out.data(&[&bytes])
    }

    fn property(&mut self, property: &Property, header: &mut Vec<u8>) -> Result<u64> {
        let (data_type, time_sampling, samples, array) = match &property.body {
            Body::Compound(children) => {
                let group = self.compound(children)?;
                self.write_header(header, property, None, 0, 0, 0, 0, 0, false, false)?;
                return Ok(group);
            }
            Body::Scalar {
                data_type,
                time_sampling,
                samples,
            } => (*data_type, *time_sampling, samples, false),
            Body::Array {
                data_type,
                time_sampling,
                samples,
            } => (*data_type, *time_sampling, samples, true),
        };
        if time_sampling as usize >= self.time_samplings {
            return Err(Error::Unsupported(format!(
                "property '{}' names a time sampling that does not exist",
                property.name
            )));
        }
        if matches!(data_type.pod, Pod::WString) {
            return Err(Error::Unsupported("wide strings".into()));
        }
        if data_type.extent == 0 {
            return Err(Error::Unsupported(format!(
                "property '{}' has an extent of 0",
                property.name
            )));
        }
        let prepared: Vec<Prepared> = samples
            .iter()
            .map(|s| {
                let mut dims = s.dims.clone();
                if dims.is_empty() && array {
                    dims = vec![match data_type.pod {
                        Pod::String => s.data.iter().filter(|&&b| b == 0).count() as u64,
                        _ => (s.data.len() / data_type.bytes().max(1)) as u64,
                    }];
                }
                Prepared {
                    key: (murmur3_x64_128(&s.data), s.data.len()),
                    dims,
                }
            })
            .collect();

        // The children of the group are the samples, but only up to the last change: a sample
        // equal to its predecessor is not stored, and the header says where the changes are.
        let mut children = Vec::new();
        let (mut first, mut last) = (0u32, 0u32);
        let mut scalar_like = true;
        let mut homogeneous = true;
        let mut previous: Option<usize> = None;
        let mut previous_points = 0u64;
        for (i, sample) in samples.iter().enumerate() {
            let same = previous.is_some_and(|p| prepared[p].key == prepared[i].key);
            if i == 0 || !same {
                if first != 0 {
                    let p = previous.expect("a sample was written");
                    for _ in last + 1..i as u32 {
                        children.push(self.sample_data(&samples[p], prepared[p].key.0)?);
                        if array {
                            children.push(self.dimensions(&prepared[p].dims, data_type.pod)?);
                        }
                    }
                }
                children.push(self.sample_data(sample, prepared[i].key.0)?);
                if array {
                    children.push(self.dimensions(&prepared[i].dims, data_type.pod)?);
                    let points: u64 = prepared[i].dims.iter().product();
                    if points != 1 {
                        scalar_like = false;
                    }
                    if i != 0 && points != previous_points {
                        homogeneous = false;
                    }
                    previous_points = points;
                }
                if first == 0 {
                    first = i as u32;
                }
                last = i as u32;
                previous = Some(i);
            }
        }
        let count = samples.len() as u32;
        let stored = if last == 0 && count > 0 { 1 } else { count };
        let slot = &mut self.max_samples[time_sampling as usize];
        *slot = (*slot).max(stored);
        self.write_header(
            header,
            property,
            Some((data_type, array)),
            time_sampling,
            count,
            first,
            last,
            0,
            scalar_like || !array,
            homogeneous,
        )?;
        self.out.group(&children)
    }

    #[allow(clippy::too_many_arguments)]
    fn write_header(
        &mut self,
        out: &mut Vec<u8>,
        property: &Property,
        typed: Option<(DataType, bool)>,
        time_sampling: u32,
        samples: u32,
        first: u32,
        last: u32,
        _reserved: u32,
        scalar_like: bool,
        homogeneous: bool,
    ) -> Result<()> {
        let metadata = property.metadata.serialize();
        let name = property.name.as_bytes();
        let largest = metadata
            .len()
            .max(name.len())
            .max(samples as usize)
            .max(time_sampling as usize);
        let size_hint = hint(largest);
        let metadata_index = self.metadata.index(&metadata);
        let mut info = ((size_hint << 2) & 0xc) | ((metadata_index << 20) & 0x0ff0_0000);
        let Some((data_type, array)) = typed else {
            out.extend_from_slice(&info.to_le_bytes());
            return self.finish_header(out, name, &metadata, metadata_index, size_hint);
        };
        info |= if array { 2 } else { 1 };
        if array && scalar_like {
            info |= 1;
        }
        info |= (data_type.pod as u32) << 4;
        if time_sampling != 0 {
            info |= 0x100;
        }
        let mut explicit = false;
        if first == 0 && last == 0 {
            info |= 0x800;
        } else if first != 1 || last != samples - 1 {
            info |= 0x200;
            explicit = true;
        }
        info |= u32::from(data_type.extent) << 12;
        if homogeneous {
            info |= 0x400;
        }
        out.extend_from_slice(&info.to_le_bytes());
        push_hinted(out, samples, size_hint);
        if explicit {
            push_hinted(out, first, size_hint);
            push_hinted(out, last, size_hint);
        }
        if time_sampling != 0 {
            push_hinted(out, time_sampling, size_hint);
        }
        self.finish_header(out, name, &metadata, metadata_index, size_hint)
    }

    fn finish_header(
        &mut self,
        out: &mut Vec<u8>,
        name: &[u8],
        metadata: &str,
        metadata_index: u32,
        size_hint: u32,
    ) -> Result<()> {
        push_hinted(out, name.len() as u32, size_hint);
        out.extend_from_slice(name);
        if metadata_index == 0xff {
            push_hinted(out, metadata.len() as u32, size_hint);
            out.extend_from_slice(metadata.as_bytes());
        }
        Ok(())
    }

    fn compound(&mut self, properties: &[Property]) -> Result<u64> {
        let mut seen = std::collections::HashSet::new();
        let mut children = Vec::with_capacity(properties.len() + 1);
        let mut headers = Vec::new();
        for property in properties {
            if property.name.is_empty() || property.name.contains('/') {
                return Err(Error::Unsupported(format!(
                    "'{}' is not a property name",
                    property.name
                )));
            }
            if !seen.insert(property.name.as_str()) {
                return Err(Error::Unsupported(format!(
                    "two properties are named '{}'",
                    property.name
                )));
            }
            children.push(self.property(property, &mut headers)?);
        }
        if !headers.is_empty() {
            children.push(self.out.data(&[&headers])?);
        }
        self.out.group(&children)
    }

    fn object(&mut self, object: &Object) -> Result<u64> {
        let mut children = vec![self.compound(&object.properties)?];
        let mut headers = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for child in &object.children {
            if child.name.is_empty() || child.name.contains('/') {
                return Err(Error::Unsupported(format!(
                    "'{}' is not an object name",
                    child.name
                )));
            }
            if !seen.insert(child.name.as_str()) {
                return Err(Error::Unsupported(format!(
                    "two objects are named '{}'",
                    child.name
                )));
            }
            children.push(self.object(child)?);
            let metadata = child.metadata.serialize();
            let index = self.metadata.index(&metadata);
            push_hinted(&mut headers, child.name.len() as u32, 2);
            headers.extend_from_slice(child.name.as_bytes());
            headers.push(index as u8);
            if index == 0xff {
                push_hinted(&mut headers, metadata.len() as u32, 2);
                headers.extend_from_slice(metadata.as_bytes());
            }
        }
        // The hashes of the contents are not computed: no reader checks them.
        headers.extend_from_slice(&[0u8; 32]);
        children.push(self.out.data(&[&headers])?);
        self.out.group(&children)
    }
}

/// Writes an archive to `out`.
pub fn write_to<W: Write + Seek>(archive: &Archive, out: W) -> Result<W> {
    let mut archiver = Archiver {
        out: Writer::new(out)?,
        metadata: MetaDataMap::default(),
        written: HashMap::new(),
        max_samples: vec![0; archive.time_samplings.len()],
        time_samplings: archive.time_samplings.len(),
    };
    let top = archiver.object(&archive.top)?;

    let version = archiver.out.data(&[&0i32.to_le_bytes()])?;
    let library = archiver.out.data(&[&LIBRARY_VERSION.to_le_bytes()])?;
    let metadata = archiver
        .out
        .data(&[archive.metadata.serialize().as_bytes()])?;
    let mut samplings = Vec::new();
    for (i, sampling) in archive.time_samplings.iter().enumerate() {
        samplings.extend_from_slice(&archiver.max_samples[i].to_le_bytes());
        samplings.extend_from_slice(
            &sampling
                .time_per_cycle
                .unwrap_or(TimeSampling::ACYCLIC)
                .to_le_bytes(),
        );
        samplings.extend_from_slice(&(sampling.times.len() as u32).to_le_bytes());
        for time in &sampling.times {
            samplings.extend_from_slice(&time.to_le_bytes());
        }
    }
    let samplings = archiver.out.data(&[&samplings])?;
    let metadata_map = archiver.out.data(&[&archiver.metadata.bytes()])?;
    let root = archiver
        .out
        .group(&[version, library, top, metadata, samplings, metadata_map])?;
    archiver.out.finish(root)
}

/// Writes an archive to a file.
pub fn write(archive: &Archive, path: &Path) -> Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    write_to(archive, file)?
        .into_inner()
        .map_err(|e| e.into_error())?;
    Ok(())
}

/// Writes an archive to memory.
pub fn write_bytes(archive: &Archive) -> Result<Vec<u8>> {
    Ok(write_to(archive, std::io::Cursor::new(Vec::new()))?.into_inner())
}
