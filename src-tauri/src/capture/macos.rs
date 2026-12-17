//! The game's picture on macOS, with ScreenCaptureKit (macOS 13 and later).
//!
//! * The windows to choose from come from the window server's list (CGWindowList). macOS gives
//!   the titles of other programs' windows only with the Screen Recording permission: without
//!   it the list has the windows on the screen under their programs' names.
//! * The chosen window's picture comes from an SCStream with a filter for that window, which
//!   gives it even while other windows cover it, at the rate the game draws; the whole screen
//!   from a filter for the main display. The stream starts only with the Screen Recording
//!   permission (access.rs asks for it).
//! * Which window is in front is read from the same list, which is in front-to-back order.
//!   Bringing a window forward makes its program the active one: macOS gives no public way to
//!   raise one window of another program, so a game with several windows shows the one it had
//!   in front.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, AnyThread, DefinedClass};
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
use objc2_core_foundation::{CFDictionary, CFString, CGRect};
use objc2_core_graphics::{
    kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowIsOnscreen, kCGWindowLayer, kCGWindowName, kCGWindowNumber, kCGWindowOwnerName, kCGWindowOwnerPID,
    CGMainDisplayID, CGPreflightScreenCaptureAccess, CGRectMakeWithDictionaryRepresentation, CGRequestScreenCaptureAccess, CGWindowListCopyWindowInfo,
    CGWindowListOption,
};
use objc2_core_media::{CMSampleBuffer, CMTime, CMTimeFlags};
use objc2_core_video::{
    CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress,
};
use objc2_foundation::{NSArray, NSDictionary, NSError, NSNumber, NSString};
use objc2_screen_capture_kit::{
    SCContentFilter, SCShareableContent, SCStream, SCStreamConfiguration, SCStreamDelegate, SCStreamOutput, SCStreamOutputType, SCWindow,
};

use super::{OnFrame, Target, WindowInfo};

/// Whether macOS lets this app see other programs' windows (Privacy & Security, Screen &
/// System Audio Recording).
pub fn screen_recording_allowed() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// Has macOS ask the person once and put PSP-Controller in the list of that pane; the answer
/// counts after the app is started again.
pub fn ask_for_screen_recording() {
    CGRequestScreenCaptureAccess();
}

/// A window as the window server lists it.
struct Listed {
    id: u32,
    pid: u32,
    title: String,
    owner: String,
    width: u32,
    height: u32,
    on_screen: bool,
}

