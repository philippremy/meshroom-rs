//! Lists the node description files, to compile them into the library.

use std::{env, fs, path::Path};

fn main() {
    let nodes = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("nodes");
    println!("cargo::rerun-if-changed=nodes");
    let mut names: Vec<String> = fs::read_dir(&nodes)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".json"))
        .collect();
    names.sort();
    let mut list = String::from("&[\n");
    for name in names {
        let path = nodes.join(&name);
        list += &format!("    ({name:?}, include_str!({path:?})),\n");
    }
    list += "]\n";
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("nodes.rs");
    fs::write(out, list).unwrap();
}
