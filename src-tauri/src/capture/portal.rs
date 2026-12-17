//! The picture in a Wayland session, for what is not a window of an X11 program: Wayland shows
//! no program another one's windows, so the person picks a window or a screen in the desktop's
//! own dialog (the ScreenCast portal, org.freedesktop.portal.ScreenCast, asked over D-Bus), and
//! the desktop then sends that picture through PipeWire. What is picked stays picked until
//! another source is chosen in PSP-Controller's window or the app ends, so stopping and
//! starting does not ask again.
//!
//! PSP-Controller cannot know what was picked, whether it is in front, or bring it there.
//!
//! PipeWire's library is opened while the app runs (dl.rs), and its messages (SPA "pods") are
//! written and read here as the few numbers they are: what its headers do with macros.

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CString};
use std::os::fd::IntoRawFd;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

use super::OnFrame;

crate::dl::library!(PipeWire, "libpipewire-0.3.so.0", {
    fn pw_init(*mut c_int, *mut *mut *mut c_char);
    fn pw_thread_loop_new(*const c_char, *const c_void) -> *mut c_void;
    fn pw_thread_loop_start(*mut c_void) -> c_int;
    fn pw_thread_loop_stop(*mut c_void);
    fn pw_thread_loop_destroy(*mut c_void);
    fn pw_thread_loop_lock(*mut c_void);
    fn pw_thread_loop_unlock(*mut c_void);
    fn pw_thread_loop_get_loop(*mut c_void) -> *mut c_void;
    fn pw_context_new(*mut c_void, *mut c_void, usize) -> *mut c_void;
    fn pw_context_destroy(*mut c_void);
    fn pw_context_connect_fd(*mut c_void, c_int, *mut c_void, usize) -> *mut c_void;
    fn pw_core_disconnect(*mut c_void) -> c_int;
    fn pw_properties_new_string(*const c_char) -> *mut c_void;
    fn pw_stream_new(*mut c_void, *const c_char, *mut c_void) -> *mut c_void;
    fn pw_stream_add_listener(*mut c_void, *mut Hook, *const Events, *mut c_void);
    fn pw_stream_connect(*mut c_void, c_int, u32, c_int, *mut *const u64, u32) -> c_int;
    fn pw_stream_update_params(*mut c_void, *mut *const u64, u32) -> c_int;
    fn pw_stream_set_active(*mut c_void, bool) -> c_int;
    fn pw_stream_dequeue_buffer(*mut c_void) -> *mut Buffer;
    fn pw_stream_queue_buffer(*mut c_void, *mut Buffer) -> c_int;
    fn pw_stream_destroy(*mut c_void);
});

fn pipewire() -> Result<&'static PipeWire, String> {
    static LIBRARY: OnceLock<Result<PipeWire, String>> = OnceLock::new();
    LIBRARY
        .get_or_init(|| {
            let library = PipeWire::load()?;
            // SAFETY: PipeWire's own start-up, once, without arguments.
            unsafe { (library.pw_init)(std::ptr::null_mut(), std::ptr::null_mut()) };
            Ok(library)
        })
        .as_ref()
        .map_err(|e| format!("The picture could not be had: PipeWire's library is missing ({e})"))
}

/// struct spa_hook: PipeWire's own notes about a listener; it only has to stay where it is.
#[repr(C)]
struct Hook {
    words: [usize; 6],
}

/// struct pw_stream_events (version 2). The functions not used are left empty.
#[repr(C)]
struct Events {
    version: u32,
    destroy: Option<unsafe extern "C" fn()>,
    state_changed: Option<unsafe extern "C" fn(*mut c_void, c_int, c_int, *const c_char)>,
    control_info: Option<unsafe extern "C" fn()>,
    io_changed: Option<unsafe extern "C" fn()>,
    param_changed: Option<unsafe extern "C" fn(*mut c_void, u32, *const u32)>,
    add_buffer: Option<unsafe extern "C" fn()>,
    remove_buffer: Option<unsafe extern "C" fn()>,
    process: Option<unsafe extern "C" fn(*mut c_void)>,
    drained: Option<unsafe extern "C" fn()>,
    command: Option<unsafe extern "C" fn()>,
    trigger_done: Option<unsafe extern "C" fn()>,
}

static EVENTS: Events = Events {
    version: 2,
    destroy: None,
    state_changed: Some(state_changed),
    control_info: None,
    io_changed: None,
    param_changed: Some(param_changed),
    add_buffer: None,
    remove_buffer: None,
    process: Some(process),
    drained: None,
    command: None,
    trigger_done: None,
};

