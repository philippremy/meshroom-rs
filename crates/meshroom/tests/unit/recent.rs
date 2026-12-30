use super::*;

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/meshroom-test")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn settings_as_qt_writes_them() {
    let upstream = "[General]\nwindowWidth=1280\n\n[RecentFiles]\n\
                        ImagesFolders\\1\\path=/images\nImagesFolders\\size=1\n\
                        Projects\\1\\filepath=/a/b.mg\nProjects\\2\\filepath=\"/c, d/e.mg\"\n\
                        Projects\\size=2\n\n[Docking]\nx=1\n";
    assert_eq!(read_list(upstream), ["/a/b.mg", "/c, d/e.mg"]);
    let written = write_list(upstream, &["/new.mg".into(), "/a/b.mg".into()]);
    assert_eq!(read_list(&written), ["/new.mg", "/a/b.mg"]);
    assert!(written.contains("windowWidth=1280") && written.contains("[Docking]\nx=1"));
    assert!(written.contains("ImagesFolders\\size=1"));
    assert!(!written.contains("e.mg"));
    let fresh = write_list("", &["C:\\x\\\"q\".mg".into(), " @lead".into()]);
    assert_eq!(read_list(&fresh), ["C:\\x\\\"q\".mg", " @lead"]);
    assert_eq!(escape("a;b"), "\"a;b\"");
    assert_eq!(escape("@x"), "@@x");
}

#[test]
fn status_of_a_project() {
    let dir = folder("recent");
    let cache = dir.join("MeshroomCache");
    let status = |node: &str, uid: &str, file: &str, text: &str| {
        let folder = cache.join(node).join(uid);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(file), text).unwrap();
    };
    status("CameraInit", "a", "0.status", r#"{"status": "SUCCESS"}"#);
    status(
        "FeatureExtraction",
        "b",
        "0.status",
        r#"{"status": "SUCCESS"}"#,
    );
    status(
        "FeatureExtraction",
        "b",
        "1.status",
        r#"{"status": "RUNNING", "execMode": "EXTERN"}"#,
    );
    let project = dir.join("p.mg");
    let write = |graph: &str| {
        let text = format!(
            r#"{{"header": {{"sourceTemplate": {{"name": "photogrammetry", "plugin": null}}}},
                    "graph": {graph}}}"#
        );
        fs::write(&project, text).unwrap();
    };
    write(
        r#"{"CameraInit_1": {"nodeType": "CameraInit", "uid": "a",
                  "inputs": {"viewpoints": [{"path": "/i/1.jpg"}, {"path": "/i/2.jpg"}]}},
                "FeatureExtraction_1": {"nodeType": "FeatureExtraction", "uid": "b"},
                "Backdrop_1": {"nodeType": "Backdrop", "uid": "c"},
                "Meshing_1": {"nodeType": "Meshing", "uids": {"0": "d"}}}"#,
    );
    let File::Read(info) = read_file(&project) else {
        panic!("not read");
    };
    assert_eq!(info.source_template.as_deref(), Some("photogrammetry"));
    assert_eq!((info.image_count, info.thumbnail.as_str()), (2, "/i/1.jpg"));
    assert_eq!(info.status, Status::Running);
    assert!(info.on_farm);
    assert_eq!((info.computed_nodes, info.total_nodes), (1, 3));
    assert_eq!(info.progress, 2.0 / 4.0);
    status("Meshing", "d", "0.status", r#"{"status": "ERROR"}"#);
    let File::Read(info) = read_file(&project) else {
        panic!("not read");
    };
    assert_eq!(
        (info.status, info.failed_node.as_str()),
        (Status::Failed, "Meshing_1")
    );
    write("[]");
    assert_eq!(read_file(&project), File::Unreadable);
    assert_eq!(read_file(&dir.join("gone.mg")), File::Missing);
    fs::write(&project, r#"{"header": {}}"#).unwrap();
    let File::Read(info) = read_file(&project) else {
        panic!("not read");
    };
    assert_eq!((info.total_nodes, info.status), (0, Status::NotComputed));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dates() {
    let paris = jiff::tz::TimeZone::get("Europe/Paris").unwrap();
    let at = |text: &str| {
        text.parse::<jiff::ZonedDateTime>()
            .unwrap()
            .timestamp()
            .as_millisecond()
    };
    let now = at("2026-12-20T00:30[Europe/Paris]");
    let date = |when: &str| date_text_in(at(when), now, &paris);
    assert_eq!(date("2026-12-20T00:05[Europe/Paris]"), "Today, 00:05");
    // Still the 19th in UTC: the day is the local one.
    assert_eq!(date("2026-12-19T23:50[Europe/Paris]"), "Yesterday");
    assert_eq!(date("2026-10-04T12:00[Europe/Paris]"), "Oct 4");
    assert_eq!(date("2025-10-14T12:00[Europe/Paris]"), "Oct 14, 2025");
    assert_eq!(date_text_in(0, now, &paris), "");
}

/// Qt reads what is written there; checked with PySide6's `QSettings`.
/// Writes a throwaway domain of the user's preferences, so run on demand.
#[cfg(target_os = "macos")]
#[test]
#[ignore]
fn macos_preferences() {
    let domain = "com.alicevisionporttest.MeshroomPortTest";
    let settings = Settings::Defaults(domain.into());
    let mut preferences = macos::export(domain).unwrap();
    preferences.insert(
        "General.windowWidth".into(),
        plist::Value::Integer(1280.into()),
    );
    macos::import(domain, &preferences).unwrap();
    settings
        .write(&["/a/b.mg".into(), "/c, d/e.mg".into()])
        .unwrap();
    settings
        .write(&["/x.y/z.mg".into(), "/a/b.mg".into()])
        .unwrap();
    assert_eq!(settings.read(), ["/x.y/z.mg", "/a/b.mg"]);
    let kept = macos::export(domain).unwrap();
    assert!(kept.contains_key("General.windowWidth"));
    assert!(!kept.contains_key("RecentFiles.Projects.3.filepath"));
    let _ = std::process::Command::new("defaults")
        .args(["delete", domain])
        .status();
    // `defaults delete` leaves the file, empty.
    if let Some(home) = env::var_os("HOME") {
        let file = Path::new(&home).join(format!("Library/Preferences/{domain}.plist"));
        let _ = fs::remove_file(file);
    }
}

#[test]
fn kept_and_reread() {
    let dir = folder("recent-list");
    let ctx = egui::Context::default();
    let file = dir.join("AliceVision/Meshroom.ini");
    let mut recent = Recent::with(&ctx, Some(Settings::Ini(file)));
    let a = dir.join("a.mg");
    fs::write(&a, r#"{"header": {}, "graph": {}}"#).unwrap();
    recent.add(&a);
    recent.add(&dir.join("b.mg"));
    recent.add(&a);
    let paths: Vec<&str> = recent.entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(
        paths,
        [a.to_str().unwrap(), dir.join("b.mg").to_str().unwrap()]
    );
    let text = fs::read_to_string(dir.join("AliceVision/Meshroom.ini")).unwrap();
    assert_eq!(read_list(&text).len(), 2);
    for _ in 0..200 {
        recent.poll();
        if recent.entries.iter().all(|e| e.file.is_some()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(matches!(recent.entries[0].file, Some(File::Read(_))));
    assert_eq!(recent.entries[1].file, Some(File::Missing));
    recent.remove(&recent.entries[1].path.clone());
    assert_eq!(recent.entries.len(), 1);
    fs::remove_dir_all(&dir).unwrap();
}
