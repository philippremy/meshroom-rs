use super::*;

fn view(metadata: serde_json::Value) -> Viewpoint {
    Viewpoint {
        metadata: metadata.as_object().unwrap().clone(),
        ..Default::default()
    }
}

fn texts(badge: &Badge) -> Vec<String> {
    badge
        .tip
        .iter()
        .map(|line| match line {
            Line::Bold(t) | Line::Plain(t) => t.clone(),
            Line::Field(n, v) => format!(" - {n}: {}", v.as_deref().unwrap_or("undefined")),
            Line::Gap => String::new(),
        })
        .collect()
}

fn intrinsic(mode: &str) -> Intrinsic {
    Intrinsic {
        id: 1,
        initialization: mode.into(),
        distortion_initialization: String::new(),
        model: "pinhole".into(),
    }
}

#[test]
fn estimated_from_the_database() {
    let v = view(serde_json::json!({
        "Make": "Apple", "Model": "iPhone 7", "Exif:FocalLength": "3.99",
        "AliceVision:SensorWidth": "4.890000",
    }));
    let badge = intrinsic_badge(&v, Some(&intrinsic("estimated"))).unwrap();
    assert_eq!(badge.color, theme::SUCCESS);
    let lines = texts(&badge);
    assert_eq!(lines[0], "Camera Intrinsics: Estimated");
    assert!(lines.contains(&"Distortion: none".into()));
    assert!(lines.contains(&" - Model: iPhone 7".into()));
    // Shown only when the focal length or the sensor is missing.
    assert!(!lines.iter().any(|l| l.contains("In35mm")));
    assert!(
        lines
            .iter()
            .any(|l| l.contains("SerialNumber metadata is missing"))
    );
}

#[test]
fn approximated_and_unknown() {
    let v = view(serde_json::json!({ "Exif:FocalLength": "4.2", "Exif:BodySerialNumber": "7" }));
    let badge = intrinsic_badge(&v, Some(&intrinsic("estimated"))).unwrap();
    assert_eq!(badge.color, YELLOW);
    assert_eq!(texts(&badge)[0], "Camera Intrinsics: Approximated");
    assert!(!texts(&badge).iter().any(|l| l.contains("SerialNumber")));
    let unknown = intrinsic_badge(&v, None).unwrap();
    assert_eq!(unknown.color, theme::WARNING);
    assert!(intrinsic_badge(&v, Some(&intrinsic("none"))).is_none());
    assert!(intrinsic_badge(&v, Some(&intrinsic(""))).is_none());
}
