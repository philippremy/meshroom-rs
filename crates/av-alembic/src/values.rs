//! Typed values in and out of samples and properties.

use std::sync::Arc;

use crate::model::*;

fn half_to_f64(bits: u16) -> f64 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exponent = i32::from((bits >> 10) & 0x1f);
    let fraction = f64::from(bits & 0x3ff);
    match exponent {
        0 => sign * fraction * 2f64.powi(-24),
        31 if fraction == 0.0 => sign * f64::INFINITY,
        31 => f64::NAN,
        _ => sign * (1.0 + fraction / 1024.0) * 2f64.powi(exponent - 15),
    }
}

/// The numbers in the bytes of a sample, whatever their type: Alembic converts between them
/// when it reads (and Maya turns every property into an array of another type).
pub fn numbers(pod: Pod, data: &[u8]) -> Vec<f64> {
    macro_rules! read {
        ($ty:ty) => {
            data.chunks_exact(std::mem::size_of::<$ty>())
                .map(|c| <$ty>::from_le_bytes(c.try_into().expect("exact chunk")) as f64)
                .collect()
        };
    }
    match pod {
        Pod::Bool | Pod::U8 => data.iter().map(|&b| f64::from(b)).collect(),
        Pod::I8 => data.iter().map(|&b| f64::from(b as i8)).collect(),
        Pod::U16 => read!(u16),
        Pod::I16 => read!(i16),
        Pod::U32 => read!(u32),
        Pod::I32 => read!(i32),
        Pod::U64 => read!(u64),
        Pod::I64 => read!(i64),
        Pod::F16 => data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| half_to_f64(u16::from_le_bytes(c)))
            .collect(),
        Pod::F32 => read!(f32),
        Pod::F64 => read!(f64),
        Pod::String | Pod::WString => Vec::new(),
    }
}

impl Property {
    /// The last sample, which is the one that applies after the property stopped changing.
    pub fn sample(&self, index: usize) -> Option<&Arc<Sample>> {
        let samples = self.samples();
        samples.get(index).or(samples.last())
    }

    /// The numbers of sample `index`, converted to doubles.
    pub fn numbers(&self, index: usize) -> Option<Vec<f64>> {
        let pod = self.data_type()?.pod;
        Some(numbers(pod, &self.sample(index)?.data))
    }

    pub fn f64s(&self, index: usize) -> Option<Vec<f64>> {
        self.numbers(index)
    }

    pub fn f32s(&self, index: usize) -> Option<Vec<f32>> {
        Some(self.numbers(index)?.into_iter().map(|v| v as f32).collect())
    }

    /// Integers, as Alembic's unsigned or signed 32-bit properties give them.
    pub fn u32s(&self, index: usize) -> Option<Vec<u32>> {
        Some(
            self.numbers(index)?
                .into_iter()
                .map(|v| v as i64 as u32)
                .collect(),
        )
    }

    pub fn bools(&self, index: usize) -> Option<Vec<bool>> {
        Some(self.numbers(index)?.into_iter().map(|v| v != 0.0).collect())
    }

    pub fn strings(&self, index: usize) -> Option<Vec<String>> {
        match self.data_type()?.pod {
            Pod::String => Some(self.sample(index)?.strings()),
            _ => None,
        }
    }

    /// The first value of a scalar, or of an array: Maya writes every property as an array.
    pub fn first_f64(&self, index: usize) -> Option<f64> {
        self.numbers(index)?.first().copied()
    }

    pub fn first_u32(&self, index: usize) -> Option<u32> {
        self.u32s(index)?.first().copied()
    }

    pub fn first_bool(&self, index: usize) -> Option<bool> {
        self.bools(index)?.first().copied()
    }

    pub fn first_string(&self, index: usize) -> Option<String> {
        self.strings(index)?.into_iter().next()
    }
}

const BOOL: DataType = DataType::new(Pod::Bool, 1);

/// Constructors of the properties Alembic's `O*Property` classes make: one value or an array,
/// at time sampling 0 unless `with_time_sampling` says otherwise.
impl Property {
    fn typed(name: &str, pod: Pod, extent: u8, array: bool, samples: Vec<Sample>) -> Self {
        let data_type = DataType::new(pod, extent);
        if array {
            Self::array(name, data_type, 0, samples)
        } else {
            Self::scalar(name, data_type, 0, samples)
        }
    }