/// struct pw_buffer, of which only the first field is read.
#[repr(C)]
struct Buffer {
    buffer: *mut SpaBuffer,
}

#[repr(C)]
struct SpaBuffer {
    n_metas: u32,
    n_datas: u32,
    metas: *mut c_void,
    datas: *mut SpaData,
}

#[repr(C)]
struct SpaData {
    kind: u32,
    flags: u32,
    fd: i64,
    mapoffset: u32,
    maxsize: u32,
    data: *mut c_void,
    chunk: *mut SpaChunk,
}

#[repr(C)]
struct SpaChunk {
    offset: u32,
    size: u32,
    stride: i32,
    flags: i32,
}

// The numbers of SPA's types, objects and keys used here (spa/utils/type.h, spa/param/).
const TYPE_ID: u32 = 3;
const TYPE_INT: u32 = 4;
const TYPE_RECTANGLE: u32 = 10;
const TYPE_FRACTION: u32 = 11;
const TYPE_OBJECT: u32 = 15;
const TYPE_CHOICE: u32 = 19;
const OBJECT_FORMAT: u32 = 0x40003;
const OBJECT_PARAM_BUFFERS: u32 = 0x40004;
const PARAM_ENUM_FORMAT: u32 = 3;
const PARAM_FORMAT: u32 = 4;
const PARAM_BUFFERS: u32 = 5;
const FORMAT_MEDIA_TYPE: u32 = 1;
const FORMAT_MEDIA_SUBTYPE: u32 = 2;
const FORMAT_VIDEO_FORMAT: u32 = 0x20001;
const FORMAT_VIDEO_SIZE: u32 = 0x20003;
const FORMAT_VIDEO_FRAMERATE: u32 = 0x20004;
const BUFFERS_DATA_TYPE: u32 = 6;
const MEDIA_TYPE_VIDEO: u32 = 2;
const MEDIA_SUBTYPE_RAW: u32 = 1;
const CHOICE_RANGE: u32 = 1;
const CHOICE_ENUM: u32 = 3;
const VIDEO_RGBX: u32 = 7;
const VIDEO_BGRX: u32 = 8;
const VIDEO_RGBA: u32 = 11;
const VIDEO_BGRA: u32 = 12;
/// Memory this program can read (a pointer or a file to map), never a picture that stays on
/// the graphics card: 1 << SPA_DATA_MemPtr | 1 << SPA_DATA_MemFd.
const DATA_IN_MEMORY: u32 = (1 << 1) | (1 << 2);
const STREAM_ERROR: c_int = -1;
const STREAM_UNCONNECTED: c_int = 0;
const STREAM_STREAMING: c_int = 3;
/// PW_STREAM_FLAG_AUTOCONNECT | PW_STREAM_FLAG_MAP_BUFFERS.
const STREAM_FLAGS: c_int = (1 << 0) | (1 << 2);

/// One property of a pod object: its key and its value (the value's type and its words). A
/// value that does not fill whole 8 bytes is padded, as SPA wants.
fn property(out: &mut Vec<u32>, key: u32, kind: u32, value: &[u32]) {
    out.extend([key, 0, value.len() as u32 * 4, kind]);
    out.extend(value);
    if value.len() % 2 == 1 {
        out.push(0);
    }
}

/// A pod object of `kind` for the parameter `id`, as 8-byte words so that it sits where SPA
/// can read it.
fn object(kind: u32, id: u32, properties: &[u32]) -> Vec<u64> {
    let mut words = vec![(properties.len() as u32 + 2) * 4, TYPE_OBJECT, kind, id];
    words.extend(properties);
    words.chunks(2).map(|pair| pair[0] as u64 | ((*pair.get(1).unwrap_or(&0) as u64) << 32)).collect()
}

/// What PSP-Controller takes: raw video, 32 bits a pixel with red or blue first, any size, at
/// most `fps` pictures a second.
fn wanted_format(fps: u32) -> Vec<u64> {
    let mut p = Vec::new();
    property(&mut p, FORMAT_MEDIA_TYPE, TYPE_ID, &[MEDIA_TYPE_VIDEO]);
    property(&mut p, FORMAT_MEDIA_SUBTYPE, TYPE_ID, &[MEDIA_SUBTYPE_RAW]);
    // A choice: its kind, its flags, the size and type of one value, the preferred value, then
    // the others (for a range: the least and the most).
    property(&mut p, FORMAT_VIDEO_FORMAT, TYPE_CHOICE, &[CHOICE_ENUM, 0, 4, TYPE_ID, VIDEO_BGRX, VIDEO_BGRX, VIDEO_BGRA, VIDEO_RGBX, VIDEO_RGBA]);
    property(&mut p, FORMAT_VIDEO_SIZE, TYPE_CHOICE, &[CHOICE_RANGE, 0, 8, TYPE_RECTANGLE, 1920, 1080, 1, 1, 16384, 16384]);
    property(&mut p, FORMAT_VIDEO_FRAMERATE, TYPE_CHOICE, &[CHOICE_RANGE, 0, 8, TYPE_FRACTION, fps, 1, 0, 1, 1000, 1]);
    object(OBJECT_FORMAT, PARAM_ENUM_FORMAT, &p)
}

