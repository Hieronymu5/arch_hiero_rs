//! On macOS, the window's close, minimise, and zoom buttons centred down the header, rather than
//! near the window's top. The title bar is see-through and the app draws under it; an empty
//! toolbar in the unified style makes the title bar as tall as the header, 52 points, and macOS
//! centres the buttons in it, keeping them there through resizing.
//!
//! In full screen the buttons are hidden, and macOS moves the toolbar into a window of its own,
//! opaque and always shown under the menu bar, which would cover the header: there the toolbar
//! is hidden (see `follow_fullscreen`).

#[cfg(target_os = "macos")]
pub fn centre_in_header() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSTitlebarSeparatorStyle, NSToolbar, NSWindowToolbarStyle};

    // The app's windows can only be changed on the main thread, where the app starts.
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    for window in NSApplication::sharedApplication(mtm).windows() {
        let toolbar = NSToolbar::new(mtm);
        window.setToolbar(Some(&toolbar));
        window.setToolbarStyle(NSWindowToolbarStyle::Unified);
        // No line under the title bar, across the header.
        window.setTitlebarSeparatorStyle(NSTitlebarSeparatorStyle::None);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn centre_in_header() {}

/// Hides the toolbar `centre_in_header` adds while the window is full screen, so the header
/// shows, and shows it again when the window leaves full screen. Called each frame; it changes
/// the windows only when full screen starts or ends.
#[cfg(target_os = "macos")]
pub fn follow_fullscreen(ctx: &egui::Context) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
    let id = egui::Id::unique("hiero-app.toolbar-hidden");
    if ctx.data(|d| d.get_temp::<bool>(id)) == Some(fullscreen) {
        return;
    }
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    for window in NSApplication::sharedApplication(mtm).windows() {
        if let Some(toolbar) = window.toolbar() {
            toolbar.setVisible(!fullscreen);
        }
    }
    ctx.data_mut(|d| d.insert_temp(id, fullscreen));
}

#[cfg(not(target_os = "macos"))]
pub fn follow_fullscreen(_ctx: &egui::Context) {}
