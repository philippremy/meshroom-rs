//! The random numbers upstream draws: `std::mt19937` and the distributions of libc++, which
//! the C++ standard does not specify. With them, the port samples what the baseline samples.

/// `std::mt19937`.
#[derive(Clone)]
pub struct Mt19937 {
    state: [u32; 624],
    next: usize,
}

impl Mt19937 {
    /// The seed C++ uses when none is given.
    pub const DEFAULT_SEED: u32 = 5489;

    pub fn new(seed: u32) -> Self {
        let mut state = [0; 624];
        state[0] = seed;
        for i in 1..624 {
            let previous = state[i - 1];
            state[i] = 1_812_433_253u32
                .wrapping_mul(previous ^ (previous >> 30))
                .wrapping_add(i as u32);
        }
        Self { state, next: 624 }
    }

    /// Seeded through `std::seed_seq` from the given values.
    pub fn from_seed_sequence(values: &[u32]) -> Self {
        let mut state = seed_sequence(values);
        if state[0] & 0x8000_0000 == 0 && state[1..].iter().all(|&v| v == 0) {
            state[0] = 0x8000_0000;
        }
        Self { state, next: 624 }
    }

    pub fn next_u32(&mut self) -> u32 {
        if self.next == 624 {
            for i in 0..624 {
                let y = (self.state[i] & 0x8000_0000) | (self.state[(i + 1) % 624] & 0x7fff_ffff);
                let odd = if y & 1 == 1 { 0x9908_b0df } else { 0 };
                self.state[i] = self.state[(i + 397) % 624] ^ (y >> 1) ^ odd;
            }
            self.next = 0;
        }
        let mut y = self.state[self.next];
        self.next += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    /// A value from 0 to `last`, as libc++'s `uniform_int_distribution(0, last)` draws it.
    pub fn uniform(&mut self, last: u32) -> u32 {
        let range = last.wrapping_add(1);
        if range == 1 {
            return 0;
        }
        if range == 0 {
            return self.next_u32();
        }
        // Take as many low bits as the range needs, until they fall within it.
        let bits = 32 - (range - 1).leading_zeros();
        let mask = u32::MAX >> (32 - bits);
        loop {
            let value = self.next_u32() & mask;
            if value < range {
                return value;
            }
        }
    }

    /// libc++'s `std::shuffle`.
    pub fn shuffle<T>(&mut self, values: &mut [T]) {
        self.shuffle_start(values, values.len());
    }

    /// Like `shuffle`, but only the first `count` values end up as it leaves them. It draws as
    /// many numbers.
    pub fn shuffle_start<T>(&mut self, values: &mut [T], count: usize) {
        let len = values.len();
        for first in 0..len.saturating_sub(1) {
            let offset = self.uniform((len - 1 - first) as u32) as usize;
            if first < count {
                values.swap(first, first + offset);
            }
        }
    }

    /// A value in [0, 1) made of two draws, as `std::generate_canonical<double>`.
    fn canonical(&mut self) -> f64 {
        let low = f64::from(self.next_u32());
        let high = f64::from(self.next_u32());
        (low + high * 4_294_967_296.0) / 18_446_744_073_709_551_616.0
    }
}

fn seed_sequence(values: &[u32]) -> [u32; 624] {
    const N: usize = 624;
    let mut out = [0x8b8b_8b8b_u32; N];
    let s = values.len();
    let t = 11;
    let p = (N - t) / 2;
    let q = p + t;
    let m = N.max(s + 1);
    let mix = |x: u32| x ^ (x >> 27);
    for k in 0..m {
        let r1 =
            1_664_525u32.wrapping_mul(mix(out[k % N] ^ out[(k + p) % N] ^ out[(k + N - 1) % N]));
        let add = if k == 0 {
            s as u32
        } else if k <= s {
            ((k % N) as u32).wrapping_add(values[k - 1])
        } else {
            (k % N) as u32
        };
        let r2 = r1.wrapping_add(add);
        out[(k + p) % N] = out[(k + p) % N].wrapping_add(r1);
        out[(k + q) % N] = out[(k + q) % N].wrapping_add(r2);
        out[k % N] = r2;
    }
    for k in m..m + N {
        let sum = out[k % N]
            .wrapping_add(out[(k + p) % N])
            .wrapping_add(out[(k + N - 1) % N]);
        let r3 = 1_566_083_941u32.wrapping_mul(mix(sum));
        let r4 = r3.wrapping_sub((k % N) as u32);
        out[(k + p) % N] ^= r3;
        out[(k + q) % N] ^= r4;
        out[k % N] = r4;
    }
    out
}

/// libc++'s `std::normal_distribution` with mean 0 and deviation 1.
#[derive(Default)]
pub struct Normal {
    spare: Option<f64>,
}

impl Normal {
    pub fn sample(&mut self, generator: &mut Mt19937) -> f64 {
        if let Some(value) = self.spare.take() {
            return value;
        }
        let (u, v, s) = loop {
            let u = 2.0 * generator.canonical() - 1.0;
            let v = 2.0 * generator.canonical() - 1.0;
            // Fused where clang fuses it.
            let s = if cfg!(target_arch = "aarch64") {
                u.mul_add(u, v * v)
            } else {
                u * u + v * v
            };
            if s <= 1.0 && s != 0.0 {
                break (u, v, s);
            }
        };
        let factor = (-2.0 * s.ln() / s).sqrt();
        self.spare = Some(v * factor);
        u * factor
    }
}

/// `count` different values below `len`, in the order they were drawn.
///
/// The set of values is upstream's. Upstream returns them in the order of an
/// `std::unordered_set`, which only changes the rounding of the models fitted to them.
pub fn sample(generator: &mut Mt19937, len: usize, count: usize, out: &mut Vec<usize>) {
    out.clear();
    if count as f64 * 1.5 > len as f64 {
        out.extend(0..len);
        generator.shuffle(out);
        out.truncate(count);
        return;
    }
    // Floyd's algorithm.
    for d in len - count..len {
        let value = generator.uniform(d as u32) as usize;
        out.push(if out.contains(&value) { d } else { value });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The expected values are printed by a C++ program built with the baseline's compiler.

    #[test]
    fn generator_matches_cpp() {
        let mut g = Mt19937::new(Mt19937::DEFAULT_SEED);
        assert_eq!(
            [g.next_u32(), g.next_u32(), g.next_u32()],
            [3_499_211_612, 581_869_302, 3_890_346_734]
        );
        let mut h = Mt19937::from_seed_sequence(&[3_499_211_612, 17, 4_000_000_000]);
        assert_eq!(
            [h.next_u32(), h.next_u32(), h.next_u32(), h.next_u32()],
            [1_524_219_371, 3_024_112_424, 2_144_464_141, 3_127_452_869]
        );
    }

    #[test]
    fn distributions_match_libcxx() {
        let mut g = Mt19937::new(Mt19937::DEFAULT_SEED);
        let drawn: Vec<u32> = [0, 1, 6, 7, 8, 9, 100, 1023, 1024, 5000, 2_000_000_000]
            .iter()
            .map(|&last| g.uniform(last))
            .collect();
        assert_eq!(drawn, [0, 0, 6, 6, 5, 1, 58, 299, 99, 1573, 1_196_140_740]);

        let mut values: Vec<u32> = (0..10).collect();
        let mut g = Mt19937::new(Mt19937::DEFAULT_SEED);
        g.shuffle(&mut values);
        assert_eq!(values, [6, 0, 3, 5, 7, 8, 4, 1, 2, 9]);
        assert_eq!(g.next_u32(), 2_348_838_239);

        let mut values: Vec<u32> = (0..10).collect();
        let mut g = Mt19937::new(Mt19937::DEFAULT_SEED);
        g.shuffle_start(&mut values, 4);
        assert_eq!(values[..4], [6, 0, 3, 5]);
        assert_eq!(g.next_u32(), 2_348_838_239);
    }

    #[test]
    fn normal_matches_libcxx() {
        let mut g = Mt19937::new(Mt19937::DEFAULT_SEED);
        let mut normal = Normal::default();
        let drawn: Vec<f64> = (0..7).map(|_| normal.sample(&mut g)).collect();
        let expected = [
            -0.146_381_781_189_722_67,
            0.134_529_658_472_328_12,
            -1.871_384_310_410_602_3,
            0.460_650_182_383_063_5,
            -0.214_253_388_208_944_24,
            0.163_711_684_234_313_34,
            -0.827_944_182_357_196_8,
        ];
        // Other maths libraries differ in the last bit.
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            assert_eq!(drawn, expected);
        }
        assert_eq!(g.next_u32(), 3_402_504_553);
    }

    #[test]
    fn samples_are_distinct() {
        let mut g = Mt19937::new(1);
        let mut out = Vec::new();
        for (len, count) in [(7, 7), (9, 7), (100, 7), (1000, 10)] {
            sample(&mut g, len, count, &mut out);
            assert_eq!(out.len(), count);
            let mut sorted = out.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), count);
            assert!(sorted.iter().all(|&v| v < len));
        }
    }
}
