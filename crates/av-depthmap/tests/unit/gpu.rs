use super::*;

#[test]
fn requests_are_parsed() {
    assert_eq!(Request::parse("auto"), Ok(Request::Auto));
    assert_eq!(Request::parse("1"), Ok(Request::Auto));
    assert_eq!(
        Request::parse("0"),
        Ok(Request::Runtime {
            backend: Backend::Cuda,
            only: vec![]
        })
    );
    assert_eq!(
        Request::parse("vulkan:0000:03:00.0, 1,Arc"),
        Ok(Request::Runtime {
            backend: Backend::Vulkan,
            only: vec!["0000:03:00.0".into(), "1".into(), "Arc".into()]
        })
    );
    assert!(Request::parse("auto:0").is_err());
    assert!(Request::parse("rocm:0,").is_err());
    assert!(Request::parse("opencl").is_err());
}

#[test]
fn a_card_reached_twice_is_used_once() {
    let selection = gpus(&[Request::Auto], 0).expect("these tests need a GPU");
    let gpus = &selection.gpus;
    for (at, one) in gpus.iter().enumerate() {
        for other in &gpus[at + 1..] {
            assert!(!one.same_card(other), "{} twice", one.describe());
        }
    }
    // Metal and Vulkan name the same card here, or the other has none: asking for both
    // gives the first's.
    let both = gpus_for(&["metal", "vulkan"]);
    if let Ok(both) = both {
        assert!(both.gpus.len() <= selection.gpus.len().max(1) + both.skipped.len());
    }
}

fn gpus_for(names: &[&str]) -> Result<Selection, String> {
    let requests: Vec<Request> = names
        .iter()
        .map(|name| Request::parse(name).unwrap())
        .collect();
    gpus(&requests, 0)
}

#[test]
fn a_count_limits_the_devices() {
    let all = gpus(&[Request::Auto], 0).expect("these tests need a GPU");
    assert_eq!(gpus(&[Request::Auto], 1).unwrap().gpus.len(), 1);
    assert_eq!(
        gpus(&[Request::Auto], 1000).unwrap().gpus.len(),
        all.gpus.len()
    );
}

#[test]
fn a_device_that_is_not_there_is_an_error_naming_what_is() {
    let backend = if cfg!(target_os = "macos") {
        "metal"
    } else {
        "vulkan"
    };
    let error = gpus_for(&[&format!("{backend}:no-such-gpu")])
        .err()
        .expect("no match");
    assert!(error.contains("no device matches 'no-such-gpu'"), "{error}");
    assert!(error.contains(&format!("{backend} 0")), "{error}");
    let by_index = gpus_for(&[&format!("{backend}:0")]).expect("the first device");
    assert_eq!(by_index.gpus.len(), 1);
    let by_name = gpus_for(&[&format!("{backend}:{}", by_index.gpus[0].identity().name)])
        .expect("its own name");
    assert_eq!(by_name.gpus.len(), 1);
}
