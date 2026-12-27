//! macOS: the window's title bar and the toolbar as one. The interface is
//! drawn behind a transparent title bar, and an empty native toolbar gives
//! that its height and centres the window's buttons in it. Elsewhere the title
//! bar is the system's, and nothing of this does anything. Also what makes a
//! window one of macOS' utility panels.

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

/// Shows a window that is a utility panel on macOS, with the small title bar,
/// over the others of this program and hidden with them. `show` opens it with
/// this title, or draws it again.
pub fn panel<T>(title: &str, show: impl FnOnce() -> T) -> T {
    #[cfg(target_os = "macos")]
    return native::panel(title, show);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = title;
        show()
    }
}

#[cfg(target_os = "macos")]
mod native {
    use eframe::egui_wgpu::wgpu::rwh::{HasWindowHandle, RawWindowHandle};
    use std::sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    };

    use objc2::{
        ClassType, MainThreadMarker,
        ffi::class_addMethod,
        msg_send,
        runtime::{AnyClass, AnyObject, Imp, NSObjectProtocol, Sel},
        sel,
    };
    use objc2_app_kit::{
        NSApplication, NSFloatingWindowLevel, NSPanel, NSToolbar, NSView, NSWindow, NSWindowButton,
        NSWindowCollectionBehavior, NSWindowStyleMask, NSWindowToolbarStyle,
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

    /// Whether the next window is to be a panel.
    static NEXT_IS_PANEL: AtomicBool = AtomicBool::new(false);

    pub fn panel<T>(title: &str, show: impl FnOnce() -> T) -> T {
        let Some(main) = MainThreadMarker::new() else {
            return show();
        };
        let find = || {
            let windows = NSApplication::sharedApplication(main).windows();
            windows
                .into_iter()
                .find(|w| w.isVisible() && w.title().to_string() == title)
        };
        NEXT_IS_PANEL.store(find().is_none() && replace_alloc(), Ordering::Relaxed);
        let shown = show();
        NEXT_IS_PANEL.store(false, Ordering::Relaxed);
        if let Some(window) = find()
            && window.isKindOfClass(NSPanel::class())
            && !window
                .styleMask()
                .contains(NSWindowStyleMask::UtilityWindow)
        {
            window.setStyleMask(window.styleMask() | NSWindowStyleMask::UtilityWindow);
            window.setLevel(NSFloatingWindowLevel);
            window.setHidesOnDeactivate(true);
            // Also over a main window in full screen.
            window.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenAuxiliary);
        }
        shown
    }

    /// Only panels have the small title bar, and winit 0.30 makes none. Its
    /// class of windows gets an `alloc` of its own, which gives a panel when
    /// one is wanted: so the window is one all its life, as AppKit, which notes
    /// observers by class, needs. Whether that could be done; without it, the
    /// window is an ordinary one.
    fn replace_alloc() -> bool {
        static REPLACED: OnceLock<bool> = OnceLock::new();
        *REPLACED.get_or_init(|| {
            let Some(class) = AnyClass::get(c"WinitWindow") else {
                return false;
            };
            // It adds no variables to `NSWindow`'s, which a panel would lack.
            if class.superclass() != Some(NSWindow::class())
                || class.instance_size() != NSWindow::class().instance_size()
            {
                return false;
            }
            type Alloc = unsafe extern "C-unwind" fn(&AnyClass, Sel) -> *mut AnyObject;
            // SAFETY: `alloc` is a method of this type, of the class itself,
            // which has none of its own. What it gives is a window without
            // variables, as winit takes it to be: its class only says that it
            // can be the key and the main window, and as a panel it can be the
            // key one.
            unsafe {
                let alloc: Imp = std::mem::transmute::<Alloc, Imp>(alloc);
                let class = std::ptr::from_ref(class.metaclass()).cast_mut();
                class_addMethod(class, sel!(alloc), alloc, c"@@:".as_ptr()).as_bool()
            }
        })
    }

    unsafe extern "C-unwind" fn alloc(class: &AnyClass, _: Sel) -> *mut AnyObject {
        // SAFETY: `alloc` takes nothing and gives an object that is the
        // caller's.
        unsafe {
            if NEXT_IS_PANEL.swap(false, Ordering::Relaxed) {
                msg_send![NSPanel::class(), alloc]
            } else {
                msg_send![super(class, NSWindow::class().metaclass()), alloc]
            }
        }
    }
}
