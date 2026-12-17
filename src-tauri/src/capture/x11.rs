//! The windows and the picture on an X11 screen, which is also how the windows of X11 programs
//! are reached in a Wayland session (they run on XWayland, as most games do).
//!
//! * The windows to choose from are the window manager's list (`_NET_CLIENT_LIST`), and the one
//!   in front is its `_NET_ACTIVE_WINDOW`; a window is brought to the front by asking the
//!   window manager, as a taskbar does.
//! * A window's picture comes from the X server's own copy of it (the Composite extension
//!   keeps one for each window that is asked for, whole even while other windows cover it),
//!   read through shared memory (MIT-SHM), so nothing is sent pixel by pixel. The Damage
//!   extension says when the window has drawn, so a still window costs nothing.
//! * The whole screen is the root window's picture, the main monitor's part of it (RandR).
//!
//! A program's number comes from the X server (the Resource extension), which knows it even
//! for a program in a sandbox; `_NET_WM_PID` is what the program says of itself.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::composite::{ConnectionExt as _, Redirect};
use x11rb::protocol::damage::{ConnectionExt as _, ReportLevel};
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::res::{ClientIdMask, ClientIdSpec, ConnectionExt as _};
use x11rb::protocol::shm::ConnectionExt as _;
use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, ImageFormat, MapState, Window, WindowClass};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

use super::{OnFrame, Target, WindowInfo};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _NET_CLIENT_LIST,
        _NET_ACTIVE_WINDOW,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_NORMAL,
        _NET_WM_WINDOW_TYPE_DIALOG,
        _GTK_FRAME_EXTENTS,
        UTF8_STRING,
    }
}

/// A connection to the X server, with what is asked of it again and again.
struct X {
    conn: RustConnection,
    root: Window,
    atoms: Atoms,
    /// Whether the server tells a window's program (the Resource extension, 1.2 or later).
    res: bool,
}

fn text<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn connect() -> Result<X, String> {
    let (conn, screen) = x11rb::connect(None).map_err(|e| format!("The X11 screen could not be reached: {e}"))?;
    let root = conn.setup().roots.get(screen).ok_or("The X11 screen has no root window.")?.root;
    let atoms = Atoms::new(&conn).map_err(text)?.reply().map_err(text)?;
    let res = conn.res_query_version(1, 2).ok().and_then(|c| c.reply().ok()).is_some_and(|v| (v.server_major, v.server_minor) >= (1, 2));
    Ok(X { conn, root, atoms, res })
}

/// The connection the questions go over (the windows, the one in front), made when first
/// needed and again after it broke.
static QUERIES: Mutex<Option<Arc<X>>> = Mutex::new(None);

fn queries() -> Option<Arc<X>> {
    let mut held = QUERIES.lock().unwrap_or_else(|e| e.into_inner());
    if held.is_none() {
        *held = connect().ok().map(Arc::new);
    }
    held.clone()
}

/// Asks with the shared connection; a connection that broke is dropped, so the next question
/// makes a new one.
fn ask<T>(question: impl FnOnce(&X) -> Result<T, String>) -> Option<T> {
    let x = queries()?;
    match question(&x) {
        Ok(answer) => Some(answer),
        Err(_) => {
            if x.conn.get_input_focus().ok().and_then(|c| c.reply().ok()).is_none() {
                *QUERIES.lock().unwrap_or_else(|e| e.into_inner()) = None;
            }
            None
        }
    }
}

/// Whether an X11 screen can be reached at all.
pub fn available() -> bool {
    queries().is_some()
}

fn cardinals(x: &X, window: Window, property: u32) -> Result<Vec<u32>, String> {
    let reply = x.conn.get_property(false, window, property, AtomEnum::ANY, 0, 4096).map_err(text)?.reply().map_err(text)?;
    Ok(reply.value32().map(|values| values.collect()).unwrap_or_default())
}

