use super::*;

#[test]
fn lookup() {
    let curve = Curve::linear(5);
    for (x, y) in [(0.0, 0.0), (0.3, 0.3), (1.0, 1.0), (7.0, 1.0), (-1.0, 0.0)] {
        assert!((curve.at(x, 1) - y).abs() < 1e-6);
    }
    assert_eq!(curve.at(f32::NAN, 0), 1.0);
}

#[test]
fn weights() {
    let gaussian = Curve::weight(Function::Gaussian, 1025);
    assert_eq!(gaussian.channels[0][512], 1.0);
    assert!(gaussian.channels[0][0] < 0.002);
    let triangle = Curve::weight(Function::Triangle, 1025);
    assert_eq!(triangle.channels[2][512], 1.0);
    assert_eq!(triangle.channels[2][1024], 0.0);
    let plateau = Curve::weight(Function::Plateau, 1025);
    assert!(plateau.at(0.5, 0) > 0.99 && plateau.at(1.0, 0) < 0.01);
}

#[test]
fn files() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/tests");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("hdr_response.csv");
    let mut curve = Curve::linear(9);
    curve.channels[2][3] = -0.25;
    curve.write(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("rgbCurve,Red,Green,Blue,\n0,0.000000,0.000000,0.000000,\n"));
    assert_eq!(Curve::read(&path).unwrap(), curve);
    std::fs::write(&path, "rgbCurve,Red,Green,Blue,\n0,1.0,x,2,\n").unwrap();
    assert!(matches!(Curve::read(&path), Err(Error::Response(_))));
}

#[test]
fn emor() {
    let curves = inverse_emor();
    assert!(curves.iter().all(|c| c.len() == EMOR_SIZE));
    assert!(curves[0].is_sorted());
    assert_eq!((curves[0][0], curves[0][1023]), (0.0, 1.0));
}
