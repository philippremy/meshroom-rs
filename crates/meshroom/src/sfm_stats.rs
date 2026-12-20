//! Upstream's StructureFromMotion statistics over the 2D viewer: those of the
//! picked view (`SfmStatsView`, QtAliceVision's `MViewStats`) and of the whole
//! reconstruction (`SfmGlobalStats`, `MSfMDataStats`). Read and worked out on a
//! thread; the SfMData and the tracks are kept while only the view changes.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::{Arc, mpsc},
};

use av_core::IndexT;
use av_sfm::statistics::{self, BoxStats, Histogram};
use av_sfmdata::SfmData;
use eframe::egui::{self, Color32, Rect, RichText, Sense, pos2};
use egui_plot::{HoverPosition, Legend, Line, LineStyle, Plot, PlotPoints};

use crate::{
    features::{self, TrackSource},
    theme,
};

/// Which statistics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    View,
    Global,
}

/// What the statistics are of.
#[derive(Clone, Debug, PartialEq)]
struct Key {
    sfm: PathBuf,
    tracks: TrackSource,
    panel: Panel,
    view: Option<IndexT>,
}

/// The statistics of one view, with those of all views averaged over the
/// cameras, as upstream draws them together.
struct ViewStats {
    residuals: [Histogram; 2],
    lengths: [Histogram; 2],
    scales: [Histogram; 2],
}

/// The statistics of each view, in the order of their ids.
struct GlobalStats {
    views: Vec<IndexT>,
    landmarks: Vec<usize>,
    /// Upstream draws no tracks without a tracks node.
    tracks: Option<Vec<usize>>,
    residuals: Vec<BoxStats>,
    lengths: Vec<BoxStats>,
}

enum Computed {
    View(Box<ViewStats>),
    Global(GlobalStats),
}

/// What a computation hands back: what it read, to keep, and what it found.
struct Done {
    key: Key,
    sfm: Option<(PathBuf, Arc<SfmData>)>,
    tracks: Option<(TrackSource, Arc<BTreeMap<IndexT, usize>>)>,
    result: Result<Computed, String>,
}

#[derive(Default)]
pub struct SfmStats {
    pub shown: Option<Panel>,
    sfm: Option<(PathBuf, Arc<SfmData>)>,
    tracks: Option<(TrackSource, Arc<BTreeMap<IndexT, usize>>)>,
    /// What is shown, or being worked out.
    current: Option<(Key, Option<Result<Computed, String>>)>,
    pending: Option<mpsc::Receiver<Done>>,
}

impl SfmStats {
    /// Forgets what was read, for files that may have changed.
    pub fn forget(&mut self) {
        self.sfm = None;
        self.tracks = None;
        self.current = None;
        // What it would bring back was read before.
        self.pending = None;
    }

    /// Takes a finished computation, and starts the one now wanted.
    fn update(&mut self, ctx: &egui::Context, wanted: Option<Key>) {
        if let Some(done) = self.pending.as_ref().and_then(|r| r.try_recv().ok()) {
            self.pending = None;
            self.sfm = done.sfm.or(self.sfm.take());
            self.tracks = done.tracks.or(self.tracks.take());
            if let Some((key, result)) = &mut self.current
                && *key == done.key
            {
                *result = Some(done.result);
            }
        }
        let Some(wanted) = wanted else {
            return;
        };
        if self.pending.is_some() || self.current.as_ref().is_some_and(|(k, _)| *k == wanted) {
            return;
        }
        self.current = Some((wanted.clone(), None));
        let sfm = self.sfm.clone().filter(|(path, _)| *path == wanted.sfm);
        let tracks = self
            .tracks
            .clone()
            .filter(|(source, _)| *source == wanted.tracks);
        let (sender, receiver) = mpsc::channel();
        self.pending = Some(receiver);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = sender.send(compute(wanted, sfm, tracks));
            ctx.request_repaint();
        });
    }

    /// Draws the statistics shown over `area`: of the SfMData `sfm`, with the
    /// tracks of `tracks`, for the view `view`.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        sfm: Option<&PathBuf>,
        tracks: &TrackSource,
        view: Option<IndexT>,
    ) {
        let wanted = match (self.shown, sfm) {
            (Some(panel), Some(sfm)) => Some(Key {
                sfm: sfm.clone(),
                // Only the global statistics draw tracks.
                tracks: match panel {
                    Panel::Global => tracks.clone(),
                    Panel::View => TrackSource::None,
                },
                panel,
                view: (panel == Panel::View).then_some(view).flatten(),
            }),
            _ => None,
        };
        self.update(ui.ctx(), wanted.clone());
        let Some(panel) = self.shown else {
            return;
        };
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(area)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let ui = &mut child;
        // Opaque: the charts are hard to read over the image.
        ui.painter().rect_filled(area, 0.0, theme::window());
        // As upstream's mouse area: nothing reaches the image under it.
        ui.interact(
            area,
            egui::Id::unique("sfm stats backing"),
            Sense::click_and_drag(),
        );
        let note = |ui: &mut egui::Ui, text: &str| {
            ui.put(
                area,
                egui::Label::new(RichText::new(text).color(theme::weak())),
            );
        };
        let Some(wanted) = wanted else {
            note(ui, "No computed StructureFromMotion");
            return;
        };
        if panel == Panel::View && wanted.view.is_none() {
            note(ui, "Pick an image in the gallery");
            return;
        }
        match self.current.as_ref().map(|(_, r)| r) {
            Some(Some(Ok(Computed::View(stats)))) => view_plots(ui, area, stats),
            Some(Some(Ok(Computed::Global(stats)))) => global_plots(ui, area, stats),
            Some(Some(Err(error))) => note(ui, error),
            _ => note(ui, "Reading…"),
        }
    }
}

