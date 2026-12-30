use super::*;

fn scratch(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/meshroom-test/downloads")
        // The bundler has these tests too, which may run at the same time.
        .join(env!("CARGO_PKG_NAME"))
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
    assert!(
        env::var_os("MESHROOM_DOWNLOAD_CHECK").is_some(),
        "set MESHROOM_DOWNLOAD_CHECK=1"
    );
    let folder = scratch("fetch");
    let received = AtomicU64::new(0);
    let path = VOCABULARY_TREE
        .fetch(&folder, &received, &AtomicBool::new(false))
        .unwrap();
    assert_eq!(VOCABULARY_TREE.find(&folder), Some(path));
    assert_eq!(received.load(Ordering::Relaxed), VOCABULARY_TREE.size());
    let _ = fs::remove_dir_all(&folder);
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
