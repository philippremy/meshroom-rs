//! Meshroom: AliceVision's pipelines as a graph. So far it opens and shows
//! projects, and changes nothing.

mod app;
mod bundle;
mod canvas;
#[cfg(feature = "screenshot")]
mod capture;
mod cli;
mod dialogs;
mod downloading;
mod features;
mod fonts;
mod gallery;
mod graph;
mod history;
mod home;
mod icons;
mod images;
mod importing;
mod inspector;
mod log;
mod model;
mod overlay;
mod recent;
mod response;
mod scene;
mod sfm_stats;
mod shapes;
mod statistics;
mod templates;
mod theme;
mod view3d;
mod viewer2d;

use std::{process::ExitCode, time::Instant};

use eframe::egui::{ViewportBuilder, viewport::IconData};

fn main() -> ExitCode {
    let bundled = bundle::use_bundle();
    let started = Instant::now();
    let arguments = cli::command().get_matches();
    tracing_subscriber::fmt()
        .with_max_level(cli::level(&arguments))
        .with_writer(std::io::stderr)
        .init();
    for (name, value) in bundled {
        tracing::debug!("from the application bundle: {name}={}", value.display());
    }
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
            .with_title(app::window_title(document.as_ref(), false))
            .with_inner_size([1400.0, 820.0])
            .with_icon(IconData::default()),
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
                if flag("MESHROOM_LIGHT") {
                    theme::toggle(&cc.egui_ctx);
                }
                if flag("MESHROOM_FEATURES") {
                    app.show_features(flag("MESHROOM_TRACKS"));
                }
                if flag("MESHROOM_METADATA") {
                    app.show_metadata();
                }
                match std::env::var("MESHROOM_SFM_STATS").as_deref() {
                    Ok("view") => app.show_sfm_stats(sfm_stats::Panel::View),
                    Ok("global") => app.show_sfm_stats(sfm_stats::Panel::Global),
                    _ => {}
                }
                if flag("MESHROOM_DUPLICATE") {
                    app.duplicate();
                }
                if let Some(scene) = std::env::var_os("MESHROOM_SCENE") {
                    app.show_scene(std::path::Path::new(&scene), &cc.egui_ctx);
                }
                if let Ok(size) = std::env::var("MESHROOM_POINT_SIZE") {
                    app.set_point_size(size.parse().unwrap_or(1.0));
                }
                if flag("MESHROOM_ADDING") {
                    app.show_adding();
                }
                if flag("MESHROOM_LOG") {
                    app.show_log();
                }
                if flag("MESHROOM_STATISTICS") {
                    app.show_statistics();
                }
                if flag("MESHROOM_SHOW_DOWNLOADS") {
                    app.show_downloads();
                }
                if flag("MESHROOM_TASKS") {
                    app.show_tasks();
                }
                if let Some(paths) = std::env::var_os("MESHROOM_IMPORT") {
                    let paths: Vec<_> = std::env::split_paths(&paths).collect();
                    app.import(&paths, flag("MESHROOM_IMPORT_GRAPH"), &cc.egui_ctx);
                }
                if let Ok(name) = std::env::var("MESHROOM_COMPUTE") {
                    app.compute(&name);
                }
            }
            Ok(Box::new(app))
        }),
    )
}

/// Whether a screenshot setting is given a value.
#[cfg(feature = "screenshot")]
fn flag(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| !v.is_empty())
}
