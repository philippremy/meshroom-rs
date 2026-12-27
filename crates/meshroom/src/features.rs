//! Upstream's features overlay (QtAliceVision's `FeaturesViewer`, `MFeatures`,
//! `MTracks` and `MSfMData`, and Meshroom's `FeaturesInfoOverlay`): the
//! features of the shown image, those that matches join into tracks, and the
//! tracks across the frames, read in the background with the port's readers.
//!
//! Landmarks are drawn where their cameras see them, with the error to the
//! feature they were seen as.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    thread::JoinHandle,
};

use av_core::IndexT;
use av_features::DescriberType;
use eframe::egui::{self, Color32, Pos2, RichText, Vec2, vec2};

use crate::{
    canvas::Canvas,
    icons,
    model::{self, Document},
    overlay::{Batch, Placement},
    theme::{self, Tip},
};

/// Upstream's node categories that provide each part.
const FEATURE_PROVIDERS: &[&str] = &[
    "FeatureExtraction",
    "FeatureMatching",
    "StructureFromMotion",
    "RomaReducer",
];
const MATCH_PROVIDERS: &[&str] = &["FeatureMatching", "StructureFromMotion", "RomaReducer"];
const TRACK_PROVIDERS: &[&str] = &["TracksBuilding", "SfMBootStrapping", "SfMExpanding"];
const CALIBRATIONS: &[&str] = &["LdrToHdrCalibration"];

/// Upstream's colours: one per describer type, then matches and landmarks.
const DESCRIBER_COLORS: [Color32; 6] = [
    Color32::from_rgb(0x03, 0xA9, 0xF4),
    Color32::from_rgb(0x4C, 0xAF, 0x50),
    Color32::from_rgb(0xFF, 0xEB, 0x3B),
    Color32::from_rgb(0x00, 0xBC, 0xD4),
    Color32::from_rgb(0xE9, 0x1E, 0x63),
    Color32::from_rgb(0xCD, 0xDC, 0x39),
];
const MATCH_COLOR: Color32 = Color32::from_rgb(0xFF, 0x98, 0x00);
const LANDMARK_COLOR: Color32 = Color32::from_rgb(0xF4, 0x43, 0x36);
const ENDPOINT_COLOR: Color32 = Color32::from_rgb(80, 80, 80);
const GAP_COLOR: Color32 = Color32::from_rgb(50, 50, 50);
/// `QColor::darker(150)` of the landmarks' colour, for reprojection errors.
const ERROR_COLOR: Color32 = Color32::from_rgb(163, 45, 36);

/// The nodes each part comes from, by name, as upstream's `activeNodes`:
/// the last of their kind after the gallery's `CameraInit`, or the one last
/// opened.
#[derive(Clone, Debug, Default)]
pub struct Active {
    features: Option<String>,
    matches: Option<String>,
    tracks: Option<String>,
    sfm: Option<String>,
    /// Not for the overlay: upstream's `LdrToHdrCalibration` category, whose
    /// camera response the 2D viewer draws.
    calibration: Option<String>,
}

impl Active {
    /// Upstream's `resetActiveNodePerCategory`.
    pub fn reset(&mut self, document: &Document, camera_init: Option<usize>) {
        let last = |types: &[&str]| {
            camera_init
                .and_then(|start| document.last_of(types, start))
                .map(|i| document.nodes[i].name.clone())
        };
        self.features = last(FEATURE_PROVIDERS);
        self.matches = last(MATCH_PROVIDERS);
        self.tracks = last(TRACK_PROVIDERS);
        self.sfm = last(&model::SFM_NODES);
        self.calibration = last(CALIBRATIONS);
    }

    /// Upstream's `setActiveNode`: a node opened provides what it can.
    pub fn activate(&mut self, document: &Document, node: usize) {
        let node = &document.nodes[node];
        let kind = node.node_type.as_str();
        for (types, slot) in [
            (FEATURE_PROVIDERS, &mut self.features),
            (MATCH_PROVIDERS, &mut self.matches),
            (TRACK_PROVIDERS, &mut self.tracks),
            (&model::SFM_NODES[..], &mut self.sfm),
            (CALIBRATIONS, &mut self.calibration),
        ] {
            if types.contains(&kind) {
                *slot = Some(node.name.clone());
            }
        }
    }

    /// The active `LdrToHdrCalibration`: its label, and its `response`
    /// template once it is computed.
    pub fn calibration(&self, document: &Document) -> Option<(String, Option<String>)> {
        let index = document.find(self.calibration.as_deref()?)?;
        let node = &document.nodes[index];
        let computed = node.status.status == meshroom_core::Status::Success;
        let response = computed
            .then(|| document.value(index, "response"))
            .flatten()
            .and_then(|v| v.as_str().map(str::to_owned));
        Some((node.label.clone(), response))
    }