/// The program's file name and the name of the folder it is in, from the system's own record
/// of the program (/proc). A Windows game under Wine runs as Wine's loader, so its name is
/// taken from what the loader was started with ("C:\Games\Lantern Keep\Game.exe"). Where the
/// program cannot be looked into, the name its window gives (WM_CLASS) stands in.
fn program_of(pid: u32, class: &str) -> (String, String) {
    let parts = |path: &str, separators: &[char]| {
        let mut names = path.rsplit(separators).filter(|part| !part.is_empty());
        let program = names.next().unwrap_or("").to_string();
        (program, names.next().unwrap_or("").to_string())
    };
    if pid == 0 {
        return (class.to_string(), String::new());
    }
    let Ok(exe) = std::fs::read_link(format!("/proc/{pid}/exe")) else { return (class.to_string(), String::new()) };
    let exe = exe.to_string_lossy().into_owned();
    let (program, folder) = parts(&exe, &['/']);
    if program.starts_with("wine") {
        let started_with = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        let first = String::from_utf8_lossy(started_with.split(|&b| b == 0).next().unwrap_or_default()).into_owned();
        if first.to_ascii_lowercase().ends_with(".exe") {
            return parts(&first, &['\\', '/']);
        }
    }
    (program, folder)
}

/// The windows the window manager manages; without one that says (a bare X server), the
/// windows on the screen that have a name.
fn candidates(x: &X) -> Result<Vec<Window>, String> {
    let listed = cardinals(x, x.root, x.atoms._NET_CLIENT_LIST)?;
    if !listed.is_empty() {
        return Ok(listed);
    }
    Ok(x.conn.query_tree(x.root).map_err(text)?.reply().map_err(text)?.children)
}

pub fn list_windows() -> Vec<WindowInfo> {
    ask(|x| {
        let windows = candidates(x)?;
        let a = &x.atoms;
        // Everything is asked first and the answers read afterwards, so the whole list costs
        // one trip to the server and back.
        let mut asked = Vec::with_capacity(windows.len());
        for &w in &windows {
            let prop = |property: u32, kind: u32| x.conn.get_property(false, w, property, kind, 0, 1024).map_err(text);
            let any: u32 = AtomEnum::ANY.into();
            asked.push((
                w,
                x.conn.get_window_attributes(w).map_err(text)?,
                x.conn.get_geometry(w).map_err(text)?,
                prop(a._NET_WM_NAME, a.UTF8_STRING)?,
                prop(AtomEnum::WM_NAME.into(), any)?,
                prop(AtomEnum::WM_CLASS.into(), any)?,
                prop(a._NET_WM_PID, any)?,
                prop(a._NET_WM_STATE, any)?,
                prop(a._NET_WM_WINDOW_TYPE, any)?,
                x.res.then(|| x.conn.res_query_client_ids(&[ClientIdSpec { client: w, mask: ClientIdMask::LOCAL_CLIENT_PID }]).map_err(text)).transpose()?,
            ));
        }
        let mut list = Vec::new();
        for (w, attributes, geometry, name, old_name, class, said_pid, state, kind, server_pid) in asked {
            // A window that closed meanwhile answers with an error: it is left out.
            let (Ok(attributes), Ok(geometry)) = (attributes.reply(), geometry.reply()) else { continue };
            let bytes = |reply: Result<x11rb::protocol::xproto::GetPropertyReply, _>| reply.map(|r| r.value).unwrap_or_default();
            let values = |reply: Result<x11rb::protocol::xproto::GetPropertyReply, _>| reply.ok().and_then(|r| r.value32().map(|v| v.collect::<Vec<u32>>())).unwrap_or_default();
            let (name, old_name, class) = (bytes(name.reply()), bytes(old_name.reply()), bytes(class.reply()));
            let (said_pid, state, kind) = (values(said_pid.reply()), values(state.reply()), values(kind.reply()));
            let server_pid = server_pid.and_then(|c| c.reply().ok()).and_then(|r| r.ids.first().and_then(|id| id.value.first().copied()));
            let title = if name.is_empty() { old_name.iter().map(|&b| b as char).collect() } else { String::from_utf8_lossy(&name).into_owned() };
            let pid = server_pid.or(said_pid.first().copied()).unwrap_or(0);
            let minimized = state.contains(&a._NET_WM_STATE_HIDDEN);
            if title.trim().is_empty() || pid == std::process::id() || attributes.class != WindowClass::INPUT_OUTPUT {
                continue;
            }
            // Docks, desktops, menus and the like are not games; a window that says nothing of
            // its kind is an ordinary one. One that is not shown and not minimized is not there.
            if !kind.is_empty() && !kind.contains(&a._NET_WM_WINDOW_TYPE_NORMAL) && !kind.contains(&a._NET_WM_WINDOW_TYPE_DIALOG) {
                continue;
            }
            if state.contains(&a._NET_WM_STATE_SKIP_TASKBAR) || (attributes.map_state != MapState::VIEWABLE && !minimized) {
                continue;
            }
            // WM_CLASS is two names, each ended by a zero: the window's and its program's kind.
            let class = String::from_utf8_lossy(class.split(|&b| b == 0).find(|part| !part.is_empty()).unwrap_or_default()).into_owned();
            let (program, folder) = program_of(pid, &class);
            list.push(WindowInfo { id: w as u64, title, program, folder, pid, width: geometry.width as u32, height: geometry.height as u32, minimized });
        }
        Ok(list)
    })
    .unwrap_or_default()
}

