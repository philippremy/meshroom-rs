use super::*;
use std::sync::Mutex;

#[test]
fn every_item_is_worked_on_once_by_some_gpu() {
    let client = av_depthmap::client(av_depthmap::Backend::Auto).expect("needs a GPU");
    let clients = vec![client.clone(), client.clone(), client];
    let done = Mutex::new(Vec::new());
    on_gpus(
        &clients,
        5..30,
        || 0usize,
        |_, kept, item| {
            *kept += 1;
            done.lock().unwrap().push(item);
            Ok(())
        },
    )
    .unwrap();
    let mut done = done.into_inner().unwrap();
    done.sort_unstable();
    assert_eq!(done, (5..30).collect::<Vec<_>>());
}

#[test]
fn the_first_error_is_returned_and_stops_the_rest() {
    let client = av_depthmap::client(av_depthmap::Backend::Auto).expect("needs a GPU");
    let clients = vec![client.clone(), client];
    let count = Mutex::new(0);
    let result = on_gpus(
        &clients,
        0..1000,
        || (),
        |_, _, item| {
            *count.lock().unwrap() += 1;
            anyhow::ensure!(item != 3, "item 3 failed");
            Ok(())
        },
    );
    assert_eq!(result.unwrap_err().to_string(), "item 3 failed");
    assert!(*count.lock().unwrap() < 1000);
}

#[test]
fn no_gpu_or_no_item_is_nothing_to_do() {
    on_gpus(&[], 0..5, || (), |_, _, _| unreachable!()).unwrap();
    let client = av_depthmap::client(av_depthmap::Backend::Auto).expect("needs a GPU");
    on_gpus(&[client], 2..2, || (), |_, _, _| unreachable!()).unwrap();
}