fn wanted_buffers() -> Vec<u64> {
    let mut p = Vec::new();
    property(&mut p, BUFFERS_DATA_TYPE, TYPE_INT, &[DATA_IN_MEMORY]);
    object(OBJECT_PARAM_BUFFERS, PARAM_BUFFERS, &p)
}

/// The format and size the two sides agreed on, read from the pod object that says so.
fn agreed_format(words: &[u32]) -> Option<(u32, u32, u32)> {
    if words.len() < 4 || words[1] != TYPE_OBJECT || words[2] != OBJECT_FORMAT {
        return None;
    }
    let end = (2 + words[0] as usize / 4).min(words.len());
    let (mut format, mut size) = (None, None);
    let mut at = 4;
    while at + 4 <= end {
        let (key, length, kind) = (words[at], words[at + 2] as usize, words[at + 3]);
        let value = &words[(at + 4).min(end)..(at + 4 + length.div_ceil(4)).min(end)];
        // A value may still be wrapped as a choice of one: its first value is the one.
        let value = if kind == TYPE_CHOICE && value.len() > 4 { &value[4..] } else { value };
        match key {
            FORMAT_VIDEO_FORMAT => format = value.first().copied(),
            FORMAT_VIDEO_SIZE if value.len() >= 2 => size = Some((value[0], value[1])),
            _ => {}
        }
        at += 4 + length.div_ceil(8) * 2;
    }
    let (width, height) = size?;
    Some((format?, width, height))
}

/// Who takes the pictures right now.
struct Consumer {
    token: u64,
    on_frame: OnFrame,
    every: Duration,
    last: Option<Instant>,
}

/// What the stream's callbacks work with.
struct State {
    library: &'static PipeWire,
    stream: *mut c_void,
    /// The agreed format and size.
    format: Mutex<Option<(u32, u32, u32)>>,
    consumer: Mutex<Option<Consumer>>,
    swapped: Mutex<Vec<u32>>,
    /// Why the stream ended, once it has.
    ended: Mutex<Option<String>>,
}

fn held<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

unsafe extern "C" fn state_changed(data: *mut c_void, old: c_int, state: c_int, error: *const c_char) {
    // SAFETY: `data` is the State this listener was added with, alive until the stream is
    // destroyed; `error` is a C string or null.
    let state_of = unsafe { &*(data as *const State) };
    let ended = match state {
        STREAM_ERROR => {
            let why = if error.is_null() { "an error".into() } else { unsafe { std::ffi::CStr::from_ptr(error) }.to_string_lossy().into_owned() };
            Some(format!("The picture that was picked stopped coming ({why}). Choose it again to pick anew."))
        }
        STREAM_UNCONNECTED if old >= STREAM_STREAMING => Some("What was picked in the desktop's dialog is gone, or its sharing was ended. Choose it again to pick anew.".to_string()),
        _ => None,
    };
    if let Some(ended) = ended {
        held(&state_of.ended).get_or_insert(ended);
    }
}

unsafe extern "C" fn param_changed(data: *mut c_void, id: u32, param: *const u32) {
    if id != PARAM_FORMAT || param.is_null() {
        return;
    }
    // SAFETY: as in `state_changed`; `param` is a pod whose first word is the length of what
    // follows its two-word head.
    let state = unsafe { &*(data as *const State) };
    let words = unsafe { std::slice::from_raw_parts(param, 2 + *param as usize / 4) };
    *held(&state.format) = agreed_format(words);
    // Pictures in memory that can be read here.
    let buffers = wanted_buffers();
    let mut params = [buffers.as_ptr()];
    // SAFETY: called from the stream's own thread, with a pod that lives through the call.
    unsafe { (state.library.pw_stream_update_params)(state.stream, params.as_mut_ptr(), 1) };
}