pub fn window_exists(id: u64) -> bool {
    ask(|x| Ok(x.conn.get_window_attributes(id as Window).map_err(text)?.reply().is_ok())).unwrap_or(false)
}

/// The window in front: the window manager's active one, or without a window manager the one
/// the keyboard goes to.
pub fn foreground() -> u64 {
    ask(|x| {
        if let Some(&active) = cardinals(x, x.root, x.atoms._NET_ACTIVE_WINDOW)?.first() {
            return Ok(active as u64);
        }
        Ok(x.conn.get_input_focus().map_err(text)?.reply().map_err(text)?.focus as u64)
    })
    .unwrap_or(0)
}

pub fn bring_to_front(id: u64) {
    ask(|x| {
        // Source 2: asked for by the person, as from a taskbar, so the window manager does it
        // rather than only marking the window as wanting attention.
        let message = ClientMessageEvent::new(32, id as Window, x.atoms._NET_ACTIVE_WINDOW, [2, x11rb::CURRENT_TIME, 0, 0, 0]);
        x.conn.send_event(false, x.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, message).map_err(text)?;
        x.conn.flush().map_err(text)
    });
}

/// A piece of memory the X server writes pictures into and this program reads.
struct Shared {
    id: i32,
    at: *mut u32,
    bytes: usize,
}

impl Shared {
    fn new(bytes: usize) -> Result<Shared, String> {
        // SAFETY: a new private segment of `bytes` bytes, attached where the system chooses.
        unsafe {
            let id = libc::shmget(libc::IPC_PRIVATE, bytes, libc::IPC_CREAT | 0o600);
            if id < 0 {
                return Err(format!("Shared memory for the picture could not be had: {}", std::io::Error::last_os_error()));
            }
            let at = libc::shmat(id, std::ptr::null(), 0);
            if at as isize == -1 {
                let e = std::io::Error::last_os_error();
                libc::shmctl(id, libc::IPC_RMID, std::ptr::null_mut());
                return Err(format!("Shared memory for the picture could not be had: {e}"));
            }
            Ok(Shared { id, at: at.cast(), bytes })
        }
    }

    /// Marks the segment to go away once nobody has it attached: from then on it cannot be
    /// left behind, whatever happens to this program.
    fn forget_when_unused(&self) {
        // SAFETY: plain call on the segment this owns.
        unsafe { libc::shmctl(self.id, libc::IPC_RMID, std::ptr::null_mut()) };
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: attached in `new`, detached once.
        unsafe {
            libc::shmdt(self.at.cast());
            libc::shmctl(self.id, libc::IPC_RMID, std::ptr::null_mut());
        }
    }
}

/// Where each colour sits in a pixel of the screen.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Masks {
    red: u32,
    green: u32,
    blue: u32,
}

const USUAL: Masks = Masks { red: 0xFF_0000, green: 0x00_FF00, blue: 0x00_00FF };

/// A colour's eight bits from a pixel laid out another way (a screen with ten bits a colour,
/// or with red and blue the other way round).
fn channel(pixel: u32, mask: u32) -> u32 {
    if mask == 0 {
        return 0;
    }
    let value = (pixel & mask) >> mask.trailing_zeros();
    let bits = 32 - (mask >> mask.trailing_zeros()).leading_zeros();
    if bits >= 8 {
        value >> (bits - 8)
    } else {
        value << (8 - bits)
    }
}

