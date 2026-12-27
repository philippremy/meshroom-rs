//! The Downloads window, for what is too large to ship (the vocabulary tree,
//! what plugins need) and the plugins themselves, and the question asked
//! before computing a node that needs a download or getting one with a licence.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

use eframe::egui::{self, Id, Key, RichText};
use meshroom_core::{
    downloads::{self, Download},
    plugins,
};

use crate::{icons, theme};

/// A download running on a thread of its own.
struct Job {
    download: &'static Download,
    received: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    done: mpsc::Receiver<Result<PathBuf, String>>,
}

/// Computing that waits for downloads, or a download with a licence.
struct Question {
    /// What to compute then, if anything.
    targets: Vec<String>,
    /// What is needed, and by which nodes.
    needed: Vec<(&'static Download, Vec<String>)>,
    /// Whether the user agreed to the licences.
    agreed: bool,
}

/// What the window asks of the project.
pub enum Outcome {
    /// What was downloaded changed: the project's values are to be worked
    /// out again.
    Changed,
    /// Everything these targets needed was downloaded: compute them.
    Compute(Vec<String>),
    Failed(String),
}

#[derive(Default)]
pub struct Downloads {
    pub open: bool,
    jobs: Vec<Job>,
    errors: HashMap<&'static str, String>,
    question: Option<Question>,
    /// Targets to compute once the downloads they wait for are done.
    waiting: Option<Vec<String>>,
}

fn megabytes(bytes: u64) -> String {
    format!("{:.0} MB", bytes as f64 / 1e6)
}

/// What the environment sets this variable to, which a download does not
/// replace.
fn from_environment(download: &Download) -> Option<String> {
    std::env::var(&*download.variable)
        .ok()
        .filter(|v| !v.is_empty())
}

impl Downloads {
    /// The downloads that the commands of `nodes` need, by node, which the
    /// environment does not give.
    pub fn needed(commands: &[(String, String)]) -> Vec<(&'static Download, Vec<String>)> {
        plugins::downloads()
            .filter_map(|download| {
                let users: Vec<String> = commands
                    .iter()
                    .filter(|(_, command)| download.needed_by(command))
                    .map(|(name, _)| name.clone())
                    .collect();
                (!users.is_empty()).then_some((download, users))
            })
            .collect()
    }

