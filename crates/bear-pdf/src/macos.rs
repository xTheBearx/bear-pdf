//! Receives the files that Finder asks the running program to open.

// AppKit sends them to the application's delegate, which winit owns. Only the one
// missing method is added to it; nothing of winit's is replaced.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, ffi, sel};
use objc2_app_kit::NSApplication;
use objc2_foundation::{NSArray, NSURL};

static WAITING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static WINDOW: OnceLock<egui::Context> = OnceLock::new();

/// Tells where to ask for a repaint when files arrive.
pub fn ready(ctx: &egui::Context) {
    let _ = WINDOW.set(ctx.clone());
}

/// The files that have arrived since the last call.
pub fn take() -> Vec<PathBuf> {
    WAITING
        .lock()
        .map(|mut w| std::mem::take(&mut *w))
        .unwrap_or_default()
}

type OpenUrls = extern "C-unwind" fn(&AnyObject, Sel, &NSApplication, &NSArray<NSURL>);

extern "C-unwind" fn open_urls(_: &AnyObject, _: Sel, _: &NSApplication, urls: &NSArray<NSURL>) {
    let paths = (0..urls.count())
        .filter_map(|i| urls.objectAtIndex(i).path())
        .map(|path| PathBuf::from(path.to_string()));
    if let Ok(mut waiting) = WAITING.lock() {
        waiting.extend(paths);
    }
    if let Some(ctx) = WINDOW.get() {
        ctx.request_repaint();
    }
}

/// Call after making the event loop, before the files of a first launch arrive.
pub fn listen() -> Result<(), &'static str> {
    let main = MainThreadMarker::new().ok_or("The program must start on the main thread")?;
    let app = NSApplication::sharedApplication(main);
    let delegate = app.delegate().ok_or("There is no application delegate")?;
    let object: &AnyObject = (*delegate).as_ref();
    add_handler(object.class(), sel!(application:openURLs:))
}

fn add_handler(class: &AnyClass, selector: Sel) -> Result<(), &'static str> {
    if class.instance_method(selector).is_some() {
        return Err("The application delegate already opens files");
    }
    // SAFETY: AppKit's application:openURLs: returns nothing and passes the receiver,
    // selector, application and NSArray<NSURL> (v@:@@), which is what `open_urls` takes.
    // An IMP erases these types. The function uses no fields of the delegate.
    let added = unsafe {
        let method = std::mem::transmute::<OpenUrls, Imp>(open_urls);
        ffi::class_addMethod(
            std::ptr::from_ref(class).cast_mut(),
            selector,
            method,
            c"v@:@@".as_ptr(),
        )
    };
    if added.as_bool() {
        Ok(())
    } else {
        Err("Could not register for opening files")
    }
}
