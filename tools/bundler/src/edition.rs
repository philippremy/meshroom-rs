//! The names of a release and of a nightly build. All of them differ, so that both can be installed
//! next to each other: folders, launchers, what systems know them by, and entries for uninstalling.

/// Which Meshroom is packaged.
#[derive(clap::Args, Clone, Copy, Default)]
pub struct Edition {
    /// Make a nightly build, with its own name and icon, which can be installed next to a release.
    #[arg(long)]
    pub nightly: bool,
}

impl Edition {
    fn pick(self, release: &'static str, nightly: &'static str) -> &'static str {
        if self.nightly { nightly } else { release }
    }

    /// As people read it, and the folder it is installed in on macOS and Windows.
    pub fn product(self) -> &'static str {
        self.pick("Meshroom", "Meshroom Nightly")
    }

    /// The same without a space: the executable on macOS, icons and the installer's file.
    pub fn file(self) -> &'static str {
        self.pick("Meshroom", "MeshroomNightly")
    }

    /// The command and the packages on Linux.
    pub fn command(self) -> &'static str {
        self.pick("meshroom", "meshroom-nightly")
    }

    /// What systems tell applications apart by. `APP_ID` in Meshroom's `main.rs` has to be the same.
    /// Flatpak allows a hyphen in the last part only.
    pub fn identifier(self) -> &'static str {
        self.pick(
            "de.philippremy.meshroom-rs",
            "de.philippremy.meshroom-rs-nightly",
        )
    }

    /// The folder of its icons in one for a platform, in `crates/meshroom/bundle`.
    pub fn icons(self, platform: &str) -> String {
        format!("{platform}{}", self.pick("", "-nightly"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_shared() {
        let (release, nightly) = (Edition::default(), Edition { nightly: true });
        for name in [
            Edition::product,
            Edition::file,
            Edition::command,
            Edition::identifier,
        ] {
            assert_ne!(name(release), name(nightly));
        }
        // The window says the same as the launcher.
        let main = include_str!("../../../crates/meshroom/src/main.rs");
        for edition in [release, nightly] {
            assert!(main.contains(&format!("\"{}\"", edition.identifier())));
            assert!(main.contains(&format!("\"{}\"", edition.product())));
        }
    }
}
