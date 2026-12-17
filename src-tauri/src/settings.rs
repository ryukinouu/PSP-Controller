//! What the app remembers (%APPDATA%\PSP-Controller\settings.json on Windows,
//! ~/.config/PSP-Controller on Linux, ~/Library/Application Support/PSP-Controller on macOS):
//! the player's profiles, the one in use, the picture chosen, and for each game's program the
//! profile and the window last used with it, so choosing that game's window again picks its
//! profile.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::profiles::{self, Profile};

/// The picture to send.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Choice {
    /// A game's window, found again by its program (and folder) and title.
    Window {
        program: String,
        title: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        folder: String,
    },
    /// The whole main screen (for a game that cannot be captured as a window).
    Screen,
    /// PSP-Controller's own test picture (shows the delay from a button to the PSP's screen).
    Test,
}

/// A game's program as remembered: the profile and the window last used with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Game {
    pub program: String,
    pub folder: String,
    pub title: String,
    pub profile: String,
}

impl Default for Game {
    fn default() -> Self {
        Game { program: String::new(), folder: String::new(), title: String::new(), profile: profiles::DEFAULT_ID.into() }
    }
}

/// How a game's program is remembered: its folder's name and its file name, in lower case
/// ("lantern keep\game.exe"), or the file name alone when the folder is not known.
pub fn game_key(program: &str, folder: &str) -> String {
    let program = program.trim().to_lowercase();
    match folder.trim() {
        "" => program,
        f => format!("{}\\{program}", f.to_lowercase()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// The player's profiles: changed copies of the built-in ones (same id) and their own.
    pub profiles: Vec<Profile>,
    pub current: String,
    /// The picture; None: none chosen yet.
    pub choice: Option<Choice>,
    /// game_key -> the profile and window last used with that program.
    pub games: BTreeMap<String, Game>,
    /// Keys go to the game only while its window is in front (else to nothing).
    pub keys_only_to_game: bool,
    /// The first version's picture per profile id: read once, moved into `choice` and `games`.
    #[serde(skip_serializing)]
    pub choices: BTreeMap<String, Choice>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            profiles: Vec::new(),
            current: profiles::DEFAULT_ID.into(),
            choice: None,
            games: BTreeMap::new(),
            keys_only_to_game: true,
            choices: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// Every profile: the built-in ones (or the player's copies of them), then the player's own.
    pub fn all_profiles(&self) -> Vec<Profile> {
        let mut out: Vec<Profile> =
            profiles::builtins().into_iter().map(|b| self.profiles.iter().find(|p| p.id == b.id).cloned().unwrap_or(b)).collect();
        for p in &self.profiles {
            if !out.iter().any(|o| o.id == p.id) {
                out.push(p.clone());
            }
        }
        out
    }

    pub fn profile(&self, id: &str) -> Option<Profile> {
        self.all_profiles().into_iter().find(|p| p.id == id)
    }

    pub fn current_profile(&self) -> Profile {
        self.profile(&self.current).or_else(|| self.profile(profiles::DEFAULT_ID)).unwrap_or_else(profiles::keyboard_arrows)
    }

    /// The game remembered for a window's program, if any (by folder and name, else by name
    /// alone, as the first version kept them).
    pub fn game_for(&self, program: &str, folder: &str) -> Option<&Game> {
        self.games.get(&game_key(program, folder)).or_else(|| self.games.get(&game_key(program, "")))
    }

    /// Remembers the chosen window's program with the profile in use.
    fn remember(&mut self) {
        if let Some(Choice::Window { program, title, folder }) = &self.choice {
            if program.is_empty() {
                return;
            }
            self.games.remove(&game_key(program, ""));
            let game = Game { program: program.clone(), folder: folder.clone(), title: title.clone(), profile: self.current.clone() };
            self.games.insert(game_key(program, folder), game);
        }
    }

    /// The picture chosen. A game's window picks the profile last used with its program, and
    /// from then on the program is remembered with the profile in use.
    pub fn choose(&mut self, choice: Option<Choice>) {
        if let Some(Choice::Window { program, folder, .. }) = &choice {
            if let Some(id) = self.game_for(program, folder).map(|g| g.profile.clone()) {
                if self.profile(&id).is_some() {
                    self.current = id;
                }
            }
        }
        self.choice = choice;
        self.remember();
    }

    /// The profile chosen: the game whose window is chosen is played with it from now on.
    pub fn select_profile(&mut self, id: &str) {
        if self.profile(id).is_some() {
            self.current = id.to_string();
            self.remember();
        }
    }

    /// Forgets which profile a game's program was played with.
    pub fn forget_game(&mut self, key: &str) {
        self.games.remove(key);
    }

    /// Keeps a changed or new profile.
    pub fn save_profile(&mut self, profile: Profile) {
        let profile = profile.sanitized();
        match self.profiles.iter_mut().find(|p| p.id == profile.id) {
            Some(p) => *p = profile,
            None => self.profiles.push(profile),
        }
    }

    /// Forgets the player's profile, or their changes to a built-in one.
    pub fn remove_profile(&mut self, id: &str) {
        self.profiles.retain(|p| p.id != id);
        self.mend();
    }

    /// An id for a new profile.
    pub fn new_id(&self, name: &str) -> String {
        let base: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        let base = base.trim_matches('-').to_string();
        let base = if base.is_empty() { "profile".to_string() } else { base };
        let taken: Vec<String> = self.all_profiles().into_iter().map(|p| p.id).collect();
        (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") }).find(|id| !taken.contains(id)).unwrap()
    }

    /// Makes what was read whole: copies of built-in profiles the app no longer has are dropped
    /// (the first version came with others), the first version's picture per profile moves to
    /// `choice` and `games`, and a profile in use or remembered for a game that is gone falls
    /// back to the default one.
    fn mend(&mut self) {
        let builtin_ids: Vec<String> = profiles::builtins().into_iter().map(|p| p.id).collect();
        let mut seen: Vec<String> = Vec::new();
        self.profiles = std::mem::take(&mut self.profiles)
            .into_iter()
            .filter(|p| !p.id.trim().is_empty() && (!p.builtin || builtin_ids.contains(&p.id)))
            .filter(|p| {
                let first = !seen.contains(&p.id);
                seen.push(p.id.clone());
                first
            })
            .map(|mut p| {
                p.builtin = builtin_ids.contains(&p.id);
                p.sanitized()
            })
            .collect();

        for (id, choice) in std::mem::take(&mut self.choices) {
            if self.profile(&id).is_none() {
                continue;
            }
            if id == self.current && self.choice.is_none() {
                self.choice = Some(choice.clone());
            }
            if let Choice::Window { program, title, folder } = choice {
                let game = Game { program: program.clone(), folder: folder.clone(), title, profile: id };
                self.games.entry(game_key(&program, &folder)).or_insert(game);
            }
        }

        if self.profile(&self.current).is_none() {
            self.current = profiles::DEFAULT_ID.into();
        }
        let all = self.all_profiles();
        self.games.retain(|key, g| !key.is_empty() && all.iter().any(|p| p.id == g.profile));
    }

    pub fn load(path: &Path) -> Settings {
        let Ok(text) = std::fs::read_to_string(path) else { return Settings::default() };
        Settings::from_json(&text)
    }

    /// Settings from a file's text: anything unreadable gives the defaults, anything out of
    /// date is mended.
    pub fn from_json(text: &str) -> Settings {
        let mut s: Settings = serde_json::from_str(text).unwrap_or_default();
        s.mend();
        s
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        // Written next to it, then put in its place: never half a file.
        let tmp = path.with_extension("json.new");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }
}

/// Where the settings live. PSP_CONTROLLER_DATA names another folder (for automated runs).
pub fn default_path() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("PSP_CONTROLLER_DATA") {
        return Some(PathBuf::from(dir).join("settings.json"));
    }
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base.map(|b| b.join("PSP-Controller").join("settings.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(program: &str, folder: &str, title: &str) -> Option<Choice> {
        Some(Choice::Window { program: program.into(), folder: folder.into(), title: title.into() })
    }

    #[test]
    fn changes_to_builtins_and_new_profiles_are_kept_and_read_back() {
        let dir = std::env::temp_dir().join(format!("pspcontroller-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut s = Settings::default();
        assert_eq!(s.current_profile().id, profiles::DEFAULT_ID);
        let mut arrows = s.current_profile();
        arrows.buttons.insert("cross".into(), "Enter".into());
        s.save_profile(arrows);
        let mut mine = profiles::keyboard_wasd();
        mine.id = s.new_id("My Game!");
        mine.name = "My Game!".into();
        mine.builtin = false;
        assert_eq!(mine.id, "my-game");
        s.save_profile(mine);
        s.select_profile("my-game");
        s.choose(window("MyGame.exe", "My Game", "My Game"));
        s.save(&path).unwrap();

        let back = Settings::load(&path);
        assert_eq!(back, s);
        let all = back.all_profiles();
        assert_eq!(all.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["keyboard-arrows", "keyboard-wasd", "gamepad", "mouse", "mouse-wasd", "my-game"]);
        assert_eq!(all[0].key_for("cross"), "Enter");
        assert_eq!(back.new_id("My Game!"), "my-game-2");
        assert_eq!(back.game_for("mygame.EXE", "my game").map(|g| g.profile.as_str()), Some("my-game"));

        // Undoing the changes to a built-in brings it back as it came.
        let mut back = back;
        back.remove_profile(profiles::DEFAULT_ID);
        assert_eq!(back.profile(profiles::DEFAULT_ID).unwrap().key_for("cross"), "KeyZ");
        // Deleting the player's profile forgets the games played with it.
        back.remove_profile("my-game");
        assert_eq!(back.current, profiles::DEFAULT_ID);
        assert!(back.games.is_empty());
        assert_eq!(back.choice, window("MyGame.exe", "My Game", "My Game"), "the picture stays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_file_gives_the_defaults() {
        let dir = std::env::temp_dir().join(format!("pspcontroller-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn choosing_a_games_window_picks_the_profile_it_was_played_with() {
        let mut s = Settings::default();
        // A new game: the profile in use stays, and is remembered for it.
        s.select_profile("keyboard-wasd");
        s.choose(window("Hollow.exe", "Hollow", "Hollow"));
        assert_eq!(s.current, "keyboard-wasd");
        // Changing the profile while it is chosen: remembered too.
        s.select_profile("gamepad");
        // Another game, with another profile.
        s.choose(window("Game.exe", "Lantern Keep", "Lantern Keep"));
        s.select_profile("keyboard-arrows");
        // Back to the first: its profile comes back by itself.
        s.choose(window("hollow.exe", "hollow", "Hollow - chapter 2"));
        assert_eq!(s.current, "gamepad");
        assert_eq!(s.games[&game_key("Hollow.exe", "Hollow")].title, "Hollow - chapter 2");
        // Two RPG Maker games share Game.exe; their folders tell them apart.
        s.choose(window("Game.exe", "Moonlit Road", "Moonlit Road"));
        assert_eq!(s.current, "gamepad", "a new game keeps the profile in use");
        s.select_profile("mouse");
        s.choose(window("Game.exe", "Lantern Keep", "Lantern Keep"));
        assert_eq!(s.current, "keyboard-arrows");
        // The whole screen and the test picture change no profile and are no game.
        s.choose(Some(Choice::Screen));
        s.choose(Some(Choice::Test));
        s.choose(None);
        assert_eq!((s.current.as_str(), s.games.len()), ("keyboard-arrows", 3));
        s.forget_game(&game_key("Game.exe", "Moonlit Road"));
        assert_eq!(s.games.len(), 2);
    }

    /// The file the first version left behind: its current profile and the windows
    /// chosen for it are gone from the app.
    #[test]
    fn settings_naming_profiles_that_are_gone_fall_back_to_the_default() {
        let first = r#"{
          "profiles": [],
          "current": "chained-echoes",
          "choices": {
            "chained-echoes": { "kind": "window", "program": "Chained Echoes.exe", "title": "Chained Echoes" },
            "general": { "kind": "window", "program": "Discord.exe", "title": "Somewhere - Discord" }
          },
          "keysOnlyToGame": false
        }"#;
        let s = Settings::from_json(first);
        assert_eq!(s.current, profiles::DEFAULT_ID);
        assert_eq!(s.current_profile().id, profiles::DEFAULT_ID);
        assert_eq!(s.choice, None);
        assert!(s.games.is_empty() && s.choices.is_empty() && s.profiles.is_empty());
        assert!(!s.keys_only_to_game, "what still means something is kept");
        let saved = serde_json::to_string(&s).unwrap();
        assert!(!saved.contains("choices") && !saved.contains("chained"), "{saved}");

        // The same with "general" in use, and changed copies of the old built-in profiles.
        let later = r#"{
          "profiles": [
            { "id": "chained-echoes", "name": "Chained Echoes", "builtin": true, "programs": ["chained echoes.exe"], "buttons": { "cross": "Enter" } },
            { "id": "general", "name": "Any game", "builtin": true, "buttons": { "cross": "Space" } }
          ],
          "current": "general",
          "choices": { "general": { "kind": "window", "program": "Discord.exe", "title": "Somewhere - Discord" } },
          "keysOnlyToGame": true
        }"#;
        let s = Settings::from_json(later);
        assert_eq!(s.current, profiles::DEFAULT_ID);
        assert!(s.profiles.is_empty(), "copies of profiles the app no longer has are dropped");
        assert_eq!(s.all_profiles().len(), profiles::builtins().len());
        assert_eq!(s.choice, None);
    }

    /// A first-version file with the player's own profile: it stays in use, its window becomes
    /// the picture and its game is remembered with it.
    #[test]
    fn the_first_versions_own_profiles_and_windows_are_kept() {
        let first = r#"{
          "profiles": [ { "id": "mine", "name": "Mine", "builtin": false, "programs": ["mine.exe"], "buttons": { "cross": "KeyJ" } } ],
          "current": "mine",
          "choices": {
            "mine": { "kind": "window", "program": "Mine.exe", "title": "Mine" },
            "termina": { "kind": "screen" }
          }
        }"#;
        let s = Settings::from_json(first);
        assert_eq!(s.current, "mine");
        assert_eq!(s.current_profile().key_for("cross"), "KeyJ");
        assert_eq!(s.choice, Some(Choice::Window { program: "Mine.exe".into(), title: "Mine".into(), folder: String::new() }));
        assert_eq!(s.game_for("MINE.exe", "Any Folder").map(|g| g.profile.as_str()), Some("mine"), "found by name alone");

        // A remembered game whose profile was deleted by hand is forgotten.
        let gone = r#"{ "current": "keyboard-wasd", "games": { "x.exe": { "program": "X.exe", "profile": "deleted" } } }"#;
        let s = Settings::from_json(gone);
        assert_eq!(s.current, "keyboard-wasd");
        assert!(s.games.is_empty());
    }
}