/// Reads what is not kept yet, and works out the statistics.
fn compute(
    key: Key,
    sfm: Option<(PathBuf, Arc<SfmData>)>,
    tracks: Option<(TrackSource, Arc<BTreeMap<IndexT, usize>>)>,
) -> Done {
    let mut done = Done {
        key: key.clone(),
        sfm: None,
        tracks: None,
        result: Err(String::new()),
    };
    let data = match sfm {
        Some((_, data)) => data,
        None => match av_sfmdata::load(&key.sfm) {
            Ok(data) => {
                let data = Arc::new(data);
                done.sfm = Some((key.sfm.clone(), data.clone()));
                data
            }
            Err(error) => {
                done.result = Err(format!("{}: {error}", key.sfm.display()));
                return done;
            }
        },
    };
    done.result = Ok(match key.panel {
        Panel::View => {
            let view = BTreeSet::from([key.view.unwrap_or_default()]);
            let all = BTreeSet::new();
            let cameras = statistics::camera_count(&data);
            let both = |f: fn(&SfmData, &BTreeSet<IndexT>) -> (BoxStats, Histogram)| {
                [f(&data, &all).1.averaged(cameras), f(&data, &view).1]
            };
            Computed::View(Box::new(ViewStats {
                residuals: both(statistics::residuals_histogram),
                lengths: both(statistics::observation_lengths_histogram),
                scales: both(statistics::scale_histogram),
            }))
        }
        Panel::Global => {
            let per_view = match tracks {
                Some((_, counts)) => Some(counts),
                None => match tracks_per_view(&key.tracks) {
                    Ok(Some(counts)) => {
                        let counts = Arc::new(counts);
                        done.tracks = Some((key.tracks.clone(), counts.clone()));
                        Some(counts)
                    }
                    Ok(None) => None,
                    Err(error) => {
                        tracing::warn!("tracks for the SfM statistics: {error}");
                        None
                    }
                },
            };
            Computed::Global(GlobalStats {
                views: data.views.keys().copied().collect(),
                landmarks: statistics::landmarks_per_view(&data),
                tracks: per_view.map(|counts| {
                    data.views
                        .keys()
                        .map(|v| counts.get(v).copied().unwrap_or(0))
                        .collect()
                }),
                residuals: statistics::residuals_per_view(&data),
                lengths: statistics::observation_lengths_per_view(&data),
            })
        }
    });
    done
}

/// Upstream's `tracksPerView`: how many tracks each view is in.
fn tracks_per_view(source: &TrackSource) -> Result<Option<BTreeMap<IndexT, usize>>, String> {
    let Some(tracks) = features::read_tracks(source)? else {
        return Ok(None);
    };
    let mut counts = BTreeMap::new();
    for (_, features) in &tracks {
        let views: BTreeSet<IndexT> = features.iter().map(|&(v, _)| v).collect();
        for view in views {
            *counts.entry(view).or_default() += 1;
        }
    }
    Ok(Some(counts))
}

/// Upstream's charts, a quarter of the panel each: top left, bottom left,
/// top right.
fn quarters(area: Rect) -> [Rect; 3] {
    let half = area.size() / 2.0;
    let at = |x: f32, y: f32| Rect::from_min_size(pos2(area.left() + x, area.top() + y), half);
    [at(0.0, 0.0), at(0.0, half.y), at(half.x, 0.0)]
}

/// A chart with its title, in `rect`.
fn chart(
    ui: &mut egui::Ui,
    rect: Rect,
    title: &str,
    plot: Plot<'_>,
    lines: impl FnOnce(&mut egui_plot::PlotUi<'_>),
) {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(6.0))
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    child.label(RichText::new(title).strong());
    let legend = Legend::default()
        .text_style(egui::TextStyle::Small)
        .follow_insertion_order(true)
        .background_alpha(0.6);
    plot.legend(legend)
        .include_x(0.0)
        .include_y(0.0)
        .show(&mut child, lines);
}