    pub fn with_time_sampling(mut self, index: u32) -> Self {
        if let Body::Scalar { time_sampling, .. } | Body::Array { time_sampling, .. } =
            &mut self.body
        {
            *time_sampling = index;
        }
        self
    }

    pub fn u32_scalar(name: &str, value: u32) -> Self {
        Self::typed(
            name,
            Pod::U32,
            1,
            false,
            vec![Sample::from_bytes(value.to_le_bytes().to_vec())],
        )
    }

    pub fn u16_scalar(name: &str, value: u16) -> Self {
        Self::typed(
            name,
            Pod::U16,
            1,
            false,
            vec![Sample::from_bytes(value.to_le_bytes().to_vec())],
        )
    }

    pub fn i8_scalar(name: &str, value: i8) -> Self {
        Self::typed(
            name,
            Pod::I8,
            1,
            false,
            vec![Sample::from_bytes(vec![value as u8])],
        )
    }

    pub fn f64_scalar(name: &str, value: f64) -> Self {
        Self::typed(
            name,
            Pod::F64,
            1,
            false,
            vec![Sample::from_bytes(value.to_le_bytes().to_vec())],
        )
    }

    pub fn bool_scalar(name: &str, value: bool) -> Self {
        Self::typed(
            name,
            Pod::Bool,
            1,
            false,
            vec![Sample::from_bytes(vec![u8::from(value)])],
        )
    }

    pub fn string_scalar(name: &str, value: &str) -> Self {
        Self::typed(
            name,
            Pod::String,
            1,
            false,
            vec![Sample::from_strings(&[value])],
        )
    }

    pub fn u32_array(name: &str, values: &[u32]) -> Self {
        let bytes = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        Self::typed(name, Pod::U32, 1, true, vec![Sample::from_bytes(bytes)])
    }

    pub fn u64_array(name: &str, values: &[u64]) -> Self {
        let bytes = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        Self::typed(name, Pod::U64, 1, true, vec![Sample::from_bytes(bytes)])
    }

    pub fn f32_array(name: &str, values: &[f32]) -> Self {
        let bytes = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        Self::typed(name, Pod::F32, 1, true, vec![Sample::from_bytes(bytes)])
    }

    pub fn f64_array(name: &str, values: &[f64]) -> Self {
        let bytes = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        Self::typed(name, Pod::F64, 1, true, vec![Sample::from_bytes(bytes)])
    }

    /// An array of `extent`-vectors: `values` holds `extent` numbers for each element.
    pub fn f64_vectors(name: &str, extent: u8, values: &[f64]) -> Self {
        let bytes = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        Self::typed(
            name,
            Pod::F64,
            extent,
            true,
            vec![Sample::from_bytes(bytes)],
        )
    }

    pub fn bool_array(name: &str, values: &[bool]) -> Self {
        let bytes = values.iter().map(|&v| u8::from(v)).collect();
        Self {
            body: Body::Array {
                data_type: BOOL,
                time_sampling: 0,
                samples: vec![Arc::new(Sample::from_bytes(bytes))],
            },
            ..Self::compound(name, MetaData::new(), Vec::new())
        }
    }

    pub fn string_array<S: AsRef<str>>(name: &str, values: &[S]) -> Self {
        Self::typed(
            name,
            Pod::String,
            1,
            true,
            vec![Sample::from_strings(values)],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_converted_between_types() {
        let p = Property::u32_array("a", &[1, 2, 3]);
        assert_eq!(p.f64s(0).unwrap(), vec![1.0, 2.0, 3.0]);
        assert_eq!(p.first_u32(0), Some(1));
        let s = Property::string_array("s", &["x", "yz"]);
        assert_eq!(s.strings(0).unwrap(), vec!["x", "yz"]);
        assert_eq!(half_to_f64(0x3c00), 1.0);
        assert_eq!(half_to_f64(0xc000), -2.0);
    }
}