/// A key of the window list's dictionaries, as the string Foundation takes.
fn key(name: &'static CFString) -> &'static NSString {
    // SAFETY: a CFString is an NSString (the two are the same object).
    unsafe { &*(name as *const CFString).cast::<NSString>() }
}

/// The ordinary windows (layer 0, not see-through, not tiny) among those `option` asks for,
/// front to back.
fn listed(option: CGWindowListOption, relative_to: u32) -> Vec<Listed> {
    let Some(array) = CGWindowListCopyWindowInfo(option, relative_to) else { return Vec::new() };
    // SAFETY: the list is a CFArray of CFDictionary with CFString keys, which are the same
    // objects as Foundation's NSArray, NSDictionary and NSString; the keys are constants of
    // CoreGraphics.
    let array: &NSArray<NSDictionary<NSString, AnyObject>> = unsafe { &*(&*array as *const objc2_core_foundation::CFArray).cast() };
    let (number, layer, pid, name, owner, bounds, alpha, on_screen) = unsafe {
        (key(kCGWindowNumber), key(kCGWindowLayer), key(kCGWindowOwnerPID), key(kCGWindowName), key(kCGWindowOwnerName), key(kCGWindowBounds), key(kCGWindowAlpha), key(kCGWindowIsOnscreen))
    };
    let mut windows = Vec::new();
    for window in array.iter() {
        let integer = |key: &NSString| window.objectForKey(key).and_then(|value| value.downcast::<NSNumber>().ok()).map(|n| n.as_i64());
        let text = |key: &NSString| window.objectForKey(key).and_then(|value| value.downcast::<NSString>().ok()).map(|s| s.to_string()).unwrap_or_default();
        let (Some(id), Some(0), Some(pid)) = (integer(number), integer(layer), integer(pid)) else { continue };
        let shown = window.objectForKey(alpha).and_then(|value| value.downcast::<NSNumber>().ok()).is_none_or(|n| n.as_f64() > 0.0);
        let mut rect = CGRect::default();
        let Some(dictionary) = window.objectForKey(bounds) else { continue };
        // SAFETY: the bounds are a CFDictionary made by CGRectCreateDictionaryRepresentation;
        // `rect` is a place for the rectangle.
        if !unsafe { CGRectMakeWithDictionaryRepresentation(Some(&*Retained::as_ptr(&dictionary).cast::<CFDictionary>()), &mut rect) } {
            continue;
        }
        let (width, height) = (rect.size.width.max(0.0) as u32, rect.size.height.max(0.0) as u32);
        if !shown || width < 100 || height < 60 {
            continue;
        }
        windows.push(Listed { id: id as u32, pid: pid as u32, title: text(name), owner: text(owner), width, height, on_screen: integer(on_screen).is_some_and(|v| v != 0) });
    }
    windows
}

/// The program's file name and the name of what it is in: for a program inside an app
/// ("/Applications/Starfall.app/Contents/MacOS/Starfall") the app's name, else its folder's.
fn program_of(pid: u32, owner: &str) -> (String, String) {
    let mut buffer = [0u8; 4096];
    // SAFETY: writes at most the buffer's size.
    let length = unsafe { libc::proc_pidpath(pid as i32, buffer.as_mut_ptr().cast::<c_void>(), buffer.len() as u32) };
    if length <= 0 {
        return (owner.to_string(), String::new());
    }
    program_from_path(&String::from_utf8_lossy(&buffer[..length as usize]))
}

fn program_from_path(path: &str) -> (String, String) {
    let mut names = path.rsplit('/').filter(|part| !part.is_empty());
    let program = names.next().unwrap_or("").to_string();
    let app = path.split('/').find(|part| part.ends_with(".app")).map(|part| part.trim_end_matches(".app").to_string());
    (program, app.unwrap_or_else(|| names.next().unwrap_or("").to_string()))
}

pub fn list_windows() -> Vec<WindowInfo> {
    let me = std::process::id();
    // With the permission every window has its title, so those on other desktops (a game in
    // full screen is on one of its own) can be told from programs' hidden ones. Without it
    // only what is on the screen is sure to be a window a person sees.
    let allowed = screen_recording_allowed();
    let option = if allowed { CGWindowListOption::OptionAll } else { CGWindowListOption::OptionOnScreenOnly } | CGWindowListOption::ExcludeDesktopElements;
    listed(option, kCGNullWindowID)
        .into_iter()
        .filter(|w| w.pid != me && (!allowed || !w.title.trim().is_empty()))
        .map(|w| {
            let (program, folder) = program_of(w.pid, &w.owner);
            let title = if w.title.trim().is_empty() { w.owner.clone() } else { w.title };
            // Not on the screen: minimized, or on another desktop.
            WindowInfo { id: w.id as u64, title, program, folder, pid: w.pid, width: w.width, height: w.height, minimized: !w.on_screen }
        })
        .collect()
}

pub fn window_exists(id: u64) -> bool {
    CGWindowListCopyWindowInfo(CGWindowListOption::OptionIncludingWindow, id as u32).is_some_and(|array| array.count() > 0)
}

/// Whether the window is the frontmost ordinary one on the screen.
pub fn is_foreground(id: u64) -> bool {
    listed(CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements, kCGNullWindowID).first().is_some_and(|front| front.id as u64 == id)
}

/// Makes the window's program the active one.
pub fn bring_to_front(id: u64) {
    let Some(pid) = listed(CGWindowListOption::OptionIncludingWindow, id as u32).first().map(|w| w.pid) else { return };
    if let Some(program) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32) {
        program.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}

/// What can be captured, as ScreenCaptureKit lists it.
pub(crate) struct Shareable(pub Retained<SCShareableContent>);

// SAFETY: the list is only read, and ScreenCaptureKit hands it over on a queue of its own.
unsafe impl Send for Shareable {}

/// An error of ScreenCaptureKit's in words; -3801 is its "the person has not allowed this".
pub(crate) fn error_text(error: *mut NSError) -> String {
    // SAFETY: null, or the error handed to a completion handler, valid during the call.
    match unsafe { error.as_ref() } {
        Some(error) if error.code() == -3801 => {
            "macOS has not allowed PSP-Controller to see the screen: switch it on in System Settings, under Privacy & Security, Screen & System Audio Recording, then start PSP-Controller again.".into()
        }
        Some(error) => format!("macOS said: {} ({})", error.localizedDescription(), error.code()),
        None => "macOS gave no reason.".into(),
    }
}

/// Asks ScreenCaptureKit for the windows, displays and programs it can capture, and waits for
/// the answer.
pub(crate) fn shareable() -> Result<Shareable, String> {
    let (answer, answered) = mpsc::channel();
    let handler = RcBlock::new(move |content: *mut SCShareableContent, error: *mut NSError| {
        // SAFETY: null, or the list, valid during the call and kept past it by retaining it.
        let result = match unsafe { Retained::retain(content) } {
            Some(content) => Ok(Shareable(content)),
            None => Err(error_text(error)),
        };
        let _ = answer.send(result);
    });
    // SAFETY: the handler is a block of the signature the method takes.
    unsafe { SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false, false, &handler) };
    answered.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| Err("macOS did not say what can be captured.".into()))
}