/// A histogram as a line through its bins' starts.
fn histogram_line<'a>(name: &str, histogram: &Histogram) -> Line<'a> {
    let points: Vec<[f64; 2]> = histogram
        .bin_starts()
        .into_iter()
        .zip(&histogram.bins)
        .map(|(x, &count)| [x, count as f64])
        .collect();
    Line::new(name.to_owned(), PlotPoints::from(points))
}

/// Upstream's pens: all views red and dashed, the current one solid and wide.
fn styled<'a>(lines: [Line<'a>; 2]) -> [Line<'a>; 2] {
    let [all, current] = lines;
    [
        all.color(Color32::from_rgb(0xe0, 0x40, 0x40))
            .style(LineStyle::dashed_loose())
            .width(1.0),
        current.color(theme::highlight()).width(3.0),
    ]
}

fn view_plots(ui: &mut egui::Ui, area: Rect, stats: &ViewStats) {
    let [residuals, lengths, scales] = quarters(area);
    let pair = |names: [&str; 2], histograms: &[Histogram; 2]| {
        styled([
            histogram_line(names[0], &histograms[0]),
            histogram_line(names[1], &histograms[1]),
        ])
    };
    let lines = pair(["Average on All Cameras", "Current"], &stats.residuals);
    chart(
        ui,
        residuals,
        "Reprojection Errors",
        Plot::new("view residuals")
            .x_axis_label("Reprojection Error")
            .y_axis_label("Number of Points"),
        |plot| lines.into_iter().for_each(|l| plot.line(l)),
    );
    let lines = pair(["All Cameras", "Current"], &stats.lengths);
    chart(
        ui,
        lengths,
        "Observations Lengths",
        Plot::new("view lengths")
            .x_axis_label("Observations Length")
            .y_axis_label("Number of Points")
            .include_x(2.0),
        |plot| lines.into_iter().for_each(|l| plot.line(l)),
    );
    let lines = pair(["Average on All Cameras", "Current"], &stats.scales);
    chart(
        ui,
        scales,
        "Observations Scale",
        Plot::new("view scales")
            .x_axis_label("Scale")
            .y_axis_label("Number of Points"),
        |plot| lines.into_iter().for_each(|l| plot.line(l)),
    );
}

/// The six lines of statistics view by view: upstream's names and order.
fn box_lines<'a>(stats: &[BoxStats]) -> Vec<Line<'a>> {
    type Value = fn(&BoxStats) -> f64;
    let series: [(&str, Value); 6] = [
        ("Min", |s| s.min),
        ("Max", |s| s.max),
        ("Mean", |s| s.mean),
        ("Median", |s| s.median),
        ("Q1", |s| s.first_quartile),
        ("Q3", |s| s.third_quartile),
    ];
    series
        .into_iter()
        .map(|(name, value)| {
            let points: Vec<[f64; 2]> = stats
                .iter()
                .enumerate()
                .map(|(i, s)| [i as f64, value(s)])
                .collect();
            Line::new(name, PlotPoints::from(points))
        })
        .collect()
}

fn global_plots(ui: &mut egui::Ui, area: Rect, stats: &GlobalStats) {
    let [residuals, lengths, landmarks] = quarters(area);
    // The hovered point's view by its id, not only its place in the order.
    let views = &stats.views;
    let label = move |hover: &HoverPosition<'_>| match hover {
        HoverPosition::NearDataPoint {
            plot_name,
            position,
            ..
        } => {
            let view = views.get(position.x.round() as usize)?;
            Some(format!("view {view}\n{plot_name}: {:.3}", position.y))
        }
        HoverPosition::Elsewhere { .. } => None,
    };
    let lines = box_lines(&stats.residuals);
    chart(
        ui,
        residuals,
        "Residuals Per View",
        Plot::new("global residuals")
            .x_axis_label("Ordered Views")
            .y_axis_label("Reprojection Error (pix)")
            .label_formatter(label),
        |plot| lines.into_iter().for_each(|l| plot.line(l)),
    );
    let lines = box_lines(&stats.lengths);
    chart(
        ui,
        lengths,
        "Observations Lengths Per View",
        Plot::new("global lengths")
            .x_axis_label("Ordered Views")
            .y_axis_label("Observations Lengths")
            .label_formatter(label),
        |plot| lines.into_iter().for_each(|l| plot.line(l)),
    );
    let counts = |name: &str, values: &[usize]| {
        let points: Vec<[f64; 2]> = values
            .iter()
            .enumerate()
            .map(|(i, &v)| [i as f64, v as f64])
            .collect();
        Line::new(name.to_owned(), PlotPoints::from(points))
    };
    let mut lines = vec![counts("Landmarks", &stats.landmarks)];
    if let Some(tracks) = &stats.tracks {
        lines.push(counts("Tracks", tracks));
    }
    chart(
        ui,
        landmarks,
        "Landmarks Per View",
        Plot::new("global landmarks")
            .x_axis_label("Ordered Views")
            .y_axis_label("Number of Landmarks")
            .label_formatter(label),
        |plot| lines.into_iter().for_each(|l| plot.line(l)),
    );
}
