//! On macOS, the window's close, minimise, and zoom buttons centred down the header, rather than
//! near the window's top. The title bar is see-through and the app draws under it; an empty
//! toolbar in the unified style makes the title bar as tall as the header, 52 points, and macOS
//! centres the buttons in it, keeping them there through resizing and full screen.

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
