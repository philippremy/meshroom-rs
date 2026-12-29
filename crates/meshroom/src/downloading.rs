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

use eframe::egui::{self, Id, Key, Pos2, RichText, ViewportBuilder, ViewportCommand, vec2};
use meshroom_core::{
    downloads::{self, Download},
    gstreamer, plugins,
};

use crate::{bundle, icons, theme, titlebar};

/// The window's title, by which macOS' window is found.
const TITLE: &str = "Downloads";
const WIDTH: f32 = 620.0;
/// How high the table of plugins gets before it scrolls.
const PLUGINS_HEIGHT: f32 = 220.0;
/// High enough for a licence to be read.
const HEIGHT_WITH_QUESTION: f32 = 460.0;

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
    /// Where the window opened, and its height, as its contents need.
    place: Option<(Pos2, f32)>,
}

/// The window's name for egui.
pub fn viewport() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("downloads")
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
        let folder = downloads::folder();
        plugins::downloads()
            .filter_map(|download| {
                // The one that no command names: only the programs know it.
                let reads_videos = *download == gstreamer::GSTREAMER
                    && from_environment(download).is_none()
                    && folder.as_deref().and_then(|f| download.find(f)).is_none();
                let needs = |command: &str| {
                    download.needed_by(command)
                        || (reads_videos && gstreamer::is_needed_by(command))
                };
                let users: Vec<String> = commands
                    .iter()
                    .filter(|(_, command)| needs(command))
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
        Some(format!("Downloading {}: {percent} %", job.download.name))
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
        // One asked for in the window is answered there.
        let in_window = |q: &Question| q.targets.is_empty();
        if !(self.open && self.question.as_ref().is_some_and(in_window))
            && let Some(answer) = self.question_ui(ctx)
        {
            outcome = answer.or(outcome);
        }
        if self.open {
            outcome = self.window(ctx).or(outcome);
        } else {
            self.place = None;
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
                    let error = format!("{} was not downloaded: {error}", job.download.name);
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
                    format!("{nodes} needs {name} ({size}), which is not downloaded yet.")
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
                ui.label(format!("{} is under the {}:", download.name, license.name));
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

    /// The window: one of the system's own, on macOS a utility panel.
    fn window(&mut self, ctx: &egui::Context) -> Option<Outcome> {
        let (place, height) = *self.place.get_or_insert_with(|| {
            let height = 300.0;
            let main = ctx.input(|i| i.viewport().outer_rect);
            let center = main.map_or(Pos2::new(500.0, 400.0), |rect| rect.center());
            (center - vec2(WIDTH, height) / 2.0, height)
        });
        let builder = ViewportBuilder::default()
            .with_title(TITLE)
            .with_app_id(crate::APP_ID)
            .with_position(place)
            .with_inner_size([WIDTH, height])
            .with_resizable(false)
            .with_minimize_button(false)
            .with_maximize_button(false)
            .with_taskbar(false)
            .with_window_type(egui::X11WindowType::Utility);
        let show = |ui: &mut egui::Ui, _| {
            let mut outcome = None;
            let closed = ui.input_mut(|i| {
                i.viewport().close_requested()
                    || i.consume_key(egui::Modifiers::COMMAND, Key::W)
                    || (self.question.is_none() && i.key_pressed(Key::Escape))
            });
            if closed {
                self.open = false;
            }
            let used = egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(theme::window()).inner_margin(12))
                .show(ui, |ui| {
                    // The panel itself always fills the window.
                    let contents = ui.scope(|ui| self.contents(ui));
                    if contents.inner {
                        outcome = Some(Outcome::Changed);
                    }
                    contents.response.rect.height()
                })
                .inner;
            let mut wanted = used + 24.0;
            if self.question.as_ref().is_some_and(|q| q.targets.is_empty()) {
                wanted = wanted.max(HEIGHT_WITH_QUESTION);
                if let Some(answer) = self.question_ui(ui.ctx()) {
                    outcome = answer.or(outcome.take());
                }
            }
            let wanted = wanted.ceil();
            if wanted != height {
                self.place = Some((place, wanted));
                ui.send_viewport_cmd(ViewportCommand::InnerSize(vec2(WIDTH, wanted)));
            }
            outcome
        };
        titlebar::panel(TITLE, || {
            ctx.show_viewport_immediate(viewport(), builder, show)
        })
    }

    /// Whether something was removed.
    fn contents(&mut self, ui: &mut egui::Ui) -> bool {
        let folder = downloads::folder();
        let mut start = None;
        let mut stop = None;
        let mut remove = None;
        {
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
                    ui.label(format!("Downloaded, {}", megabytes(download.size_there())));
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
                        let layout = egui::Layout::right_to_left(egui::Align::Center);
                        ui.with_layout(layout, |ui| {
                            // Made by the first download.
                            let open = ui.add_enabled(
                                folder.is_dir(),
                                egui::Button::new(icons::with(
                                    icons::FOLDER_OPEN,
                                    "Downloads Folder",
                                )),
                            );
                            if open.clicked() {
                                crate::graph::reveal(folder);
                            }
                            let path = RichText::new(folder.display().to_string())
                                .color(theme::weak())
                                .small();
                            let layout = egui::Layout::left_to_right(egui::Align::Center);
                            ui.with_layout(layout, |ui| {
                                ui.add(egui::Label::new(path).truncate());
                            });
                        });
                    });
                }
                None => {
                    ui.label("There is no folder for downloads: set MESHROOM_DOWNLOADS.");
                }
            }
            ui.add_space(8.0);
            plugins_ui(ui);
        }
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
    ui.horizontal(|ui| {
        ui.heading("Plugins");
        let Some(folder) = plugins::folder() else {
            return;
        };
        let text = "To add one, put its folder in here and restart Meshroom. A plugin runs \
                    programs with your rights: only add those you trust.";
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.with_layout(layout, |ui| {
            let button = ui.button(icons::with(icons::FOLDER_OPEN, "Plugins Folder"));
            if button.on_hover_text(text).clicked() && std::fs::create_dir_all(&folder).is_ok() {
                crate::graph::reveal(&folder);
            }
        });
    });
    ui.add_space(4.0);
    let found = plugins::installed();
    egui::ScrollArea::vertical()
        .id_salt("plugins")
        .max_height(PLUGINS_HEIGHT)
        .show(ui, |ui| plugins_table(ui, found));
    for (folder, error) in &found.failed {
        ui.label(
            RichText::new(format!("{}: {error}", folder.display()))
                .color(ui.visuals().error_fg_color),
        );
    }
}

