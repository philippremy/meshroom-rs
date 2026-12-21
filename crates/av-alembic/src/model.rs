//! The contents of an archive: objects, properties and their samples.
//!
//! This is Alembic's own model (`AbcCoreAbstract`) held in memory. Reading an archive fills it
//! and writing walks it, so an archive is a plain tree that can be built, changed and compared.

use std::collections::BTreeMap;
use std::sync::Arc;

/// A property's or object's metadata: `key=value` pairs, sorted by key as Alembic writes them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MetaData(BTreeMap<String, String>);

impl MetaData {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, key: &str, value: &str) -> Self {
        self.set(key, value);
        self
    }

    pub fn set(&mut self, key: &str, value: &str) {
        if value.is_empty() {
            self.0.remove(key);
        } else {
            self.0.insert(key.to_string(), value.to_string());
        }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `a=b;c=d`, entries without a value left out.
    pub fn serialize(&self) -> String {
        self.0
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(";")
    }

    /// The first of two equal keys wins, and a malformed pair ends the parsing, as Alembic does.
    pub fn deserialize(text: &str) -> Self {
        let mut map = BTreeMap::new();
        let mut rest = text;
        loop {
            let pair = rest.find(';');
            let assign = rest.find('=');
            let Some(assign) = assign else { break };
            if pair.is_some_and(|p| assign > p) {
                break;
            }
            let end = pair.unwrap_or(rest.len());
            map.entry(rest[..assign].to_string())
                .or_insert_with(|| rest[assign + 1..end].to_string());
            match pair {
                Some(p) => rest = &rest[p + 1..],
                None => break,
            }
        }
        Self(map)
    }
}

/// The type of one element of a property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Pod {
    Bool = 0,
    U8 = 1,
    I8 = 2,
    U16 = 3,
    I16 = 4,
    U32 = 5,
    I32 = 6,
    U64 = 7,
    I64 = 8,
    F16 = 9,
    F32 = 10,
    F64 = 11,
    String = 12,
    WString = 13,
}

impl Pod {
    pub fn from_code(code: u8) -> Option<Self> {
        use Pod::*;
        Some(match code {
            0 => Bool,
            1 => U8,
            2 => I8,
            3 => U16,
            4 => I16,
            5 => U32,
            6 => I32,
            7 => U64,
            8 => I64,
            9 => F16,
            10 => F32,
            11 => F64,
            12 => String,
            13 => WString,
            _ => return None,
        })
    }

    /// The bytes of one element in a file; for strings, none (they have no fixed size).
    pub fn size(self) -> usize {
        use Pod::*;
        match self {
            Bool | U8 | I8 => 1,
            U16 | I16 | F16 => 2,
            U32 | I32 | F32 => 4,
            U64 | I64 | F64 => 8,
            String | WString => 0,
        }
    }
}

/// The type of a property: what its elements are and how many make up one value (3 for a point).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataType {
    pub pod: Pod,
    pub extent: u8,
}

impl DataType {
    pub const fn new(pod: Pod, extent: u8) -> Self {
        Self { pod, extent }
    }

    /// The bytes of one value.
    pub fn bytes(self) -> usize {
        self.pod.size() * usize::from(self.extent)
    }
}

/// When a property's samples are. Index 0 of an archive is one sample a second from time 0.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeSampling {
    /// `None` for acyclic sampling, where the times are arbitrary and all stored.
    pub time_per_cycle: Option<f64>,
    /// The times of one cycle (or all of them, if acyclic).
    pub times: Vec<f64>,
}

impl TimeSampling {
    /// What Alembic stores as an acyclic time per cycle: `f64::MAX / 32`.
    pub const ACYCLIC: f64 = f64::MAX / 32.0;

    pub fn uniform(time_per_sample: f64, start: f64) -> Self {
        Self {
            time_per_cycle: Some(time_per_sample),
            times: vec![start],
        }
    }

    pub fn acyclic(times: Vec<f64>) -> Self {
        Self {
            time_per_cycle: None,
            times,
        }
    }

    pub fn identity() -> Self {
        Self::uniform(1.0, 0.0)
    }

