use super::*;

fn boxed(name: &[u8; 4], content: &[&[u8]]) -> Vec<u8> {
    let content = content.concat();
    let mut bytes = (content.len() as u32 + 8).to_be_bytes().to_vec();
    bytes.extend(name);
    bytes.extend(content);
    bytes
}

#[test]
fn the_test_video_says_its_camera() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/turned.mov");
    let header = read(&path);
    assert_eq!(header.transform, Some([0.0, 1.0, -1.0, 0.0]));
    assert_eq!(
        (&*header.make(), &*header.model()),
        ("Apple", "iPhone 15 Pro")
    );
    assert_eq!(header.focal_length(), None);
    let ordinary = Colors {
        matrix: Matrix::Bt709,
        full_range: false,
        transfer: Transfer::Ordinary,
        primaries: Primaries::Bt709,
    };
    assert_eq!(header.colors, Some(ordinary));
    assert_eq!(read(Path::new("missing.mov")), Header::default());
}

#[test]
fn numbers_are_texts_too() {
    let zero = [0; 4];
    let key = |name: &[u8]| boxed(b"mdta", &[name]);
    let item = |index: u32, kind: u32, bytes: &[u8]| {
        let data = boxed(b"data", &[&kind.to_be_bytes(), &zero, bytes]);
        boxed(&index.to_be_bytes(), &[&data])
    };
    let keys = [
        &zero[..],
        &3u32.to_be_bytes(),
        &key(b"a"),
        &key(b"b"),
        &key(b"c"),
    ];
    let items = [
        item(1, 21, &[26]),
        item(2, 23, &1.5f32.to_be_bytes()),
        item(3, 21, &[255]),
    ];
    // As in MP4 files, with a version.
    let meta = boxed(
        b"meta",
        &[
            &zero,
            &boxed(b"hdlr", &[&[0; 24]]),
            &boxed(b"keys", &keys),
            &boxed(b"ilst", &[&items.concat()]),
        ],
    );
    let mut texts = HashMap::new();
    read_texts(&meta, &mut texts);
    let text = |name: &str| texts.get(name).map(String::as_str);
    assert_eq!(
        [text("a"), text("b"), text("c")],
        [Some("26"), Some("1.5"), Some("-1")]
    );
    // Cut anywhere, it is no more than incomplete.
    for end in 0..meta.len() {
        read_texts(&meta[..end], &mut HashMap::new());
    }
}

#[test]
fn a_lens_says_its_focal_length() {
    let focal = |lens| focal_length(lens);
    assert_eq!(focal("iPhone Air back camera 5.96mm f/1.6"), Some(5.96));
    assert_eq!(focal("a lens f/2"), None);
    assert_eq!(focal("0mm"), None);
}
