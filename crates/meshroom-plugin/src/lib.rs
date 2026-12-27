//! What a plugin's library and `meshroom-worker`, which loads it, agree on: one C function,
//! [`SYMBOL`], of the type [`Run`]. A library in Rust makes it with [`export!`]; one in another
//! language exports
//!
//! ```c
//! int meshroom_plugin_run(uint32_t version, const char *program,
//!                         uint32_t count, const char *const *arguments);
//! ```
//!
//! It runs one of the library's programs, named as in the node's command line, and returns its
//! exit code. `arguments` are those after the program's name, `count` of them, as the system has
//! them; on Windows they are UTF-8. It is called once, on the main thread of a process of its
//! own, whose standard output is the node's log.

use std::ffi::{CStr, OsString, c_char, c_int};
use std::io::Write as _;
use std::process::ExitCode;

/// The version of this interface. It changes when a library made for the last one cannot be
/// called any more.
pub const VERSION: u32 = 1;

/// The name of the function.
pub const SYMBOL: &str = "meshroom_plugin_run";

/// The function's type.
pub type Run = unsafe extern "C" fn(
    version: u32,
    program: *const c_char,
    count: u32,
    arguments: *const *const c_char,
) -> c_int;

/// The environment variable the worker sets to the library's file. What asks for the running
/// executable gets the worker, which is the same for every library.
pub const LIBRARY_VARIABLE: &str = "MESHROOM_PLUGIN_LIBRARY";

/// Returned, before anything is done, by a library that does not know the version it is called
/// with; and by the worker for one that it cannot load. Meshroom then tries the next way to run
/// the program.
pub const NOT_LOADED: c_int = 126;

/// Returned by a library that does not have the program. Meshroom then tries the next way.
pub const NO_SUCH_PROGRAM: c_int = 127;

/// Exports the function from a library. It is given a `fn(&str, Vec<OsString>) ->
/// Option<ExitCode>`, which runs the program of that name, or returns `None` if there is none.
#[macro_export]
macro_rules! export {
    ($main:expr) => {
        /// Runs a program: see the crate `meshroom-plugin`.
        ///
        /// # Safety
        ///
        /// `program` and the `count` pointers at `arguments` point to strings that end with 0.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn meshroom_plugin_run(
            version: u32,
            program: *const ::std::ffi::c_char,
            count: u32,
            arguments: *const *const ::std::ffi::c_char,
        ) -> ::std::ffi::c_int {
            let main: fn(&str, ::std::vec::Vec<::std::ffi::OsString>) -> _ = $main;
            // SAFETY: as this function's.
            unsafe { $crate::run(version, program, count, arguments, main) }
        }
        const _: $crate::Run = meshroom_plugin_run;
    };
}

/// What the exported function does.
///
/// # Safety
///
/// `program` and the `count` pointers at `arguments` point to strings that end with 0.
pub unsafe fn run(
    version: u32,
    program: *const c_char,
    count: u32,
    arguments: *const *const c_char,
    main: fn(&str, Vec<OsString>) -> Option<ExitCode>,
) -> c_int {
    if version != VERSION {
        return NOT_LOADED;
    }
    // SAFETY: the caller's promise.
    let Ok(program) = unsafe { CStr::from_ptr(program) }.to_str() else {
        return NO_SUCH_PROGRAM;
    };
    let arguments = (0..count as usize)
        // SAFETY: the caller's promise.
        .map(|i| argument(unsafe { CStr::from_ptr(*arguments.add(i)) }))
        .collect();
    // A panic may not leave through C.
    let code = std::panic::catch_unwind(|| main(program, arguments));
    // The library has a standard library of its own, whose output nobody else flushes.
    let _ = std::io::stdout().flush();
    match code {
        Ok(Some(code)) => c_int::from(code != ExitCode::SUCCESS),
        Ok(None) => NO_SUCH_PROGRAM,
        // What Rust's own programs return.
        Err(_) => 101,
    }
}

#[cfg(unix)]
fn argument(text: &CStr) -> OsString {
    use std::os::unix::ffi::OsStringExt;
    OsString::from_vec(text.to_bytes().to_vec())
}

#[cfg(not(unix))]
fn argument(text: &CStr) -> OsString {
    text.to_string_lossy().into_owned().into()
}

#[cfg(test)]
mod tests {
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
}