    /// What to read for the images of the gallery, and the nodes it comes from.
    pub fn request(&self, document: &Document, views: &[IndexT]) -> (Request, Providers) {
        let computed = |name: &Option<String>| {
            let node = document.find(name.as_deref()?)?;
            (document.nodes[node].status.status == meshroom_core::Status::Success).then_some(node)
        };
        let label = |node: Option<usize>| node.map(|n| document.nodes[n].label.clone());
        let mut request = Request {
            views: views.to_vec(),
            ..Request::default()
        };

        let features = computed(&self.features);
        if let Some(node) = features {
            request.describers = strings(document.value(node, "describerTypes"));
            request.feature_folders = match document.nodes[node].node_type.as_str() {
                "FeatureExtraction" => paths(document.value(node, "output")),
                "RomaReducer" => paths(document.value(node, "featuresFolder")),
                _ => paths(document.value(node, "featuresFolders")),
            };
        }
        // Tracks when a node gives them, else the matches joined here.
        let tracks = computed(&self.tracks);
        let matches = computed(&self.matches);
        let tracks_node = tracks.or(matches);
        request.tracks = match (tracks, matches) {
            (Some(node), _) => {
                let key = match document.nodes[node].node_type.as_str() {
                    "TracksBuilding" => "output",
                    _ => "tracksFilename",
                };
                paths(document.value(node, key))
                    .into_iter()
                    .next()
                    .map_or(TrackSource::None, TrackSource::File)
            }
            (None, Some(node)) => {
                TrackSource::Matches(match document.nodes[node].node_type.as_str() {
                    "FeatureMatching" => paths(document.value(node, "output")),
                    _ => paths(document.value(node, "matchesFolders")),
                })
            }
            (None, None) => TrackSource::None,
        };
        let sfm = computed(&self.sfm);
        request.sfm = sfm.and_then(|node| paths(document.value(node, "output")).into_iter().next());
        let providers = Providers {
            features: label(features),
            tracks: label(tracks_node),
            sfm: label(sfm),
        };
        (request, providers)
    }
}