unsafe extern "C" fn process(data: *mut c_void) {
    // SAFETY: as in `state_changed`.
    let state = unsafe { &*(data as *const State) };
    let library = state.library;
    // The newest picture; older ones that queued up go straight back.
    let mut newest: *mut Buffer = std::ptr::null_mut();
    loop {
        // SAFETY: the stream's own thread asks its stream for the next filled buffer.
        let next = unsafe { (library.pw_stream_dequeue_buffer)(state.stream) };
        if next.is_null() {
            break;
        }
        if !newest.is_null() {
            unsafe { (library.pw_stream_queue_buffer)(state.stream, newest) };
        }
        newest = next;
    }
    if newest.is_null() {
        return;
    }
    // SAFETY: the buffer is this function's until it is queued back below, and what it points
    // at is laid out as PipeWire's headers say.
    unsafe {
        hand_on(state, &*newest);
        (library.pw_stream_queue_buffer)(state.stream, newest);
    }
}

/// Gives the picture in `buffer` to whoever takes pictures now, if it is time for one.
///
/// SAFETY: `buffer` must be a buffer just taken from the stream.
unsafe fn hand_on(state: &State, buffer: &Buffer) {
    let Some((format, width, height)) = *held(&state.format) else { return };
    let mut consumer = held(&state.consumer);
    let Some(consumer) = consumer.as_mut() else { return };
    if consumer.last.is_some_and(|at| at.elapsed() + Duration::from_millis(2) < consumer.every) {
        return;
    }
    let spa = unsafe { &*buffer.buffer };
    if spa.n_datas == 0 || spa.datas.is_null() {
        return;
    }
    let data = unsafe { &*spa.datas };
    if data.data.is_null() || data.chunk.is_null() {
        return;
    }
    let chunk = unsafe { &*data.chunk };
    let (width, height) = (width as usize, height as usize);
    let stride = if chunk.stride > 0 { chunk.stride as usize / 4 } else { width };
    let offset = chunk.offset as usize;
    let room = (data.maxsize as usize).saturating_sub(offset);
    if width == 0 || height == 0 || stride < width || chunk.size == 0 || room < ((height - 1) * stride + width) * 4 {
        return;
    }
    let at = unsafe { data.data.cast::<u8>().add(offset) };
    if at as usize % 4 != 0 {
        return;
    }
    // SAFETY: `room` says the mapped memory holds all of these pixels.
    let pixels = unsafe { std::slice::from_raw_parts(at.cast::<u32>(), (height - 1) * stride + width) };
    consumer.last = Some(Instant::now());
    match format {
        // Blue first in memory is 0x00RRGGBB read as a number.
        VIDEO_BGRX | VIDEO_BGRA => (consumer.on_frame)(pixels, width, height, stride),
        _ => {
            let mut swapped = held(&state.swapped);
            swapped.clear();
            swapped.extend(pixels.iter().map(|&p| ((p & 0xFF) << 16) | (p & 0xFF00) | ((p >> 16) & 0xFF)));
            (consumer.on_frame)(&swapped, width, height, stride);
        }
    }
}

/// What the desktop sends after the pick: the portal's session and the PipeWire stream.
struct Remote {
    library: &'static PipeWire,
    connection: Connection,
    session: String,
    thread_loop: *mut c_void,
    context: *mut c_void,
    core: *mut c_void,
    state: Box<State>,
    _hook: Box<Hook>,
}

// SAFETY: PipeWire's objects are only touched with its thread loop locked, or after it stopped.
unsafe impl Send for Remote {}
unsafe impl Sync for Remote {}
unsafe impl Send for State {}
unsafe impl Sync for State {}

impl Remote {
    fn locked<T>(&self, work: impl FnOnce() -> T) -> T {
        // SAFETY: the loop is this Remote's, alive until it is dropped.
        unsafe { (self.library.pw_thread_loop_lock)(self.thread_loop) };
        let result = work();
        unsafe { (self.library.pw_thread_loop_unlock)(self.thread_loop) };
        result
    }

    fn give_to(&self, consumer: Consumer) {
        *held(&self.state.consumer) = Some(consumer);
        // SAFETY: with the loop locked, as PipeWire asks of calls from another thread.
        self.locked(|| unsafe { (self.library.pw_stream_set_active)(self.state.stream, true) });
    }

    /// Stops handing pictures to `token`; with nobody taking them the desktop is told to stop
    /// sending for now.
    fn take_from(&self, token: u64) {
        let mut consumer = held(&self.state.consumer);
        if consumer.as_ref().is_some_and(|c| c.token == token) {
            *consumer = None;
            drop(consumer);
            self.locked(|| unsafe { (self.library.pw_stream_set_active)(self.state.stream, false) });
        }
    }

