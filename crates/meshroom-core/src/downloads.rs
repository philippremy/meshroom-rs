//! Data that AliceVision's programs and plugins need but that is too large to
//! ship, such as the vocabulary tree: downloaded when wanted into one folder
//! for all projects, and checked as upstream's build checks it, against a
//! SHA-256. A variable set in the environment takes precedence over a download.

use std::{
    borrow::Cow,
    collections::HashMap,
    env,
    fs::{self, File},
    io::{BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};

use serde::Deserialize;
use sha2::{Digest, Sha256};

type Text = Cow<'static, str>;

/// Files to download, and the variable whose value is their path.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Download {
    pub name: Text,
    /// What it is for, for the user.
    pub purpose: Text,
    /// The variable that nodes' values use, as `${NAME}`.
    pub variable: Text,
    /// A folder of its own for the files, which is then the variable's value.
    /// Without one, that is the path of the only file.
    #[serde(default)]
    pub folder: Option<Text>,
    pub files: Cow<'static, [DownloadFile]>,
    /// What the user has to agree to first.
    #[serde(default)]
    pub license: Option<License>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DownloadFile {
    pub file: Text,
    pub url: Text,
    pub sha256: Text,
    pub size: u64,
    /// For a ZIP archive: what to take from it. It is not kept itself then.
    #[serde(skip)]
    pub unpack: Option<Unpack>,
}

/// Files to take from an archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unpack {
    /// The folder in the archive that they are in.
    pub root: &'static str,
    /// Their paths, there as well as in the download's folder, and sizes.
    pub files: &'static [(&'static str, u64)],
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct License {
    pub name: Text,
    /// Where its text is, in the plugin's folder.
    pub file: Text,
    /// Its text, read when the plugin is.
    #[serde(skip)]
    pub text: String,
}

/// The vocabulary tree that image matching uses to find which images look
/// alike, at the commit upstream's build pins (`src/cmake/VocTree.cmake`).
pub const VOCABULARY_TREE: Download = Download {
    name: Cow::Borrowed("Vocabulary Tree"),
    purpose: Cow::Borrowed("Image matching uses it to find which images show the same things."),
    variable: Cow::Borrowed("ALICEVISION_VOCTREE"),
    folder: None,
    files: Cow::Borrowed(&[DownloadFile {
        file: Cow::Borrowed("vlfeat_K80L3.SIFT.tree"),
        url: Cow::Borrowed(
            "https://gitlab.com/alicevision/trainedVocabularyTreeData/-/raw/\
             f934e8252360c7d2d274c3902db9702e74a42560/vlfeat_K80L3.SIFT.tree",
        ),
        sha256: Cow::Borrowed("4ae79c2170fbb54a00195f866f2b4213ea2b4bc303f451b6b360709a1d194cb8"),
        size: 265_980_252,
        unpack: None,
    }]),
    license: None,
};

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
    Some(data_folder()?.join("Downloads"))
}

