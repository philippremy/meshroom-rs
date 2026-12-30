//! Loads a plugin's library and runs one of its programs: `meshroom-worker LIBRARY PROGRAM
//! [ARGUMENTS...]`. Packages call it `MeshroomWorker`.
//!
//! Meshroom starts one for each program, rather than loading libraries itself: a program can
//! then be stopped, can crash or run out of memory without taking Meshroom with it, has its log
//! and its statistics to itself, and may set up what there is only one of in a process.

use std::env;
use std::error::Error as _;
use std::ffi::{CString, OsString, c_int};
use std::path::Path;
use std::process::exit;

use libloading::Library;
use meshroom_plugin::{LIBRARY_VARIABLE, NOT_LOADED, Run, SYMBOL, VERSION};

av_system::check_processor!();

fn main() {
    let mut arguments = env::args_os().skip(1);
    let (Some(library), Some(program)) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: meshroom-worker <library> <program> [arguments...]");
        exit(2);
    };
    // macOS takes no relative ones in a program with the hardened runtime.
    let library = std::path::absolute(&library).unwrap_or_else(|_| library.into());
    // SAFETY: there is no other thread yet.
    unsafe { env::set_var(LIBRARY_VARIABLE, &library) };
    match run(&library, program, arguments) {
        Ok(code) => exit(code),
        Err(error) => {
            eprintln!("cannot run a program of '{}': {error}", library.display());
            exit(NOT_LOADED);
        }
    }
}

fn run(
    library: &Path,
    program: OsString,
    arguments: impl Iterator<Item = OsString>,
) -> Result<c_int, String> {
    let program = c_string(program)?;
    let arguments: Vec<CString> = arguments.map(c_string).collect::<Result<_, _>>()?;
    let pointers: Vec<_> = arguments.iter().map(|a| a.as_ptr()).collect();
    let count = u32::try_from(pointers.len()).map_err(|e| e.to_string())?;
    // SAFETY: the plugin is trusted with this process, as an executable of its would be.
    let library = unsafe { open(library) }.map_err(reason)?;
    // SAFETY: the interface of `meshroom-plugin` says that this is the function's type.
    let run = unsafe { library.get::<Run>(SYMBOL) }.map_err(reason)?;
    // SAFETY: C strings, which live as long as the call.
    let code = unsafe { run(VERSION, program.as_ptr(), count, pointers.as_ptr()) };
    // Not unloaded: its threads may still run until the process ends.
    std::mem::forget(library);
    Ok(code)
}

/// The system's own words, which the error keeps to its source.
fn reason(error: libloading::Error) -> String {
    match error.source() {
        Some(source) => format!("{error}: {source}"),
        None => error.to_string(),
    }
}

/// Every symbol looked up now, so that a library that lacks one does not start, and none given
/// to other libraries.
#[cfg(unix)]
unsafe fn open(path: &Path) -> Result<Library, libloading::Error> {
    use libloading::os::unix;
    // SAFETY: the caller's promise.
    unsafe { unix::Library::open(Some(path), unix::RTLD_NOW | unix::RTLD_LOCAL) }.map(Library::from)
}

/// With the libraries next to it, and none from the working folder or `PATH`.
#[cfg(windows)]
unsafe fn open(path: &Path) -> Result<Library, libloading::Error> {
    use libloading::os::windows;
    let flags =
        windows::LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | windows::LOAD_LIBRARY_SEARCH_DEFAULT_DIRS;
    // SAFETY: the caller's promise.
    unsafe { windows::Library::load_with_flags(path, flags) }.map(Library::from)
}

#[cfg(unix)]
fn c_string(text: OsString) -> Result<CString, String> {
    use std::os::unix::ffi::OsStringExt;
    CString::new(text.into_vec()).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn c_string(text: OsString) -> Result<CString, String> {
    let text = text
        .into_string()
        .map_err(|text| format!("'{}' is not Unicode", text.display()))?;
    CString::new(text).map_err(|e| e.to_string())
}
