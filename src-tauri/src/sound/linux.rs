//! The game's sound on Linux, through the sound server's PulseAudio side: PipeWire has one
//! (pipewire-pulse) and PulseAudio is one, so the same calls work on both. The server converts
//! to 44.1 kHz 16-bit stereo itself.
//!
//! * The game's own sound: every stream the game's program plays (and the programs it started)
//!   is recorded by itself, the way a volume control draws one program's level, and several are
//!   added up. A stream is the game's when it gives the game's program number
//!   (`application.process.id`).
//! * Where the game's program plays no stream that says so within a couple of seconds (its
//!   sound comes from another program, or it runs in a sandbox that numbers programs its own
//!   way), and for a picture picked in the desktop's dialog or the whole screen, where there is
//!   no program to go by: what the computer plays, all of it (the default output's monitor).
//!   The window says which of the two it is (`note`).
//!
//! The server's library (libpulse) is opened while the app runs (dl.rs).

use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::{OnSamples, EVERYTHING};

crate::dl::library!(Pulse, "libpulse.so.0", {
    fn pa_threaded_mainloop_new() -> *mut c_void;
    fn pa_threaded_mainloop_free(*mut c_void);
    fn pa_threaded_mainloop_start(*mut c_void) -> c_int;
    fn pa_threaded_mainloop_stop(*mut c_void);
    fn pa_threaded_mainloop_lock(*mut c_void);
    fn pa_threaded_mainloop_unlock(*mut c_void);
    fn pa_threaded_mainloop_get_api(*mut c_void) -> *mut c_void;
    fn pa_context_new(*mut c_void, *const c_char) -> *mut c_void;
    fn pa_context_unref(*mut c_void);
    fn pa_context_connect(*mut c_void, *const c_char, c_int, *const c_void) -> c_int;
    fn pa_context_disconnect(*mut c_void);
    fn pa_context_get_state(*mut c_void) -> c_int;
    fn pa_context_set_state_callback(*mut c_void, Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>, *mut c_void);
    fn pa_context_set_subscribe_callback(*mut c_void, Option<unsafe extern "C" fn(*mut c_void, c_int, u32, *mut c_void)>, *mut c_void);
    fn pa_context_subscribe(*mut c_void, c_int, *const c_void, *mut c_void) -> *mut c_void;
    fn pa_context_get_sink_info_list(*mut c_void, unsafe extern "C" fn(*mut c_void, *const SinkInfo, c_int, *mut c_void), *mut c_void) -> *mut c_void;
    fn pa_context_get_sink_input_info_list(*mut c_void, unsafe extern "C" fn(*mut c_void, *const SinkInputInfo, c_int, *mut c_void), *mut c_void) -> *mut c_void;
    fn pa_context_rttime_new(*mut c_void, u64, unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_void, *mut c_void), *mut c_void) -> *mut c_void;
    fn pa_rtclock_now() -> u64;
    fn pa_operation_unref(*mut c_void);
    fn pa_proplist_gets(*const c_void, *const c_char) -> *const c_char;
    fn pa_stream_new(*mut c_void, *const c_char, *const SampleSpec, *const c_void) -> *mut c_void;
    fn pa_stream_set_monitor_stream(*mut c_void, u32) -> c_int;
    fn pa_stream_set_read_callback(*mut c_void, Option<unsafe extern "C" fn(*mut c_void, usize, *mut c_void)>, *mut c_void);
    fn pa_stream_set_state_callback(*mut c_void, Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>, *mut c_void);
    fn pa_stream_get_state(*mut c_void) -> c_int;
    fn pa_stream_connect_record(*mut c_void, *const c_char, *const BufferAttr, c_int) -> c_int;
    fn pa_stream_peek(*mut c_void, *mut *const c_void, *mut usize) -> c_int;
    fn pa_stream_drop(*mut c_void) -> c_int;
    fn pa_stream_disconnect(*mut c_void) -> c_int;
    fn pa_stream_unref(*mut c_void);
});

fn pulse() -> Result<&'static Pulse, String> {
    static LIBRARY: OnceLock<Result<Pulse, String>> = OnceLock::new();
    LIBRARY.get_or_init(Pulse::load).as_ref().map_err(|e| format!("The sound could not be taken: the sound server's library is missing ({e})"))
}

/// pa_sample_spec.
#[repr(C)]
struct SampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}

