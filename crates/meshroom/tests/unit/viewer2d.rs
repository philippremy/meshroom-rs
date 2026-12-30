use super::*;

#[test]
fn metadata_as_upstream_lists_it() {
    let metadata = serde_json::json!({
        "Make": "Apple", "Exif:FNumber": "1.8", "GPS:Latitude": "37, 46, 30",
        "GPS:LatitudeRef": "N", "GPS:Longitude": "122, 25, 9.6", "GPS:LongitudeRef": "W",
        "oiio/ColorSpace": "sRGB",
    });
    let metadata = metadata.as_object().unwrap();
    let all = entries(metadata, "");
    let groups: Vec<_> = all
        .iter()
        .map(|e| (e.group.as_str(), e.key.as_str()))
        .collect();
    assert_eq!(
        groups,
        [
            ("-", "Make"),
            ("Exif", "FNumber"),
            ("GPS", "Latitude"),
            ("GPS", "LatitudeRef"),
            ("GPS", "Longitude"),
            ("GPS", "LongitudeRef"),
            ("oiio", "ColorSpace"),
        ]
    );
    assert_eq!(entries(metadata, "apple").len(), 1);
    let (latitude, longitude, altitude) = gps(metadata).unwrap();
    assert!((latitude - 37.775).abs() < 1e-9);
    assert!((longitude + 122.4193333).abs() < 1e-6);
    assert_eq!(altitude, "0");
    assert_eq!(exposure("0.004"), "1/250");
    assert_eq!(exposure("2"), "2");
}
