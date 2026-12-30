use super::*;

/// The palette's derived colours are what `QColor` gave.
#[test]
fn lighter_and_darker_as_qt() {
    assert_eq!(darker(DARK.window, 1.15), DARK.bar);
    assert_eq!(darker(DARK.window, 1.3), DARK.toolbar);
    assert_eq!(darker(LIGHT.window, 1.15), LIGHT.bar);
    assert_eq!(lighter(Color32::WHITE, 1.5), Color32::WHITE);
}
