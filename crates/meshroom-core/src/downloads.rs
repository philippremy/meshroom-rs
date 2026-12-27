//! Data that AliceVision's programs need but that is too large to ship, such
//! as the vocabulary tree: downloaded when wanted into one folder for all
//! projects, and checked as upstream's build checks it, against a SHA-256.
//! A variable set in the environment takes precedence over a download.

use std::{
    collections::HashMap,
    env,
    fs::{self, File},
    io::{BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};

use sha2::{Digest, Sha256};

/// A file to download, and the variable whose value is its path.
#[derive(Debug, PartialEq, Eq)]
pub struct Download {
    pub name: &'static str,
    /// What it is for, for the user.
    pub purpose: &'static str,
    /// The variable that nodes' values use, as `${NAME}`.
    pub variable: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub size: u64,
}

/// The vocabulary tree that image matching uses to find which images look
/// alike, at the commit upstream's build pins (`src/cmake/VocTree.cmake`).
pub const VOCABULARY_TREE: Download = Download {
    name: "Vocabulary Tree",
    purpose: "Image matching uses it to find which images show the same things.",
    variable: "ALICEVISION_VOCTREE",
    file: "vlfeat_K80L3.SIFT.tree",
    url: "https://gitlab.com/alicevision/trainedVocabularyTreeData/-/raw/\
          f934e8252360c7d2d274c3902db9702e74a42560/vlfeat_K80L3.SIFT.tree",
    sha256: "4ae79c2170fbb54a00195f866f2b4213ea2b4bc303f451b6b360709a1d194cb8",
    size: 265_980_252,
};

/// Everything that can be downloaded.
pub const ALL: &[Download] = &[VOCABULARY_TREE];

/// The folder downloads go to: `MESHROOM_DOWNLOADS` if set, else Meshroom's
/// folder for application data.
pub fn folder() -> Option<PathBuf> {
    let some = |name| {
        env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if let Some(folder) = some("MESHROOM_DOWNLOADS") {
        return Some(folder);
    }
    let data = if cfg!(target_os = "macos") {
        some("HOME")?.join("Library/Application Support")
    } else if cfg!(windows) {
        some("LOCALAPPDATA")?
    } else {
        some("XDG_DATA_HOME").or_else(|| some("HOME").map(|h| h.join(".local/share")))?
    };
    Some(data.join("AliceVision").join("Meshroom").join("Downloads"))
}

impl Download {
    /// Where it is, or would be, in `folder`.
    pub fn path(&self, folder: &Path) -> PathBuf {
        folder.join(self.file)
    }

    /// The downloaded file in `folder`, if it is there whole.
    pub fn find(&self, folder: &Path) -> Option<PathBuf> {
        let path = self.path(folder);
        let size = fs::metadata(&path).ok()?.len();
        (size == self.size).then_some(path)
    }

    /// Downloads it into `folder`, counting the bytes received in `received`,
    /// until done or `stop` is set. The file is written beside its place and
    /// moved there once its SHA-256 is right.
    pub fn fetch(
        &self,
        folder: &Path,
        received: &AtomicU64,
        stop: &AtomicBool,
    ) -> Result<PathBuf, String> {
        fs::create_dir_all(folder)
            .map_err(|e| format!("cannot create '{}': {e}", folder.display()))?;
        let path = self.path(folder);
        let partial = folder.join(format!("{}.part", self.file));
        let result = self.fetch_to(&partial, received, stop);
        match result {
            Ok(()) => match fs::rename(&partial, &path) {
                Ok(()) => Ok(path),
                Err(e) => Err(format!("cannot move it to '{}': {e}", path.display())),
            },
            Err(error) => {
                let _ = fs::remove_file(&partial);
                Err(error)
            }
        }
    }

    fn fetch_to(
        &self,
        partial: &Path,
        received: &AtomicU64,
        stop: &AtomicBool,
    ) -> Result<(), String> {
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        // The system's TLS and certificates (Security.framework on macOS).
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_recv_body(None)
            .build()
            .new_agent();
        let response = agent
            .get(self.url)
            .call()
            .map_err(|e| format!("cannot download {}: {e}", self.url))?;
        let mut body = response.into_body().into_reader().take(self.size + 1);
        let file = File::create(partial)
            .map_err(|e| format!("cannot write '{}': {e}", partial.display()))?;
        let mut file = BufWriter::new(file);
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 1 << 16];
        let mut total = 0;
        received.store(0, Ordering::Relaxed);
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err("stopped".into());
            }
            let read = body
                .read(&mut buffer)
                .map_err(|e| format!("the download failed: {e}"))?;
            if read == 0 {
                break;
            }
            hash.update(&buffer[..read]);
            file.write_all(&buffer[..read])
                .map_err(|e| format!("cannot write '{}': {e}", partial.display()))?;
            total += read as u64;
            received.store(total, Ordering::Relaxed);
        }
        file.flush()
            .map_err(|e| format!("cannot write '{}': {e}", partial.display()))?;
        if total != self.size {
            return Err(format!("received {total} bytes instead of {}", self.size));
        }
        let hash = hex(&hash.finalize());
        if hash != self.sha256 {
            return Err(format!(
                "the file is damaged: its SHA-256 is {hash}, not {}",
                self.sha256
            ));
        }
        Ok(())
    }

    /// Whether a command still holds its variable: it is not set.
    pub fn needed_by(&self, command: &str) -> bool {
        command.contains(&format!("${{{}}}", self.variable))
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Sets the variables of what was downloaded into `folder` that `environment`
/// does not set already.
pub fn fill(environment: &mut HashMap<String, String>, folder: &Path) {
    for download in ALL {
        if environment
            .get(download.variable)
            .is_some_and(|v| !v.is_empty())
        {
            continue;
        }
        if let Some(path) = download.find(folder) {
            environment.insert(download.variable.into(), path.display().to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/meshroom-test/downloads")
            .join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn downloads_fill_only_unset_variables() {
        let folder = scratch("fill");
        let mut environment = HashMap::new();
        fill(&mut environment, &folder);
        assert!(environment.is_empty());

        // Only a whole file counts.
        let path = VOCABULARY_TREE.path(&folder);
        File::create(&path).unwrap().set_len(10).unwrap();
        fill(&mut environment, &folder);
        assert!(environment.is_empty());
        File::create(&path)
            .unwrap()
            .set_len(VOCABULARY_TREE.size)
            .unwrap();
        fill(&mut environment, &folder);
        assert_eq!(
            environment["ALICEVISION_VOCTREE"],
            path.display().to_string()
        );

        let mut set = HashMap::from([("ALICEVISION_VOCTREE".into(), "/mine.tree".into())]);
        fill(&mut set, &folder);
        assert_eq!(set["ALICEVISION_VOCTREE"], "/mine.tree");
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_command_needs_what_it_does_not_have() {
        let command = "aliceVision_imageMatching --tree \"${ALICEVISION_VOCTREE}\"";
        assert!(VOCABULARY_TREE.needed_by(command));
        assert!(!VOCABULARY_TREE.needed_by("aliceVision_imageMatching --tree \"/a.tree\""));
    }

    /// Downloads the vocabulary tree (266 MB): set `MESHROOM_DOWNLOAD_CHECK=1`.
    #[test]
    #[ignore]
    fn the_vocabulary_tree_downloads() {
        if env::var_os("MESHROOM_DOWNLOAD_CHECK").is_none() {
            return;
        }
        let folder = scratch("fetch");
        let received = AtomicU64::new(0);
        let path = VOCABULARY_TREE
            .fetch(&folder, &received, &AtomicBool::new(false))
            .unwrap();
        assert_eq!(VOCABULARY_TREE.find(&folder), Some(path));
        assert_eq!(received.load(Ordering::Relaxed), VOCABULARY_TREE.size);
        let _ = fs::remove_dir_all(&folder);
    }
}
