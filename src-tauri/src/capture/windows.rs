//! The game's picture on Windows: Windows Graphics Capture (Windows 10 1903 and later). The
//! compositor hands over each new picture of the window as a GPU texture; the GPU copies the
//! window's inside (without its title bar and frame) into a texture the app can read, and the
//! app scales that (scale.rs) for the PSP. The yellow "being captured" frame and the mouse
//! pointer are left out where Windows allows it.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::core::{Interface, BOOL};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{CloseHandle, HMODULE, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{ClientToScreen, MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, SetForegroundWindow, ShowWindow, GWL_EXSTYLE, GW_OWNER, SW_RESTORE, WS_EX_TOOLWINDOW,
};

use super::{OnFrame, Target, WindowInfo};

fn hwnd(id: u64) -> HWND {
    HWND(id as usize as *mut _)
}

fn dpi_aware() {
    // SAFETY: changes only this thread's DPI handling, so sizes come in real pixels.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// The program's file name and the name of the folder it is in.
fn program_of(pid: u32) -> (String, String) {
    // SAFETY: the handle is closed below; the buffer is as long as stated.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return Default::default() };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(process);
        if !ok {
            return Default::default();
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let mut parts = path.rsplit('\\');
        let program = parts.next().unwrap_or("").to_string();
        (program, parts.next().unwrap_or("").to_string())
    }
}

/// The window's inside, in screen pixels.
fn client_rect(h: HWND) -> Option<RECT> {
    // SAFETY: plain queries with outputs that live through the calls.
    unsafe {
        let mut rc = RECT::default();
        GetClientRect(h, &mut rc).ok()?;
        let mut origin = POINT::default();
        if !ClientToScreen(h, &mut origin).as_bool() {
            return None;
        }
        Some(RECT { left: origin.x, top: origin.y, right: origin.x + rc.right, bottom: origin.y + rc.bottom })
    }
}

/// The window as the compositor draws it (what the capture holds), in screen pixels.
fn frame_bounds(h: HWND) -> Option<RECT> {
    let mut rc = RECT::default();
    // SAFETY: the attribute is a RECT, written into `rc`.
    unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut rc).cast(), std::mem::size_of::<RECT>() as u32) }.ok()?;
    Some(rc)
}

fn info(h: HWND) -> Option<WindowInfo> {
    // SAFETY: plain queries about a window handle the system gave us.
    unsafe {
        // This app's own windows first of all, and before GetWindowTextW: for a window of its
        // own process that call sends WM_GETTEXT to the window's thread and waits for it.
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == std::process::id() {
            return None;
        }
        if !IsWindowVisible(h).as_bool() || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
            return None;
        }
        if GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return None;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        if cloaked != 0 {
            return None;
        }
        let mut title = [0u16; 512];
        let n = GetWindowTextW(h, &mut title);
        if n <= 0 {
            return None;
        }
        let minimized = IsIconic(h).as_bool();
        let (width, height) = client_rect(h).map(|r| ((r.right - r.left).max(0) as u32, (r.bottom - r.top).max(0) as u32)).unwrap_or((0, 0));
        let (program, folder) = program_of(pid);
        if program.eq_ignore_ascii_case("explorer.exe") && (width == 0 || height == 0) {
            return None;
        }
        Some(WindowInfo { id: h.0 as usize as u64, title: String::from_utf16_lossy(&title[..n as usize]), program, folder, pid, width, height, minimized })
    }
}

/// The windows a game could be in. Never this app's own: asking for their titles from another
/// thread would wait for the window's thread (see `info`).
pub fn list_windows() -> Vec<WindowInfo> {
    dpi_aware();
    unsafe extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
        // SAFETY: `out` is the Vec passed to EnumWindows below, alive through the call.
        let list = unsafe { &mut *(out.0 as *mut Vec<WindowInfo>) };
        if let Some(w) = info(h) {
            list.push(w);
        }
        BOOL(1)
    }
    let mut list: Vec<WindowInfo> = Vec::new();
    // SAFETY: the callback only reads windows and pushes into `list`.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut list as isize));
    }
    list
}

