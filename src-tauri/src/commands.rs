//! What the window asks of the app (src/lib/api.ts calls these).
//!
//! Every command runs off the window's main thread (`async`): they take the engine's lock, and
//! the main thread must stay free to answer Windows' messages for the window. Were it to wait
//! for the lock while the lock's holder waited for one of those answers, the app would hang.

use serde::Serialize;
use tauri::State;

use crate::capture::{self, WindowInfo};
use crate::engine::{Engine, Status};
use crate::profiles::{self, Profile, BUTTONS};
use crate::settings::{Choice, Settings};
use crate::{driver, keys};

/// Where the player gets the ViGEmBus driver themselves (its last release, 1.22.0).
pub const VIGEM_PAGE: &str = "https://github.com/nefarius/ViGEmBus/releases/latest";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyName {
    code: &'static str,
    label: &'static str,
    /// "key", "mouse" or "pad".
    group: &'static str,
}

/// A game's program and the profile it was last played with.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameEntry {
    key: String,
    program: String,
    folder: String,
    title: String,
    profile: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    profiles: Vec<Profile>,
    builtin_ids: Vec<String>,
    /// Built-in profiles the player changed (they can be put back as they came).
    changed: Vec<String>,
    default_id: &'static str,
    current: String,
    choice: Option<Choice>,
    games: Vec<GameEntry>,
    keys_only_to_game: bool,
    keys: Vec<KeyName>,
    buttons: Vec<&'static str>,
    version: &'static str,
    demo: bool,
    vigem_page: &'static str,
    /// "windows", "linux" or "macos": the window words a few things by it.
    system: &'static str,
    /// A Wayland session (Linux): only the windows of X11 programs can be listed; anything
    /// else is picked in the desktop's own dialog.
    wayland: bool,
}

fn setup(s: &Settings, demo: bool) -> Setup {
    let system = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    setup_on(s, demo, system, capture::wayland_session())
}

/// The setup as the window gets it on `system`.
fn setup_on(s: &Settings, demo: bool, system: &'static str, wayland: bool) -> Setup {
    let keys = keys::KEYS
        .iter()
        .map(|k| KeyName { code: k.code, label: k.label, group: "key" })
        .chain(keys::MOUSE.iter().map(|m| KeyName { code: m.0, label: m.1, group: "mouse" }))
        .chain(keys::PAD.iter().map(|p| KeyName { code: p.0, label: p.1, group: "pad" }))
        .collect();
    Setup {
        profiles: s.all_profiles(),
        builtin_ids: profiles::builtins().into_iter().map(|p| p.id).collect(),
        changed: profiles::builtins().into_iter().filter(|b| s.profiles.iter().any(|p| p.id == b.id && *p != b.clone().sanitized())).map(|b| b.id).collect(),
        default_id: profiles::DEFAULT_ID,
        current: s.current.clone(),
        choice: s.choice.clone(),
        games: s
            .games
            .iter()
            .map(|(key, g)| GameEntry { key: key.clone(), program: g.program.clone(), folder: g.folder.clone(), title: g.title.clone(), profile: g.profile.clone() })
            .collect(),
        keys_only_to_game: s.keys_only_to_game,
        keys,
        buttons: BUTTONS.iter().map(|b| b.0).collect(),
        version: crate::edition::VERSION,
        demo,
        vigem_page: VIGEM_PAGE,
        system,
        wayland,
    }
}

#[tauri::command(async)]
pub fn get_setup(engine: State<'_, Engine>) -> Setup {
    setup(&engine.settings(), engine.demo())
}

#[tauri::command(async)]
pub fn get_status(engine: State<'_, Engine>) -> Status {
    engine.status()
}

/// The profile to play with; the game whose window is chosen is remembered with it.
#[tauri::command(async)]
pub fn set_profile(engine: State<'_, Engine>, id: String) -> Setup {
    let s = engine.update_settings(|s| s.select_profile(&id));
    setup(&s, engine.demo())
}

#[tauri::command(async)]
pub fn save_profile(engine: State<'_, Engine>, profile: Profile) -> Setup {
    let s = engine.update_settings(|s| s.save_profile(profile));
    setup(&s, engine.demo())
}