/// pa_channel_map and pa_cvolume: a count and 32 numbers.
#[repr(C)]
struct PerChannel {
    channels: u8,
    values: [u32; 32],
}

/// pa_buffer_attr.
#[repr(C)]
struct BufferAttr {
    maxlength: u32,
    tlength: u32,
    prebuf: u32,
    minreq: u32,
    fragsize: u32,
}

/// The start of pa_sink_info: up to the name of the source that gives what the sink plays.
#[repr(C)]
struct SinkInfo {
    name: *const c_char,
    index: u32,
    description: *const c_char,
    sample_spec: SampleSpec,
    channel_map: PerChannel,
    owner_module: u32,
    volume: PerChannel,
    mute: c_int,
    monitor_source: u32,
    monitor_source_name: *const c_char,
}

/// The start of pa_sink_input_info (a stream some program plays): up to what the program says
/// of itself.
#[repr(C)]
struct SinkInputInfo {
    index: u32,
    name: *const c_char,
    owner_module: u32,
    client: u32,
    sink: u32,
    sample_spec: SampleSpec,
    channel_map: PerChannel,
    volume: PerChannel,
    buffer_usec: u64,
    sink_usec: u64,
    resample_method: *const c_char,
    driver: *const c_char,
    mute: c_int,
    proplist: *const c_void,
}

const SAMPLE_S16LE: c_int = 3;
const CONTEXT_READY: c_int = 4;
const CONTEXT_FAILED: c_int = 5;
const CONTEXT_TERMINATED: c_int = 6;
const STREAM_FAILED: c_int = 3;
/// PA_SUBSCRIPTION_MASK_SINK | _SINK_INPUT | _SERVER.
const WATCHED: c_int = 0x0001 | 0x0004 | 0x0080;
const FACILITY: c_int = 0x000F;
const FACILITY_SERVER: c_int = 7;
/// PA_STREAM_ADJUST_LATENCY: the pieces come as small as asked (`fragsize`).
const ADJUST_LATENCY: c_int = 0x2000;
/// PA_STREAM_DONT_MOVE: a stream's recording stays on that stream.
const DONT_MOVE: c_int = 0x0200;
/// What the computer plays: the default output's monitor, by the server's own name for it.
const DEFAULT_MONITOR: &str = "@DEFAULT_MONITOR@";
/// How long the game's program has to play its first stream before the computer's whole sound
/// stands in.
const PATIENCE: Duration = Duration::from_secs(2);
/// A stream whose sound waits this long (in samples: 60 ms) for the one that sets the pace
/// sets the pace itself from then on.
const BACKLOG: usize = 44100 * 2 * 60 / 1000;

/// One recording: of a stream the game plays (`input`), or of everything.
struct Recording {
    stream: *mut c_void,
    input: Option<u32>,
    queue: VecDeque<i16>,
}

struct Inner {
    library: &'static Pulse,
    mainloop: *mut c_void,
    context: *mut c_void,
    /// The game's program; 0 for everything the computer plays.
    pid: u32,
    on_samples: OnSamples,
    recordings: Vec<Recording>,
    /// The recording that sets the pace of what is handed on.
    leader: *mut c_void,
    /// Each output's monitor source, by the output's number.
    monitors: HashMap<u32, String>,
    /// The game's streams found by the list being read.
    found: Vec<(u32, u32)>,
    programs: HashSet<u32>,
    listing: bool,
    list_again: bool,
    /// The game's program has played a stream of its own at some point.
    seen_own: bool,
    started: Instant,
    mixed: Vec<i16>,
    note: Arc<Mutex<String>>,
}

/// `pid` and every program started by it, or by one of those: from /proc's record of who
/// started whom.
fn family(pid: u32) -> HashSet<u32> {
    let mut parents: HashMap<u32, u32> = HashMap::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(child) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else { continue };
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else { continue };
        if let Some(parent) = parent_in_stat(&stat) {
            parents.insert(child, parent);
        }
    }
    let mut family = HashSet::from([pid]);
    loop {
        let more: Vec<u32> = parents.iter().filter(|(child, parent)| family.contains(parent) && !family.contains(child)).map(|(child, _)| *child).collect();
        if more.is_empty() {
            return family;
        }
        family.extend(more);
    }
}