    fn ended(&self) -> Option<String> {
        held(&self.state.ended).clone()
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        let library = self.library;
        // SAFETY: the order PipeWire wants: the stream goes with the loop locked, then the
        // loop stops, then what it ran is taken apart.
        unsafe {
            (library.pw_thread_loop_lock)(self.thread_loop);
            (library.pw_stream_destroy)(self.state.stream);
            (library.pw_thread_loop_unlock)(self.thread_loop);
            (library.pw_thread_loop_stop)(self.thread_loop);
            (library.pw_core_disconnect)(self.core);
            (library.pw_context_destroy)(self.context);
            (library.pw_thread_loop_destroy)(self.thread_loop);
        }
        // Ends the sharing, so the desktop's "being shared" mark goes away.
        let _ = self.connection.call_method(Some(PORTAL), self.session.as_str(), Some("org.freedesktop.portal.Session"), "Close", &());
    }
}

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const NOTHING_PICKED: &str = "Nothing was picked in the desktop's dialog. Choose this source again, or press Start playing, to be asked again.";

/// One of the portal's requests: its answer comes later, as a signal on a path that is known
/// beforehand, so the listening starts before the request is made.
struct Asking<'a> {
    connection: &'a Connection,
    sender: String,
    count: u32,
}

impl Asking<'_> {
    fn expect(&mut self) -> Result<(String, MessageIterator), String> {
        self.count += 1;
        let token = format!("pspcontroller{}_{}", std::process::id(), self.count);
        let path = format!("/org/freedesktop/portal/desktop/request/{}/{token}", self.sender);
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.portal.Request")
            .and_then(|b| b.member("Response"))
            .and_then(|b| b.path(path))
            .map_err(|e| e.to_string())?
            .build();
        let answers = MessageIterator::for_match_rule(rule, self.connection, Some(4)).map_err(|e| e.to_string())?;
        Ok((token, answers))
    }

    fn answer(mut answers: MessageIterator) -> Result<HashMap<String, OwnedValue>, String> {
        let message = answers.next().ok_or("The desktop's portal went away.")?.map_err(|e| e.to_string())?;
        let (code, results): (u32, HashMap<String, OwnedValue>) = message.body().deserialize().map_err(|e| e.to_string())?;
        match code {
            0 => Ok(results),
            1 => Err(NOTHING_PICKED.into()),
            _ => Err("The desktop's dialog for picking a window or screen ended with an error.".into()),
        }
    }
}

/// Asks the desktop for a window or screen (its dialog opens and this waits for the person),
/// and starts the stream of what was picked.
fn ask(fps: u32) -> Result<Remote, String> {
    let library = pipewire()?;
    let no_portal = |e: zbus::Error| {
        format!("This desktop has no screen sharing portal (xdg-desktop-portal with a ScreenCast part), the only way to a picture in a Wayland session that is not a window of an X11 program ({e}).")
    };
    let connection = Connection::session().map_err(|e| format!("The desktop's message bus could not be reached: {e}"))?;
    let portal = Proxy::new(&connection, PORTAL, "/org/freedesktop/portal/desktop", "org.freedesktop.portal.ScreenCast").map_err(no_portal)?;
    let sender = connection.unique_name().map(|name| name.as_str().trim_start_matches(':').replace('.', "_")).ok_or("The desktop's message bus gave no name.")?;
    let mut asking = Asking { connection: &connection, sender, count: 0 };
    let kinds: u32 = portal.get_property("AvailableSourceTypes").map_err(no_portal)?;
    let cursors: u32 = portal.get_property("AvailableCursorModes").unwrap_or(0);

    let (token, answers) = asking.expect()?;
    let options: HashMap<&str, Value> = HashMap::from([("handle_token", Value::from(token.as_str())), ("session_handle_token", Value::from("pspcontroller"))]);
    portal.call_method("CreateSession", &(options,)).map_err(no_portal)?;
    let created = Asking::answer(answers)?;
    let session = created.get("session_handle").and_then(|v| v.downcast_ref::<&str>().ok()).ok_or("The desktop's portal gave no session.")?.to_string();
    let session_path = ObjectPath::try_from(session.as_str()).map_err(|e| e.to_string())?;

    let (token, answers) = asking.expect()?;
    // Screens and windows, whichever the desktop offers (1 and 2); one of them; without the
    // mouse pointer in the picture where that can be asked for (1).
    let mut options: HashMap<&str, Value> = HashMap::from([("handle_token", Value::from(token.as_str())), ("types", Value::from(kinds & 3)), ("multiple", Value::from(false))]);
    if cursors & 1 != 0 {
        options.insert("cursor_mode", Value::from(1u32));
    }
    portal.call_method("SelectSources", &(&session_path, options)).map_err(|e| e.to_string())?;
    Asking::answer(answers)?;

    let (token, answers) = asking.expect()?;
    let options: HashMap<&str, Value> = HashMap::from([("handle_token", Value::from(token.as_str()))]);
    portal.call_method("Start", &(&session_path, "", options)).map_err(|e| e.to_string())?;
    let started = Asking::answer(answers)?;
    // "streams" is a list of (PipeWire node, what is known of it).
    let node = started
        .get("streams")
        .and_then(|streams| match &**streams {
            Value::Array(list) => list.iter().find_map(|stream| match stream {
                Value::Structure(fields) => match fields.fields().first() {
                    Some(Value::U32(node)) => Some(*node),
                    _ => None,
                },
                _ => None,
            }),
            _ => None,
        })
        .ok_or("The desktop's portal gave no picture to take.")?;

    let options: HashMap<&str, Value> = HashMap::new();
    let reply = portal.call_method("OpenPipeWireRemote", &(&session_path, options)).map_err(|e| e.to_string())?;
    let fd: zbus::zvariant::OwnedFd = reply.body().deserialize().map_err(|e| e.to_string())?;
    let fd = std::os::fd::OwnedFd::from(fd).into_raw_fd();
    drop(portal);
    connect(library, connection, session, fd, node, fps)
}