/// The strings of a value: a list, or one string of names joined by commas.
fn strings(value: Option<serde_json::Value>) -> Vec<String> {
    match value {
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .filter_map(|v| v.as_str())
            .map(str::to_owned)
            .collect(),
        Some(serde_json::Value::String(text)) => text
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

fn paths(value: Option<serde_json::Value>) -> Vec<PathBuf> {
    strings_keep_commas(value)
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// As [`strings`], with a single string taken whole: paths may hold commas.
fn strings_keep_commas(value: Option<serde_json::Value>) -> Vec<String> {
    match value {
        Some(serde_json::Value::String(text)) => vec![text],
        other => strings(other),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum TrackSource {
    #[default]
    None,
    /// A tracks file.
    File(PathBuf),
    /// Folders of matches, joined into tracks as upstream's `TracksBuilder`.
    Matches(Vec<PathBuf>),
}

/// What to read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request {
    pub describers: Vec<String>,
    pub feature_folders: Vec<PathBuf>,
    pub views: Vec<IndexT>,
    pub tracks: TrackSource,
    pub sfm: Option<PathBuf>,
}

/// The labels of the nodes that provide each part.
#[derive(Clone, Debug, Default)]
pub struct Providers {
    pub features: Option<String>,
    pub tracks: Option<String>,
    pub sfm: Option<String>,
}

#[derive(Clone, Copy, Debug)]
struct Feature {
    x: f32,
    y: f32,
    scale: f32,
    orientation: f32,
    track: bool,
    landmark: bool,
    /// Where the camera sees its landmark, if it has one; else where it is.
    rx: f32,
    ry: f32,
}

#[derive(Clone, Copy, Debug)]
struct Element {
    view: IndexT,
    feature: u32,
    frame: IndexT,
}

#[derive(Debug)]
struct Track {
    average_scale: f32,
    reconstructed: usize,
    /// By frame.
    elements: Vec<Element>,
}

/// One describer type's features, by view, and its tracks.
#[derive(Debug)]
struct Describer {
    name: String,
    views: HashMap<IndexT, Vec<Feature>>,
    tracks: Vec<Track>,
    min_scale: f32,
    max_scale: f32,
    /// Tracks and landmarks seen in each view: upstream's counts.
    matches: HashMap<IndexT, usize>,
    landmarks: HashMap<IndexT, usize>,
}

/// Everything read.
#[derive(Debug, Default)]
pub struct Loaded {
    describers: Vec<Describer>,
    /// The frame of each view, from the SfMData.
    frames: HashMap<IndexT, IndexT>,
    has_tracks: bool,
    has_sfm: bool,
    errors: Vec<String>,
}

/// The tracks of a source, each with its describer type and its features by
/// view; `None` for no source.
pub type Tracks = Vec<(DescriberType, Vec<(IndexT, u32)>)>;

pub fn read_tracks(source: &TrackSource) -> Result<Option<Tracks>, String> {
    match source {
        TrackSource::None => Ok(None),
        TrackSource::File(path) => {
            let stored =
                av_matching::tracks::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(Some(
                stored
                    .into_values()
                    .map(|t| {
                        let features = t
                            .observations
                            .iter()
                            .map(|(v, o)| (*v, o.feature))
                            .collect();
                        (t.describer, features)
                    })
                    .collect(),
            ))
        }
        TrackSource::Matches(folders) => {
            let folders: Vec<&Path> = folders.iter().map(PathBuf::as_path).collect();
            let matches = av_matching::matches::load(&folders).map_err(|e| e.to_string())?;
            Ok(Some(
                av_matching::tracks::build(&matches, false, 2)
                    .tracks
                    .into_iter()
                    .map(|t| (t.describer, t.features))
                    .collect(),
            ))
        }
    }
}

/// Reads what a request names.
fn load(request: &Request) -> Loaded {
    let mut loaded = Loaded::default();
    let mut describers: Vec<(DescriberType, Describer)> = Vec::new();
    for name in &request.describers {
        let Ok(kind) = name.parse::<DescriberType>() else {
            loaded
                .errors
                .push(format!("unknown describer type '{name}'"));
            continue;
        };
        let mut views = HashMap::new();
        let (mut min_scale, mut max_scale) = (f32::MAX, 0f32);
        for &view in &request.views {
            let Some(file) = request
                .feature_folders
                .iter()
                .map(|folder| folder.join(format!("{view}.{name}.feat")))
                .find(|file| file.is_file())
            else {
                continue;
            };
            match av_features::read_features(&file) {
                Ok(read) => {
                    let features: Vec<Feature> = read
                        .iter()
                        .map(|f| Feature {
                            x: f.x,
                            y: f.y,
                            scale: f.scale,
                            orientation: f.orientation,
                            track: false,
                            landmark: false,
                            rx: f.x,
                            ry: f.y,
                        })
                        .collect();
                    for f in &features {
                        min_scale = min_scale.min(f.scale);
                        max_scale = max_scale.max(f.scale);
                    }
                    views.insert(view, features);
                }
                Err(error) => loaded.errors.push(error.to_string()),
            }
        }
        if views.is_empty() {
            (min_scale, max_scale) = (0.0, 0.0);
        }
        describers.push((
            kind,
            Describer {
                name: name.clone(),
                views,
                tracks: Vec::new(),
                min_scale,
                max_scale,
                matches: HashMap::new(),
                landmarks: HashMap::new(),
            },
        ));
    }

    let sfm = request.sfm.as_deref().and_then(|path| {
        av_sfmdata::load(path)
            .map_err(|e| loaded.errors.push(format!("{}: {e}", path.display())))
            .ok()
    });
    if let Some(sfm) = &sfm {
        loaded.has_sfm = true;
        loaded.frames = sfm
            .views
            .iter()
            .filter_map(|(&id, view)| Some((id, view.frame?)))
            .collect();
        for landmark in sfm.landmarks.values() {
            // Upstream marks the features of every describer type with the
            // landmarks of all of them; only a landmark's own type is meant.
            let Some((_, describer)) = describers
                .iter_mut()
                .find(|(k, _)| *k == landmark.describer)
            else {
                continue;
            };
            for (view, observation) in &landmark.observations {
                *describer.landmarks.entry(*view).or_default() += 1;
                if let Some(feature) = observation
                    .feature
                    .and_then(|f| describer.views.get_mut(view)?.get_mut(f as usize))
                {
                    feature.landmark = true;
                    // Upstream's `transformProject`, for views with a pose and
                    // a camera.
                    let seen = sfm.views.get(view).and_then(|v| {
                        let pose = crate::scene::camera_pose(sfm, v)?;
                        let camera = sfm.intrinsics.get(&v.intrinsic?)?;
                        let local = pose.rotation * (landmark.position - pose.center);
                        Some(camera.project(local))
                    });
                    if let Some(seen) = seen {
                        feature.rx = seen.x as f32;
                        feature.ry = seen.y as f32;
                    }
                }
            }
        }
    }

    let tracks = read_tracks(&request.tracks).unwrap_or_else(|error| {
        loaded.errors.push(error);
        None
    });
    if let Some(tracks) = tracks {
        loaded.has_tracks = true;
        for (kind, features) in tracks {
            // Upstream takes every track's features from each describer type.
            let Some((_, describer)) = describers.iter_mut().find(|(k, _)| *k == kind) else {
                continue;
            };
            for &(view, _) in &features {
                *describer.matches.entry(view).or_default() += 1;
            }
            if features.len() < 2 {
                continue;
            }
            let mut track = Track {
                average_scale: 0.0,
                reconstructed: 0,
                elements: Vec::new(),
            };
            for &(view, id) in &features {
                let Some(feature) = describer
                    .views
                    .get_mut(&view)
                    .and_then(|f| f.get_mut(id as usize))
                else {
                    continue;
                };
                feature.track = true;
                track.average_scale += feature.scale;
                // Upstream places a track in time only with the SfMData.
                if loaded.has_sfm
                    && let Some(&frame) = loaded.frames.get(&view)
                {
                    track.elements.push(Element {
                        view,
                        feature: id,
                        frame,
                    });
                    if feature.landmark {
                        track.reconstructed += 1;
                    }
                }
            }
            track.average_scale /= features.len() as f32;
            track.elements.sort_by_key(|e| e.frame);
            describer.tracks.push(track);
        }
    }
    loaded.describers = describers.into_iter().map(|(_, d)| d).collect();
    loaded
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum FeatureMode {
    Points,
    Squares,
    OrientedSquares,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TrackMode {
    LinesOnly,
    CurrentMatches,
    AllMatches,
}

/// What each describer type shows.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    features: bool,
    tracks: bool,
    matches: bool,
    landmarks: bool,
}

impl Default for Shown {
    fn default() -> Self {
        Self {
            features: true,
            tracks: false,
            matches: true,
            landmarks: true,
        }
    }
}

/// The overlay: its settings, and what it read.
pub struct Features {
    pub on: bool,
    feature_mode: FeatureMode,
    track_mode: TrackMode,
    /// Upstream's scale filter, as the sliders give it: the fourth root of
    /// the part of the scale range.
    scale_range: [f32; 2],
    contiguous: bool,
    inliers: bool,
    endpoints: bool,
    /// Tracks drawn between where landmarks are seen.
    tracks_3d: bool,
    time_window: i32,
    time_window_on: bool,
    shown: HashMap<String, Shown>,
    /// What a describer type shows at first.
    first_shown: Shown,
    request: Option<Request>,
    pending: Option<JoinHandle<Loaded>>,
    loaded: Option<Arc<Loaded>>,
    /// What was last drawn, kept while what it shows stays the same:
    /// building it anew for each frame churns large allocations.
    drawn: Option<(Drawn, Picture)>,
}

/// The overlay drawn: in a texture of the GPU, or meshes for egui without one.
enum Picture {
    Texture(egui::TextureId),
    Meshes(Vec<Arc<egui::Mesh>>),
}

/// What the overlay drawn depends on.
#[derive(Clone, Debug, PartialEq)]
struct Drawn {
    view: IndexT,
    area: [f32; 4],
    place: [f32; 6],
    px: f32,
    loaded: usize,
    settings: (FeatureMode, TrackMode, [f32; 2], [bool; 5], i32),
    shown: Vec<Shown>,
}

impl Default for Features {
    fn default() -> Self {
        Self {
            on: false,
            feature_mode: FeatureMode::OrientedSquares,
            track_mode: TrackMode::CurrentMatches,
            scale_range: [0.0, 1.0],
            contiguous: true,
            inliers: false,
            endpoints: true,
            tracks_3d: false,
            time_window: 1,
            time_window_on: false,
            shown: HashMap::new(),
            first_shown: Shown::default(),
            request: None,
            pending: None,
            loaded: None,
            drawn: None,
        }
    }
}

impl Features {
    /// Reads what the request names, when it differs from what was read.
    pub fn update(&mut self, ctx: &egui::Context, request: Request) {
        if self.pending.as_ref().is_some_and(JoinHandle::is_finished) {
            let pending = self.pending.take().expect("pending");
            self.loaded = pending.join().ok().map(Arc::new);
        }
        if !self.on || self.request.as_ref() == Some(&request) || self.pending.is_some() {
            return;
        }
        self.request = Some(request.clone());
        self.loaded = None;
        let ctx = ctx.clone();
        self.pending = Some(std::thread::spawn(move || {
            let loaded = load(&request);
            ctx.request_repaint();
            loaded
        }));
    }

    /// Shows the tracks of every describer type.
    #[cfg(feature = "screenshot")]
    /// With every part of them and at every frame: the Monstree frames are
    /// two apart, which upstream's contiguous filter hides.
    pub fn show_tracks(&mut self) {
        self.first_shown.tracks = true;
        self.time_window_on = true;
        self.time_window = -1;
        self.contiguous = false;
    }

    /// Forgets what was read, to read it again.
    pub fn forget(&mut self) {
        self.request = None;
    }

    pub fn loading(&self) -> bool {
        self.pending.is_some()
    }

    /// The scale range shown, in the describer's scales.
    fn scale_filter(&self, describer: &Describer) -> (f32, f32) {
        let span = describer.max_scale - describer.min_scale;
        let at = |v: f32| describer.min_scale + v.powi(4).clamp(0.0, 1.0) * span;
        (at(self.scale_range[0]), at(self.scale_range[1]))
    }

    /// Draws the features of a view.
    /// Draws the features of a view over `area`, into the canvas if there is
    /// one.
    pub fn paint(
        &mut self,
        painter: &egui::Painter,
        view: IndexT,
        place: &Placement,
        area: egui::Rect,
        canvas: Option<&mut Canvas>,
    ) {
        let Some(loaded) = self.loaded.clone() else {
            return;
        };
        // Upstream's sizes are in pixels of the screen, not points.
        let px = 1.0 / painter.pixels_per_point();
        let key = Drawn {
            view,
            area: [area.min.x, area.min.y, area.max.x, area.max.y],
            place: [
                place.origin.x,
                place.origin.y,
                place.shown.x,
                place.shown.y,
                place.zoom,
                f32::from(place.orientation),
            ],
            px,
            loaded: Arc::as_ptr(&loaded) as usize,
            settings: (
                self.feature_mode,
                self.track_mode,
                self.scale_range,
                [
                    self.contiguous,
                    self.inliers,
                    self.endpoints,
                    self.time_window_on,
                    self.tracks_3d,
                ],
                self.time_window,
            ),
            shown: loaded
                .describers
                .iter()
                .map(|d| self.shown.get(&d.name).copied().unwrap_or(self.first_shown))
                .collect(),
        };
        if self.drawn.as_ref().map(|(k, _)| k) != Some(&key) {
            let meshes = self.meshes(&loaded, view, place, px);
            let picture = match canvas {
                Some(canvas) => {
                    Picture::Texture(canvas.draw(&meshes, area, painter.pixels_per_point()))
                }
                None => Picture::Meshes(meshes),
            };
            self.drawn = Some((key, picture));
        }
        match &self.drawn {
            Some((_, Picture::Texture(id))) => {
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                painter.image(*id, area, uv, Color32::WHITE);
            }
            Some((_, Picture::Meshes(meshes))) => {
                for mesh in meshes {
                    painter.add(egui::Shape::Mesh(mesh.clone()));
                }
            }
            None => {}
        }
    }

    /// The meshes of a view, one for each describer type.
    fn meshes(
        &self,
        loaded: &Loaded,
        view: IndexT,
        place: &Placement,
        px: f32,
    ) -> Vec<Arc<egui::Mesh>> {
        let mut meshes = Vec::new();
        for (index, describer) in loaded.describers.iter().enumerate() {
            let shown = self
                .shown
                .get(&describer.name)
                .copied()
                .unwrap_or(self.first_shown);
            let color = DESCRIBER_COLORS[index % DESCRIBER_COLORS.len()];
            let (min, max) = self.scale_filter(describer);
            let features = describer
                .views
                .get(&view)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let in_range = |f: &&Feature| f.scale >= min && f.scale <= max;
            let mut batch = Batch::default();
            if shown.features {
                for f in features.iter().filter(in_range) {
                    self.paint_feature(&mut batch, f, color, place, px);
                }
            }
            if shown.tracks && loaded.has_tracks && loaded.has_sfm {
                self.paint_tracks(
                    &mut batch,
                    loaded,
                    describer,
                    view,
                    color,
                    place,
                    (min, max),
                    px,
                );
            }
            let landmarks = shown.landmarks && loaded.has_sfm;
            if shown.matches && loaded.has_tracks {
                // Those with a landmark are drawn with it.
                let matched = |f: &&Feature| f.track && !(f.landmark && landmarks);
                for f in features.iter().filter(in_range).filter(matched) {
                    batch.point(place.screen(f.x, f.y), 6.0 * px, MATCH_COLOR);
                }
            }
            if landmarks {
                let seen: Vec<&Feature> = features
                    .iter()
                    .filter(in_range)
                    .filter(|f| f.landmark)
                    .collect();
                for f in &seen {
                    let at = place.screen(f.x, f.y);
                    batch.line(at, place.screen(f.rx, f.ry), px, ERROR_COLOR);
                }
                for f in &seen {
                    batch.point(place.screen(f.rx, f.ry), 6.0 * px, LANDMARK_COLOR);
                }
            }
            meshes.push(Arc::new(batch.mesh));
        }
        meshes
    }

    fn paint_feature(
        &self,
        batch: &mut Batch,
        f: &Feature,
        color: Color32,
        place: &Placement,
        px: f32,
    ) {
        let center = vec2(f.x, f.y);
        let r = f.scale;
        let corners = [vec2(-r, -r), vec2(r, -r), vec2(r, r), vec2(-r, r)];
        match self.feature_mode {
            FeatureMode::Points => batch.point(place.screen(f.x, f.y), 6.0 * px, color),
            FeatureMode::Squares => {
                let [a, b, c, d] = corners.map(|k| screen(place, center + k));
                batch.triangle([a, b, c], color);
                batch.triangle([c, d, a], color);
            }
            FeatureMode::OrientedSquares => {
                let turn = |k: Vec2| {
                    let (sin, cos) = (-f.orientation).sin_cos();
                    vec2(k.x * cos - k.y * sin, k.x * sin + k.y * cos)
                };
                let points = corners.map(|k| screen(place, center + turn(k)));
                for i in 0..4 {
                    batch.line(points[i], points[(i + 1) % 4], 2.0 * px, color);
                }
                let tip = screen(place, center + turn(vec2(0.0, -r)));
                batch.line(screen(place, center), tip, 2.0 * px, color);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_tracks(
        &self,
        batch: &mut Batch,
        loaded: &Loaded,
        describer: &Describer,
        view: IndexT,
        color: Color32,
        place: &Placement,
        (min, max): (f32, f32),
        px: f32,
    ) {
        let Some(&current) = loaded.frames.get(&view) else {
            return;
        };
        let window = self.time_window;
        let window_on = self.time_window_on && window >= 0;
        let feature = |e: &Element| describer.views[&e.view][e.feature as usize];
        // Layers in upstream's order: those drawn later lie above.
        let mut endpoints = Vec::new();
        let mut highlights = Vec::new();
        let [mut none, mut outliers, mut inliers, mut full, mut gaps]: [Vec<(Pos2, Pos2)>; 5] =
            Default::default();
        let mut points_out = Vec::new();
        let mut points_in = Vec::new();
        for track in &describer.tracks {
            if track.elements.len() < 2 || track.average_scale < min || track.average_scale > max {
                continue;
            }
            let has_inliers = track.reconstructed > 0;
            let fully = track.reconstructed == track.elements.len();
            if !has_inliers && self.inliers {
                continue;
            }
            let start = track.elements[0].frame;
            let end = track.elements[track.elements.len() - 1].frame;
            if current < start || current > end {
                continue;
            }
            let mut previous: Option<(Element, Feature)> = None;
            for e in &track.elements {
                if window_on {
                    let w = window as IndexT;
                    let low = current.max(w) - w;
                    if e.frame < low || e.frame > current.saturating_add(w) {
                        continue;
                    }
                }
                let f = feature(e);
                // With 3D tracks, inliers where their landmarks are seen.
                let at = |f: Feature| match self.tracks_3d && f.landmark {
                    true => place.screen(f.rx, f.ry),
                    false => place.screen(f.x, f.y),
                };
                let point = at(f);
                if let Some((pe, pf)) = previous {
                    let before = at(pf);
                    let segment = (before, point);
                    let contiguous = pe.frame + 1 == e.frame;
                    if !contiguous {
                        gaps.push(segment);
                    } else if !has_inliers {
                        none.push(segment);
                    } else if !fully {
                        if pf.landmark && f.landmark {
                            inliers.push(segment);
                        } else {
                            outliers.push(segment);
                        }
                    } else {
                        full.push(segment);
                    }
                    if self.track_mode != TrackMode::LinesOnly {
                        if pe.frame == current {
                            highlights.push(before);
                        } else if e.frame == current {
                            highlights.push(point);
                        }
                    }
                    let mut mark = |p: Pos2, landmark: bool| {
                        if landmark {
                            points_in.push(p);
                        } else {
                            points_out.push(p);
                        }
                    };
                    if self.track_mode == TrackMode::AllMatches
                        || (e.frame == current && self.track_mode == TrackMode::CurrentMatches)
                    {
                        mark(point, f.landmark);
                    }
                    if (self.track_mode == TrackMode::AllMatches && pe.frame == start)
                        || (self.track_mode == TrackMode::CurrentMatches && pe.frame == current)
                    {
                        mark(before, pf.landmark);
                    }
                    if self.endpoints {
                        let file = |f: Feature| vec2(f.x, f.y);
                        if pe.frame == start {
                            endpoints.push(arrow(place, file(pf), file(f)));
                        }
                        if e.frame == end {
                            endpoints.push(arrow(place, file(f), file(pf)));
                        }
                    }
                }
                previous = Some((*e, f));
            }
        }
        for corners in endpoints {
            batch.triangle(corners, ENDPOINT_COLOR);
        }
        for p in highlights {
            batch.point(p, 6.0 * px, Color32::WHITE);
        }
        for (a, b) in none {
            batch.line(a, b, 2.0 * px, color);
        }
        for (a, b) in outliers {
            batch.line(a, b, 2.0 * px, MATCH_COLOR);
        }
        for (a, b) in inliers {
            batch.line(a, b, 2.0 * px, LANDMARK_COLOR);
        }
        for (a, b) in full {
            batch.line(a, b, 5.0 * px, LANDMARK_COLOR);
        }
        let gap = if self.contiguous {
            Color32::TRANSPARENT
        } else {
            GAP_COLOR
        };
        for (a, b) in gaps {
            batch.line(a, b, 2.0 * px, gap);
        }
        for p in points_out {
            batch.point(p, 4.0 * px, MATCH_COLOR);
        }
        for p in points_in {
            batch.point(p, 4.0 * px, LANDMARK_COLOR);
        }
    }

    /// Upstream's `FeaturesInfoOverlay`: the providers, the settings, and for
    /// each describer type what is shown and how many there are.
    pub fn info(&mut self, ui: &mut egui::Ui, providers: &Providers, view: Option<IndexT>) {
        let none = || "None".to_owned();
        ui.horizontal(|ui| {
            ui.menu_button(icons::SETTINGS, |ui| self.settings(ui))
                .response
                .tip("Settings");
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let small = |t: String| RichText::new(t).size(11.0);
                ui.label(small(format!(
                    "Features Provider: {}",
                    providers.features.clone().unwrap_or_else(none)
                )));
                ui.label(small(format!(
                    "Tracks Provider: {}",
                    providers.tracks.clone().unwrap_or_else(none)
                )));
                ui.label(small(format!(
                    "SfMData Provider: {}",
                    providers.sfm.clone().unwrap_or_else(none)
                )));
            });
        });
        if self.loading() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading…");
            });
        }
        let Some(loaded) = self.loaded.clone() else {
            return;
        };
        if loaded.describers.is_empty() && !self.loading() {
            ui.label(RichText::new("No features to show").color(theme::weak()));
        }
        for (index, describer) in loaded.describers.iter().enumerate() {
            let shown = self
                .shown
                .entry(describer.name.clone())
                .or_insert(self.first_shown);
            ui.horizontal(|ui| {
                theme::flat(ui);
                let color = DESCRIBER_COLORS[index % DESCRIBER_COLORS.len()];
                theme::check(ui, &mut shown.features, icons::CENTER_FOCUS_STRONG)
                    .tip("Display Extracted Features");
                if theme::check(ui, &mut shown.tracks, icons::TIMELINE)
                    .tip("Display Tracks")
                    .changed()
                {
                    self.time_window_on = shown.tracks;
                }
                theme::check(ui, &mut shown.matches, icons::SYNC).tip("Display Matches");
                theme::check(ui, &mut shown.landmarks, icons::FIBER_MANUAL_RECORD)
                    .tip("Display Landmarks");
                let count = |map: &HashMap<IndexT, usize>, known: bool| match (view, known) {
                    (Some(view), true) => map.get(&view).copied().unwrap_or(0).to_string(),
                    _ => " - ".to_owned(),
                };
                let features = match view {
                    Some(view) => describer.views.get(&view).map_or(0, Vec::len).to_string(),
                    None => " - ".to_owned(),
                };
                ui.label(RichText::new("■").color(color));
                ui.label(format!(
                    "{}: {features} / {} / {}",
                    describer.name,
                    count(&describer.matches, loaded.has_tracks),
                    count(&describer.landmarks, loaded.has_sfm),
                ))
                .tip("Features / Matches / Landmarks");
            });
        }
        for error in &loaded.errors {
            ui.label(RichText::new(error).color(theme::WARNING).size(11.0));
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("features settings")
            .num_columns(2)
            .spacing(vec2(8.0, 4.0))
            .show(ui, |ui| {
                ui.label("Feature Scale Filter:").tip(
                    "Filters features according to their scale (or filters tracks according to \
                     their average feature scale).",
                );
                ui.horizontal(|ui| {
                    let [low, high] = &mut self.scale_range;
                    ui.add(egui::Slider::new(low, 0.0..=1.0).show_value(false));
                    ui.add(egui::Slider::new(high, 0.0..=1.0).show_value(false));
                    if *low > *high {
                        std::mem::swap(low, high);
                    }
                });
                ui.end_row();

                ui.label("Feature Display Mode:").tip(
                    "Feature Display Mode:\n\
                     * Points: Simple points.\n\
                     * Square: Scaled filled squares.\n\
                     * Oriented Square: Scaled and oriented squares.",
                );
                egui::ComboBox::from_id_salt("feature mode")
                    .selected_text(feature_mode_name(self.feature_mode))
                    .show_ui(ui, |ui| {
                        for mode in [
                            FeatureMode::Points,
                            FeatureMode::Squares,
                            FeatureMode::OrientedSquares,
                        ] {
                            ui.selectable_value(
                                &mut self.feature_mode,
                                mode,
                                feature_mode_name(mode),
                            );
                        }
                    });
                ui.end_row();

                ui.label("Track Display Mode:").tip(
                    "Track Display Mode:\n\
                     * Lines Only: Only track lines.\n\
                     * Current Matches: Track lines with current matches / landmarks.\n\
                     * All Matches: Track lines with all matches / landmarks.",
                );
                egui::ComboBox::from_id_salt("track mode")
                    .selected_text(track_mode_name(self.track_mode))
                    .show_ui(ui, |ui| {
                        for mode in [
                            TrackMode::LinesOnly,
                            TrackMode::CurrentMatches,
                            TrackMode::AllMatches,
                        ] {
                            ui.selectable_value(&mut self.track_mode, mode, track_mode_name(mode));
                        }
                    });
                ui.end_row();

                ui.label("Track Contiguous Filter:")
                    .tip("Hides non-contiguous track parts.");
                ui.checkbox(&mut self.contiguous, "");
                ui.end_row();
                ui.label("Track Inliers Filter:")
                    .tip("Hides tracks without at least one inlier.");
                ui.checkbox(&mut self.inliers, "");
                ui.end_row();
                ui.label("Display 3D Tracks:")
                    .tip("Draws tracks between 3d points instead of 2d points (if possible).");
                ui.checkbox(&mut self.tracks_3d, "");
                ui.end_row();
                ui.label("Display Track Endpoints:")
                    .tip("Draws markers indicating the global start/end point of each track.");
                ui.checkbox(&mut self.endpoints, "");
                ui.end_row();

                ui.label("Time Window:").tip(
                    "Time Window: The number of frames to consider for tracks display.\n\
                     e.g. With time window set at x, tracks will start at current frame - x and \
                     they will end at current frame + x.",
                );
                ui.add(
                    egui::DragValue::new(&mut self.time_window)
                        .range(-1..=50)
                        .custom_formatter(|v, _| match v as i32 {
                            -1 => "No Limit".to_owned(),
                            0 => "Disable".to_owned(),
                            v => v.to_string(),
                        }),
                );
                ui.end_row();
            });
    }
}

fn feature_mode_name(mode: FeatureMode) -> &'static str {
    match mode {
        FeatureMode::Points => "Points",
        FeatureMode::Squares => "Squares",
        FeatureMode::OrientedSquares => "Oriented Squares",
    }
}

fn track_mode_name(mode: TrackMode) -> &'static str {
    match mode {
        TrackMode::LinesOnly => "Lines Only",
        TrackMode::CurrentMatches => "Current Matches",
        TrackMode::AllMatches => "All Matches",
    }
}

fn screen(place: &Placement, p: Vec2) -> Pos2 {
    place.screen(p.x, p.y)
}

/// Upstream's track end marker: a triangle 20 by 20 pixels pointing at `at`,
/// away from `from`.
fn arrow(place: &Placement, at: Vec2, from: Vec2) -> [Pos2; 3] {
    let direction = (at - from).normalized();
    let direction = if direction.is_finite() {
        direction
    } else {
        vec2(1.0, 0.0)
    };
    let across = vec2(-direction.y, direction.x);
    [
        screen(place, at),
        screen(place, at - direction * 20.0 + across * 10.0),
        screen(place, at - direction * 20.0 - across * 10.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_as_lists() {
        let list = serde_json::json!(["sift", "dspsift"]);
        assert_eq!(strings(Some(list)), ["sift", "dspsift"]);
        assert_eq!(
            strings(Some(serde_json::json!("sift,akaze"))),
            ["sift", "akaze"]
        );
        assert_eq!(
            paths(Some(serde_json::json!("/a,b/c"))),
            [PathBuf::from("/a,b/c")]
        );
    }
}
