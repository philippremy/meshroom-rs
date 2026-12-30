//! Meshroom: AliceVision's pipelines as a graph. So far it opens and shows
//! projects, and changes nothing.

// A window, not a console, on Windows. Debug builds keep the console, for
// the log.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod canvas;
#[cfg(feature = "screenshot")]
mod capture;
mod chunks;
mod cli;
mod command;
mod dialogs;
mod docs;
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
mod tasks;
mod templates;
mod theme;
mod titlebar;
mod view3d;
mod viewer2d;

use std::{process::ExitCode, time::Instant};

use eframe::egui::{ViewportBuilder, viewport::IconData};

av_system::check_processor!(window);

fn main() -> ExitCode {
    let environment = meshroom_core::bundle::set_environment();
    let started = Instant::now();
    let arguments = cli::command().get_matches();
    tracing_subscriber::fmt()
        .with_max_level(cli::level(&arguments))
        .with_writer(std::io::stderr)
        .init();
    for (name, value) in environment {
        tracing::debug!("set for this package: {name}={}", value.display());
    }
    meshroom_core::plugins::report();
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
/// By which desktops on Linux find the launcher that a window belongs to, and its name and icon:
/// that of the `.desktop` file, `StartupWMClass` in it and the package's identifier
/// (`tools/bundler/src/edition.rs`).
pub const APP_ID: &str = if cfg!(feature = "nightly") {
    "de.philippremy.meshroom-rs-nightly"
} else {
    "de.philippremy.meshroom-rs"
};

/// What windows are called: nightly builds are installed next to releases.
pub const NAME: &str = if cfg!(feature = "nightly") {
    "Meshroom Nightly"
} else {
    "Meshroom"
};

/// The window's icon: on Windows, the one in the executable (`build.rs`); on Linux one for X11,
/// as Wayland takes the launcher's; none on macOS, so that it shows the bundle's.
fn window_icon() -> IconData {
    #[cfg(meshroom_icon)]
    {
        #[cfg(not(feature = "nightly"))]
        let bytes = include_bytes!("../bundle/windows/Meshroom.ico");
        #[cfg(feature = "nightly")]
        let bytes = include_bytes!("../bundle/windows/MeshroomNightly.ico");
        match image::load_from_memory_with_format(bytes, image::ImageFormat::Ico) {
            Ok(image) => {
                let image = image.to_rgba8();
                return IconData {
                    width: image.width(),
                    height: image.height(),
                    rgba: image.into_raw(),
                };
            }
            Err(error) => tracing::warn!("cannot read Meshroom's icon: {error}"),
        }
    }
    #[cfg(target_os = "linux")]
    {
        #[cfg(not(feature = "nightly"))]
        let bytes = include_bytes!("../bundle/linux/icons/128.png");
        #[cfg(feature = "nightly")]
        let bytes = include_bytes!("../bundle/linux/icons-nightly/128.png");
        match eframe::icon_data::from_png_bytes(bytes) {
            Ok(icon) => return icon,
            Err(error) => tracing::warn!("cannot read Meshroom's icon: {error}"),
        }
    }
    IconData::default()
}

/// egui's device, asking also for what the 3D viewer uses when the GPU has it: wireframes
/// drawn as lines, and buffers and textures as large as the GPU allows, for meshes of many
/// millions of triangles and `texturing`'s largest atlases.
fn wgpu_options() -> eframe::egui_wgpu::WgpuConfiguration {
    use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, wgpu};
    let mut options = WgpuConfiguration::default();
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_setup {
        let base = setup.device_descriptor.clone();
        setup.device_descriptor = std::sync::Arc::new(move |adapter| {
            let mut descriptor = base(adapter);
            descriptor.required_features |= adapter.features() & wgpu::Features::POLYGON_MODE_LINE;
            let (limits, allowed) = (&mut descriptor.required_limits, adapter.limits());
            limits.max_buffer_size = allowed.max_buffer_size;
            limits.max_texture_dimension_2d = allowed.max_texture_dimension_2d;
            descriptor
        });
    }
    options
}

fn run(document: Option<model::Document>, started: Instant) -> eframe::Result {
    // Only screenshots say how long the first frame took.
    #[cfg(not(feature = "screenshot"))]
    let _ = started;
    let options = eframe::NativeOptions {
        viewport: titlebar::window(
            ViewportBuilder::default()
                .with_title(app::window_title(document.as_ref(), false))
                .with_inner_size([1400.0, 820.0])
                .with_app_id(APP_ID)
                .with_icon(window_icon()),
        ),
        wgpu_options: wgpu_options(),
        ..Default::default()
    };
    eframe::run_native(
        NAME,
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
                    let files: Vec<_> = std::env::split_paths(&scene).collect();
                    app.show_scene(&files, &cc.egui_ctx);
                }
                if let Ok(drawing) = std::env::var("MESHROOM_MESH") {
                    app.set_mesh_drawing(&drawing);
                }
                if let Ok(size) = std::env::var("MESHROOM_POINT_SIZE") {
                    app.set_point_size(size.parse().unwrap_or(1.0));
                }
                if flag("MESHROOM_ADDING") {
                    app.show_adding();
                }
                if flag("MESHROOM_ARRANGE") {
                    app.arrange();
                }
                if flag("MESHROOM_LOG") {
                    app.show_log();
                }
                if flag("MESHROOM_STATISTICS") {
                    app.show_statistics();
                }
                if flag("MESHROOM_COMMAND") {
                    app.show_tab(app::Tab::Command);
                }
                if flag("MESHROOM_DOCS") {
                    app.show_tab(app::Tab::Docs);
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

#[cfg(test)]
mod tests {
    /// The icon `build.rs` puts in the Windows executable can be read for the
    /// window, as `window_icon` reads it there.
    #[test]
    fn the_windows_icon_is_readable() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("bundle/windows/Meshroom.ico");
        let Ok(bytes) = std::fs::read(path) else {
            return;
        };
        let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Ico).unwrap();
        assert!(image.width() >= 32 && image.width() == image.height());
    }
}