/// A new profile, a copy of `from`, made the one in use (and the chosen game's).
#[tauri::command(async)]
pub fn new_profile(engine: State<'_, Engine>, from: String, name: String) -> Setup {
    let s = engine.update_settings(|s| {
        let mut p = s.profile(&from).unwrap_or_else(profiles::keyboard_arrows);
        p.id = s.new_id(&name);
        p.name = name;
        p.builtin = false;
        let id = p.id.clone();
        s.save_profile(p);
        s.select_profile(&id);
    });
    setup(&s, engine.demo())
}

/// Deletes the player's profile, or undoes their changes to a built-in one.
#[tauri::command(async)]
pub fn remove_profile(engine: State<'_, Engine>, id: String) -> Setup {
    let s = engine.update_settings(|s| s.remove_profile(&id));
    setup(&s, engine.demo())
}

#[tauri::command(async)]
pub fn set_keys_only_to_game(engine: State<'_, Engine>, on: bool) -> Setup {
    let s = engine.update_settings(|s| s.keys_only_to_game = on);
    setup(&s, engine.demo())
}

#[tauri::command(async)]
pub fn list_windows(engine: State<'_, Engine>) -> Vec<WindowInfo> {
    if engine.demo() {
        return Vec::new();
    }
    let mut list = capture::list_windows();
    list.sort_by_key(|w| (w.minimized, w.title.to_lowercase()));
    list
}

/// The picture: a game's window (which picks the profile last used with its program), the
/// whole screen, the test picture, or none.
#[tauri::command(async)]
pub fn choose(engine: State<'_, Engine>, choice: Option<Choice>) -> Setup {
    // In a Wayland session: what was picked in the desktop's dialog is let go, so choosing
    // that source again asks anew.
    capture::ask_again(true);
    let s = engine.update_settings(|s| s.choose(choice));
    setup(&s, engine.demo())
}

/// Forgets which profile a game was played with.
#[tauri::command(async)]
pub fn forget_game(engine: State<'_, Engine>, key: String) -> Setup {
    let s = engine.update_settings(|s| s.forget_game(&key));
    setup(&s, engine.demo())
}

/// Opens ViGEmBus's download page in the browser (only that page).
#[tauri::command(async)]
pub fn open_vigem_page() {
    crate::log!("opened ViGEmBus's page");
    open_in_browser(VIGEM_PAGE);
}

/// Where Raven Suite Pro is explained: the Pro part of Raven Suite's website.
pub const PRO_PAGE: &str = "https://raven-suite.com/#pro";

/// Opens the website's Pro part in the browser (only that page).
#[tauri::command(async)]
pub fn open_pro_page() {
    crate::log!("opened Raven Suite Pro's page");
    open_in_browser(PRO_PAGE);
}

fn open_in_browser(url: &str) {
    #[cfg(windows)]
    {
        use windows::core::{w, HSTRING};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        // SAFETY: strings that live through the call; no window owns it.
        unsafe {
            ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL);
        }
    }
    #[cfg(unix)]
    if let Err(e) = crate::unix::open_address(url) {
        crate::log!("error: {e}");
    }
}

/// Asks the system for what a notice in the window names (access.rs): on Linux the udev rules
/// for the PSP and /dev/uinput, with the system's password prompt; on macOS the pane of
/// System Settings to switch PSP-Controller on in. The sentence to show.
#[tauri::command(async)]
pub async fn allow(engine: State<'_, Engine>, id: String) -> Result<String, String> {
    let engine = engine.inner().clone();
    engine.set_driver_busy(true);
    crate::log!("allowing \"{id}\": asked");
    let worker = engine.clone();
    let said = tauri::async_runtime::spawn_blocking(move || worker.allow(&id)).await.unwrap_or_else(|_| Err("Asking the system stopped.".into()));
    engine.set_driver_busy(false);
    match &said {
        Ok(text) => crate::log!("allowing: {text}"),
        Err(text) => crate::log!("error: allowing: {text}"),
    }
    said
}

#[tauri::command(async)]
pub fn set_playing(engine: State<'_, Engine>, on: bool) {
    engine.set_playing(on);
}

