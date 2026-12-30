use super::*;

#[test]
fn leaving_the_sandbox_has_to_be_allowed() {
    let policy = |name: &str| {
        format!("[Context]\nshared=ipc;\n\n[Session Bus Policy]\n{name}=talk\n\n[Environment]\n")
    };
    assert!(may_leave(&policy("org.freedesktop.Flatpak")));
    assert!(!may_leave(&policy("org.freedesktop.FileManager1")));
    assert!(!may_leave("[Context]\norg.freedesktop.Flatpak=talk\n"));
    for name in ["a.b.mine", "a.b.mine-nightly"] {
        let error = outside("blender", &format!("[Application]\nname={name}\n")).unwrap_err();
        let command = format!("--talk-name=org.freedesktop.Flatpak {name}\n");
        assert!(error.to_string().contains(&command));
    }
}
