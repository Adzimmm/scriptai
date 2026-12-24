//! Where the pointer is while files are dragged in from Finder: macOS tells the window nothing about it then.

#[cfg(any(target_os = "macos", test))]
use egui::pos2;
use egui::{Context, Pos2};

/// The pointer in the window, in points.
#[cfg(target_os = "macos")]
pub fn now(ctx: &Context) -> Option<Pos2> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSEvent, NSScreen};
    let window = ctx.input(|i| i.viewport().inner_rect)?;
    let first = NSScreen::screens(MainThreadMarker::new()?).firstObject()?;
    let q = NSEvent::mouseLocation();
    Some(in_window((q.x, q.y), first.frame().size.height, window.min, ctx.zoom_factor()))
}

#[cfg(not(target_os = "macos"))]
pub fn now(ctx: &Context) -> Option<Pos2> {
    ctx.input(|i| i.pointer.latest_pos())
}

/// macOS measures up from the bottom of the first screen, egui down from the top of the window.
#[cfg(any(target_os = "macos", test))]
fn in_window(q: (f64, f64), high: f64, window: Pos2, zoom: f32) -> Pos2 {
    pos2(q.0 as f32 / zoom - window.x, (high - q.1) as f32 / zoom - window.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_the_screen_to_the_window() {
        // a window 100 from the left and 40 from the top of a screen 900 high
        assert_eq!(in_window((160.0, 800.0), 900.0, pos2(100.0, 40.0), 1.0), pos2(60.0, 60.0));
        // with the text made larger, egui's points are larger too
        assert_eq!(in_window((160.0, 800.0), 900.0, pos2(50.0, 20.0), 2.0), pos2(30.0, 30.0));
    }
}
