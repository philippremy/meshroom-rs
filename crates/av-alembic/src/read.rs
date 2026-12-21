//! Reading an archive into the model.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use crate::error::{Result, format};
use crate::model::*;
use crate::ogawa::Reader;

/// A cursor over the bytes of a header block.
struct Bytes<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        match self.data.get(self.pos..self.pos.saturating_add(n)) {
            Some(b) => {
                self.pos += n;
                Ok(b)
            }
            None => format("a header ends too early"),
        }
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }

    fn f64(&mut self) -> Result<f64> {
        Ok(f64::from_le_bytes(
            self.take(8)?.try_into().expect("8 bytes"),
        ))
    }

    /// A number in 1, 2 or 4 bytes, as the `hint` of a property header says.
    fn hinted(&mut self, hint: u32) -> Result<u32> {
        Ok(match hint {
            0 => u32::from(self.take(1)?[0]),
            1 => u32::from(u16::from_le_bytes(
                self.take(2)?.try_into().expect("2 bytes"),
            )),
            2 => self.u32()?,
            _ => return format("a header has a bad size hint"),
        })
    }

    fn done(&self) -> bool {
        self.pos >= self.data.len()
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

struct Context<'a> {
    ogawa: Reader<'a>,
    metadata: Vec<MetaData>,
    max_time_sampling: usize,
}

/// A property header: everything but the samples.
struct Header {
    name: String,
    metadata: MetaData,
    kind: u32,
    data_type: Option<DataType>,
    samples: u32,
    first_changed: u32,
    last_changed: u32,
    time_sampling: u32,
}

impl Context<'_> {
    fn property_headers(&self, data: &[u8]) -> Result<Vec<Header>> {
        let mut bytes = Bytes { data, pos: 0 };
        let mut headers = Vec::new();
        while !bytes.done() {
            let info = bytes.u32()?;
            let kind = info & 3;
            let hint = (info >> 2) & 3;
            let mut header = Header {
                name: String::new(),
                metadata: MetaData::new(),
                kind,
                data_type: None,
                samples: 0,
                first_changed: 0,
                last_changed: 0,
                time_sampling: 0,
            };
            if kind != 0 {
                let Some(pod) = Pod::from_code(((info >> 4) & 0xf) as u8) else {
                    return format("a property has an unknown type");
                };
                header.data_type = Some(DataType::new(pod, ((info >> 12) & 0xff) as u8));
                header.samples = bytes.hinted(hint)?;
                if info & 0x200 != 0 {
                    header.first_changed = bytes.hinted(hint)?;
                    header.last_changed = bytes.hinted(hint)?;
                } else if info & 0x800 != 0 {
                    header.first_changed = 0;
                    header.last_changed = 0;
                } else {
                    header.first_changed = 1;
                    header.last_changed = header.samples.saturating_sub(1);
                }
                if info & 0x100 != 0 {
                    header.time_sampling = bytes.hinted(hint)?;
                }
            }
            let name_size = bytes.hinted(hint)? as usize;
            header.name = text(bytes.take(name_size)?);
            let index = ((info >> 20) & 0xff) as usize;
            header.metadata = if index == 0xff {
                let size = bytes.hinted(hint)? as usize;
                MetaData::deserialize(&text(bytes.take(size)?))
            } else {
                match self.metadata.get(index) {
                    Some(m) => m.clone(),
                    None => return format("a property names metadata that does not exist"),
                }
            };
            headers.push(header);
        }
        Ok(headers)
    }

    fn object_headers(&self, data: &[u8]) -> Result<Vec<(String, MetaData)>> {
        if data.len() <= 32 {
            return Ok(Vec::new());
        }
        let mut bytes = Bytes {
            data: &data[..data.len() - 32],
            pos: 0,
        };
        let mut headers = Vec::new();
        while !bytes.done() {
            let size = bytes.u32()? as usize;
            if size == 0 {
                return format("an object has no name");
            }
            let name = text(bytes.take(size)?);
            let index = usize::from(bytes.take(1)?[0]);
            let metadata = if index == 0xff {
                let size = bytes.u32()? as usize;
                MetaData::deserialize(&text(bytes.take(size)?))
            } else {
                match self.metadata.get(index) {
                    Some(m) => m.clone(),
                    None => return format("an object names metadata that does not exist"),
                }
            };
            headers.push((name, metadata));
        }
        Ok(headers)
    }

    fn compound(&mut self, group: u64) -> Result<Vec<Property>> {
        let children = self.ogawa.group(group)?;
        let Some(&last) = children.last() else {
            return Ok(Vec::new());
        };
        if !Reader::is_data(last) {
            return Ok(Vec::new());
        }
        let headers = self.property_headers(self.ogawa.data(last)?)?;
        let mut properties = Vec::with_capacity(headers.len());
        for (i, header) in headers.into_iter().enumerate() {
            let Some(&child) = children.get(i) else {
                return format("a compound has fewer groups than headers");
            };
            properties.push(self.property(header, child)?);
        }
        Ok(properties)
    }

    fn property(&mut self, header: Header, child: u64) -> Result<Property> {
        let Some(data_type) = header.data_type else {
            return Ok(Property {
                body: Body::Compound(self.compound(child)?),
                name: header.name,
                metadata: header.metadata,
            });
        };
        self.max_time_sampling = self.max_time_sampling.max(header.time_sampling as usize);
        let array = header.kind == 2 || (header.kind == 3);
        let children = self.ogawa.group(child)?;
        let stride = if array { 2 } else { 1 };
        // Where sample `i` is: those before the first change are sample 0, those after the last
        // change are the last one written.
        let slot = |i: u32| -> usize {
            if i < header.first_changed || (header.first_changed == 0 && header.last_changed == 0) {
                0
            } else if i >= header.last_changed {
                (header.last_changed - header.first_changed + 1) as usize
            } else {
                (i - header.first_changed + 1) as usize
            }
        };
        let mut cache: HashMap<usize, Arc<Sample>> = HashMap::new();
        let mut samples = Vec::with_capacity(header.samples as usize);
        for i in 0..header.samples {
            let slot = slot(i);
            if let Some(sample) = cache.get(&slot) {
                samples.push(sample.clone());
                continue;
            }
            let Some(&data) = children.get(slot * stride) else {
                return format(format!("property '{}' lacks sample {i}", header.name));
            };
            let bytes = self.ogawa.data(data)?;
            let payload = bytes.get(16..).unwrap_or(&[]).to_vec();
            let mut dims = Vec::new();
            if array && let Some(&dims_child) = children.get(slot * stride + 1) {
                let raw = self.ogawa.data(dims_child)?;
                dims = raw
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|&c| u64::from_le_bytes(c))
                    .collect();
            }
            let sample = Arc::new(Sample {
                data: payload,
                dims,
            });
            cache.insert(slot, sample.clone());
            samples.push(sample);
        }
        let body = if array {
            Body::Array {
                data_type,
                time_sampling: header.time_sampling,
                samples,
            }
        } else {
            Body::Scalar {
                data_type,
                time_sampling: header.time_sampling,
                samples,
            }
        };
        Ok(Property {
            name: header.name,
            metadata: header.metadata,
            body,
        })
    }

    fn object(&mut self, name: String, metadata: MetaData, group: u64) -> Result<Object> {
        let children = self.ogawa.group(group)?;
        let mut object = Object::new(&name, metadata);
        if children.is_empty() {
            return Ok(object);
        }
        if !Reader::is_data(children[0]) {
            object.properties = self.compound(children[0])?;
        }
        let last = children[children.len() - 1];
        if children.len() > 1 && Reader::is_data(last) {
            let headers = self.object_headers(self.ogawa.data(last)?)?;
            for (i, (name, metadata)) in headers.into_iter().enumerate() {
                let Some(&child) = children.get(i + 1) else {
                    return format("an object has fewer groups than headers");
                };
                object.children.push(self.object(name, metadata, child)?);
            }
        }
        Ok(object)
    }
}

