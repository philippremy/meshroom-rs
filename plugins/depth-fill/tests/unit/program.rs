use super::*;

#[test]
fn the_command_line_is_valid() {
    command().debug_assert();
}

#[test]
fn sizes_change_around_the_pixels_centers() {
    let to = resized((100, 50), (400, 200));
    // The first pixel covers the first four, whose middle is 1.5.
    assert_eq!(
        to * Vector3::new(0.0, 0.0, 1.0),
        Vector3::new(1.5, 1.5, 1.0)
    );
    assert_eq!(
        to * Vector3::new(99.0, 49.0, 1.0),
        Vector3::new(397.5, 197.5, 1.0)
    );
}