/// The parent's number in a line of /proc/<pid>/stat: "1234 (name with ) in it) S 1000 ...".
fn parent_in_stat(stat: &str) -> Option<u32> {
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

impl Inner {
    fn say(&self, note: &str) {
        let mut said = self.note.lock().unwrap_or_else(|e| e.into_inner());
        if *said != note {
            if !note.is_empty() {
                crate::log!("the sound: {note}");
            } else if !said.is_empty() {
                crate::log!("the sound: the game's program's own");
            }
            *said = note.to_string();
        }
    }

    /// Reads the outputs and the streams again; while a reading is under way, another is
    /// noted for when it ends.
    ///
    /// SAFETY: on the mainloop's thread, or with the mainloop locked.
    unsafe fn list(&mut self) {
        if self.listing {
            self.list_again = true;
            return;
        }
        self.listing = true;
        self.list_again = false;
        self.found.clear();
        self.monitors.clear();
        self.programs = if self.pid == 0 { HashSet::new() } else { family(self.pid) };
        let me = (&raw mut *self).cast::<c_void>();
        let operation = unsafe { (self.library.pa_context_get_sink_info_list)(self.context, on_sink, me) };
        if operation.is_null() {
            self.listing = false;
        } else {
            unsafe { (self.library.pa_operation_unref)(operation) };
        }
    }

    /// Starts a recording: of the stream `input` on the source that monitors its output, or of
    /// everything.
    unsafe fn record(&mut self, input: Option<u32>, source: &str) {
        let library = self.library;
        let Ok(name) = CString::new("PSP-Controller") else { return };
        let Ok(source) = CString::new(source) else { return };
        let spec = SampleSpec { format: SAMPLE_S16LE, rate: 44100, channels: 2 };
        // Pieces of 10 ms, so the PSP gets the sound as it is played.
        let attr = BufferAttr { maxlength: u32::MAX, tlength: u32::MAX, prebuf: u32::MAX, minreq: u32::MAX, fragsize: 44100 * 4 / 100 };
        unsafe {
            let stream = (library.pa_stream_new)(self.context, name.as_ptr(), &spec, std::ptr::null());
            if stream.is_null() {
                return;
            }
            let mut flags = ADJUST_LATENCY;
            if let Some(input) = input {
                (library.pa_stream_set_monitor_stream)(stream, input);
                flags |= DONT_MOVE;
            }
            (library.pa_stream_set_read_callback)(stream, Some(on_read), (&raw mut *self).cast());
            (library.pa_stream_set_state_callback)(stream, Some(on_stream_state), (&raw mut *self).cast());
            if (library.pa_stream_connect_record)(stream, source.as_ptr(), &attr, flags) < 0 {
                (library.pa_stream_set_read_callback)(stream, None, std::ptr::null_mut());
                (library.pa_stream_set_state_callback)(stream, None, std::ptr::null_mut());
                (library.pa_stream_unref)(stream);
                return;
            }
            self.recordings.push(Recording { stream, input, queue: VecDeque::new() });
        }
    }

    unsafe fn stop(&mut self, at: usize) {
        let recording = self.recordings.remove(at);
        if self.leader == recording.stream {
            self.leader = std::ptr::null_mut();
        }
        unsafe {
            (self.library.pa_stream_set_read_callback)(recording.stream, None, std::ptr::null_mut());
            (self.library.pa_stream_set_state_callback)(recording.stream, None, std::ptr::null_mut());
            (self.library.pa_stream_disconnect)(recording.stream);
            (self.library.pa_stream_unref)(recording.stream);
        }
    }

    /// With the streams read: records each of the game's that is not recorded yet, stops
    /// recording those that are gone, and decides between the game's own sound and everything.
    unsafe fn settle(&mut self) {
        let found = std::mem::take(&mut self.found);
        if !found.is_empty() {
            self.seen_own = true;
        }
        let everything = self.pid == 0 || (!self.seen_own && self.started.elapsed() >= PATIENCE);
        for at in (0..self.recordings.len()).rev() {
            let keep = match self.recordings[at].input {
                Some(input) => found.iter().any(|f| f.0 == input),
                None => everything,
            };
            if !keep {
                unsafe { self.stop(at) };
            }
        }
        for (input, sink) in found {
            if self.recordings.iter().all(|r| r.input != Some(input)) {
                if let Some(monitor) = self.monitors.get(&sink).cloned() {
                    unsafe { self.record(Some(input), &monitor) };
                }
            }
        }
        if everything && self.recordings.iter().all(|r| r.input.is_some()) {
            unsafe { self.record(None, DEFAULT_MONITOR) };
        }
        if everything {
            let why = if self.pid == 0 { String::new() } else { " (the game's own sound could not be told apart)".to_string() };
            self.say(&format!("{EVERYTHING}{why}"));
        } else {
            self.say("");
        }
    }

}

/// Sound came in on `stream`: it goes on to the PSP at the pace of one recording (`leader`:
/// the first to bring any, or one whose sound piled up waiting), with what the others have for
/// the same stretch added to it. What is to go on is left in `mixed`.
fn mix(recordings: &mut [Recording], leader: &mut *mut c_void, mixed: &mut Vec<i16>, stream: *mut c_void) {
    mixed.clear();
    let Some(at) = recordings.iter().position(|r| r.stream == stream) else { return };
    if leader.is_null() || (*leader != stream && recordings[at].queue.len() > BACKLOG) {
        *leader = stream;
    }
    if *leader != stream {
        return;
    }
    let count = recordings[at].queue.len() & !1;
    mixed.resize(count, 0);
    for recording in recordings {
        let take = count.min(recording.queue.len());
        for (out, sample) in mixed.iter_mut().zip(recording.queue.drain(..take)) {
            *out = out.saturating_add(sample);
        }
    }
}

/// A recording ended by itself: the server ends the recording of a stream when that stream
/// moves to another output. It is dropped, and the list read again finds the stream anew.
unsafe extern "C" fn on_stream_state(stream: *mut c_void, data: *mut c_void) {
    // SAFETY: as in `on_state`.
    let inner = unsafe { &mut *(data as *mut Inner) };
    if unsafe { (inner.library.pa_stream_get_state)(stream) } < STREAM_FAILED {
        return;
    }
    if let Some(at) = inner.recordings.iter().position(|r| r.stream == stream) {
        let recording = inner.recordings.remove(at);
        if inner.leader == recording.stream {
            inner.leader = std::ptr::null_mut();
        }
        unsafe {
            (inner.library.pa_stream_set_read_callback)(stream, None, std::ptr::null_mut());
            (inner.library.pa_stream_set_state_callback)(stream, None, std::ptr::null_mut());
            (inner.library.pa_stream_unref)(stream);
            inner.list();
        }
    }
}

unsafe extern "C" fn on_state(context: *mut c_void, data: *mut c_void) {
    // SAFETY: `data` is the Inner these callbacks were set with, used only on the mainloop's
    // thread once it runs, and alive until the mainloop has stopped.
    let inner = unsafe { &mut *(data as *mut Inner) };
    if unsafe { (inner.library.pa_context_get_state)(context) } != CONTEXT_READY {
        return;
    }
    unsafe {
        (inner.library.pa_context_set_subscribe_callback)(context, Some(on_change), data);
        let operation = (inner.library.pa_context_subscribe)(context, WATCHED, std::ptr::null(), std::ptr::null_mut());
        if !operation.is_null() {
            (inner.library.pa_operation_unref)(operation);
        }
        // Looked at again once the game's program has had its time to play a first stream.
        (inner.library.pa_context_rttime_new)(context, (inner.library.pa_rtclock_now)() + PATIENCE.as_micros() as u64 + 100_000, on_timer, data);
        inner.list();
    }
}

unsafe extern "C" fn on_timer(_api: *mut c_void, _event: *mut c_void, _time: *const c_void, data: *mut c_void) {
    // SAFETY: as in `on_state`.
    unsafe { (*(data as *mut Inner)).list() };
}

unsafe extern "C" fn on_change(_context: *mut c_void, event: c_int, _index: u32, data: *mut c_void) {
    // SAFETY: as in `on_state`.
    let inner = unsafe { &mut *(data as *mut Inner) };
    // The default output changed: everything is now what the new one plays.
    if event & FACILITY == FACILITY_SERVER {
        for at in (0..inner.recordings.len()).rev() {
            if inner.recordings[at].input.is_none() {
                unsafe { inner.stop(at) };
            }
        }
    }
    unsafe { inner.list() };
}

unsafe extern "C" fn on_sink(_context: *mut c_void, info: *const SinkInfo, end: c_int, data: *mut c_void) {
    // SAFETY: as in `on_state`; `info` is valid during the call when `end` is 0.
    let inner = unsafe { &mut *(data as *mut Inner) };
    if end == 0 && !info.is_null() {
        let info = unsafe { &*info };
        if !info.monitor_source_name.is_null() {
            inner.monitors.insert(info.index, unsafe { CStr::from_ptr(info.monitor_source_name) }.to_string_lossy().into_owned());
        }
        return;
    }
    let operation = if end > 0 { unsafe { (inner.library.pa_context_get_sink_input_info_list)(inner.context, on_sink_input, data) } } else { std::ptr::null_mut() };
    if operation.is_null() {
        inner.listing = false;
    } else {
        unsafe { (inner.library.pa_operation_unref)(operation) };
    }
}

unsafe extern "C" fn on_sink_input(_context: *mut c_void, info: *const SinkInputInfo, end: c_int, data: *mut c_void) {
    // SAFETY: as in `on_sink`.
    let inner = unsafe { &mut *(data as *mut Inner) };
    if end == 0 && !info.is_null() {
        let info = unsafe { &*info };
        if info.proplist.is_null() {
            return;
        }
        let said = unsafe { (inner.library.pa_proplist_gets)(info.proplist, c"application.process.id".as_ptr()) };
        if said.is_null() {
            return;
        }
        let pid = unsafe { CStr::from_ptr(said) }.to_str().ok().and_then(|text| text.trim().parse::<u32>().ok());
        if pid.is_some_and(|pid| inner.programs.contains(&pid)) {
            inner.found.push((info.index, info.sink));
        }
        return;
    }
    inner.listing = false;
    if end > 0 {
        unsafe { inner.settle() };
    }
    if inner.list_again {
        unsafe { inner.list() };
    }
}

unsafe extern "C" fn on_read(stream: *mut c_void, _bytes: usize, data: *mut c_void) {
    // SAFETY: as in `on_state`.
    let inner = unsafe { &mut *(data as *mut Inner) };
    let library = inner.library;
    loop {
        let mut piece: *const c_void = std::ptr::null();
        let mut bytes = 0usize;
        if unsafe { (library.pa_stream_peek)(stream, &mut piece, &mut bytes) } < 0 || bytes == 0 {
            break;
        }
        if let Some(recording) = inner.recordings.iter_mut().find(|r| r.stream == stream) {
            if piece.is_null() {
                // A gap in the recording: silence for as long.
                recording.queue.extend(std::iter::repeat_n(0, bytes / 2));
            } else {
                // SAFETY: `piece` holds `bytes` bytes of 16-bit samples until it is dropped below.
                let samples = unsafe { std::slice::from_raw_parts(piece.cast::<u8>(), bytes) };
                recording.queue.extend(samples.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]])));
            }
        }
        unsafe { (library.pa_stream_drop)(stream) };
    }
    mix(&mut inner.recordings, &mut inner.leader, &mut inner.mixed, stream);
    if !inner.mixed.is_empty() {
        (inner.on_samples)(&inner.mixed);
    }
}