/// What the capturing thread works with.
struct Grabber {
    x: X,
    target: Target,
    /// The window's picture kept by the server, and the size it was named at.
    pixmap: Option<(u32, u16, u16)>,
    segment: u32,
    shared: Option<Shared>,
    damage: Option<u32>,
    masks: Masks,
    /// The part of the screen to take (the main monitor), for the whole screen.
    area: (i16, i16, u16, u16),
    converted: Vec<u32>,
    on_frame: OnFrame,
}

// SAFETY: the shared memory's address is only used by the capturing thread, which owns the
// Grabber; everything else in it is Send already.
unsafe impl Send for Grabber {}

impl Grabber {
    fn masks_of(x: &X, visual: u32) -> Masks {
        x.conn
            .setup()
            .roots
            .iter()
            .flat_map(|screen| &screen.allowed_depths)
            .flat_map(|depth| &depth.visuals)
            .find(|v| v.visual_id == visual)
            .map(|v| Masks { red: v.red_mask, green: v.green_mask, blue: v.blue_mask })
            .unwrap_or(USUAL)
    }

    fn new(target: Target, on_frame: OnFrame) -> Result<Grabber, String> {
        let x = connect()?;
        let have = |name: &'static str| x.conn.extension_information(name).ok().flatten().is_some();
        if !have(x11rb::protocol::shm::X11_EXTENSION_NAME) || x.conn.shm_query_version().map_err(text)?.reply().is_err() {
            return Err("The picture could not be captured: this X11 screen has no shared memory (MIT-SHM), as over a network.".into());
        }
        let mut area = (0, 0, 0, 0);
        let visual;
        match target {
            Target::Window(id) => {
                let window = id as Window;
                if !have(x11rb::protocol::composite::X11_EXTENSION_NAME) || x.conn.composite_query_version(0, 4).map_err(text)?.reply().is_err() {
                    return Err("The picture could not be captured: this X11 screen has no Composite extension.".into());
                }
                visual = x.conn.get_window_attributes(window).map_err(text)?.reply().map_err(|_| "The game's window is gone.".to_string())?.visual;
                x.conn.composite_redirect_window(window, Redirect::AUTOMATIC).map_err(text)?.check().map_err(|e| format!("The picture could not be captured: {e}"))?;
            }
            Target::Screen => {
                let screen = x.conn.setup().roots.iter().find(|s| s.root == x.root).ok_or("The X11 screen has no root window.")?;
                visual = screen.root_visual;
                area = (0, 0, screen.width_in_pixels, screen.height_in_pixels);
                // The main monitor's part, where the screen is several monitors side by side.
                let main = (|| {
                    let output = x.conn.randr_get_output_primary(x.root).ok()?.reply().ok()?.output;
                    let crtc = x.conn.randr_get_output_info(output, 0).ok()?.reply().ok()?.crtc;
                    let info = x.conn.randr_get_crtc_info(crtc, 0).ok()?.reply().ok()?;
                    (info.width > 0 && info.height > 0).then_some((info.x, info.y, info.width, info.height))
                })();
                if let Some(main) = main {
                    area = main;
                }
            }
        }
        let drawable = match target {
            Target::Window(id) => id as u32,
            Target::Screen => x.root,
        };
        let damage = if have(x11rb::protocol::damage::X11_EXTENSION_NAME) && x.conn.damage_query_version(1, 1).ok().and_then(|c| c.reply().ok()).is_some() {
            let damage = x.conn.generate_id().map_err(text)?;
            x.conn.damage_create(damage, drawable, ReportLevel::NON_EMPTY).map_err(text)?.check().ok().map(|_| damage)
        } else {
            None
        };
        let masks = Self::masks_of(&x, visual);
        let segment = x.conn.generate_id().map_err(text)?;
        Ok(Grabber { x, target, pixmap: None, segment, shared: None, damage, masks, area, converted: Vec::new(), on_frame })
    }

    /// Makes the shared memory hold `bytes`, telling the server about a new piece.
    fn room(&mut self, bytes: usize) -> Result<(), String> {
        if self.shared.as_ref().is_some_and(|s| s.bytes >= bytes) {
            return Ok(());
        }
        if self.shared.take().is_some() {
            let _ = self.x.conn.shm_detach(self.segment);
        }
        // Room to grow into, so a window being resized does not make a new piece each time.
        let shared = Shared::new(bytes + bytes / 4)?;
        self.x.conn.shm_attach(self.segment, shared.id as u32, false).map_err(text)?.check().map_err(|e| format!("The X server could not use the shared memory: {e}"))?;
        shared.forget_when_unused();
        self.shared = Some(shared);
        Ok(())
    }