    /// Asks whether to download what computing `targets` needs.
    pub fn ask(&mut self, targets: Vec<String>, needed: Vec<(&'static Download, Vec<String>)>) {
        self.question = Some(Question {
            targets,
            needed,
            agreed: false,
        });
    }

    pub fn running(&self) -> bool {
        !self.jobs.is_empty()
    }

    /// For the status bar.
    pub fn status(&self) -> Option<String> {
        let job = self.jobs.first()?;
        let received = job.received.load(Ordering::Relaxed);
        let percent = 100 * received / job.download.size().max(1);
        Some(format!(
            "Downloading the {}: {percent} %",
            job.download.name.to_lowercase()
        ))
    }

    fn start(&mut self, download: &'static Download) -> Result<(), String> {
        if self.jobs.iter().any(|j| j.download == download) {
            return Ok(());
        }
        let folder = downloads::folder()
            .ok_or("there is no folder for downloads: set MESHROOM_DOWNLOADS")?;
        self.errors.remove(&*download.variable);
        let received = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (sender, done) = mpsc::channel();
        let (r, s) = (received.clone(), stop.clone());
        std::thread::spawn(move || {
            tracing::info!("downloading {} to {}", download.name, folder.display());
            let _ = sender.send(download.fetch(&folder, &r, &s));
        });
        self.jobs.push(Job {
            download,
            received,
            stop,
            done,
        });
        Ok(())
    }

    fn stop(&mut self, download: &Download) {
        for job in &self.jobs {
            if job.download == download {
                job.stop.store(true, Ordering::Relaxed);
            }
        }
        self.waiting = None;
    }

    /// Draws the window and the question, and takes what the downloads did.
    pub fn ui(&mut self, ctx: &egui::Context) -> Option<Outcome> {
        let mut outcome = self.poll();
        if let Some(answer) = self.question_ui(ctx) {
            outcome = answer.or(outcome);
        }
        if self.open && self.window(ctx) {
            outcome = outcome.or(Some(Outcome::Changed));
        }
        if self.running() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        outcome
    }

    fn poll(&mut self) -> Option<Outcome> {
        let mut changed = false;
        let mut failed = None;
        self.jobs.retain(|job| match job.done.try_recv() {
            Ok(Ok(path)) => {
                tracing::info!("downloaded {}", path.display());
                changed = true;
                false
            }
            Ok(Err(error)) => {
                tracing::error!("{}: {error}", job.download.name);
                if !job.stop.load(Ordering::Relaxed) {
                    let error = format!(
                        "The {} was not downloaded: {error}",
                        job.download.name.to_lowercase()
                    );
                    failed = Some((&*job.download.variable, error));
                }
                false
            }
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => false,
        });
        if let Some((variable, error)) = failed {
            self.errors.insert(variable, error.clone());
            self.waiting = None;
            return Some(Outcome::Failed(error));
        }
        if !changed {
            return None;
        }
        if self.jobs.is_empty()
            && let Some(targets) = self.waiting.take()
        {
            return Some(Outcome::Compute(targets));
        }
        Some(Outcome::Changed)
    }

    fn question_ui(&mut self, ctx: &egui::Context) -> Option<Option<Outcome>> {
        let question = self.question.as_mut()?;
        let mut answer = None;
        egui::Modal::new(Id::unique("download needed")).show(ctx, |ui| {
            ui.set_width(380.0);
            let compute = !question.targets.is_empty();
            ui.heading(if compute {
                "Download Needed"
            } else {
                "Download"
            });
            ui.add_space(4.0);
            for (download, nodes) in &question.needed {
                let (name, size) = (&download.name, megabytes(download.size()));
                ui.label(if nodes.is_empty() {
                    format!("{name}, {size}.")
                } else {
                    let nodes = nodes.join(", ");
                    format!("{nodes} needs the {name} ({size}), which is not downloaded yet.")
                });
            }
            ui.label(
                RichText::new("It is downloaded once, for every project.").color(theme::weak()),
            );
            let mut licensed = false;
            for (download, _) in &question.needed {
                let Some(license) = &download.license else {
                    continue;
                };
                licensed = true;
                ui.add_space(8.0);
                ui.label(format!(
                    "The {} is under the {}:",
                    download.name, license.name
                ));
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt(&download.variable)
                        .max_height(220.0)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(&license.text).small());
                        });
                });
            }
            if licensed {
                // The theme's empty box hardly shows, and this one must.
                ui.scope(|ui| {
                    let color = ui.visuals().text_color();
                    ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1.0, color);
                    ui.checkbox(&mut question.agreed, "I have read this and agree to it");
                });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let text = if compute {
                    "Download and Compute"
                } else {
                    "Download"
                };
                let ready = question.agreed || !licensed;
                if ui.add_enabled(ready, egui::Button::new(text)).clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    answer = Some(false);
                }
            });
        });
        let answer = answer?;
        let question = self.question.take()?;
        if !answer {
            return Some(None);
        }
        for (download, _) in &question.needed {
            if let Err(error) = self.start(download) {
                return Some(Some(Outcome::Failed(error)));
            }
        }
        if !question.targets.is_empty() {
            self.waiting = Some(question.targets);
        }
        self.open = true;
        Some(None)
    }

    /// Whether something was removed.
    fn window(&mut self, ctx: &egui::Context) -> bool {
        let folder = downloads::folder();
        let mut open = self.open;
        let mut start = None;
        let mut stop = None;
        let mut remove = None;
        egui::Window::new("Downloads")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .show(ctx, |ui| {
                for download in plugins::downloads() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&*download.name).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let job = self.jobs.iter().find(|j| j.download == download);
                            let found = folder.as_deref().and_then(|f| download.find(f));
                            if job.is_some() {
                                if ui.button("Stop").clicked() {
                                    stop = Some(download);
                                }
                            } else if found.is_some() {
                                if ui.button(icons::with(icons::DELETE, "Remove")).clicked() {
                                    remove = Some(download);
                                }
                            } else if from_environment(download).is_none()
                                && ui
                                    .button(icons::with(icons::FILE_DOWNLOAD, "Download"))
                                    .clicked()
                            {
                                start = Some(download);
                            }
                        });
                    });
                    ui.label(RichText::new(&*download.purpose).color(theme::weak()));
                    let job = self.jobs.iter().find(|j| j.download == download);
                    if let Some(job) = job {
                        let received = job.received.load(Ordering::Relaxed);
                        let fraction = received as f32 / download.size() as f32;
                        ui.add(egui::ProgressBar::new(fraction).text(format!(
                            "{} of {}",
                            megabytes(received),
                            megabytes(download.size())
                        )));
                    } else if let Some(value) = from_environment(download) {
                        ui.label(format!("Set by {}: {value}", download.variable));
                    } else if folder.as_deref().and_then(|f| download.find(f)).is_some() {
                        ui.label(format!("Downloaded, {}", megabytes(download.size())));
                    } else {
                        ui.label(format!("Not downloaded, {}", megabytes(download.size())));
                    }
                    if let Some(error) = self.errors.get(&*download.variable) {
                        ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
                    }
                    ui.separator();
                }
                match &folder {
                    Some(folder) => {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(folder.display().to_string())
                                    .color(theme::weak())
                                    .small(),
                            );
                            if folder.is_dir()
                                && ui
                                    .small_button(icons::FOLDER_OPEN)
                                    .on_hover_text("Open Folder")
                                    .clicked()
                            {
                                crate::graph::reveal(folder);
                            }
                        });
                    }
                    None => {
                        ui.label("There is no folder for downloads: set MESHROOM_DOWNLOADS.");
                    }
                }
                ui.add_space(8.0);
                plugins_ui(ui);
            });
        self.open = open;
        if let Some(download) = start {
            if download.license.is_some() {
                self.ask(Vec::new(), vec![(download, Vec::new())]);
            } else if let Err(error) = self.start(download) {
                self.errors.insert(&download.variable, error);
            }
        }
        if let Some(download) = stop {
            self.stop(download);
        }
        if let (Some(download), Some(folder)) = (remove, &folder) {
            match download.remove(folder) {
                Ok(()) => return true,
                Err(error) => {
                    self.errors
                        .insert(&download.variable, format!("cannot remove it: {error}"));
                }
            }
        }
        false
    }
}