fn time_samplings(data: &[u8]) -> Result<Vec<TimeSampling>> {
    let mut bytes = Bytes { data, pos: 0 };
    let mut out = Vec::new();
    while !bytes.done() {
        let _max_samples = bytes.u32()?;
        let period = bytes.f64()?;
        let count = bytes.u32()? as usize;
        if count < 1 || count > data.len() / 8 {
            return format("a time sampling has no times");
        }
        let times = (0..count)
            .map(|_| bytes.f64())
            .collect::<Result<Vec<_>>>()?;
        out.push(TimeSampling {
            time_per_cycle: (period != TimeSampling::ACYCLIC).then_some(period),
            times,
        });
    }
    Ok(out)
}

fn indexed_metadata(data: &[u8]) -> Result<Vec<MetaData>> {
    // Index 0 is the empty metadata.
    let mut out = vec![MetaData::new()];
    let mut bytes = Bytes { data, pos: 0 };
    while !bytes.done() {
        let size = usize::from(bytes.take(1)?[0]);
        out.push(MetaData::deserialize(&text(bytes.take(size)?)));
    }
    Ok(out)
}

/// Reads an archive from the bytes of a file.
pub fn read_bytes(bytes: &[u8]) -> Result<Archive> {
    let ogawa = Reader::new(bytes)?;
    let root = ogawa.group(ogawa.root()?)?;
    let valid = root.len() > 5
        && Reader::is_data(root[0])
        && Reader::is_data(root[1])
        && !Reader::is_data(root[2])
        && Reader::is_data(root[3])
        && Reader::is_data(root[4])
        && Reader::is_data(root[5]);
    if !valid {
        return format("the root group has not the layout of an Alembic archive");
    }
    let version = ogawa.data(root[0])?;
    if version.len() != 4 || i32::from_le_bytes(version.try_into().expect("4 bytes")) != 0 {
        return format("the archive has an unsupported Ogawa version");
    }
    let library = ogawa.data(root[1])?;
    if library.len() != 4 || i32::from_le_bytes(library.try_into().expect("4 bytes")) < 9999 {
        return format("the archive was written by an unsupported Alembic version");
    }
    let mut time_samplings = time_samplings(ogawa.data(root[4])?)?;
    if time_samplings.is_empty() {
        time_samplings.push(TimeSampling::identity());
    }
    let metadata = indexed_metadata(ogawa.data(root[5])?)?;
    let archive_metadata = MetaData::deserialize(&text(ogawa.data(root[3])?));
    let mut context = Context {
        ogawa,
        metadata,
        max_time_sampling: 0,
    };
    let top = context.object("ABC".into(), archive_metadata.clone(), root[2])?;
    if context.max_time_sampling >= time_samplings.len() {
        return format("a property names a time sampling that does not exist");
    }
    Ok(Archive {
        metadata: archive_metadata,
        time_samplings,
        top,
    })
}

/// Reads the archive in a file.
pub fn read(path: &Path) -> Result<Archive> {
    read_bytes(&std::fs::read(path)?)
}
