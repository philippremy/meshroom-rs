//! Makes the table of programs from `programs.list` and, next to the executable, a link
//! `aliceVision_<name>` to it for each, so that `cargo build` leaves what Meshroom looks for.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

const LIST: &str = "programs.list";
const EXECUTABLE: &str = "alicevision";

fn main() {
    println!("cargo:rerun-if-changed={LIST}");
    println!("cargo:rerun-if-changed=build.rs");

    let list = fs::read_to_string(LIST).expect("programs.list is readable");
    let programs: Vec<[&str; 3]> = list
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let words: Vec<_> = line.split_whitespace().collect();
            words.try_into().unwrap_or_else(|_| {
                panic!("programs.list: '{line}' is not '<name> <module> <version>'")
            })
        })
        .collect();

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let mut table = String::from("const PROGRAMS: &[Program] = &[\n");
    for [name, module, version] in &programs {
        writeln!(
            table,
            "    Program {{ name: {name:?}, version: {version:?}, run: programs::{module}::run }},"
        )
        .unwrap();
    }
    table.push_str("];\n");
    fs::write(out.join("programs.rs"), table).expect("OUT_DIR is writable");

    // OUT_DIR is <target>/<profile>/build/<package>[-<hash>]/[<hash>/]out, depending on the
    // version of Cargo: the executable is in <profile>, the parent of `build`.
    let profile = out
        .ancestors()
        .find(|path| path.file_name().is_some_and(|name| name == "build"))
        .and_then(Path::parent);
    match profile {
        Some(profile) => link_programs(profile, &programs),
        None => println!("cargo:warning=no links made: unexpected build directory layout"),
    }
}

#[cfg(unix)]
fn link_programs(directory: &Path, programs: &[[&str; 3]]) {
    use std::os::unix::fs::symlink;

    let wanted: Vec<String> = programs
        .iter()
        .map(|[name, ..]| format!("aliceVision_{name}"))
        .collect();
    // Links of programs that are no longer in the list.
    if let Ok(entries) = fs::read_dir(directory) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let ours = fs::read_link(entry.path()).is_ok_and(|to| to == Path::new(EXECUTABLE));
            if ours && name.starts_with("aliceVision_") && !wanted.contains(&name) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    for name in wanted {
        let path = directory.join(&name);
        if fs::read_link(&path).is_ok_and(|to| to == Path::new(EXECUTABLE)) {
            continue;
        }
        let _ = fs::remove_file(&path);
        // Relative, so that the folder can be moved. The executable itself is linked after this.
        if let Err(error) = symlink(EXECUTABLE, &path) {
            println!("cargo:warning=cannot link {}: {error}", path.display());
        }
    }
}

#[cfg(not(unix))]
fn link_programs(_directory: &Path, _programs: &[[&str; 3]]) {
    println!("cargo:warning=links to the executable are only made on unix; copy it per program");
}