/// Marks a plugin that comes with Meshroom, at the right end of a cell this
/// wide, and returns the width that takes.
fn badge(ui: &mut egui::Ui, width: f32) -> f32 {
    let color = theme::weak();
    let font = egui::TextStyle::Small.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap("Built-in".into(), font, color);
    let size = galley.size() + vec2(10.0, 2.0);
    let cell = ui.max_rect();
    let right = Pos2::new(cell.left() + width - size.x / 2.0, cell.center().y);
    let rect = egui::Rect::from_center_size(right, size);
    let stroke = egui::Stroke::new(1.0, color.gamma_multiply(0.6));
    ui.painter()
        .rect_stroke(rect, size.y / 2.0, stroke, egui::StrokeKind::Inside);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
    ui.interact(rect, ui.scope_id().with("built-in"), egui::Sense::hover())
        .on_hover_text("Comes with Meshroom");
    size.x + 6.0
}

fn plugins_table(ui: &mut egui::Ui, found: &plugins::Plugins) {
    const SPACING: f32 = 12.0;
    const NAME: f32 = 185.0;
    const VERSION: f32 = 50.0;
    const NODES: f32 = 40.0;
    let description = ui.available_width() - NAME - VERSION - NODES - 3.0 * SPACING;
    let widths = [NAME, VERSION, NODES, description];
    let row = |ui: &mut egui::Ui, cells: [RichText; 4], hovers: [&str; 4], built_in: bool| {
        for (i, ((text, hover), width)) in cells.into_iter().zip(hovers).zip(widths).enumerate() {
            let layout = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(vec2(width, ui.spacing().interact_size.y), layout, |ui| {
                ui.set_min_width(width);
                if i == 0 && built_in {
                    let taken = badge(ui, width);
                    ui.set_max_width(width - taken);
                }
                let label = ui.add(egui::Label::new(text).truncate());
                if !hover.is_empty() {
                    label.on_hover_text(hover);
                }
            });
        }
        ui.end_row();
    };
    // The heads' row is the first of the stripes.
    egui::Grid::new("plugins table")
        .striped(true)
        .spacing([SPACING, 2.0])
        .show(ui, |ui| {
            let heads = ["Name", "Version", "Nodes", "Description"];
            let head = |text| RichText::new(text).small().color(theme::weak());
            row(ui, heads.map(head), [""; 4], false);
            if let Some(nodes) = plugins::alicevision_on_path() {
                let text = "Its programs are those on the path.";
                let cells = [
                    RichText::new("AliceVision").strong(),
                    RichText::new("n/a").color(theme::weak()),
                    RichText::new(nodes.len().to_string()),
                    RichText::new(text).color(theme::weak()),
                ];
                row(ui, cells, ["", "", &nodes.join(", "), ""], false);
            }
            for plugin in &found.loaded {
                let nodes = plugin.computes();
                let cells = [
                    RichText::new(&plugin.name).strong(),
                    RichText::new(&plugin.version),
                    RichText::new(nodes.len().to_string()),
                    RichText::new(&plugin.description).color(theme::weak()),
                ];
                let folder = plugin.folder.display().to_string();
                let built_in =
                    bundle::plugins().is_some_and(|package| plugin.folder.starts_with(package));
                row(ui, cells, [&folder, "", &nodes.join(", "), ""], built_in);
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
