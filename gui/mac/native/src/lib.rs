//! What the window library leaves out: file windows, files opened from the
//! Finder, and showing files in other apps. Only public AppKit calls.
//!
//! This is the one place in Guion where unsafe code is allowed.
#![cfg(target_os = "macos")]
use block2::RcBlock;
use objc2::ffi::class_addMethod;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{class, msg_send, sel, MainThreadMarker};
use objc2_app_kit::{
    NSApplication, NSModalResponse, NSModalResponseOK, NSOpenPanel, NSSavePanel, NSWorkspace, NSWorkspaceOpenConfiguration,
};
use objc2_foundation::{ns_string, NSArray, NSString, NSURL};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

type Wake = Box<dyn Fn() + Send>;

static WAKE: Mutex<Option<Wake>> = Mutex::new(None);
static PICKED: Mutex<Option<Option<PathBuf>>> = Mutex::new(None);
static OPENED: Mutex<Vec<PathBuf>> = Mutex::new(vec![]);

fn wake() {
    if let Ok(Some(w)) = WAKE.lock().as_deref() {
        w();
    }
}

/// What the file window closed with: a file, or None if it was cancelled.
pub fn picked() -> Option<Option<PathBuf>> {
    PICKED.lock().ok()?.take()
}

/// Files the Finder asked for since the last call.
pub fn opened() -> Vec<PathBuf> {
    OPENED.lock().map(|mut o| std::mem::take(&mut *o)).unwrap_or_default()
}

/// Runs in the App Store's sandbox, where only files the user picked can be used.
pub fn sandboxed() -> bool {
    std::env::var_os("APP_SANDBOX_CONTAINER_ID").is_some()
}

unsafe extern "C-unwind" fn open_urls(_: &AnyObject, _: Sel, _: &AnyObject, urls: &NSArray<NSURL>) {
    if let Ok(mut o) = OPENED.lock() {
        o.extend(urls.iter().filter_map(|u| u.to_file_path()));
    }
    wake();
}

/// Call `w` when there is something in `picked` or `opened`. Goes after the
/// event loop is built: winit does not pass on files from the Finder and
/// insists on its own delegate, so the missing method is added to that.
pub fn listen(w: impl Fn() + Send + 'static) {
    if let Ok(mut to) = WAKE.lock() {
        *to = Some(Box::new(w));
    }
    let Some(app) = MainThreadMarker::new().map(NSApplication::sharedApplication) else { return };
    let Some(delegate) = app.delegate() else { return };
    let object: &AnyObject = delegate.as_ref();
    let class: *const AnyClass = object.class();
    let f: unsafe extern "C-unwind" fn(&AnyObject, Sel, &AnyObject, &NSArray<NSURL>) = open_urls;
    // SAFETY: the signature is the one of application:openURLs:, as described
    // by the type string, and a method that is already there is left alone.
    unsafe {
        let f: Imp = std::mem::transmute(f);
        class_addMethod(class.cast_mut(), sel!(application:openURLs:), f, c"v@:@@".as_ptr());
    }
    // AppKit notes what a delegate can do when it is set
    app.setDelegate(None);
    app.setDelegate(Some(&delegate));
}

fn sheet(panel: Retained<NSSavePanel>, folder: Option<&Path>) -> bool {
    let window = MainThreadMarker::new().map(NSApplication::sharedApplication).and_then(|a| a.mainWindow().or_else(|| a.windows().firstObject()));
    if let Some(u) = folder.and_then(NSURL::from_directory_path) {
        panel.setDirectoryURL(Some(&u));
    }
    let p = panel.clone();
    let done = RcBlock::new(move |r: NSModalResponse| {
        let file = (r == NSModalResponseOK).then(|| p.URL()).flatten().and_then(|u| u.to_file_path());
        if let Ok(mut to) = PICKED.lock() {
            *to = Some(file);
        }
        wake();
    });
    match window {
        Some(w) => panel.beginSheetModalForWindow_completionHandler(&w, &done),
        None => panel.beginWithCompletionHandler(&done),
    }
    true
}

/// Ask for a file to open. False if there is no way to ask.
pub fn open(folder: Option<&Path>) -> bool {
    let Some(m) = MainThreadMarker::new() else { return false };
    sheet(Retained::into_super(NSOpenPanel::openPanel(m)), folder)
}

/// Ask where to save, with one of `types` as the suffix.
pub fn save(folder: Option<&Path>, name: &str, types: &[&str]) -> bool {
    let Some(m) = MainThreadMarker::new() else { return false };
    let panel = NSSavePanel::savePanel(m);
    let types: Vec<_> = types.iter().map(|t| NSString::from_str(t)).collect();
    #[allow(deprecated)] // its successor needs another library
    panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&types)));
    panel.setExtensionHidden(false);
    panel.setNameFieldStringValue(&NSString::from_str(name));
    sheet(panel, folder)
}

/// Pass an edit command to the text field in use, as the stock menu does.
pub fn edit(key: &str) {
    let action = match key {
        "x" => sel!(cut:),
        "c" => sel!(copy:),
        "v" => sel!(paste:),
        "a" => sel!(selectAll:),
        "z" => sel!(undo:),
        "Z" => sel!(redo:),
        _ => return,
    };
    if let Some(m) = MainThreadMarker::new() {
        // SAFETY: these standard actions accept any sender, or none
        unsafe { NSApplication::sharedApplication(m).sendAction_to_from(action, None, None) };
    }
}

/// Open a file in its usual app, or in the text editor.
pub fn show(file: &Path, as_text: bool) -> bool {
    let (Some(url), space) = (NSURL::from_file_path(file), NSWorkspace::sharedWorkspace()) else { return false };
    if !as_text {
        return space.openURL(&url);
    }
    // SAFETY: UTType is part of AppKit since macOS 11, and the app for a type
    // can be asked for since 12, the oldest version Guion runs on
    let editor: Option<Retained<NSURL>> = unsafe {
        let text: Option<Retained<AnyObject>> =
            msg_send![class!(UTType), typeWithFilenameExtension: ns_string!("txt")];
        text.and_then(|t| msg_send![&*space, URLForApplicationToOpenContentType: &*t])
    };
    let Some(editor) = editor else { return space.openURL(&url) };
    let how = NSWorkspaceOpenConfiguration::configuration();
    space.openURLs_withApplicationAtURL_configuration_completionHandler(&NSArray::from_retained_slice(&[url]), &editor, &how, None);
    true
}
