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
