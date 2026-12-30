use super::*;

const DATABASE: &str = "# comment\n\
        Canon;Canon EOS 5D;35.8;x\n\
        Apple;iPhone 7;4.89;x\n\
        Apple;iPhone 7 Plus;4.80;x\n\
        Short;Line;1.0\n";

fn width(make: &str, model: &str) -> Option<f64> {
    SensorDatabase::parse(DATABASE)
        .find(make, model)
        .map(|s| s.width)
}

#[test]
fn names_are_compared_loosely() {
    assert_eq!(width("APPLE", "iphone-7"), Some(4.89));
    assert_eq!(width("Apple Inc.", "iPhone 7 Plus"), Some(4.80));
    // The model in the database may leave out the make.
    assert_eq!(width("Canon", "EOS 5D"), Some(35.8));
    assert_eq!(width("Canon", "EOS 6D"), None);
}

#[test]
fn the_whole_model_goes_before_its_end() {
    let database = SensorDatabase::parse(
        "Fujifilm;Fujifilm FinePix T200;6.17;x\n\
             Fujifilm;Fujifilm X-T200;23.5;x\n\
             Panasonic;Panasonic Lumix DMC-TZ70;6.17;x\n\
             Canon;Canon EOS 5D;35.8;x\n",
    );
    let width = |make, model| database.find(make, model).map(|s| s.width);
    assert_eq!(width("FUJIFILM", "X-T200"), Some(23.5));
    assert_eq!(width("Panasonic", "DMC-TZ70"), Some(6.17));
    assert_eq!(width("Canon", "Canon EOS 5D"), Some(35.8));
    // Not from within a word.
    let finepix = SensorDatabase::parse("Fujifilm;Fujifilm FinePix T200;6.17;x\n");
    assert!(finepix.find("FUJIFILM", "X-T200").is_none());
    assert!(finepix.find("FUJIFILM", "T200").is_some());
}

#[test]
fn a_model_is_needed() {
    assert_eq!(width("Apple", ""), None);
    assert_eq!(width("Short", "Line"), None);
}
