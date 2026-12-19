//! Meshroom: AliceVision's pipelines as a graph. So far it opens and shows
//! projects, and changes nothing.

mod app;
#[cfg(feature = "screenshot")]
mod capture;
mod cli;
mod fonts;
mod gallery;
mod graph;
mod icons;
mod images;
mod inspector;
mod log;
mod model;
mod scene;
mod theme;
mod view3d;
mod viewer2d;

use std::{process::ExitCode, time::Instant};

use eframe::egui::ViewportBuilder;

fn main() -> ExitCode {
    let started = Instant::now();
    let arguments = cli::command().get_matches();
    tracing_subscriber::fmt()
        .with_max_level(cli::level(&arguments))
        .with_writer(std::io::stderr)
        .init();
    let document = match cli::document(&arguments) {
        Ok(document) => document,
        Err(error) => {
            tracing::error!("{error}");
            return ExitCode::FAILURE;
        }
    };
    match run(document, started) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg_attr(not(feature = "screenshot"), allow(unused_variables))]
fn run(document: Option<model::Document>, started: Instant) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(app::window_title(document.as_ref()))
            .with_inner_size([1400.0, 820.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Meshroom",
        options,
        Box::new(move |cc| {
            fonts::install(&cc.egui_ctx);
            theme::apply(&cc.egui_ctx);
            #[allow(unused_mut)]
            let mut app = app::App::new(&cc.egui_ctx, cc.wgpu_render_state.clone(), document);
            #[cfg(feature = "screenshot")]
            {
                app.capture = capture::Capture::from_environment(started);
                if let Ok(name) = std::env::var("MESHROOM_SELECT") {
                    app.select(&name);
                }
                if std::env::var_os("MESHROOM_LIGHT").is_some() {
                    theme::toggle(&cc.egui_ctx);
                }
                if std::env::var_os("MESHROOM_METADATA").is_some() {
                    app.show_metadata();
                }
                if std::env::var_os("MESHROOM_LOG").is_some() {
                    app.show_log();
                }
            }
            Ok(Box::new(app))
        }),
    )
}
