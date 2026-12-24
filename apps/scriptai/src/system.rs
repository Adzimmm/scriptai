//! What the system does for the app: files opened from Finder, showing things in Finder or Explorer, other apps.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

#[cfg(target_os = "macos")]
pub use on_mac::*;
#[cfg(windows)]
pub use on_windows::*;

/// Files waiting to be opened.
pub static OPEN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// To wake the window when a file arrives.
pub static WAKE: OnceLock<eframe::egui::Context> = OnceLock::new();

/// Another ScriptAI window: a program of its own, so nothing is shared.
pub fn new_window(file: Option<&Path>) {
    if let Ok(me) = std::env::current_exe() {
        let _ = Command::new(me).args(file).spawn();
    }
}

#[cfg(target_os = "macos")]
mod on_mac {
    use super::*;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::{MainThreadMarker, sel};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{NSArray, NSURL};

    extern "C-unwind" fn open_urls(_: *mut AnyObject, _: Sel, _: *mut AnyObject, urls: *mut NSArray<NSURL>) {
        // SAFETY: AppKit passes a valid array for the length of the call, or nil.
        if let Some(urls) = unsafe { urls.as_ref() } {
            let paths = urls.iter().filter_map(|u| u.path()).map(|p| PathBuf::from(p.to_string()));
            if let Ok(mut o) = OPEN.lock() {
                o.extend(paths);
            }
        }
        if let Some(c) = WAKE.get() {
            c.request_repaint();
        }
    }

    /// Like `eframe::run_native`, with winit's application delegate taught to take files from Finder.
    pub fn run(name: &str, options: eframe::NativeOptions, make: eframe::AppCreator<'static>) -> eframe::Result {
        use winit::platform::macos::EventLoopBuilderExtMacOS;
        let mut b = winit::event_loop::EventLoop::<eframe::UserEvent>::with_user_event();
        b.with_default_menu(false).with_close_requested_on_terminate(true);
        let event_loop = b.build()?;
        if let Some(mtm) = MainThreadMarker::new() {
            let app = NSApplication::sharedApplication(mtm);
            if let Some(d) = app.delegate() {
                let object: &AnyObject = d.as_ref();
                let class: *const AnyClass = object.class();
                // SAFETY: the signature is that of application:openURLs: (nothing, two objects); the class is alive for
                // ever, and winit's delegate has no such method of its own.
                unsafe {
                    let f: extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, *mut NSArray<NSURL>) = open_urls;
                    let imp: Imp = std::mem::transmute(f);
                    let _ = objc2::ffi::class_addMethod(
                        class.cast_mut(),
                        sel!(application:openURLs:),
                        imp,
                        c"v@:@@".as_ptr(),
                    );
                }
                // AppKit looks at what a delegate can do when it is set
                app.setDelegate(None);
                app.setDelegate(Some(&d));
            }
        }
        let mut app = eframe::create_native(name, options, make, &event_loop);
        event_loop.run_app(&mut app)?;
        Ok(())
    }

    pub fn show_in_finder(p: &Path) {
        let _ = Command::new("/usr/bin/open").arg("-R").arg(p).spawn();
    }

    pub fn open_folder(p: &Path) {
        let _ = std::fs::create_dir_all(p);
        let _ = Command::new("/usr/bin/open").arg(p).spawn();
    }

    /// Start another app by name, with a file when it can take one. False when it is not on this Mac.
    pub fn open_app(name: &str, file: Option<&Path>) -> bool {
        let mut c = Command::new("/usr/bin/open");
        c.arg("-a").arg(name);
        if let Some(f) = file {
            c.arg(f);
        }
        c.output().is_ok_and(|o| o.status.success())
    }
}

#[cfg(windows)]
mod on_windows {
    use super::*;
    use std::os::windows::process::CommandExt;

    pub fn run(name: &str, options: eframe::NativeOptions, make: eframe::AppCreator<'static>) -> eframe::Result {
        eframe::run_native(name, options, make)
    }

    pub fn show_in_finder(p: &Path) {
        // Explorer reads its command line in its own way: the quotes go round the path only
        let _ = Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", p.display())).spawn();
    }

    pub fn open_folder(p: &Path) {
        let _ = std::fs::create_dir_all(p);
        let _ = Command::new("explorer.exe").arg(p).spawn();
    }

    /// The other apps of the family: each in its folder under Programs, or together in AILauncher's.
    pub fn open_app(name: &str, file: Option<&Path>) -> bool {
        let roots = ["LOCALAPPDATA", "PROGRAMFILES"].iter().filter_map(std::env::var_os).map(PathBuf::from);
        let folders = roots.flat_map(|r| {
            let base = if r.ends_with("Local") { r.join("Programs") } else { r };
            [base.join(name), base.join("AILauncher").join(name)]
        });
        let Some(exe) = folders.map(|f| f.join(format!("{name}.exe"))).find(|e| e.is_file()) else { return false };
        Command::new(exe).args(file).spawn().is_ok()
    }
}
