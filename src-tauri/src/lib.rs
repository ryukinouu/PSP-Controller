//! PSP-Controller: the PSP's buttons for a game on the PC, the game's picture and sound on the
//! PSP. See README.md at the repository root for how the parts fit together.

pub mod access;
pub mod capture;
pub mod codec;
mod commands;
#[cfg(target_os = "linux")]
mod dl;
pub mod driver;
pub mod edition;
pub mod engine;
pub mod exclusive;
pub mod input;
pub mod keys;
pub mod logfile;
pub mod mapping;
pub mod mounts;
pub mod pretend;
pub mod profiles;
pub mod proto;
pub mod psp_app;
pub mod psp;
pub mod scale;
pub mod settings;
pub mod sound;
pub mod testpic;
#[cfg(unix)]
pub mod unix;
pub mod usb;
pub mod vigem_setup;

use std::sync::{Arc, Mutex};

use tauri::http::Response;
use tauri::{AppHandle, Manager, PhysicalPosition, RunEvent};

use crate::engine::{Engine, EngineThreads};

// The theme's `--ink-0`, `--text-2` and `--ink-4` (src/theme.css), as `0xRRGGBB`: the window's
// title bar, its title and its border on Windows.
#[cfg_attr(not(windows), allow(dead_code))]
const CAPTION: u32 = 0x07080c;
#[cfg_attr(not(windows), allow(dead_code))]
const TEXT: u32 = 0xadb3c4;
#[cfg_attr(not(windows), allow(dead_code))]
const BORDER: u32 = 0x1e2330;

/// What the command line asks for.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Args {
    /// A pretend PSP and written-down keys: try the app without a PSP.
    pub demo: bool,
    /// The window off the screen (for automated runs).
    pub offscreen: bool,
    /// The elevated driver setup (driver.rs); the app itself does not start.
    pub install_winusb: bool,
}

pub fn parse_args(args: impl IntoIterator<Item = String>) -> Args {
    let mut a = Args::default();
    for arg in args {
        match arg.as_str() {
            "--demo" => a.demo = true,
            "--offscreen" => a.offscreen = true,
            "--install-winusb" => a.install_winusb = true,
            _ => {}
        }
    }
    a
}

#[cfg(windows)]
fn tint_frame(hwnd: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR};
    let colorref = |rgb: u32| ((rgb & 0xff) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 0xff);
    for (attribute, rgb) in [(DWMWA_CAPTION_COLOR, CAPTION), (DWMWA_TEXT_COLOR, TEXT), (DWMWA_BORDER_COLOR, BORDER)] {
        let value = colorref(rgb);
        // SAFETY: the attribute is a COLORREF read from `value` during the call; Windows
        // versions that do not know it refuse, which is ignored.
        unsafe {
            let _ = DwmSetWindowAttribute(HWND(hwnd as *mut _), attribute, (&raw const value).cast(), 4);
        }
    }
}

fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn run() {
    // Linux: the web view's settings, before anything else runs (unix.rs).
    #[cfg(unix)]
    unix::prepare_web_view();
    let args = parse_args(std::env::args().skip(1));
    #[cfg(windows)]
    if args.install_winusb {
        std::process::exit(driver::install_main() as i32);
    }
    // PSP-Controller's mark, for PSP-Projector and PSP-Connect to see (exclusive.rs); the demo
    // leaves the USB connection alone, so it sets none.
    let _mark = (!args.demo).then(exclusive::mark);
    // The demo starts from the profiles as they come and keeps no changes.
    let engine = Engine::new(if args.demo { None } else { settings::default_path() }, args.demo);
    let threads: Arc<Mutex<Option<EngineThreads>>> = Arc::default();
    let started = threads.clone();
    let offscreen = args.offscreen;
    let mut builder = tauri::Builder::default();
    if !args.demo {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_window(app)));
    }
    let demo = args.demo;
    let app = builder
        .register_asynchronous_uri_scheme_protocol("pctl", |context, _request, responder| {
            // The picture last sent to the PSP: 480x272 in the PSP's 16-bit colours (the window
            // draws it). Answered off the main thread, which never waits for the engine's lock.
            let engine = context.app_handle().state::<Engine>().inner().clone();
            tauri::async_runtime::spawn_blocking(move || {
                let response = Response::builder()
                    .header("Content-Type", "application/octet-stream")
                    .header("Cache-Control", "no-store")
                    .header("Access-Control-Allow-Origin", "*")
                    .body(engine.preview())
                    .unwrap_or_default();
                responder.respond(response);
            });
        })
        .manage(engine.clone())
        .setup(move |app| {
            // The log (logfile.rs): the app's own, not the demo's unless PSP_CONTROLLER_LOG
            // asks for it. Started here, where a second copy of the app has already handed
            // over to the first and ended.
            if !demo || std::env::var_os("PSP_CONTROLLER_LOG").is_some() {
                if let Some(path) = logfile::default_path() {
                    logfile::start(path);
                }
            }
            let profile = engine.settings().current_profile().name;
            crate::log!("PSP-Controller {} started{}, profile: {profile}", edition::VERSION, if demo { " (demo)" } else { "" });
            if let Some(window) = app.get_webview_window("main") {
                #[cfg(windows)]
                if let Ok(hwnd) = window.hwnd() {
                    tint_frame(hwnd.0 as isize);
                    engine.set_our_window(hwnd.0 as usize as u64);
                }
                if offscreen {
                    let _ = window.set_position(PhysicalPosition::new(-30000, -30000));
                    let _ = window.show();
                } else {
                    show_window(app.handle());
                }
            }
            // The engine starts once the log is written to and the window is known.
            *started.lock().unwrap_or_else(|e| e.into_inner()) = Some(engine.start());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_setup,
            commands::get_status,
            commands::set_profile,
            commands::save_profile,
            commands::new_profile,
            commands::remove_profile,
            commands::set_keys_only_to_game,
            commands::list_windows,
            commands::choose,
            commands::forget_game,
            commands::open_vigem_page,
            commands::open_pro_page,
            commands::set_playing,
            commands::setup_driver,
            commands::allow,
            commands::install_vigem,
            commands::copy_psp_app,
            commands::demo_button,
            commands::demo_stick,
        ])
        .build(tauri::generate_context!())
        .expect("PSP-Controller could not start");
    app.run(move |app, event| match event {
        RunEvent::Exit => {
            // Every key let go, the PSP told, the USB connection let go.
            app.state::<Engine>().shutdown(threads.lock().unwrap_or_else(|e| e.into_inner()).take());
        }
        // Linux and macOS: the window says itself when it has the keyboard, and no key is
        // pressed into it meanwhile (on Windows the system is asked which window is in front).
        #[cfg(not(windows))]
        RunEvent::WindowEvent { label, event: tauri::WindowEvent::Focused(focused), .. } if label == "main" => {
            app.state::<Engine>().set_our_focus(focused);
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(name: &str) -> u32 {
        let css = include_str!("../../src/theme.css");
        let start = css.find(&format!("{name}: #")).unwrap_or_else(|| panic!("{name} is not in theme.css"));
        u32::from_str_radix(&css[start + name.len() + 3..][..6], 16).unwrap()
    }

    #[test]
    fn the_frame_has_the_themes_colours() {
        assert_eq!(theme("--ink-0"), CAPTION);
        assert_eq!(theme("--text-2"), TEXT);
        assert_eq!(theme("--ink-4"), BORDER);
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["app"]["windows"][0]["backgroundColor"], format!("#{CAPTION:06x}"));
    }

    #[test]
    fn the_command_line_is_read() {
        let a = parse_args(["--demo".to_string(), "--offscreen".to_string(), "other".to_string()]);
        assert_eq!(a, Args { demo: true, offscreen: true, install_winusb: false });
        assert!(parse_args(["--install-winusb".to_string()]).install_winusb);
    }

    #[test]
    fn versions_agree() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let package: serde_json::Value = serde_json::from_str(include_str!("../../package.json")).unwrap();
        assert_eq!(conf["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(package["version"], env!("CARGO_PKG_VERSION"));
        // The PSP app says the same (psp/app/app.h).
        let header = include_str!("../../psp/app/app.h");
        assert!(header.contains(&format!("#define APP_VERSION_TEXT    \"{}\"", env!("CARGO_PKG_VERSION"))));
    }
}