/// Joins the desktop's PipeWire with the file descriptor the portal gave (which PipeWire then
/// owns) and asks for the pictures of `node`.
fn connect(library: &'static PipeWire, connection: Connection, session: String, fd: c_int, node: u32, fps: u32) -> Result<Remote, String> {
    let failed = |what: &str| format!("The picture could not be had: PipeWire {what}.");
    let name = CString::new("PSP-Controller").map_err(|e| e.to_string())?;
    let about = CString::new("media.type=Video media.category=Capture media.role=Screen").map_err(|e| e.to_string())?;
    // SAFETY: PipeWire's calls in the order its documentation gives; each object made here
    // is destroyed in Remote's drop, or below if a later step fails.
    unsafe {
        let thread_loop = (library.pw_thread_loop_new)(name.as_ptr(), std::ptr::null());
        if thread_loop.is_null() {
            libc::close(fd);
            return Err(failed("made no loop"));
        }
        let context = (library.pw_context_new)((library.pw_thread_loop_get_loop)(thread_loop), std::ptr::null_mut(), 0);
        if context.is_null() || (library.pw_thread_loop_start)(thread_loop) < 0 {
            if !context.is_null() {
                (library.pw_context_destroy)(context);
            }
            (library.pw_thread_loop_destroy)(thread_loop);
            libc::close(fd);
            return Err(failed("made no context"));
        }
        (library.pw_thread_loop_lock)(thread_loop);
        let core = (library.pw_context_connect_fd)(context, fd, std::ptr::null_mut(), 0);
        let stream = if core.is_null() { std::ptr::null_mut() } else { (library.pw_stream_new)(core, name.as_ptr(), (library.pw_properties_new_string)(about.as_ptr())) };
        if stream.is_null() {
            (library.pw_thread_loop_unlock)(thread_loop);
            (library.pw_thread_loop_stop)(thread_loop);
            if !core.is_null() {
                (library.pw_core_disconnect)(core);
            }
            (library.pw_context_destroy)(context);
            (library.pw_thread_loop_destroy)(thread_loop);
            return Err(failed("did not let PSP-Controller in"));
        }
        let state = Box::new(State { library, stream, format: Mutex::new(None), consumer: Mutex::new(None), swapped: Mutex::new(Vec::new()), ended: Mutex::new(None) });
        let mut hook = Box::new(Hook { words: [0; 6] });
        (library.pw_stream_add_listener)(stream, &raw mut *hook, &raw const EVENTS, (&raw const *state).cast_mut().cast());
        let format = wanted_format(fps.clamp(1, 240));
        let mut params = [format.as_ptr()];
        // Direction "input": the stream takes what the node gives.
        let connected = (library.pw_stream_connect)(stream, 0, node, STREAM_FLAGS, params.as_mut_ptr(), 1);
        (library.pw_thread_loop_unlock)(thread_loop);
        let remote = Remote { library, connection, session, thread_loop, context, core, state, _hook: hook };
        if connected < 0 {
            return Err(failed("did not start the stream"));
        }
        Ok(remote)
    }
}

/// What has been picked.
enum Picked {
    Nothing,
    /// The desktop's dialog is open.
    Asking,
    Have(Arc<Remote>),
    /// The dialog was closed, or there is no portal: said again without asking again, until
    /// the person chooses anew (`ask_again`).
    Refused(String),
}

