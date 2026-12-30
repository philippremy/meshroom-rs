use super::*;

#[test]
fn matches_the_reference_vectors() {
    // MurmurHash3_x64_128("", 0) is all zeros; the others are from the reference
    // implementation (smhasher).
    assert_eq!(murmur3_x64_128(b""), [0; 16]);
    let hex = |d: [u8; 16]| d.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(
        hex(murmur3_x64_128(
            b"The quick brown fox jumps over the lazy dog"
        )),
        "6c1b07bc7bbc4be347939ac4a93c437a"
    );
}