    /// Takes one picture and hands it on. Ok(false): there is none right now (the window is
    /// minimized or being resized).
    fn grab(&mut self) -> Result<bool, String> {
        let (drawable, x0, y0, width, height) = match self.target {
            Target::Screen => (self.x.root, self.area.0, self.area.1, self.area.2, self.area.3),
            Target::Window(id) => {
                let window = id as Window;
                let Ok(geometry) = self.x.conn.get_geometry(window).map_err(text)?.reply() else { return Err("The game's window is gone.".into()) };
                if self.pixmap.is_some_and(|(_, w, h)| (w, h) != (geometry.width, geometry.height)) {
                    if let Some((old, ..)) = self.pixmap.take() {
                        let _ = self.x.conn.free_pixmap(old);
                    }
                }
                if self.pixmap.is_none() {
                    let pixmap = self.x.conn.generate_id().map_err(text)?;
                    // Refused while the window is not shown (minimized).
                    if self.x.conn.composite_name_window_pixmap(window, pixmap).map_err(text)?.check().is_err() {
                        return Ok(false);
                    }
                    self.pixmap = Some((pixmap, geometry.width, geometry.height));
                }
                // A window that draws its own frame and shadow (GTK) says how wide they are.
                let frame = cardinals(&self.x, window, self.x.atoms._GTK_FRAME_EXTENTS).unwrap_or_default();
                let (left, right, top, bottom) = match frame[..] {
                    [l, r, t, b] if l + r + 16 < geometry.width as u32 && t + b + 16 < geometry.height as u32 => (l as u16, r as u16, t as u16, b as u16),
                    _ => (0, 0, 0, 0),
                };
                (self.pixmap.map(|p| p.0).unwrap_or(0), left as i16, top as i16, geometry.width - left - right, geometry.height - top - bottom)
            }
        };
        if width == 0 || height == 0 {
            return Ok(false);
        }
        let pixels = width as usize * height as usize;
        self.room(pixels * 4)?;
        let reply = self.x.conn.shm_get_image(drawable, x0, y0, width, height, !0, ImageFormat::Z_PIXMAP.into(), self.segment, 0).map_err(text)?.reply();
        let Ok(reply) = reply else {
            // The picture the server kept is out of date (the window changed size or was
            // hidden just now): a new one is named next time.
            if let Some((old, ..)) = self.pixmap.take() {
                let _ = self.x.conn.free_pixmap(old);
            }
            return Ok(false);
        };
        if reply.size as usize != pixels * 4 {
            return Err("The picture could not be captured: this screen's colours are not 32 bits a pixel.".into());
        }
        let shared = self.shared.as_ref().ok_or("no shared memory")?;
        // SAFETY: the server wrote `pixels` 32-bit pixels at the start of the segment, which
        // is at least that long (`room`) and stays attached while `self` lives.
        let picture = unsafe { std::slice::from_raw_parts(shared.at, pixels) };
        if self.masks == USUAL {
            (self.on_frame)(picture, width as usize, height as usize, width as usize);
        } else {
            let m = self.masks;
            self.converted.clear();
            self.converted.extend(picture.iter().map(|&p| (channel(p, m.red) << 16) | (channel(p, m.green) << 8) | channel(p, m.blue)));
            (self.on_frame)(&self.converted, width as usize, height as usize, width as usize);
        }
        Ok(true)
    }

    /// Whether the window or screen has drawn since the last look; without the Damage
    /// extension every look says yes.
    fn drew(&mut self) -> Result<bool, String> {
        let Some(damage) = self.damage else { return Ok(true) };
        let mut drew = false;
        while let Some(event) = self.x.conn.poll_for_event().map_err(text)? {
            drew |= matches!(event, Event::DamageNotify(_));
        }
        if drew {
            // Told again from now on, before the picture is taken, so nothing drawn meanwhile
            // is missed.
            self.x.conn.damage_subtract(damage, x11rb::NONE, x11rb::NONE).map_err(text)?;
            self.x.conn.flush().map_err(text)?;
        }
        Ok(drew)
    }
}

