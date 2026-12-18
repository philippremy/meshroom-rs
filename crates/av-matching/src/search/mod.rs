//! For each query descriptor, the two nearest descriptors of a database.

pub mod cascade;
pub mod exact;
pub mod kdtree;

/// The nearest database descriptor, and the squared distances to it and to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Neighbours {
    pub index: u32,
    pub best: f32,
    pub second: f32,
}

/// The two smallest distances met so far.
#[derive(Clone, Copy)]
pub(crate) struct Two {
    pub index: u32,
    pub best: f32,
    pub second: f32,
}

impl Two {
    pub const NONE: Two = Two {
        index: 0,
        best: f32::INFINITY,
        second: f32::INFINITY,
    };

    #[inline(always)]
    pub fn add(&mut self, distance: f32, index: u32) {
        if distance < self.second {
            if distance < self.best {
                self.second = self.best;
                self.best = distance;
                self.index = index;
            } else {
                self.second = distance;
            }
        }
    }

    pub fn is_full(&self) -> bool {
        self.second < f32::INFINITY
    }

    pub fn neighbours(self) -> Option<Neighbours> {
        self.is_full().then_some(Neighbours {
            index: self.index,
            best: self.best,
            second: self.second,
        })
    }
}

/// A value of a descriptor: a byte or a float.
pub trait Element: Copy + Send + Sync + Into<f32> + 'static {
    /// What is computed once for a descriptor to speed up its distances.
    type Norm: Copy + Send + Sync;

    fn norm(descriptor: &[Self; 128]) -> Self::Norm;

    /// The squared Euclidean distance.
    fn distance(a: &[Self; 128], a_norm: Self::Norm, b: &[Self; 128], b_norm: Self::Norm) -> f32;

    /// The exact two nearest neighbours of every query.
    fn exact(database: &exact::Exact<'_, Self>, queries: &[[Self; 128]])
    -> Vec<Option<Neighbours>>;
}

#[inline(always)]
fn dot(a: &[u8; 128], b: &[u8; 128]) -> u32 {
    let mut sum = 0u32;
    for k in 0..128 {
        sum += u32::from(a[k]) * u32::from(b[k]);
    }
    sum
}

impl Element for u8 {
    type Norm = u32;

    #[inline(always)]
    fn norm(descriptor: &[u8; 128]) -> u32 {
        dot(descriptor, descriptor)
    }

    // As |a|² + |b|² - 2ab, which compiles to the dot product instructions.
    #[inline(always)]
    fn distance(a: &[u8; 128], a_norm: u32, b: &[u8; 128], b_norm: u32) -> f32 {
        // Exact: at most 128 x 255², below the 2^24 of single precision.
        (a_norm + b_norm - 2 * dot(a, b)) as f32
    }

    fn exact(database: &exact::Exact<'_, u8>, queries: &[[u8; 128]]) -> Vec<Option<Neighbours>> {
        database.bytes(queries)
    }
}

impl Element for f32 {
    type Norm = ();

    #[inline(always)]
    fn norm(_: &[f32; 128]) {}

    #[inline(always)]
    fn distance(a: &[f32; 128], _: (), b: &[f32; 128], _: ()) -> f32 {
        // Eight sums side by side, which the compiler can put in one register.
        let mut sums = [0.0f32; 8];
        for (a, b) in a.as_chunks::<8>().0.iter().zip(b.as_chunks::<8>().0) {
            for k in 0..8 {
                let d = a[k] - b[k];
                sums[k] += d * d;
            }
        }
        sums.iter().sum()
    }

    fn exact(database: &exact::Exact<'_, f32>, queries: &[[f32; 128]]) -> Vec<Option<Neighbours>> {
        database.pairwise(queries)
    }
}