/// The plugins there are, and where to put more.
fn plugins_ui(ui: &mut egui::Ui) {
    ui.heading("Plugins");
    let found = plugins::installed();
    for plugin in &found.loaded {
        ui.label(RichText::new(format!("{} {}", plugin.name, plugin.version)).strong())
            .on_hover_text(plugin.folder.display().to_string());
        let nodes: Vec<&str> = plugin.nodes.iter().map(|n| n.name.as_str()).collect();
        let nodes = (!nodes.is_empty()).then(|| format!("Nodes: {}", nodes.join(", ")));
        for text in [Some(&plugin.description), nodes.as_ref()]
            .into_iter()
            .flatten()
        {
            ui.label(RichText::new(text).color(theme::weak()));
        }
    }
    for (folder, error) in &found.failed {
        ui.label(
            RichText::new(format!("{}: {error}", folder.display()))
                .color(ui.visuals().error_fg_color),
        );
    }
    let Some(folder) = plugins::folder() else {
        return;
    };
    ui.horizontal(|ui| {
        let text = "To add one, put its folder in here and restart Meshroom. A plugin runs \
                    programs with your rights: only add those you trust.";
        if ui
            .button(icons::with(icons::FOLDER_OPEN, "Plugins Folder"))
            .on_hover_text(text)
            .clicked()
            && std::fs::create_dir_all(&folder).is_ok()
        {
            crate::graph::reveal(&folder);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computing_asks_for_what_its_commands_lack() {
        let commands = [
            (
                "FeatureMatching_1".to_owned(),
                "aliceVision_featureMatching -i a.sfm".to_owned(),
            ),
            (
                "ImageMatching_1".to_owned(),
                "aliceVision_imageMatching --tree \"${ALICEVISION_VOCTREE}\"".to_owned(),
            ),
        ];
        let needed = Downloads::needed(&commands);
        assert_eq!(needed.len(), 1);
        assert_eq!(needed[0].0.variable, "ALICEVISION_VOCTREE");
        assert_eq!(needed[0].1, ["ImageMatching_1"]);
        assert!(Downloads::needed(&commands[..1]).is_empty());
    }
}