/// Waits for a stream's start or stop to be answered.
pub(crate) fn wait_for(what: &str, ask: impl FnOnce(&block2::DynBlock<dyn Fn(*mut NSError)>)) -> Result<(), String> {
    let (answer, answered) = mpsc::channel();
    let handler = RcBlock::new(move |error: *mut NSError| {
        let _ = answer.send(if error.is_null() { Ok(()) } else { Err(error_text(error)) });
    });
    ask(&handler);
    answered.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| Err(format!("macOS did not answer ({what}).")))
}

/// What the stream's object holds: where the pictures go, and why the stream stopped.
struct Ivars {
    on_frame: Mutex<OnFrame>,
    error: Arc<Mutex<Option<String>>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and `Output` does not implement Drop.
    #[unsafe(super(NSObject))]
    #[ivars = Ivars]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn stream_did_output(&self, _stream: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            if kind == SCStreamOutputType::Screen {
                self.picture(sample);
            }
        }
    }

    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        fn stream_did_stop(&self, _stream: &SCStream, error: &NSError) {
            let why = error_text(std::ptr::from_ref(error).cast_mut());
            *self.ivars().error.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("The picture stopped. {why}"));
        }
    }
);

impl Output {
    fn new(on_frame: OnFrame, error: Arc<Mutex<Option<String>>>) -> Retained<Output> {
        let this = Output::alloc().set_ivars(Ivars { on_frame: Mutex::new(on_frame), error });
        // SAFETY: NSObject's init, on a new object whose instance variables are set.
        unsafe { msg_send![super(this), init] }
    }

    /// Hands a picture on. A sample without one only says that nothing was drawn.
    fn picture(&self, sample: &CMSampleBuffer) {
        // SAFETY: the sample is valid during the call; its picture is read between locking
        // and unlocking it, for as many rows and bytes a row as it says it has.
        unsafe {
            let Some(image) = sample.image_buffer() else { return };
            if CVPixelBufferLockBaseAddress(&image, CVPixelBufferLockFlags::ReadOnly) != 0 {
                return;
            }
            let at = CVPixelBufferGetBaseAddress(&image);
            let (width, height, row) = (CVPixelBufferGetWidth(&image), CVPixelBufferGetHeight(&image), CVPixelBufferGetBytesPerRow(&image) / 4);
            if !at.is_null() && width > 0 && height > 0 && row >= width {
                // Blue, green, red, unused: on these computers the same as 0x00RRGGBB.
                let pixels = std::slice::from_raw_parts(at.cast::<u32>(), row * (height - 1) + width);
                let mut on_frame = self.ivars().on_frame.lock().unwrap_or_else(|e| e.into_inner());
                (*on_frame)(pixels, width, height, row);
            }
            CVPixelBufferUnlockBaseAddress(&image, CVPixelBufferLockFlags::ReadOnly);
        }
    }
}

/// The settings of a stream of pictures `width` by `height` pixels, at most `max_fps` a second.
fn settings(width: usize, height: usize, max_fps: u32) -> Retained<SCStreamConfiguration> {
    // SAFETY: plain setters on a new object.
    unsafe {
        let config = SCStreamConfiguration::new();
        config.setWidth(width.max(2));
        config.setHeight(height.max(2));
        config.setMinimumFrameInterval(CMTime { value: 1, timescale: max_fps.clamp(1, 240) as i32, flags: CMTimeFlags::Valid, epoch: 0 });
        // 'BGRA'.
        config.setPixelFormat(u32::from_be_bytes(*b"BGRA"));
        config.setShowsCursor(false);
        config.setQueueDepth(3);
        config
    }
}

/// The size to capture a window at: its own, in the screen's points. The PSP's picture is far
/// smaller, so the sharper pixels of a Retina screen would only be thrown away.
fn size_of(window: &SCWindow) -> (usize, usize) {
    // SAFETY: plain getter.
    let frame = unsafe { window.frame() };
    (frame.size.width.max(2.0) as usize, frame.size.height.max(2.0) as usize)
}

pub struct Session {
    stream: Retained<SCStream>,
    _output: Retained<Output>,
    _queue: DispatchRetained<DispatchQueue>,
    error: Arc<Mutex<Option<String>>>,
    stop: Arc<AtomicBool>,
    watcher: Option<JoinHandle<()>>,
}

