use super::*;

#[test]
fn exposures() {
    let at = |shutter, f_number, iso| {
        ExposureSetting {
            shutter,
            f_number,
            iso,
        }
        .exposure(100.0, 1.0)
    };
    // ISO 400 is the light of ISO 100 at twice the f-number.
    assert_eq!(at(1.0, 2.0, 400.0), at(1.0, 4.0, 100.0));
    assert_eq!(at(0.01, 4.0, 100.0), 0.01 / 16.0);
    assert_eq!(at(-1.0, -1.0, 100.0), -1.0);
    // No f-number: the reference one.
    assert_eq!(at(0.5, -1.0, 0.0), 0.5);
    // No shutter speed: 1/200 s.
    assert_eq!(at(-1.0, 1.0, 0.0), 1.0 / 200.0);
}

fn image(metadata: &[(&str, &str)]) -> ImageInfo {
    ImageInfo {
        path: "/photos/IMG_1.JPG".to_owned(),
        metadata: metadata
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        ..ImageInfo::default()
    }
}

#[test]
fn names_are_found_loosely() {
    let info = image(&[("canon:lenstype", "4"), ("MAKE", "Canon")]);
    assert_eq!(info.lens_id(), Some(4));
    assert_eq!(info.make(), "Canon");
    assert_eq!(info.model(), "");
}

#[test]
fn numbers_as_upstream_reads_them() {
    assert_eq!(real_number("3.99 mm"), 3.99);
    assert_eq!(real_number("399/100"), 3.99);
    assert_eq!(real_number("5/0"), 0.0);
    assert_eq!(real_number("unknown"), -1.0);
    assert_eq!(leading_integer(" 4032 px"), Some(4032));
    assert_eq!(image(&[("Exif:FocalLength", "65535")]).focal_length(), None);
    assert_eq!(
        image(&[("focal_length", "[880, 100]")]).focal_length(),
        Some(8.8)
    );
}

#[test]
fn timestamps_order_pictures() {
    let at = |time| image(&[("DateTime", time)]).timestamp();
    assert!(at("2017:07:18 15:31:32") < at("2017:07:18 15:31:33"));
    assert!(at("2017:07:18 23:59:59") < at("2017:07:19 00:00:00"));
    assert_eq!(at("yesterday"), None);
}

#[test]
fn view_identity_depends_on_the_picture() {
    let id = |metadata: &[(&str, &str)]| image(metadata).view_identity().finish();
    let first = id(&[("DateTime", "2017:07:18 15:31:32")]);
    assert_eq!(first, id(&[("DateTime", "2017:07:18 15:31:32")]));
    assert_ne!(first, id(&[("DateTime", "2017:07:18 15:31:33")]));
    assert_ne!(
        first,
        id(&[
            ("DateTime", "2017:07:18 15:31:32"),
            ("Exif:BodySerialNumber", "7")
        ])
    );
}