    /// The time of sample `index`.
    pub fn time(&self, index: usize) -> f64 {
        match self.time_per_cycle {
            None => self.times.get(index).copied().unwrap_or(f64::NAN),
            Some(period) => {
                let n = self.times.len().max(1);
                self.times.get(index % n).copied().unwrap_or(0.0) + period * (index / n) as f64
            }
        }
    }

    /// Alembic merges time samplings that are equal to within 1e-5 of a second.
    pub fn same_as(&self, other: &Self) -> bool {
        const EPSILON: f64 = 1e-5;
        let periods = match (self.time_per_cycle, other.time_per_cycle) {
            (None, None) => true,
            (Some(a), Some(b)) => (a - b).abs() < EPSILON,
            _ => false,
        };
        periods
            && self.times.len() == other.times.len()
            && self
                .times
                .iter()
                .zip(&other.times)
                .all(|(a, b)| (a - b).abs() < EPSILON)
    }
}

/// One sample of a property: the bytes of its values, as the file holds them, little-endian.
///
/// Strings are stored as they are in a file: each followed by a zero byte.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sample {
    pub data: Vec<u8>,
    /// The extent of an array of arrays or strings; empty for what has one dimension (and the
    /// size of the data tells it) and for scalars.
    pub dims: Vec<u64>,
}

impl Sample {
    pub fn from_bytes(data: Vec<u8>) -> Self {
        Self {
            data,
            dims: Vec::new(),
        }
    }

    pub fn from_strings<S: AsRef<str>>(strings: &[S]) -> Self {
        let mut data = Vec::new();
        for s in strings {
            data.extend_from_slice(s.as_ref().as_bytes());
            data.push(0);
        }
        Self {
            data,
            dims: vec![strings.len() as u64],
        }
    }

    pub fn strings(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut start = 0;
        for (i, &b) in self.data.iter().enumerate() {
            if b == 0 {
                out.push(String::from_utf8_lossy(&self.data[start..i]).into_owned());
                start = i + 1;
            }
        }
        out
    }
}

/// How the samples of a property are laid out.
#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    Compound(Vec<Property>),
    /// One value of `data_type` in each sample.
    Scalar {
        data_type: DataType,
        time_sampling: u32,
        samples: Vec<Arc<Sample>>,
    },
    /// An array of `data_type` values in each sample.
    Array {
        data_type: DataType,
        time_sampling: u32,
        samples: Vec<Arc<Sample>>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub name: String,
    pub metadata: MetaData,
    pub body: Body,
}

impl Property {
    pub fn compound(name: &str, metadata: MetaData, children: Vec<Property>) -> Self {
        Self {
            name: name.to_string(),
            metadata,
            body: Body::Compound(children),
        }
    }

    pub fn scalar(
        name: &str,
        data_type: DataType,
        time_sampling: u32,
        samples: Vec<Sample>,
    ) -> Self {
        Self {
            name: name.to_string(),
            metadata: MetaData::new(),
            body: Body::Scalar {
                data_type,
                time_sampling,
                samples: samples.into_iter().map(Arc::new).collect(),
            },
        }
    }

    pub fn array(
        name: &str,
        data_type: DataType,
        time_sampling: u32,
        samples: Vec<Sample>,
    ) -> Self {
        Self {
            name: name.to_string(),
            metadata: MetaData::new(),
            body: Body::Array {
                data_type,
                time_sampling,
                samples: samples.into_iter().map(Arc::new).collect(),
            },
        }
    }

    pub fn with_metadata(mut self, metadata: MetaData) -> Self {
        self.metadata = metadata;
        self
    }

    /// The child properties, if this is a compound.
    pub fn children(&self) -> &[Property] {
        match &self.body {
            Body::Compound(children) => children,
            _ => &[],
        }
    }

    pub fn find(&self, name: &str) -> Option<&Property> {
        self.children().iter().find(|p| p.name == name)
    }

    pub fn samples(&self) -> &[Arc<Sample>] {
        match &self.body {
            Body::Scalar { samples, .. } | Body::Array { samples, .. } => samples,
            Body::Compound(_) => &[],
        }
    }

    pub fn data_type(&self) -> Option<DataType> {
        match &self.body {
            Body::Scalar { data_type, .. } | Body::Array { data_type, .. } => Some(*data_type),
            Body::Compound(_) => None,
        }
    }

