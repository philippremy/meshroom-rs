//! For checking the interface without hands on it, behind the `screenshot`
//! feature. With `MESHROOM_SCREENSHOT=file.png` set, saves a picture of the
//! window, says how long the first one took and closes; `MESHROOM_SELECT=Node_1`
//! selects a node first, and `MESHROOM_LOG=1` brings the log forward.

use std::{path::PathBuf, time::Instant};

use eframe::egui::{self, ScreenshotCallback, ViewportCommand};

/// Frames before the picture, for layouts to settle and fonts to load.
const SETTLE: u32 = 10;

pub struct Capture {
    file: PathBuf,
    started: Instant,
    frames: u32,
}

impl Capture {
    pub fn from_environment(started: Instant) -> Option<Self> {
        Some(Self {
            file: std::env::var_os("MESHROOM_SCREENSHOT")?.into(),
            started,
            frames: 0,
        })
    }

    pub fn frame(&mut self, ctx: &egui::Context) {
        self.frames += 1;
        if self.frames == 1 {
            println!("first frame after {:?}", self.started.elapsed());
        }
        if self.frames == SETTLE {
            let (file, ctx) = (self.file.clone(), ctx.clone());
            ctx.clone()
                .send_viewport_cmd(ViewportCommand::Screenshot(ScreenshotCallback::new(
                    move |picture| {
                        let [w, h] = picture.resolution();
                        let pixels: Vec<u8> =
                            picture.pixels().iter().flat_map(|p| p.to_array()).collect();
                        let color = image::ColorType::Rgba8;
                        match image::save_buffer(&file, &pixels, w as u32, h as u32, color) {
                            Ok(()) => println!("saved {}", file.display()),
                            Err(error) => eprintln!("{}: {error}", file.display()),
                        }
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                        ctx.request_repaint();
                    },
                )));
        }
        ctx.request_repaint();
    }
}