/// Sets WinUSB up for the PSP (Windows asks for administrator rights). The sentence to show.
#[tauri::command]
pub async fn setup_driver(engine: State<'_, Engine>, window: tauri::Window) -> Result<String, String> {
    #[cfg(windows)]
    {
        let owner = window.hwnd().ok().map(|h| h.0 as isize);
        engine.set_driver_busy(true);
        crate::log!("the driver setup: started");
        let code = tauri::async_runtime::spawn_blocking(move || driver::run_elevated_setup(owner)).await.unwrap_or(31);
        engine.set_driver_busy(false);
        let message = driver::message(code);
        crate::log!("the driver setup: {message} (code {code})");
        Ok(message)
    }
    #[cfg(not(windows))]
    {
        let _ = (engine, window);
        Ok(driver::message(driver::OK))
    }
}

/// Copies PSP-Controller to the memory stick of the PSP in USB mode, when it has none
/// (psp_app.rs; an older one is replaced by itself). The sentence to show.
#[tauri::command(async)]
pub async fn copy_psp_app(engine: State<'_, Engine>) -> Result<String, String> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.copy_psp_app()).await.unwrap_or_else(|_| Err("The copy stopped.".into()))
}

/// Downloads ViGEmBus 1.22.0's setup, checks it, and runs it as administrator (Windows asks
/// first): src/vigem_setup.rs. The message for the window; one that starts "ViGEmBus is
/// installed" is good news.
#[tauri::command(async)]
pub async fn install_vigem(engine: State<'_, Engine>, window: tauri::Window) -> Result<String, String> {
    #[cfg(windows)]
    {
        use crate::vigem_setup;
        let owner = window.hwnd().ok().map(|h| h.0 as isize);
        // %LOCALAPPDATA%\PSP-Controller\setup, beside the log
        let dir = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("PSP-Controller").join("setup");
        engine.set_vigem_setup("downloading");
        crate::log!("ViGEmBus: downloading its setup");
        let fetched = tauri::async_runtime::spawn_blocking(move || vigem_setup::fetch(&dir, vigem_setup::download))
            .await
            .unwrap_or_else(|_| Err("the download stopped.".into()));
        let outcome = match fetched {
            Ok(setup) => {
                engine.set_vigem_setup("installing");
                crate::log!("ViGEmBus: running its setup ({})", vigem_setup::SWITCHES);
                let code = tauri::async_runtime::spawn_blocking(move || vigem_setup::run(&setup, owner)).await.unwrap_or(1603);
                crate::log!("ViGEmBus: its setup ended with code {code}");
                vigem_setup::outcome(code)
            }
            Err(why) => vigem_setup::Outcome::Failed(why),
        };
        engine.set_vigem_setup("");
        let message = outcome.message();
        crate::log!("ViGEmBus: {message}");
        Ok(message)
    }
    #[cfg(not(windows))]
    {
        let _ = (engine, window);
        Err("ViGEmBus is for Windows.".into())
    }
}

/// The window's drawing of the PSP, pressed with the mouse (demo only).
#[tauri::command(async)]
pub fn demo_button(engine: State<'_, Engine>, button: String, down: bool) {
    if let Some(bit) = profiles::button_bit(&button) {
        engine.demo_button(bit, down);
    }
}

#[tauri::command(async)]
pub fn demo_stick(engine: State<'_, Engine>, x: u8, y: u8) {
    engine.demo_stick(x, y);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The browser preview (src/lib/demo.ts) shows the real built-in profiles and keys: it
    /// reads them from src/lib/sample-setup.json, which this test keeps up to date.
    /// `UPDATE_SAMPLES=1 cargo test` writes it again. The preview is the window as on Windows,
    /// whichever system the test runs on.
    #[test]
    fn the_previews_sample_setup_is_current() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/lib/sample-setup.json");
        // The preview shows the base version's number, whichever version the test runs in.
        let mut sample = setup_on(&Settings::default(), true, "windows", false);
        sample.version = env!("CARGO_PKG_VERSION");
        let want = serde_json::to_string_pretty(&sample).unwrap() + "\n";
        if std::env::var_os("UPDATE_SAMPLES").is_some() {
            std::fs::write(path, &want).unwrap();
        }
        let have = std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
        assert!(have == want, "src/lib/sample-setup.json is out of date: run UPDATE_SAMPLES=1 cargo test");
    }
}
