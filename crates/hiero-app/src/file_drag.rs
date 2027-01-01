//! Where the pointer is while files are dragged over the window from outside the app. The window
//! library says which files they are but not where, and the pointer moves without telling the
//! app, so the place is asked for, for the page to see what they're over and dropped on.

/// Moves egui's pointer to where the files in `raw` are, and keeps the window drawing while
/// they're dragged over it.
pub fn follow(ctx: &egui::Context, raw: &mut egui::RawInput) {
    if raw.hovered_files.is_empty() && raw.dropped_files.is_empty() {
        return;
    }
    if let Some(at) = pointer(ctx, raw) {
        raw.events.push(egui::Event::PointerMoved(at));
    }
    ctx.request_repaint();
}

#[cfg(target_os = "macos")]
fn pointer(ctx: &egui::Context, raw: &egui::RawInput) -> Option<egui::Pos2> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    let mtm = MainThreadMarker::new()?;
    // The app's own window has the toolbar `window_buttons` gives it. It isn't the key one
    // while files come from another app.
    let window = NSApplication::sharedApplication(mtm)
        .windows()
        .into_iter()
        .find(|w| w.toolbar().is_some())?;
    let at = window.mouseLocationOutsideOfEventStream();
    // From the window's bottom left, in points; the app fills the window, title bar and all.
    let zoom = ctx.zoom_factor();
    let height = raw
        .screen_rect
        .unwrap_or_else(|| ctx.viewport_rect())
        .height();
    Some(egui::pos2(at.x as f32 / zoom, height - at.y as f32 / zoom))
}

/// Elsewhere, where egui last saw it.
#[cfg(not(target_os = "macos"))]
fn pointer(_: &egui::Context, _: &egui::RawInput) -> Option<egui::Pos2> {
    None
}
