//! A plugin's library without any crate, as one in another language would be. The test compiles
//! it with `rustc`.

use std::ffi::{CStr, c_char, c_int};

#[unsafe(no_mangle)]
unsafe extern "C" fn meshroom_plugin_run(
    version: u32,
    program: *const c_char,
    count: u32,
    arguments: *const *const c_char,
) -> c_int {
    if version != 1 {
        return 126;
    }
    let text = |pointer| unsafe { CStr::from_ptr(pointer) }.to_str().unwrap();
    let arguments: Vec<&str> = (0..count as usize)
        .map(|i| text(unsafe { *arguments.add(i) }))
        .collect();
    match text(program) {
        "say" => println!("library: {arguments:?}"),
        "fail" => return 3,
        "crash" => std::process::abort(),
        "file" => println!("{}", std::env::var("MESHROOM_PLUGIN_LIBRARY").unwrap()),
        _ => return 127,
    }
    0
}
