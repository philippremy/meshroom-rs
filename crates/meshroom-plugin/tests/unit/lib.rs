use super::*;

fn main(program: &str, arguments: Vec<OsString>) -> Option<ExitCode> {
    match program {
        "same" if arguments == ["a", "b c", "ü"] => Some(ExitCode::SUCCESS),
        "same" => Some(ExitCode::from(3)),
        "panic" => panic!("on purpose"),
        _ => None,
    }
}

export!(main);

fn call(version: u32, program: &CStr, arguments: &[&CStr]) -> c_int {
    let pointers: Vec<_> = arguments.iter().map(|a| a.as_ptr()).collect();
    // SAFETY: C strings that outlive the call.
    unsafe {
        meshroom_plugin_run(
            version,
            program.as_ptr(),
            pointers.len() as u32,
            pointers.as_ptr(),
        )
    }
}

#[test]
fn programs_run_through_c() {
    assert_eq!(call(VERSION, c"same", &[c"a", c"b c", c"ü"]), 0);
    assert_eq!(call(VERSION, c"same", &[]), 1);
    assert_eq!(call(VERSION, c"panic", &[]), 101);
    assert_eq!(call(VERSION, c"other", &[]), NO_SUCH_PROGRAM);
    assert_eq!(call(VERSION + 1, c"same", &[]), NOT_LOADED);
}