pub fn window_exists(id: u64) -> bool {
    // SAFETY: a plain query.
    unsafe { IsWindow(Some(hwnd(id))).as_bool() }
}

pub fn foreground() -> u64 {
    // SAFETY: a plain query.
    unsafe { GetForegroundWindow().0 as usize as u64 }
}

pub fn bring_to_front(id: u64) {
    // SAFETY: plain calls on a window handle; Windows may refuse, which is fine.
    unsafe {
        if IsIconic(hwnd(id)).as_bool() {
            let _ = ShowWindow(hwnd(id), SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd(id));
    }
}

/// What the frame handler keeps between pictures.
struct Reader {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    staging: Option<(ID3D11Texture2D, u32, u32)>,
    window: Option<HWND>,
    on_frame: OnFrame,
    every: Duration,
    last: Option<Instant>,
    pool_size: SizeInt32,
    winrt_device: IDirect3DDevice,
}

// SAFETY: the D3D11 device, its context and the WinRT device are used only under the Mutex
// that holds the Reader, one thread at a time (the frame pool is free-threaded, so its frames
// come on a thread pool thread); D3D11 devices may be used from any thread, and the context is
// never used by two threads at once.
unsafe impl Send for Reader {}

impl Reader {
    /// The part of the captured picture to keep: the window's inside.
    fn crop(&self, tex_w: u32, tex_h: u32) -> (u32, u32, u32, u32) {
        let full = (0, 0, tex_w, tex_h);
        let Some(h) = self.window else { return full };
        let (Some(client), Some(frame)) = (client_rect(h), frame_bounds(h)) else { return full };
        let left = (client.left - frame.left).clamp(0, tex_w as i32) as u32;
        let top = (client.top - frame.top).clamp(0, tex_h as i32) as u32;
        let right = ((client.right - frame.left).max(0) as u32).min(tex_w);
        let bottom = ((client.bottom - frame.top).max(0) as u32).min(tex_h);
        if right <= left + 8 || bottom <= top + 8 {
            return full;
        }
        (left, top, right - left, bottom - top)
    }

    fn handle(&mut self, pool: &Direct3D11CaptureFramePool) -> windows::core::Result<()> {
        let frame = pool.TryGetNextFrame()?;
        let size = frame.ContentSize()?;
        if size.Width != self.pool_size.Width || size.Height != self.pool_size.Height {
            // The window changed size: new buffers for the next pictures.
            self.pool_size = size;
            pool.Recreate(&self.winrt_device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
        }
        let now = Instant::now();
        if self.last.is_some_and(|t| now.duration_since(t) < self.every) {
            return Ok(()); // faster than wanted: skipped
        }
        self.last = Some(now);

        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: COM calls on live objects; the mapped memory is read only between Map and
        // Unmap, within the sizes D3D gives.
        unsafe {
            let texture: ID3D11Texture2D = access.GetInterface()?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            texture.GetDesc(&mut desc);
            let (x, y, w, h) = self.crop(desc.Width.min(size.Width.max(1) as u32), desc.Height.min(size.Height.max(1) as u32));
            if self.staging.as_ref().is_none_or(|s| s.1 != w || s.2 != h) {
                let sd = D3D11_TEXTURE2D_DESC {
                    Width: w,
                    Height: h,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_STAGING,
                    BindFlags: 0,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    MiscFlags: 0,
                };
                let mut t = None;
                self.device.CreateTexture2D(&sd, None, Some(&mut t))?;
                self.staging = t.map(|t| (t, w, h));
            }
            let Some((staging, _, _)) = &self.staging else { return Ok(()) };
            let src_box = D3D11_BOX { left: x, top: y, front: 0, right: x + w, bottom: y + h, back: 1 };
            self.context.CopySubresourceRegion(staging, 0, 0, 0, 0, &texture, 0, Some(&src_box));
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let stride = mapped.RowPitch as usize / 4;
            let pixels = std::slice::from_raw_parts(mapped.pData as *const u32, stride * (h as usize - 1) + w as usize);
            (self.on_frame)(pixels, w as usize, h as usize, stride);
            self.context.Unmap(staging, 0);
        }
        Ok(())
    }
}

pub struct Session {
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    token: i64,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.pool.RemoveFrameArrived(self.token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

impl Session {
    pub fn start(target: Target, max_fps: u32, on_frame: OnFrame) -> Result<Session, String> {
        Self::try_start(target, max_fps, on_frame).map_err(|e| format!("The picture could not be captured: {}", e.message()))
    }

    fn try_start(target: Target, max_fps: u32, on_frame: OnFrame) -> windows::core::Result<Session> {
        dpi_aware();
        // SAFETY: COM and D3D calls with outputs that live through them.
        unsafe {
            let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
            let (item, window): (GraphicsCaptureItem, Option<HWND>) = match target {
                Target::Window(id) => (interop.CreateForWindow(hwnd(id))?, Some(hwnd(id))),
                Target::Screen => (interop.CreateForMonitor(MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY))?, None),
            };
            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let (device, context) = (device.unwrap(), context.unwrap());
            let dxgi: IDXGIDevice = device.cast()?;
            let winrt_device: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?;
            let size = item.Size()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&winrt_device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
            let session = pool.CreateCaptureSession(&item)?;
            let _ = session.SetIsCursorCaptureEnabled(false);
            let _ = session.SetIsBorderRequired(false);

            let reader = Arc::new(Mutex::new(Reader {
                device,
                context,
                staging: None,
                window,
                on_frame,
                every: Duration::from_micros(1_000_000 / max_fps.clamp(1, 240) as u64).saturating_sub(Duration::from_millis(2)),
                last: None,
                pool_size: size,
                winrt_device,
            }));
            let token = pool.FrameArrived(&TypedEventHandler::<Direct3D11CaptureFramePool, windows::core::IInspectable>::new(move |pool, _| {
                if let Some(pool) = pool.as_ref() {
                    if let Ok(mut r) = reader.lock() {
                        let _ = r.handle(pool);
                    }
                }
                Ok(())
            }))?;
            session.StartCapture()?;
            Ok(Session { session, pool, token })
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::proto::{PIC_H, PIC_W};
    use crate::scale::{Filter, Scaler};
    use windows::core::w;
    use windows::Win32::Graphics::Gdi::CreateSolidBrush;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW, RegisterClassW, SetLayeredWindowAttributes,
        TranslateMessage, LWA_ALPHA, MSG, PM_REMOVE, SW_SHOWNOACTIVATE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT, WS_POPUP,
    };

    unsafe extern "system" fn proc(h: HWND, m: u32, w: windows::Win32::Foundation::WPARAM, l: LPARAM) -> windows::Win32::Foundation::LRESULT {
        // SAFETY: the default handling of a message for our own window.
        unsafe { DefWindowProcW(h, m, w, l) }
    }

    /// A window of the test's own, one colour, never activated: the only window the tests
    /// capture. Windows sends no new pictures of a window off the screen, so it is on the
    /// screen, but all but see-through (1/255) and click-through: nothing shows, nothing changes
    /// for the person at the computer. The capture takes its own pixels, not the see-through mix.
    pub struct TestWindow(pub HWND);

    impl TestWindow {
        pub fn new(rgb: u32, w: i32, h: i32) -> TestWindow {
            Self::make(rgb, 0, 0, w, h, WS_EX_TOOLWINDOW)
        }

        /// One that the window listing would take for a game's (not a tool window), off the
        /// screen; it gets no taskbar button either, as it is never activated.
        pub fn listed() -> TestWindow {
            Self::make(0, -20000, -20000, 64, 64, Default::default())
        }

        fn make(rgb: u32, x: i32, y: i32, w: i32, h: i32, ex: windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE) -> TestWindow {
            // SAFETY: registering a class and making a window of this process.
            unsafe {
                let instance = GetModuleHandleW(None).unwrap();
                let colorref = ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF);
                let class = WNDCLASSW {
                    lpfnWndProc: Some(proc),
                    hInstance: instance.into(),
                    lpszClassName: w!("PSPControllerTestWindow"),
                    hbrBackground: CreateSolidBrush(windows::Win32::Foundation::COLORREF(colorref)),
                    ..Default::default()
                };
                RegisterClassW(&class);
                let h = CreateWindowExW(
                    ex | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                    w!("PSPControllerTestWindow"),
                    w!("PSP-Controller test window"),
                    WS_POPUP,
                    x,
                    y,
                    w,
                    h,
                    None,
                    None,
                    Some(instance.into()),
                    None,
                )
                .unwrap();
                let _ = SetLayeredWindowAttributes(h, windows::Win32::Foundation::COLORREF(0), 1, LWA_ALPHA);
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                TestWindow(h)
            }
        }
        pub fn pump(&self) {
            // SAFETY: the usual message loop step for this thread's windows; the window is
            // drawn again each time, so the capture has something new to take.
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(self.0), None, true);
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        pub fn id(&self) -> u64 {
            self.0 .0 as usize as u64
        }
    }

    impl Drop for TestWindow {
        fn drop(&mut self) {
            // SAFETY: our own window.
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }

    /// The listing never asks this process's own windows for their titles, which from another
    /// thread waits for the window's thread. Here that thread answers no messages at all while
    /// the listing runs: a message sent to its window would never be answered.
    #[test]
    fn the_listing_leaves_this_apps_own_windows_alone() {
        let window = TestWindow::listed();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(list_windows());
        });
        let list = rx.recv_timeout(Duration::from_secs(10)).expect("the listing waited for the test window's thread");
        assert!(list.iter().all(|w| w.pid != std::process::id() && w.id != window.0 .0 as usize as u64));
    }

    /// Captures a window the test opens itself (never another): needs a desktop, so it runs
    /// only when asked: cargo test -- --ignored capture
    #[test]
    #[ignore]
    fn capture_reads_the_tests_own_window() {
        let window = TestWindow::new(0x00F4_72B6, 640, 360);
        let pink = crate::scale::psp_colour(0xF4, 0x72, 0xB6);
        // (pictures, the newest one, its size as captured)
        type Seen = (u32, Option<Vec<u16>>, (usize, usize));
        let got: Arc<Mutex<Seen>> = Arc::new(Mutex::new((0, None, (0, 0))));
        let sink = got.clone();
        let mut scaler = Scaler::default();
        let started = Instant::now();
        let capture = Session::start(
            Target::Window(window.id()),
            60,
            Box::new(move |px, w, h, stride| {
                let mut out = vec![0u16; PIC_W * PIC_H];
                scaler.scale(px, w, h, stride, Filter::Area, true, &mut out);
                let mut g = sink.lock().unwrap();
                g.0 += 1;
                g.1 = Some(out);
                g.2 = (w, h);
            }),
        )
        .expect("capture starts");
        // The first pictures can come before the window has drawn itself.
        let mut first_pink = None;
        while started.elapsed() < Duration::from_secs(5) {
            window.pump();
            if first_pink.is_none() && got.lock().unwrap().1.as_ref().is_some_and(|p| p[136 * PIC_W + 240] == pink) {
                first_pink = Some(started.elapsed());
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        drop(capture);
        let (count, picture, size) = got.lock().unwrap().clone();
        let picture = picture.expect("a picture of the test window arrived");
        println!("{count} pictures of {}x{}, middle {:04x}, first right one after {:?}", size.0, size.1, picture[136 * PIC_W + 240], first_pink);
        assert_eq!(picture[136 * PIC_W + 240], pink);
        assert_eq!(picture[0], pink, "640x360 fills the PSP's screen");
        assert!(list_windows().iter().all(|w| w.id != window.id()), "tool windows are not offered");
    }
}
