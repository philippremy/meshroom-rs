use super::*;

#[test]
fn no_image_is_lost() {
    command().debug_assert();
    let two = |a: &str, b: &str| vec![(Some(1), a.into()), (Some(2), b.into())];
    let folder = Path::new("/out");
    let of = |sources, extension, keep| jobs(sources, folder, extension, keep);
    assert!(of(two("/a/x.jpg", "/b/x.jpg"), "exr", true).is_err());
    let found = of(two("/a/x.jpg", "/b/x.JPG"), "", false).unwrap();
    assert_eq!(found[1].destination, folder.join("2.JPG"));
    assert!(of(two("/out/x.exr", "/b/y.exr"), "exr", true).is_err());
    assert!(of(two("/a/x.webp", "/b/y.exr"), "", true).is_err());
}
