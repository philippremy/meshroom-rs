//! The system's file dialogs, through `rfd`: on Linux the XDG desktop portal,
//! so no GTK. Each runs on a thread of its own and the window goes on drawing;
//! while one is open, [`waiting`] covers the window, so that nothing changes
//! under it.

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, TryRecvError},
    },
    thread,
};

use eframe::egui::{self, Id, RichText};

use crate::theme;

/// Upstream's filter for projects.
const PROJECTS: (&str, &[&str]) = ("Meshroom Graphs", &["mg"]);

/// How many dialogs are open.
static OPEN: AtomicUsize = AtomicUsize::new(0);

/// Counts a dialog as open until dropped, even if its thread panics.
struct Open;

impl Open {
    fn new() -> Self {
        OPEN.fetch_add(1, Ordering::SeqCst);
        Open
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        OPEN.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A dialog that is open, and what was chosen in it once it is closed.
pub struct Dialog<T>(mpsc::Receiver<Option<T>>);

impl<T: Send + 'static> Dialog<T> {
    fn spawn(ctx: &egui::Context, run: impl FnOnce() -> Option<T> + Send + 'static) -> Self {
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        let open = Open::new();
        let spawned = thread::Builder::new()
            .name("file dialog".into())
            .spawn(move || {
                let _open = open;
                let chosen = run();
                // Sent before the dialog stops counting as open, so that the
                // window is never drawn uncovered without the answer.
                let _ = sender.send(chosen);
                ctx.request_repaint();
            });
        if let Err(error) = spawned {
            // The closure, and the count it held, are dropped with the error.
            tracing::error!("no thread for a file dialog: {error}");
        }
        Dialog(receiver)
    }

    /// `None` while the dialog is open; then what was chosen, if anything.
    pub fn poll(&self) -> Option<Option<T>> {
        match self.0.try_recv() {
            Ok(chosen) => Some(chosen),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(None),
        }
    }
}

fn in_folder(dialog: rfd::FileDialog, folder: Option<PathBuf>) -> rfd::FileDialog {
    match folder {
        Some(folder) if folder.is_dir() => dialog.set_directory(folder),
        _ => dialog,
    }
}

/// Upstream's "Open File": a project to open.
pub fn open_project(ctx: &egui::Context, folder: Option<PathBuf>) -> Dialog<PathBuf> {
    Dialog::spawn(ctx, move || {
        let dialog = rfd::FileDialog::new()
            .set_title("Open File")
            .add_filter(PROJECTS.0, PROJECTS.1);
        in_folder(dialog, folder).pick_file()
    })
}

/// Upstream's "Save File": the file to save the project to, `.mg` added if
/// left out.
pub fn save_project(ctx: &egui::Context, folder: Option<PathBuf>) -> Dialog<PathBuf> {
    Dialog::spawn(ctx, move || {
        let dialog = rfd::FileDialog::new()
            .set_title("Save File")
            .add_filter(PROJECTS.0, PROJECTS.1);
        in_folder(dialog, folder).save_file().map(with_mg)
    })
}

/// Upstream's "Import Images": any files, which the import sorts.
pub fn import_images(ctx: &egui::Context, folder: Option<PathBuf>) -> Dialog<Vec<PathBuf>> {
    Dialog::spawn(ctx, move || {
        let dialog = rfd::FileDialog::new().set_title("Import Images");
        in_folder(dialog, folder).pick_files()
    })
}

/// A file or a folder for a value; it starts where `current` is.
pub fn choose_path(ctx: &egui::Context, current: &str, folder: bool) -> Dialog<PathBuf> {
    let current = Path::new(current);
    let start = if current.is_dir() {
        Some(current.to_owned())
    } else {
        current.parent().map(Path::to_owned)
    };
    Dialog::spawn(ctx, move || {
        let dialog = in_folder(rfd::FileDialog::new(), start);
        if folder {
            dialog.set_title("Choose Folder").pick_folder()
        } else {
            dialog.set_title("Choose File").pick_file()
        }
    })
}

/// A path as a value: with forward slashes, as upstream's `Filepath` gives
/// them on Windows too.
pub fn value_of(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

/// The path with `.mg` added, unless it ends with it.
pub fn with_mg(mut path: PathBuf) -> PathBuf {
    if path.extension().is_none_or(|e| e != "mg") {
        path.as_mut_os_string().push(".mg");
    }
    path
}

/// Whether a dialog is open: commands typed meanwhile are not taken.
pub fn any_open() -> bool {
    OPEN.load(Ordering::SeqCst) > 0
}

/// Covers the window while a dialog is open; the dialog itself may be behind
/// it, as it is not a child of the window.
pub fn waiting(ctx: &egui::Context) {
    if !any_open() {
        return;
    }
    egui::Modal::new(Id::unique("file dialog open")).show(ctx, |ui| {
        ui.label(RichText::new("Waiting for the file dialog…").color(theme::weak()));
    });
    // Nothing else repaints if the dialog's thread is the last to finish.
    ctx.request_repaint_after(std::time::Duration::from_millis(250));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mg_is_added_once() {
        assert_eq!(with_mg("a/project".into()), PathBuf::from("a/project.mg"));
        assert_eq!(
            with_mg("a/project.mg".into()),
            PathBuf::from("a/project.mg")
        );
        assert_eq!(with_mg("a/v1.2".into()), PathBuf::from("a/v1.2.mg"));
    }
}