/// Meshroom's folder for application data.
pub fn data_folder() -> Option<PathBuf> {
    let some = |name| {
        env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let data = if cfg!(target_os = "macos") {
        some("HOME")?.join("Library/Application Support")
    } else if cfg!(windows) {
        some("LOCALAPPDATA")?
    } else {
        some("XDG_DATA_HOME").or_else(|| some("HOME").map(|h| h.join(".local/share")))?
    };
    Some(data.join("AliceVision").join("Meshroom"))
}

impl Download {
    /// How large all its files are.
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// How large it is once it is downloaded.
    pub fn size_there(&self) -> u64 {
        let size = |file: &DownloadFile| match &file.unpack {
            Some(unpack) => unpack.files.iter().map(|(_, size)| size).sum(),
            None => file.size,
        };
        self.files.iter().map(size).sum()
    }

    /// The folder its files are in, for downloads in `folder`.
    fn place(&self, folder: &Path) -> PathBuf {
        match &self.folder {
            Some(own) => folder.join(&**own),
            None => folder.to_owned(),
        }
    }

    /// The variable's value: where it is, or would be, in `folder`.
    pub fn path(&self, folder: &Path) -> PathBuf {
        match (&self.folder, &self.files[..]) {
            (None, [file, ..]) => folder.join(&*file.file),
            _ => self.place(folder),
        }
    }

    /// [`path`](Self::path), if all of it is there whole.
    pub fn find(&self, folder: &Path) -> Option<PathBuf> {
        let place = self.place(folder);
        let whole = self.files.iter().all(|f| f.is_whole(&place));
        whole.then(|| self.path(folder))
    }

    /// Downloads what is not there yet into `folder`, counting the bytes there
    /// are in `received`, until done or `stop` is set. A file is written beside
    /// its place and moved there once its SHA-256 is right.
    pub fn fetch(
        &self,
        folder: &Path,
        received: &AtomicU64,
        stop: &AtomicBool,
    ) -> Result<PathBuf, String> {
        let place = self.place(folder);
        fs::create_dir_all(&place)
            .map_err(|e| format!("cannot create '{}': {e}", place.display()))?;
        let mut before = 0;
        for file in &*self.files {
            if !file.is_whole(&place) {
                file.fetch(&place, before, received, stop)?;
            }
            before += file.size;
            received.store(before, Ordering::Relaxed);
        }
        Ok(self.path(folder))
    }

    /// Removes its files from `folder`, and their own folder if nothing else
    /// is in it.
    pub fn remove(&self, folder: &Path) -> std::io::Result<()> {
        let place = self.place(folder);
        let remove = |file: &str| match fs::remove_file(place.join(file)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
        for file in &*self.files {
            remove(&file.file)?;
            for (path, _) in file.unpack.iter().flat_map(|unpack| unpack.files) {
                remove(path)?;
                // Those that are empty now, up to the download's own.
                let folders = Path::new(path).ancestors().skip(1);
                for folder in folders.filter(|folder| !folder.as_os_str().is_empty()) {
                    let _ = fs::remove_dir(place.join(folder));
                }
            }
        }
        if self.folder.is_some() {
            let _ = fs::remove_dir(place);
        }
        Ok(())
    }

    /// Whether a command still holds its variable: it is not set.
    pub fn needed_by(&self, command: &str) -> bool {
        command.contains(&format!("${{{}}}", self.variable))
    }
}

/// How often a download that is cut off is continued without anything coming, and how long it
/// waits before the first time.
const RETRIES: u32 = 4;
const RETRY: Duration = Duration::from_secs(1);
/// How long one connection may take before the download goes on over another: a dead one would
/// be waited for without end.
const CONNECTION: Duration = Duration::from_secs(300);

impl DownloadFile {
    pub fn is_whole(&self, place: &Path) -> bool {
        let is_there = |file: &str, size| {
            fs::metadata(place.join(file)).is_ok_and(|metadata| metadata.len() == size)
        };
        match &self.unpack {
            Some(unpack) => (unpack.files.iter()).all(|&(file, size)| is_there(file, size)),
            None => is_there(&self.file, self.size),
        }
    }

    /// Downloads it into the folder `place`, and unpacks it if it is to be;
    /// `before` is what `received` starts from.
    pub fn fetch(
        &self,
        place: &Path,
        before: u64,
        received: &AtomicU64,
        stop: &AtomicBool,
    ) -> Result<(), String> {
        let path = place.join(&*self.file);
        let partial = place.join(format!("{}.part", self.file));
        let moved = self
            .fetch_to(&partial, before, received, stop)
            .and_then(|()| match &self.unpack {
                Some(unpack) => unpack.unpack(&partial, place),
                None => fs::rename(&partial, &path)
                    .map_err(|e| format!("cannot move it to '{}': {e}", path.display())),
            });
        if moved.is_err() || self.unpack.is_some() {
            let _ = fs::remove_file(&partial);
        }
        moved
    }

    fn fetch_to(
        &self,
        partial: &Path,
        before: u64,
        received: &AtomicU64,
        stop: &AtomicBool,
    ) -> Result<(), String> {
        use ureq::config::IpFamily;
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        let agent = |family| {
            // The system's TLS and certificates (Security.framework on macOS).
            let tls = TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build();
            ureq::Agent::config_builder()
                .tls_config(tls)
                .ip_family(family)
                .timeout_connect(Some(Duration::from_secs(30)))
                .timeout_recv_body(Some(CONNECTION))
                .build()
                .new_agent()
        };
        // ModelScope's servers for IPv6 were ten times slower than those for IPv4.
        let mut any_family = false;
        let mut client = agent(IpFamily::Ipv4Only);
        let file = File::create(partial)
            .map_err(|e| format!("cannot write '{}': {e}", partial.display()))?;
        let mut file = BufWriter::new(file);
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 1 << 16];
        let mut total = 0;
        received.store(before, Ordering::Relaxed);
        // How often it was cut off since something came.
        let mut failures = 0;
        while total < self.size {
            if failures > 0 {
                // Longer each time, but not deaf to `stop`.
                for _ in 0..(failures * failures * 4) {
                    if stop.load(Ordering::Relaxed) {
                        return Err("stopped".into());
                    }
                    std::thread::sleep(RETRY / 4);
                }
            }
            let mut request = client.get(&*self.url);
            if total > 0 {
                request = request.header("Range", format!("bytes={total}-"));
            }
            let response = match request.call() {
                Ok(response) => response,
                Err(error) => {
                    let refused = matches!(error, ureq::Error::StatusCode(400..500));
                    if !refused && !any_family {
                        any_family = true;
                        client = agent(IpFamily::Any);
                        continue;
                    }
                    failures += 1;
                    if total == 0 || refused || failures > RETRIES {
                        return Err(format!("cannot download {}: {error}", self.url));
                    }
                    continue;
                }
            };
            if total > 0 && response.status() != 206 {
                return Err("the download was cut off, and the server cannot continue it".into());
            }
            let mut body = (response.into_body().into_reader()).take(self.size + 1 - total);
            let start = total;
            let end = loop {
                if stop.load(Ordering::Relaxed) {
                    return Err("stopped".into());
                }
                let read = match body.read(&mut buffer) {
                    Ok(0) => break None,
                    Ok(read) => read,
                    Err(error) => break Some(error),
                };
                hash.update(&buffer[..read]);
                file.write_all(&buffer[..read])
                    .map_err(|e| format!("cannot write '{}': {e}", partial.display()))?;
                total += read as u64;
                received.store(before + total, Ordering::Relaxed);
            };
            failures = if total > start { 1 } else { failures + 1 };
            match end {
                Some(error) if failures > RETRIES => {
                    return Err(format!("the download failed: {error}"));
                }
                None if failures > RETRIES => break,
                _ => {}
            }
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
}

impl Unpack {
    /// Each file is written beside its place and moved there once it is whole;
    /// the archive itself was checked before.
    fn unpack(&self, archive: &Path, place: &Path) -> Result<(), String> {
        let damaged = |e: zip::result::ZipError| format!("the archive cannot be read: {e}");
        let file = File::open(archive).map_err(|e| format!("cannot open the archive: {e}"))?;
        let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(damaged)?;
        for (path, size) in self.files {
            let target = place.join(path);
            let failed = |e| format!("cannot write '{}': {e}", target.display());
            if let Some(folder) = target.parent() {
                fs::create_dir_all(folder).map_err(failed)?;
            }
            let packed = format!("{}/{path}", self.root);
            let packed = archive.by_name(&packed).map_err(damaged)?;
            let partial = target.with_added_extension("part");
            let written = File::create(&partial)
                .and_then(|mut file| std::io::copy(&mut packed.take(size + 1), &mut file))
                .and_then(|written| {
                    if written != *size {
                        return Err(std::io::Error::other("it has another size than expected"));
                    }
                    fs::rename(&partial, &target)
                });
            if written.is_err() {
                let _ = fs::remove_file(&partial);
            }
            written.map_err(failed)?;
        }
        Ok(())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Gives a program started for a node the variables of downloads that it reads
/// itself.
pub fn pass_on(environment: &HashMap<String, String>, command: &mut std::process::Command) {
    let name = &*crate::gstreamer::GSTREAMER.variable;
    if let Some(value) = environment.get(name) {
        command.env(name, value);
    }
}

/// Sets the variables of those `downloads` that are in `folder` and that
/// `environment` does not set already.
pub fn fill<'a>(
    environment: &mut HashMap<String, String>,
    folder: &Path,
    downloads: impl IntoIterator<Item = &'a Download>,
) {
    for download in downloads {
        if environment
            .get(&*download.variable)
            .is_some_and(|v| !v.is_empty())
        {
            continue;
        }
        if let Some(path) = download.find(folder) {
            environment.insert(
                download.variable.clone().into_owned(),
                path.display().to_string(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gstreamer::GSTREAMER;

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
        fill(&mut environment, &folder, [&VOCABULARY_TREE]);
        assert!(environment.is_empty());

        // Only a whole file counts.
        let path = VOCABULARY_TREE.path(&folder);
        File::create(&path).unwrap().set_len(10).unwrap();
        fill(&mut environment, &folder, [&VOCABULARY_TREE]);
        assert!(environment.is_empty());
        File::create(&path)
            .unwrap()
            .set_len(VOCABULARY_TREE.size())
            .unwrap();
        fill(&mut environment, &folder, [&VOCABULARY_TREE]);
        assert_eq!(
            environment["ALICEVISION_VOCTREE"],
            path.display().to_string()
        );

        let mut set = HashMap::from([("ALICEVISION_VOCTREE".into(), "/mine.tree".into())]);
        fill(&mut set, &folder, [&VOCABULARY_TREE]);
        assert_eq!(set["ALICEVISION_VOCTREE"], "/mine.tree");
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_command_needs_what_it_does_not_have() {
        let command = "aliceVision_imageMatching --tree \"${ALICEVISION_VOCTREE}\"";
        assert!(VOCABULARY_TREE.needed_by(command));
        assert!(!VOCABULARY_TREE.needed_by("aliceVision_imageMatching --tree \"/a.tree\""));
    }

    #[test]
    fn several_files_have_a_folder() {
        let file = |name: &str, size| DownloadFile {
            file: name.to_owned().into(),
            // Nothing answers there.
            url: "http://127.0.0.1:9/".into(),
            sha256: "".into(),
            size,
            unpack: None,
        };
        let model = Download {
            name: "Model".into(),
            purpose: "".into(),
            variable: "MODEL".into(),
            folder: Some("model-1".into()),
            files: vec![file("a", 3), file("b", 4)].into(),
            license: None,
        };
        let folder = scratch("several");
        let own = folder.join("model-1");
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join("a"), "abc").unwrap();
        assert_eq!(model.find(&folder), None);
        // Only what is missing is fetched, and what is there stays.
        let received = AtomicU64::new(0);
        let failed = model.fetch(&folder, &received, &AtomicBool::new(false));
        assert!(failed.is_err());
        assert_eq!(received.load(Ordering::Relaxed), 3);
        assert!(own.join("a").is_file() && !own.join("b.part").exists());

        fs::write(own.join("b"), "abcd").unwrap();
        assert_eq!(model.find(&folder), Some(own.clone()));
        assert_eq!(model.size(), 7);
        let mut environment = HashMap::new();
        fill(&mut environment, &folder, [&model]);
        assert_eq!(environment["MODEL"], own.display().to_string());
        model.remove(&folder).unwrap();
        assert!(!own.exists());
        let _ = fs::remove_dir_all(&folder);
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
        assert_eq!(received.load(Ordering::Relaxed), VOCABULARY_TREE.size());
        let _ = fs::remove_dir_all(&folder);
    }

    /// Downloads GStreamer (107 MB): set `MESHROOM_DOWNLOAD_CHECK=1`.
    #[test]
    #[ignore]
    fn gstreamer_downloads() {
        if env::var_os("MESHROOM_DOWNLOAD_CHECK").is_none() {
            return;
        }
        let folder = scratch("gstreamer");
        let received = AtomicU64::new(0);
        let path = GSTREAMER
            .fetch(&folder, &received, &AtomicBool::new(false))
            .unwrap();
        assert_eq!(GSTREAMER.find(&folder), Some(path.clone()));
        assert_eq!(received.load(Ordering::Relaxed), GSTREAMER.size());
        // No archive is left.
        assert_eq!(fs::read_dir(&path).unwrap().count(), 2);
        GSTREAMER.remove(&folder).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn only_what_is_wanted_is_taken_from_an_archive() {
        let place = scratch("unpack");
        let archive = place.join("a.zip");
        let mut writer = zip::ZipWriter::new(File::create(&archive).unwrap());
        for (name, text) in [("a/x/one", "one"), ("a/two", "two"), ("a/three", "three")] {
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file(name, options).unwrap();
            writer.write_all(text.as_bytes()).unwrap();
        }
        writer.finish().unwrap();
        let files: &[(&str, u64)] = &[("x/one", 3), ("two", 3)];
        let unpack = Unpack { root: "a", files };
        unpack.unpack(&archive, &place).unwrap();
        assert_eq!(fs::read(place.join("x/one")).unwrap(), b"one");
        assert!(place.join("two").is_file() && !place.join("three").exists());
        // Neither one of another size nor a missing one is accepted.
        let wrong: [&[(&str, u64)]; 2] = [&[("three", 4)], &[("four", 4)]];
        for files in wrong {
            assert!(
                Unpack { root: "a", files }
                    .unpack(&archive, &place)
                    .is_err()
            );
            assert_eq!(fs::read_dir(&place).unwrap().count(), 3);
        }
        let _ = fs::remove_dir_all(&place);
    }

    /// A server that hangs up in the middle, twice, before it gives the rest.
    #[test]
    fn a_download_that_is_cut_off_is_continued() {
        use std::io::{BufRead, BufReader};
        let data: Vec<u8> = (0..300_000_u32).map(|i| (i % 251) as u8).collect();
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file", server.local_addr().unwrap());
        let sent = data.clone();
        let serve = std::thread::spawn(move || {
            let mut starts = Vec::new();
            while starts.len() < 3 {
                let (mut stream, _) = server.accept().unwrap();
                let mut start = 0;
                for line in BufReader::new(&stream).lines() {
                    let line = line.unwrap().to_lowercase();
                    if let Some(range) = line.strip_prefix("range: bytes=") {
                        start = range.trim_end_matches('-').parse().unwrap();
                    }
                    if line.is_empty() {
                        break;
                    }
                }
                starts.push(start);
                let status = if start > 0 {
                    "206 Partial Content"
                } else {
                    "200 OK"
                };
                let rest = &sent[start..];
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n",
                    rest.len()
                );
                stream.write_all(head.as_bytes()).unwrap();
                let some = if starts.len() < 3 {
                    100_000
                } else {
                    rest.len()
                };
                stream.write_all(&rest[..some]).unwrap();
            }
            starts
        });
        let place = scratch("cut-off");
        let file = DownloadFile {
            file: "file".into(),
            url: url.into(),
            sha256: hex(&Sha256::digest(&data)).into(),
            size: data.len() as u64,
            unpack: None,
        };
        let received = AtomicU64::new(0);
        file.fetch(&place, 0, &received, &AtomicBool::new(false))
            .unwrap();
        assert_eq!(serve.join().unwrap(), [0, 100_000, 200_000]);
        assert_eq!(received.load(Ordering::Relaxed), file.size);
        assert_eq!(fs::read(place.join("file")).unwrap(), data);
        fs::remove_dir_all(place).unwrap();
    }
}