pub struct Session {
    stop: Arc<AtomicBool>,
    error: Arc<Mutex<Option<String>>>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    pub fn start(target: Target, max_fps: u32, on_frame: OnFrame) -> Result<Session, String> {
        let mut grabber = Grabber::new(target, on_frame)?;
        let stop = Arc::new(AtomicBool::new(false));
        let error = Arc::new(Mutex::new(None));
        let every = Duration::from_micros(1_000_000 / max_fps.clamp(1, 240) as u64);
        let thread = {
            let (stop, error) = (stop.clone(), error.clone());
            std::thread::Builder::new()
                .name("x11 capture".into())
                .spawn(move || {
                    let mut next = Instant::now();
                    let mut last = None::<Instant>;
                    while !stop.load(Ordering::SeqCst) {
                        // A still picture is sent again once a second, so the PSP has it even
                        // if the game drew before the capture began.
                        let due = last.is_none_or(|at: Instant| at.elapsed() >= Duration::from_secs(1));
                        let step = grabber.drew().and_then(|drew| if drew || due { grabber.grab() } else { Ok(false) });
                        match step {
                            Ok(true) => last = Some(Instant::now()),
                            Ok(false) => {}
                            Err(e) => {
                                *error.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
                                return;
                            }
                        }
                        next += every;
                        let now = Instant::now();
                        if next > now {
                            std::thread::sleep(next - now);
                        } else {
                            next = now;
                        }
                    }
                })
                .map_err(|e| format!("The capture's thread could not be started: {e}"))?
        };
        Ok(Session { stop, error, thread: Some(thread) })
    }

