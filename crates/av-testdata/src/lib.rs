//! Finds the test data of the submodule `test-data`, which is fetched only when wanted. Only for
//! tests: a dependency under `[dev-dependencies]`.

use std::path::{Path, PathBuf};

/// The path of a file or folder in `test-data`.
///
/// # Panics
///
/// Says how to fetch the data if it is not there, so that no test passes without it.
pub fn path(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-data");
    let path = root.join(name);
    assert!(
        path.exists(),
        "{name} is not in test-data. Fetch it with:\n    \
         git submodule update --init --checkout test-data"
    );
    path
}