pub struct Loopback {
    inner: *mut Inner,
    note: Arc<Mutex<String>>,
}

// SAFETY: the Inner is only touched by the mainloop's thread while it runs, and by `drop`
// after it stopped.
unsafe impl Send for Loopback {}

impl Loopback {
    /// Starts taking the sound of program `pid` and the programs it started; 0 for everything
    /// the computer plays.
    pub fn start(pid: u32, on_samples: OnSamples) -> Result<Loopback, String> {
        let library = pulse()?;
        let no_server = "The sound could not be taken: this system's sound server (PipeWire or PulseAudio) did not answer.";
        let note = Arc::new(Mutex::new(String::new()));
        let name = CString::new("PSP-Controller").map_err(|e| e.to_string())?;
        // SAFETY: libpulse's calls in the order its documentation gives; what is made here is
        // taken apart again in `drop`.
        unsafe {
            let mainloop = (library.pa_threaded_mainloop_new)();
            if mainloop.is_null() {
                return Err(no_server.into());
            }
            let context = (library.pa_context_new)((library.pa_threaded_mainloop_get_api)(mainloop), name.as_ptr());
            if context.is_null() {
                (library.pa_threaded_mainloop_free)(mainloop);
                return Err(no_server.into());
            }
            let inner = Box::into_raw(Box::new(Inner {
                library,
                mainloop,
                context,
                pid,
                on_samples,
                recordings: Vec::new(),
                leader: std::ptr::null_mut(),
                monitors: HashMap::new(),
                found: Vec::new(),
                programs: HashSet::new(),
                listing: false,
                list_again: false,
                seen_own: false,
                started: Instant::now(),
                mixed: Vec::new(),
                note: note.clone(),
            }));
            let loopback = Loopback { inner, note };
            (library.pa_context_set_state_callback)(context, Some(on_state), inner.cast());
            // No server is started for this (PA_CONTEXT_NOAUTOSPAWN).
            if (library.pa_context_connect)(context, std::ptr::null(), 1, std::ptr::null()) < 0 || (library.pa_threaded_mainloop_start)(mainloop) < 0 {
                return Err(no_server.into());
            }
            // The server answers within moments, or not at all.
            let asked = Instant::now();
            loop {
                (library.pa_threaded_mainloop_lock)(mainloop);
                let state = (library.pa_context_get_state)(context);
                (library.pa_threaded_mainloop_unlock)(mainloop);
                match state {
                    CONTEXT_READY => return Ok(loopback),
                    CONTEXT_FAILED | CONTEXT_TERMINATED => return Err(no_server.into()),
                    _ if asked.elapsed() > Duration::from_secs(3) => return Err(no_server.into()),
                    _ => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        }
    }

    /// What to tell the person about the sound being sent: empty for the game's own.
    pub fn note(&self) -> String {
        self.note.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        // SAFETY: the mainloop's thread is stopped first; after that this is the only user of
        // the Inner, which is then freed.
        unsafe {
            let inner = &mut *self.inner;
            let library = inner.library;
            (library.pa_threaded_mainloop_stop)(inner.mainloop);
            (library.pa_context_set_state_callback)(inner.context, None, std::ptr::null_mut());
            (library.pa_context_set_subscribe_callback)(inner.context, None, std::ptr::null_mut());
            while !inner.recordings.is_empty() {
                inner.stop(0);
            }
            (library.pa_context_disconnect)(inner.context);
            (library.pa_context_unref)(inner.context);
            (library.pa_threaded_mainloop_free)(inner.mainloop);
            drop(Box::from_raw(self.inner));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_programs_parent_is_read_from_its_stat_line() {
        assert_eq!(parent_in_stat("1234 (game) S 1000 1234 1000 0 -1"), Some(1000));
        assert_eq!(parent_in_stat("77 (Web Content (x) y) R 42 77"), Some(42));
        assert_eq!(parent_in_stat("garbage"), None);
        let me = std::process::id();
        let mine = family(me);
        assert!(mine.contains(&me));
        let mut child = std::process::Command::new("sleep").arg("5").spawn().unwrap();
        assert!(family(me).contains(&child.id()), "a program this one started is of its family");
        assert!(!family(child.id()).contains(&me));
        let _ = child.kill();
        let _ = child.wait();
    }

    /// Two recordings: the first to bring sound sets the pace, and the other's sound for the
    /// same stretch is added; one left waiting too long takes the pace over.
    #[test]
    fn several_streams_are_added_up_at_one_pace() {
        let (a, b) = (1usize as *mut c_void, 2usize as *mut c_void);
        let mut recordings = vec![Recording { stream: a, input: Some(1), queue: VecDeque::new() }, Recording { stream: b, input: Some(2), queue: VecDeque::new() }];
        let mut leader = std::ptr::null_mut();
        let mut mixed = Vec::new();
        recordings[0].queue.extend([100, 200, 300, 400]);
        mix(&mut recordings, &mut leader, &mut mixed, a);
        assert_eq!(mixed, [100, 200, 300, 400]);
        recordings[1].queue.extend([1, 2, 30000, -30000]);
        mix(&mut recordings, &mut leader, &mut mixed, b);
        assert!(mixed.is_empty(), "the other stream waits for the pace-setter");
        recordings[0].queue.extend([10, 20, 10000, -10000, 5, 6]);
        mix(&mut recordings, &mut leader, &mut mixed, a);
        assert_eq!(mixed, [11, 22, 32767, -32768, 5, 6]);
        // The pace-setter falls silent: the other takes over once its sound has piled up.
        recordings[1].queue.extend(std::iter::repeat_n(7, BACKLOG + 2));
        mix(&mut recordings, &mut leader, &mut mixed, b);
        assert_eq!(mixed.len(), BACKLOG + 2);
        assert_eq!(leader, b);
        // A stream that is not recorded is nobody's.
        mix(&mut recordings, &mut leader, &mut mixed, 3usize as *mut c_void);
        assert!(mixed.is_empty());
    }

    /// How much of a tone of `hz` there is in interleaved stereo sound at 44.1 kHz: the
    /// tone's own size, 0 to 32767 (Goertzel's sum over the left side).
    fn tone_in(samples: &[i16], hz: f64) -> f64 {
        let left: Vec<f64> = samples.chunks_exact(2).map(|s| s[0] as f64).collect();
        let w = std::f64::consts::TAU * hz / 44100.0;
        let (mut re, mut im) = (0.0, 0.0);
        for (n, sample) in left.iter().enumerate() {
            re += sample * (w * n as f64).cos();
            im += sample * (w * n as f64).sin();
        }
        2.0 * (re * re + im * im).sqrt() / left.len().max(1) as f64
    }

    /// A program that plays a tone until it is dropped: sox's `play`.
    struct Tone(std::process::Child);

    impl Tone {
        fn of(hz: u32) -> Tone {
            let tone = std::process::Command::new("play")
                .args(["-q", "-n", "-r", "44100", "-c", "2", "synth", "30", "sine", &hz.to_string(), "vol", "0.5"])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .expect("sox's play is installed");
            Tone(tone)
        }
    }

    impl Drop for Tone {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// A second of what a loopback of `pid` gives, taken once `ready` says so of its note
    /// (at most ten seconds are waited).
    fn listen(pid: u32, ready: impl Fn(&str, &[i16]) -> bool) -> (Vec<i16>, String) {
        let heard: Arc<Mutex<Vec<i16>>> = Arc::default();
        let sink = heard.clone();
        let loopback = Loopback::start(pid, Box::new(move |samples| sink.lock().unwrap().extend_from_slice(samples))).expect("the sound server answers");
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(50));
            if ready(&loopback.note(), &heard.lock().unwrap()) {
                break;
            }
        }
        heard.lock().unwrap().clear();
        std::thread::sleep(Duration::from_millis(1200));
        let note = loopback.note();
        drop(loopback);
        let heard = heard.lock().unwrap().clone();
        (heard, note)
    }

    /// With a sound server running (PipeWire with its PulseAudio side, or PulseAudio; run with
    /// `cargo test -- --ignored`, as README says) and two programs playing tones: the game's
    /// loopback has the game's tone and none of the other's; "everything" has both; and a
    /// program that plays nothing gets everything after a moment, and says so.
    #[test]
    #[ignore = "needs a sound server and sox"]
    fn the_games_own_sound_is_taken_and_no_other_programs() {
        let game = Tone::of(440);
        let other = Tone::of(1000);
        let playing = |_: &str, heard: &[i16]| heard.len() > 44100 / 2;

        let (heard, note) = listen(game.0.id(), playing);
        assert!(heard.len() > 44100 * 2 * 9 / 10 && heard.len() < 44100 * 2 * 16 / 10, "{} samples in 1.2 seconds", heard.len());
        let (own, others) = (tone_in(&heard, 440.0), tone_in(&heard, 1000.0));
        assert!(own > 8000.0 && others < own / 100.0, "the game's tone at {own:.0}, the other program's at {others:.0}");
        assert_eq!(note, "", "the game's own sound needs no note");

        let (heard, note) = listen(other.0.id(), playing);
        let (own, others) = (tone_in(&heard, 1000.0), tone_in(&heard, 440.0));
        assert!(own > 8000.0 && others < own / 100.0, "the other way round: {own:.0} and {others:.0}");
        assert_eq!(note, "");

        let (heard, note) = listen(0, playing);
        let (a, b) = (tone_in(&heard, 440.0), tone_in(&heard, 1000.0));
        assert!(a > 4000.0 && b > 4000.0, "everything: both tones ({a:.0}, {b:.0})");
        assert_eq!(note, EVERYTHING);

        // A program with no sound of its own: everything, after the wait, said so.
        let mut silent = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let (heard, note) = listen(silent.id(), |note, _| !note.is_empty());
        let _ = silent.kill();
        let _ = silent.wait();
        let (a, b) = (tone_in(&heard, 440.0), tone_in(&heard, 1000.0));
        assert!(note.starts_with(EVERYTHING) && note.len() > EVERYTHING.len(), "{note}");
        assert!(a > 4000.0 && b > 4000.0, "everything instead: both tones ({a:.0}, {b:.0})");
    }
}