    pub fn time_sampling(&self) -> u32 {
        match &self.body {
            Body::Scalar { time_sampling, .. } | Body::Array { time_sampling, .. } => {
                *time_sampling
            }
            Body::Compound(_) => 0,
        }
    }
}

/// An object of the hierarchy; its properties are the children of its top compound.
#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    pub name: String,
    pub metadata: MetaData,
    pub properties: Vec<Property>,
    pub children: Vec<Object>,
}

impl Object {
    pub fn new(name: &str, metadata: MetaData) -> Self {
        Self {
            name: name.to_string(),
            metadata,
            properties: Vec::new(),
            children: Vec::new(),
        }
    }

    pub fn property(&self, name: &str) -> Option<&Property> {
        self.properties.iter().find(|p| p.name == name)
    }

    pub fn child(&self, name: &str) -> Option<&Object> {
        self.children.iter().find(|o| o.name == name)
    }

    /// The `schema` metadata of the object, such as `AbcGeom_Xform_v3`.
    pub fn schema(&self) -> Option<&str> {
        self.metadata.get("schema")
    }
}

/// A whole file.
#[derive(Debug, Clone, PartialEq)]
pub struct Archive {
    pub metadata: MetaData,
    /// Index 0 is always the identity sampling; it is added if a file does not have it.
    pub time_samplings: Vec<TimeSampling>,
    /// The top object, named `ABC`.
    pub top: Object,
}

impl Default for Archive {
    fn default() -> Self {
        Self {
            metadata: MetaData::new(),
            time_samplings: vec![TimeSampling::identity()],
            top: Object::new("ABC", MetaData::new()),
        }
    }
}

impl Archive {
    /// The index of a time sampling equal to `sampling`, adding it if there is none.
    pub fn add_time_sampling(&mut self, sampling: TimeSampling) -> u32 {
        if let Some(i) = self
            .time_samplings
            .iter()
            .position(|t| t.same_as(&sampling))
        {
            return i as u32;
        }
        self.time_samplings.push(sampling);
        (self.time_samplings.len() - 1) as u32
    }
}

impl Archive {
    /// A text outline of the tree, for looking at a file.
    pub fn describe(&self) -> String {
        fn property(out: &mut String, p: &Property, depth: usize) {
            let pad = "  ".repeat(depth);
            let md = p.metadata.serialize();
            match &p.body {
                Body::Compound(children) => {
                    out.push_str(&format!("{pad}[{}] {md}\n", p.name));
                    for c in children {
                        property(out, c, depth + 1);
                    }
                }
                Body::Scalar {
                    data_type,
                    time_sampling,
                    samples,
                }
                | Body::Array {
                    data_type,
                    time_sampling,
                    samples,
                } => {
                    let kind = if matches!(p.body, Body::Scalar { .. }) {
                        "scalar"
                    } else {
                        "array"
                    };
                    let first = samples.first().map_or(String::new(), |s| {
                        let n = s.data.len().min(24);
                        format!(
                            " {:02x?}{}",
                            &s.data[..n],
                            if s.data.len() > n { "…" } else { "" }
                        )
                    });
                    out.push_str(&format!(
                        "{pad}{} {kind} {:?}x{} ts={time_sampling} samples={} {md}{first}\n",
                        p.name,
                        data_type.pod,
                        data_type.extent,
                        samples.len()
                    ));
                }
            }
        }
        fn object(out: &mut String, o: &Object, depth: usize) {
            let pad = "  ".repeat(depth);
            out.push_str(&format!(
                "{pad}object {} {}\n",
                o.name,
                o.metadata.serialize()
            ));
            for p in &o.properties {
                property(out, p, depth + 1);
            }
            for c in &o.children {
                object(out, c, depth + 1);
            }
        }
        let mut out = format!("archive {}\n", self.metadata.serialize());
        for (i, t) in self.time_samplings.iter().enumerate() {
            out.push_str(&format!("time sampling {i}: {t:?}\n"));
        }
        object(&mut out, &self.top, 0);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_round_trips_and_sorts() {
        let md = MetaData::new()
            .with("schema", "AbcGeom_Xform_v3")
            .with("a", "b")
            .with("empty", "");
        assert_eq!(md.serialize(), "a=b;schema=AbcGeom_Xform_v3");
        assert_eq!(MetaData::deserialize(&md.serialize()), md);
    }
}