static PICKED: Mutex<Picked> = Mutex::new(Picked::Nothing);
/// Who waits for the dialog's outcome.
static WAITING: Mutex<Option<Consumer>> = Mutex::new(None);
static TOKENS: AtomicU64 = AtomicU64::new(1);

pub struct Session {
    token: u64,
}

pub fn start(max_fps: u32, on_frame: OnFrame) -> Result<Session, String> {
    let token = TOKENS.fetch_add(1, Ordering::SeqCst);
    let consumer = Consumer { token, on_frame, every: Duration::from_micros(1_000_000 / max_fps.clamp(1, 240) as u64), last: None };
    let mut picked = held(&PICKED);
    if let Picked::Have(remote) = &*picked {
        if remote.ended().is_none() {
            remote.give_to(consumer);
            return Ok(Session { token });
        }
        *picked = Picked::Nothing;
    }
    match &*picked {
        Picked::Refused(why) => return Err(why.clone()),
        Picked::Asking => {}
        _ => {
            *picked = Picked::Asking;
            std::thread::Builder::new()
                .name("screen portal".into())
                .spawn(move || {
                    let outcome = ask(max_fps);
                    let mut picked = held(&PICKED);
                    *picked = match outcome {
                        Ok(remote) => {
                            crate::log!("the picture: a window or screen was picked in the desktop's dialog");
                            if let Some(consumer) = held(&WAITING).take() {
                                remote.give_to(consumer);
                            }
                            Picked::Have(Arc::new(remote))
                        }
                        Err(why) => Picked::Refused(why),
                    };
                })
                .map_err(|e| format!("The desktop's dialog could not be asked for: {e}"))?;
        }
    }
    *held(&WAITING) = Some(consumer);
    Ok(Session { token })
}