    /// Why the capture stopped by itself, if it did.
    pub fn error(&self) -> Option<String> {
        self.error.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use x11rb::protocol::xproto::{CreateGCAux, CreateWindowAux, PropMode, Rectangle};
    use x11rb::wrapper::ConnectionExt as _;

    /// A window of the tests' own on the X11 screen: four squares of different colours, each
    /// half the window wide and high, drawn again whenever the server asks.
    pub struct TestWindow {
        x: X,
        pub id: Window,
        size: (u16, u16),
    }

    pub const COLOURS: [u32; 4] = [0xE0_2020, 0x20_C040, 0x30_40F0, 0xF0_D010];

    impl TestWindow {
        pub fn new(title: &str, width: u16, height: u16) -> TestWindow {
            let x = connect().expect("an X11 screen (run the test under Xvfb)");
            let id = x.conn.generate_id().unwrap();
            let screen = &x.conn.setup().roots[0];
            let aux = CreateWindowAux::new().background_pixel(0).event_mask(EventMask::EXPOSURE | EventMask::STRUCTURE_NOTIFY);
            x.conn.create_window(x11rb::COPY_DEPTH_FROM_PARENT, id, x.root, 40, 40, width, height, 0, WindowClass::INPUT_OUTPUT, screen.root_visual, &aux).unwrap();
            x.conn.change_property8(PropMode::REPLACE, id, x.atoms._NET_WM_NAME, x.atoms.UTF8_STRING, title.as_bytes()).unwrap();
            x.conn.change_property8(PropMode::REPLACE, id, AtomEnum::WM_CLASS, AtomEnum::STRING, b"pctl-test\0Pctl-test\0").unwrap();
            x.conn.change_property32(PropMode::REPLACE, id, x.atoms._NET_WM_PID, AtomEnum::CARDINAL, &[std::process::id()]).unwrap();
            x.conn.map_window(id).unwrap();
            x.conn.flush().unwrap();
            let window = TestWindow { x, id, size: (width, height) };
            window.draw();
            window
        }

        pub fn draw(&self) {
            let (w, h) = (self.size.0 / 2, self.size.1 / 2);
            for (i, colour) in COLOURS.iter().enumerate() {
                let gc = self.x.conn.generate_id().unwrap();
                self.x.conn.create_gc(gc, self.id, &CreateGCAux::new().foreground(*colour)).unwrap();
                let at = Rectangle { x: (i as i16 % 2) * w as i16, y: (i as i16 / 2) * h as i16, width: w, height: h };
                self.x.conn.poly_fill_rectangle(self.id, gc, &[at]).unwrap();
                self.x.conn.free_gc(gc).unwrap();
            }
            self.x.conn.flush().unwrap();
        }

        /// Lets the window answer the server for a while, drawing when asked to.
        pub fn pump(&self, time: Duration) {
            let until = Instant::now() + time;
            while Instant::now() < until {
                while let Ok(Some(event)) = self.x.conn.poll_for_event() {
                    if matches!(event, Event::Expose(_) | Event::MapNotify(_) | Event::ConfigureNotify(_)) {
                        self.draw();
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    impl Drop for TestWindow {
        fn drop(&mut self) {
            let _ = self.x.conn.destroy_window(self.id);
            let _ = self.x.conn.flush();
        }
    }

    fn wait_for(what: &str, mut ok: impl FnMut() -> bool) {
        for _ in 0..100 {
            if ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("{what} did not happen within five seconds");
    }

    /// What the test below starts this test program again with: the title and size of the
    /// window to show.
    const SHOW: &str = "PSP_CONTROLLER_TEST_WINDOW";

    /// Another program with a window, as a game is: this test program started again to run
    /// only the test below this one. The app's own windows are left out of the list, so the
    /// test's window cannot be the test's own. Dropping it ends the program and its window.
    struct OtherProgram(std::process::Child);

    impl OtherProgram {
        fn with_window(title: &str, width: u16, height: u16) -> OtherProgram {
            let me = std::env::current_exe().unwrap();
            let test = "capture::x11::tests::a_window_is_shown_for_the_test_that_asks";
            OtherProgram(std::process::Command::new(me).args(["--ignored", "--exact", test]).env(SHOW, format!("{title}|{width}|{height}")).stdout(std::process::Stdio::null()).spawn().unwrap())
        }
    }

    impl Drop for OtherProgram {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Shows the window the test below asks for, for a minute at most; by itself it does
    /// nothing.
    #[test]
    #[ignore = "started by the test of the X11 screen"]
    fn a_window_is_shown_for_the_test_that_asks() {
        let Ok(asked) = std::env::var(SHOW) else { return };
        let mut parts = asked.split('|');
        let title = parts.next().unwrap();
        let (width, height) = (parts.next().unwrap().parse().unwrap(), parts.next().unwrap().parse().unwrap());
        TestWindow::new(title, width, height).pump(Duration::from_secs(60));
    }

    #[test]
    fn colours_of_other_layouts_become_eight_bits_each() {
        assert_eq!(channel(0x00AB_CDEF, 0xFF_0000), 0xAB);
        assert_eq!(channel(0x00AB_CDEF, 0x00_00FF), 0xEF);
        // Ten bits a colour: the top eight count.
        assert_eq!(channel(0x3FF << 20, 0x3FF << 20), 0xFF);
        assert_eq!(channel(0x200 << 10, 0x3FF << 10), 0x80);
        // Five bits: spread over eight.
        assert_eq!(channel(0x1F << 11, 0x1F << 11), 0xF8);
        assert_eq!(channel(123, 0), 0);
    }

    #[test]
    fn a_program_is_named_by_its_file_and_folder() {
        let me = std::process::id();
        let (program, folder) = program_of(me, "fallback");
        let exe = std::env::current_exe().unwrap();
        assert_eq!(program, exe.file_name().unwrap().to_string_lossy());
        assert_eq!(folder, exe.parent().unwrap().file_name().unwrap().to_string_lossy());
        assert_eq!(program_of(0, "Some-Game"), ("Some-Game".to_string(), String::new()));
        assert_eq!(program_of(u32::MAX - 1, "gone"), ("gone".to_string(), String::new()));
    }

    /// With an X11 screen and a window manager (run with `cargo test -- --ignored` under Xvfb
    /// with openbox, as README says): another program's window is listed with its title,
    /// program and size, comes to the front when asked, and its picture is what was drawn in it.
    #[test]
    #[ignore = "needs an X11 screen with a window manager"]
    fn a_window_on_the_x11_screen_is_listed_fronted_and_captured() {
        let other_program = OtherProgram::with_window("PSP-Controller other window", 200, 120);
        let program = OtherProgram::with_window("PSP-Controller test window", 320, 240);
        let listed = |title: &str| super::list_windows().into_iter().find(|w| w.title == title);
        wait_for("listing the windows", || listed("PSP-Controller test window").is_some() && listed("PSP-Controller other window").is_some());
        let info = listed("PSP-Controller test window").unwrap();
        let (window, other) = (info.id, listed("PSP-Controller other window").unwrap().id);
        assert_eq!((info.width, info.height, info.minimized), (320, 240, false));
        let me = std::env::current_exe().unwrap();
        assert_eq!((info.pid, info.program.as_str()), (program.0.id(), &*me.file_name().unwrap().to_string_lossy()));
        assert_eq!(info.folder, me.parent().unwrap().file_name().unwrap().to_string_lossy());
        assert!(super::window_exists(window) && !super::window_exists(0x7FFF_0001));
        // The app's own windows are never listed.
        let own = TestWindow::new("PSP-Controller own window", 100, 100);
        own.pump(Duration::from_millis(500));
        assert!(super::list_windows().iter().all(|w| w.pid != std::process::id() && w.title != "PSP-Controller own window"));
        drop(own);

        super::bring_to_front(other);
        wait_for("the other window in front", || super::foreground() == other);
        super::bring_to_front(window);
        wait_for("the test window in front", || super::foreground() == window);

        let seen: Arc<Mutex<Option<(Vec<u32>, usize, usize)>>> = Arc::new(Mutex::new(None));
        let session = {
            let seen = seen.clone();
            Session::start(
                Target::Window(window),
                30,
                Box::new(move |pixels, w, h, stride| {
                    let rows: Vec<u32> = (0..h).flat_map(|y| pixels[y * stride..y * stride + w].iter().map(|p| p & 0xFF_FFFF)).collect();
                    *seen.lock().unwrap() = Some((rows, w, h));
                }),
            )
            .expect("the capture starts")
        };
        let whole = |seen: &Arc<Mutex<Option<(Vec<u32>, usize, usize)>>>| {
            seen.lock().unwrap().as_ref().is_some_and(|(px, w, h)| {
                (*w, *h) == (320, 240) && [(80, 60), (240, 60), (80, 180), (240, 180)].iter().zip(COLOURS).all(|(&(x, y), colour)| px[y * w + x] == colour)
            })
        };
        wait_for("capturing what was drawn", || whole(&seen));
        // Every pixel, not only the middles: each quarter is its colour edge to edge.
        let (pixels, w, h) = seen.lock().unwrap().clone().unwrap();
        for y in 0..h {
            for x in 0..w {
                assert_eq!(pixels[y * w + x], COLOURS[(y / 120) * 2 + x / 160], "at {x},{y}");
            }
        }
        // Covered by the other window, the picture is still the window's own.
        super::bring_to_front(other);
        wait_for("the other window in front", || super::foreground() == other);
        *seen.lock().unwrap() = None;
        wait_for("capturing while covered", || whole(&seen));
        assert!(session.error().is_none());

        // The whole screen: the test window's colours are somewhere on it once it is in front.
        super::bring_to_front(window);
        wait_for("the test window in front", || super::foreground() == window);
        let screen: Arc<Mutex<Option<(Vec<u32>, usize, usize)>>> = Arc::new(Mutex::new(None));
        let whole_screen = {
            let screen = screen.clone();
            Session::start(
                Target::Screen,
                30,
                Box::new(move |pixels, w, h, stride| {
                    let rows: Vec<u32> = (0..h).flat_map(|y| pixels[y * stride..y * stride + w].iter().map(|p| p & 0xFF_FFFF)).collect();
                    *screen.lock().unwrap() = Some((rows, w, h));
                }),
            )
            .expect("the screen's capture starts")
        };
        wait_for("capturing the screen", || {
            screen.lock().unwrap().as_ref().is_some_and(|(px, w, h)| *w >= 320 && *h >= 240 && COLOURS.iter().all(|colour| px.iter().filter(|p| *p == colour).count() >= 160 * 120 / 2))
        });
        drop(whole_screen);

        // The game is closed: its window leaves the list, and the capture says why it stopped.
        drop(program);
        wait_for("the closed window leaving the list", || listed("PSP-Controller test window").is_none() && !super::window_exists(window));
        wait_for("the capture saying its window is gone", || session.error().is_some());
        drop(session);
        drop(other_program);
    }
}
