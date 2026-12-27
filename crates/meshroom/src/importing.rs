//! Importing images: the dialog that chooses them, and `CameraInit`'s program
//! run on a thread, as upstream's `importImagesAsync`, while the project can
//! still be looked at.

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, TryRecvError},
    },
    thread,
};

use eframe::egui;
use meshroom_core::{Context, Project, import::Intrinsics, registry};

use crate::dialogs::{self, Dialog};

/// An import running.
pub struct Job {
    receiver: mpsc::Receiver<Result<Intrinsics, String>>,
    /// The `CameraInit` the images go to; none for a new one, put at
    /// `position`.
    pub node: Option<String>,
    pub position: [i64; 2],
    pub images: usize,
}

#[derive(Default)]
pub struct Importer {
    dialog: Option<Dialog<Vec<PathBuf>>>,
    job: Option<Job>,
    /// Upstream's `imagesFolder`: where images were imported from last.
    pub folder: Option<PathBuf>,
}

impl Importer {
    /// Opens the dialog, unless it is open already.
    pub fn ask(&mut self, ctx: &egui::Context, folder: Option<PathBuf>) {
        if self.dialog.is_none() {
            self.dialog = Some(dialogs::import_images(ctx, folder));
        }
    }

    /// The files chosen, once the dialog is closed with some.
    pub fn chosen(&mut self) -> Option<Vec<PathBuf>> {
        let chosen = self.dialog.as_ref()?.poll()?;
        self.dialog = None;
        let files = chosen.filter(|f| !f.is_empty())?;
        self.folder = files[0].parent().map(PathBuf::from);
        Some(files)
    }

    /// Forgets the import running, for another project.
    pub fn cancel(&mut self) {
        self.job = None;
    }

    /// The number of images being imported, if any are.
    pub fn running(&self) -> Option<usize> {
        self.job.as_ref().map(|j| j.images)
    }

    /// Runs `CameraInit`'s program for `images` added to `node`, or to a new
    /// node, in a folder of the system's temporary files, as upstream.
    pub fn start(
        &mut self,
        ctx: &egui::Context,
        project: Project,
        context: Context,
        node: Option<String>,
        position: [i64; 2],
        images: Vec<PathBuf>,
    ) {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let scratch = std::env::temp_dir().join(format!(
            "meshroom-import-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        let name = node.clone();
        let count = images.len();
        let spawned = thread::Builder::new()
            .name("import images".into())
            .spawn(move || {
                let built = meshroom_core::import::build_intrinsics(
                    &project,
                    registry(),
                    &context,
                    name.as_deref(),
                    &images,
                    false,
                    &scratch,
                );
                let _ = sender.send(built);
                ctx.request_repaint();
            });
        if let Err(error) = spawned {
            tracing::error!("no thread to import images: {error}");
            return;
        }
        self.job = Some(Job {
            receiver,
            node,
            position,
            images: count,
        });
    }

    /// The import that ended, and what it gave.
    pub fn finished(&mut self) -> Option<(Job, Result<Intrinsics, String>)> {
        let result = match self.job.as_ref()?.receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("the import stopped".into()),
        };
        Some((self.job.take().expect("a job"), result))
    }
}