impl Session {
    /// Why no picture comes, once that is known: nothing was picked, or what was picked ended.
    pub fn error(&self) -> Option<String> {
        match &*held(&PICKED) {
            Picked::Refused(why) => Some(why.clone()),
            Picked::Have(remote) => remote.ended(),
            _ => None,
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let mut waiting = held(&WAITING);
        if waiting.as_ref().is_some_and(|c| c.token == self.token) {
            *waiting = None;
        }
        drop(waiting);
        let remote = match &*held(&PICKED) {
            Picked::Have(remote) => Some(remote.clone()),
            _ => None,
        };
        if let Some(remote) = remote {
            remote.take_from(self.token);
        }
    }
}

/// The person chose a source or pressed Start: a dialog that was closed may be shown again.
/// With `forget`, what was picked is let go too, so the next start asks anew.
pub fn ask_again(forget: bool) {
    let mut picked = held(&PICKED);
    let let_go = match &*picked {
        Picked::Refused(_) => true,
        Picked::Have(remote) => forget || remote.ended().is_some(),
        _ => false,
    };
    if let_go {
        let old = std::mem::replace(&mut *picked, Picked::Nothing);
        drop(picked);
        drop(old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The message that says what is wanted, word for word as PipeWire's own macros build it.
    #[test]
    fn the_wanted_format_is_a_well_formed_pod() {
        let pod = wanted_format(30);
        let words: Vec<u32> = pod.iter().flat_map(|w| [*w as u32, (*w >> 32) as u32]).collect();
        // Head: the body's length in bytes, "object"; body: a format, for EnumFormat.
        assert_eq!(words[..4], [(words.len() as u32 - 2) * 4, 15, 0x40003, 3]);
        assert_eq!(words[4..10], [1, 0, 4, 3, 2, 0], "media type: video");
        assert_eq!(words[10..16], [2, 0, 4, 3, 1, 0], "media subtype: raw");
        assert_eq!(words[16..20], [0x20001, 0, 36, 19], "the pixel format: a choice");
        assert_eq!(words[20..30], [3, 0, 4, 3, 8, 8, 12, 7, 11, 0], "one of BGRx, BGRA, RGBx, RGBA; then padding");
        assert_eq!(words[30..44], [0x20003, 0, 40, 19, 1, 0, 8, 10, 1920, 1080, 1, 1, 16384, 16384]);
        assert_eq!(words[44..58], [0x20004, 0, 40, 19, 1, 0, 8, 11, 30, 1, 0, 1, 1000, 1]);
        assert_eq!(words.len(), 58);
        assert_eq!(wanted_buffers(), [32u64 | 15 << 32, 0x40004 | 5 << 32, 6, 4 | 4 << 32, 6]);
    }

    /// What comes back once both sides agree: plain values, or choices of one.
    #[test]
    fn the_agreed_format_is_read_from_its_pod() {
        let mut p = Vec::new();
        property(&mut p, FORMAT_MEDIA_TYPE, TYPE_ID, &[MEDIA_TYPE_VIDEO]);
        property(&mut p, FORMAT_MEDIA_SUBTYPE, TYPE_ID, &[MEDIA_SUBTYPE_RAW]);
        property(&mut p, FORMAT_VIDEO_FORMAT, TYPE_ID, &[VIDEO_BGRX]);
        property(&mut p, FORMAT_VIDEO_SIZE, TYPE_RECTANGLE, &[1280, 720]);
        property(&mut p, FORMAT_VIDEO_FRAMERATE, TYPE_FRACTION, &[60, 1]);
        let words = |pod: Vec<u64>| pod.iter().flat_map(|w| [*w as u32, (*w >> 32) as u32]).collect::<Vec<u32>>();
        assert_eq!(agreed_format(&words(object(OBJECT_FORMAT, PARAM_FORMAT, &p))), Some((VIDEO_BGRX, 1280, 720)));
        let mut p = Vec::new();
        property(&mut p, FORMAT_VIDEO_SIZE, TYPE_CHOICE, &[0, 0, 8, TYPE_RECTANGLE, 640, 480]);
        property(&mut p, FORMAT_VIDEO_FORMAT, TYPE_CHOICE, &[0, 0, 4, TYPE_ID, VIDEO_RGBA]);
        assert_eq!(agreed_format(&words(object(OBJECT_FORMAT, PARAM_FORMAT, &p))), Some((VIDEO_RGBA, 640, 480)));
        assert_eq!(agreed_format(&words(object(OBJECT_PARAM_BUFFERS, PARAM_BUFFERS, &p))), None);
        assert_eq!(agreed_format(&[8, 15, 0x40003, 4]), None);
        assert_eq!(agreed_format(&[]), None);
    }

    /// In a Wayland session with the ScreenCast portal (run with `cargo test -- --ignored` on
    /// sway with xdg-desktop-portal-wlr set to pick the only screen by itself, as README
    /// says): what is picked comes as pictures of the screen's size, in the screen's colour
    /// when PSP_CONTROLLER_TEST_COLOUR names the one the whole screen is filled with; stopping
    /// and starting again does not ask again; choosing anew does.
    #[test]
    #[ignore = "needs a Wayland session with the ScreenCast portal"]
    fn what_is_picked_in_the_desktops_dialog_is_captured() {
        type Seen = Arc<Mutex<Vec<(usize, usize, Vec<u32>)>>>;
        let capture = |seen: &Seen| {
            let seen = seen.clone();
            start(
                30,
                Box::new(move |pixels, w, h, stride| {
                    let rows: Vec<u32> = (0..h).flat_map(|y| pixels[y * stride..y * stride + w].iter().map(|p| p & 0xFF_FFFF)).collect();
                    seen.lock().unwrap().push((w, h, rows));
                }),
            )
            .expect("the portal is asked")
        };
        let wait_for_pictures = |seen: &Seen, session: &Session, what: &str| {
            for _ in 0..300 {
                assert_eq!(session.error(), None, "{what}");
                if seen.lock().unwrap().len() >= 2 {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            panic!("no picture within fifteen seconds: {what}");
        };
        let seen: Seen = Arc::default();
        let session = capture(&seen);
        wait_for_pictures(&seen, &session, "the first start");
        let (w, h, pixels) = seen.lock().unwrap().last().cloned().unwrap();
        assert!(w >= 320 && h >= 200 && pixels.len() == w * h, "{w}x{h}");
        if let Ok(colour) = std::env::var("PSP_CONTROLLER_TEST_COLOUR") {
            let colour = u32::from_str_radix(&colour, 16).unwrap();
            let same = pixels.iter().filter(|p| **p == colour).count();
            assert!(same * 10 >= pixels.len() * 9, "{same} of {} pixels are {colour:06X}; the first is {:06X}", pixels.len(), pixels[0]);
        }
        // Stopped and started: the same source, with no dialog in between.
        drop(session);
        let again: Seen = Arc::default();
        let session = capture(&again);
        assert!(matches!(&*held(&PICKED), Picked::Have(_)), "what was picked is kept");
        wait_for_pictures(&again, &session, "the second start");
        drop(session);
        // Another source chosen in the window: what was picked is let go.
        ask_again(true);
        assert!(matches!(&*held(&PICKED), Picked::Nothing));
    }
}