// SAFETY: a stream may be used from any thread (its answers come on queues of its own), and
// the output object's state is behind locks.
unsafe impl Send for Session {}

/// What the watcher keeps of the stream to change its size with.
struct Resize(Retained<SCStream>);

// SAFETY: as for `Session`.
unsafe impl Send for Resize {}

impl Session {
    pub fn start(target: Target, max_fps: u32, on_frame: OnFrame) -> Result<Session, String> {
        let content = shareable()?.0;
        let error = Arc::new(Mutex::new(None));
        let output = Output::new(on_frame, error.clone());
        // SAFETY: ScreenCaptureKit's calls as its documentation gives them, on objects made
        // here or taken from its own list.
        let (stream, queue, size) = unsafe {
            let (filter, size) = match target {
                Target::Window(id) => {
                    let windows = content.windows();
                    let window = windows.iter().find(|w| w.windowID() as u64 == id).ok_or("The game's window is not there any more.")?;
                    (SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &window), size_of(&window))
                }
                Target::Screen => {
                    let displays = content.displays();
                    let main = CGMainDisplayID();
                    let display = displays.iter().find(|d| d.displayID() == main).or_else(|| displays.iter().next()).ok_or("macOS lists no screen to capture.")?;
                    let none = NSArray::<SCWindow>::new();
                    (SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), &display, &none), (display.width().max(2) as usize, display.height().max(2) as usize))
                }
            };
            let config = settings(size.0, size.1, max_fps);
            let delegate: &ProtocolObject<dyn SCStreamDelegate> = ProtocolObject::from_ref(&*output);
            let stream = SCStream::initWithFilter_configuration_delegate(SCStream::alloc(), &filter, &config, Some(delegate));
            let queue = DispatchQueue::new("PSP-Controller picture", DispatchQueueAttr::SERIAL);
            let receiver: &ProtocolObject<dyn SCStreamOutput> = ProtocolObject::from_ref(&*output);
            stream.addStreamOutput_type_sampleHandlerQueue_error(receiver, SCStreamOutputType::Screen, Some(&queue)).map_err(|e| error_text(Retained::as_ptr(&e).cast_mut()))?;
            wait_for("starting the picture", |handler| stream.startCaptureWithCompletionHandler(Some(handler)))?;
            (stream, queue, size)
        };

        // A window that goes away ends the capture with its reason; one that changes its size
        // has the stream's size follow, so the picture keeps the window's shape.
        let stop = Arc::new(AtomicBool::new(false));
        let watcher = match target {
            Target::Screen => None,
            Target::Window(id) => {
                let (stop, error, resize) = (stop.clone(), error.clone(), Resize(stream.clone()));
                let watch = move || {
                    let resize = resize;
                    let mut size = size;
                    while !stop.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(500));
                        let Some(window) = listed(CGWindowListOption::OptionIncludingWindow, id as u32).into_iter().next() else {
                            if !window_exists(id) {
                                *error.lock().unwrap_or_else(|e| e.into_inner()) = Some("The game's window is not there any more.".into());
                                return;
                            }
                            continue;
                        };
                        let now = (window.width as usize, window.height as usize);
                        if now != size {
                            size = now;
                            // SAFETY: new settings for the running stream; no answer is waited for.
                            unsafe { resize.0.updateConfiguration_completionHandler(&settings(now.0, now.1, max_fps), None) };
                        }
                    }
                };
                Some(std::thread::Builder::new().name("mac capture".into()).spawn(watch).map_err(|e| format!("The capture's thread could not be started: {e}"))?)
            }
        };
        Ok(Session { stream, _output: output, _queue: queue, error, stop, watcher })
    }

    /// Why the capture stopped by itself, if it did.
    pub fn error(&self) -> Option<String> {
        self.error.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(watcher) = self.watcher.take() {
            let _ = watcher.join();
        }
        // SAFETY: stops the stream this started; waited for, so no picture comes after this.
        let _ = wait_for("stopping the picture", |handler| unsafe { self.stream.stopCaptureWithCompletionHandler(Some(handler)) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_named_by_its_file_and_its_app() {
        assert_eq!(program_from_path("/Applications/Starfall Tactics.app/Contents/MacOS/Starfall"), ("Starfall".to_string(), "Starfall Tactics".to_string()));
        assert_eq!(program_from_path("/usr/local/bin/mgba"), ("mgba".to_string(), "bin".to_string()));
        assert_eq!(program_from_path(""), (String::new(), String::new()));
    }
}
