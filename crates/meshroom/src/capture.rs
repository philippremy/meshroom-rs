//! For checking the interface without hands on it, behind the `screenshot`
//! feature. With `MESHROOM_SCREENSHOT=file.png` set, saves a picture of the
//! window, says how long the first one took and closes; `MESHROOM_SELECT=Node_1`
//! selects a node first, `MESHROOM_LOG=1` brings the log forward, `MESHROOM_STATISTICS=1` the statistics,
//! `MESHROOM_COMMAND=1` the command line, `MESHROOM_DOCS=1` the documentation,
//! `MESHROOM_METADATA=1` opens the image's metadata, `MESHROOM_SFM_STATS=view` or `global` the SfM statistics, `MESHROOM_FEATURES=1`
//! the features overlay (`MESHROOM_TRACKS=1` with its tracks), `MESHROOM_LIGHT=1` switches to the light palette,
//! `MESHROOM_DUPLICATE=1` duplicates the node selected, `MESHROOM_COMPUTE=Node_1`
//! computes a node, `MESHROOM_TASKS=1` brings the task manager forward, `MESHROOM_ADDING=1`
//! opens the menu of node types, `MESHROOM_ARRANGE=1` lays the graph out, shows the colours and
//! searches for "map", `MESHROOM_IMPORT=a.jpg:folder` imports files as dropped on the gallery
//! (`MESHROOM_IMPORT_GRAPH=1` on the graph editor), `MESHROOM_HOVER=x,y` puts
//! the pointer there (in points), for a tooltip, `MESHROOM_WAIT=2` waits that many seconds, for images to be read,
//! `MESHROOM_SCENE=file.usda` shows a file in the 3D viewer (several, separated as in
//! `PATH`; `MESHROOM_MESH=normal,both,0.5` draws meshes with normal shading, edges and half
//! opacity, its parts `textured`/`shaded`/`normal`, `solid`/`both`/`wire` and an opacity) (`MESHROOM_POINT_SIZE=3` its points that large),
//! `MESHROOM_SHOW_DOWNLOADS=1` opens the Downloads window, and the picture is of that,
//! `MESHROOM_PROFILE=1` prints how many frames were drawn and how often the 3D scene and the overlays were,
//! and `MESHROOM_SETTINGS=file.ini` keeps the recent projects there instead of in the user's settings.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};

/// Drawings into textures, counted for `MESHROOM_PROFILE`: the 3D scene, the
/// large 2D overlays.
pub static SCENES: AtomicUsize = AtomicUsize::new(0);
pub static OVERLAYS: AtomicUsize = AtomicUsize::new(0);

use eframe::egui::{self, ScreenshotCallback, ViewportCommand, ViewportId};

/// Frames before the picture, for layouts to settle and fonts to load.
const SETTLE: u32 = 10;

pub struct Capture {
    file: PathBuf,
    started: Instant,
    frames: u32,
    wait: std::time::Duration,
    taken: bool,
    hover: Option<egui::Pos2>,
}

impl Capture {
    pub fn from_environment(started: Instant) -> Option<Self> {
        Some(Self {
            file: std::env::var_os("MESHROOM_SCREENSHOT")?.into(),
            started,
            frames: 0,
            wait: std::time::Duration::from_secs_f32(
                std::env::var("MESHROOM_WAIT")
                    .ok()
                    .and_then(|w| w.parse().ok())
                    .unwrap_or(0.0),
            ),
            taken: false,
            hover: std::env::var("MESHROOM_HOVER").ok().and_then(|at| {
                let (x, y) = at.split_once(',')?;
                Some(egui::pos2(x.trim().parse().ok()?, y.trim().parse().ok()?))
            }),
        })
    }

    /// Moves the pointer where `MESHROOM_HOVER` says, once the window settled,
    /// and leaves it there: tooltips wait for it to be still.
    pub fn input(&mut self, input: &mut egui::RawInput) {
        if self.frames >= SETTLE / 2
            && let Some(at) = self.hover.take()
        {
            input.events.push(egui::Event::PointerMoved(at));
        }
    }

    pub fn frame(&mut self, ctx: &egui::Context) {
        self.frames += 1;
        if self.frames == 1 {
            println!("first frame after {:?}", self.started.elapsed());
        }
        if self.frames >= SETTLE && self.started.elapsed() >= self.wait && !self.taken {
            self.taken = true;
            if std::env::var_os("MESHROOM_PROFILE").is_some() {
                let seconds = self.started.elapsed().as_secs_f32();
                println!("{} frames in {seconds:.1} s", self.frames);
            }
            let (file, ctx) = (self.file.clone(), ctx.clone());
            let window = if std::env::var_os("MESHROOM_SHOW_DOWNLOADS").is_some() {
                crate::downloading::viewport()
            } else {
                ViewportId::ROOT
            };
            ctx.clone().send_viewport_cmd_to(
                window,
                ViewportCommand::Screenshot(ScreenshotCallback::new(move |picture| {
                    let [w, h] = picture.resolution();
                    let pixels: Vec<u8> =
                        picture.pixels().iter().flat_map(|p| p.to_array()).collect();
                    let color = image::ColorType::Rgba8;
                    match image::save_buffer(&file, &pixels, w as u32, h as u32, color) {
                        Ok(()) => println!("saved {}", file.display()),
                        Err(error) => eprintln!("{}: {error}", file.display()),
                    }
                    if std::env::var_os("MESHROOM_PROFILE").is_some() {
                        println!(
                            "scenes drawn {}, overlays drawn {}",
                            SCENES.load(Ordering::Relaxed),
                            OVERLAYS.load(Ordering::Relaxed)
                        );
                    }
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
                    ctx.request_repaint();
                })),
            );
        }
        ctx.request_repaint();
    }
}
