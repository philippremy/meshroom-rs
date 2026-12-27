//! macOS: the window's title bar and the toolbar as one. The interface is
//! drawn behind a transparent title bar, and an empty native toolbar gives
//! that its height and centres the window's buttons in it. Elsewhere the title
//! bar is the system's, and nothing of this does anything.

use eframe::egui::{Context, Id, Rect, Sense, Ui, ViewportBuilder, ViewportCommand};

/// What the title bar takes of the interface's top, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Titlebar {
    /// Its height: 0 without one over the interface, as in full screen.
    pub height: f32,
    /// How far the window's buttons reach from the left, with a gap.
    pub buttons: f32,
}

/// Whether the toolbar is where the title bar would be.
pub const UNIFIED: bool = cfg!(target_os = "macos");

/// The window, drawn into behind its title bar.
pub fn window(builder: ViewportBuilder) -> ViewportBuilder {
    if !UNIFIED {
        return builder;
    }
    // The title is still set, for the Window menu and Mission Control.
    builder
        .with_fullsize_content_view(true)
        .with_titlebar_shown(false)
        .with_title_shown(false)
}

impl Titlebar {
    /// Of this window, now. macOS changes it in full screen, and its measures
    /// differ between versions.
    pub fn of(frame: &eframe::Frame, ctx: &Context) -> Self {
        #[cfg(target_os = "macos")]
        if let Some((height, buttons)) = native::measure(frame) {
            let zoom = ctx.zoom_factor();
            return Self {
                height: height / zoom,
                buttons: (buttons + 12.0) / zoom,
            };
        }
        let _ = (frame, ctx);
        Self::default()
    }

    /// Makes `rect` move the window, and zoom it with a double click, where
    /// nothing added to `ui` later is.
    pub fn handle(&self, ui: &Ui, rect: Rect, id: &str) {
        if self.height == 0.0 {
            return;
        }
        let response = ui.interact(rect, Id::unique(id), Sense::click_and_drag());
        if response.double_clicked() {
            let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        } else if response.drag_started_by(eframe::egui::PointerButton::Primary) {
            ui.send_viewport_cmd(ViewportCommand::StartDrag);
        }
    }
}

#[cfg(target_os = "macos")]
mod native {
    use eframe::egui_wgpu::wgpu::rwh::{HasWindowHandle, RawWindowHandle};
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSToolbar, NSView, NSWindowButton, NSWindowStyleMask, NSWindowToolbarStyle,
    };

    /// The title bar's height and the right end of the window's buttons.
    pub fn measure(frame: &eframe::Frame) -> Option<(f32, f32)> {
        let main = MainThreadMarker::new()?;
        let RawWindowHandle::AppKit(handle) = frame.window_handle().ok()?.as_raw() else {
            return None;
        };
        // SAFETY: the handle is of the window's view, which lives as long as
        // the frame, and this is the main thread.
        let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
        let window = view.window()?;
        // In full screen a toolbar would cover the interface.
        if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
            if window.toolbar().is_some() {
                window.setToolbar(None);
            }
            return None;
        }
        if window.toolbar().is_none() {
            window.setToolbarStyle(NSWindowToolbarStyle::Unified);
            window.setToolbar(Some(&NSToolbar::new(main)));
        }
        let button = window.standardWindowButton(NSWindowButton::ZoomButton)?;
        let place = button.convertRect_toView(button.bounds(), None);
        // The buttons are in the middle. `contentLayoutRect` leaves out more
        // than the bar on macOS 27.
        let middle = place.origin.y + place.size.height / 2.0;
        let height = 2.0 * (window.frame().size.height - middle);
        Some((height as f32, (place.origin.x + place.size.width) as f32))
    }
}
