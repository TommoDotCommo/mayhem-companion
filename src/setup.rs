//! What has to be right on this PC before anything shows up over a match: where League is, how its window
//! is set, and whether Windows can read the cards. Also whether the app starts with Windows.
use std::path::{Path, PathBuf};

/// How League's window is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowMode {
    /// Nothing can draw over it.
    Fullscreen,
    Windowed,
    Borderless,
}

/// What was found, the last time somebody looked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// League's folder.
    pub league: Option<String>,
    /// Not there before the first match.
    pub window: Option<WindowMode>,
    /// What the cards are written in, or what's missing to read them.
    pub reads: Option<Result<String, String>>,
}

pub fn is_league(dir: &str) -> bool {
    let dir = Path::new(dir);
    !dir.as_os_str().is_empty() && ["LeagueClient.exe", "lockfile"].iter().any(|f| dir.join(f).is_file())
}

/// Every folder Riot's own list of installed games has, the public server's League first.
fn installed(list: &str) -> Vec<String> {
    let list: serde_json::Value = serde_json::from_str(list).unwrap_or_default();
    let mut dirs: Vec<String> =
        list["associated_client"].as_object().into_iter().flatten().map(|(dir, _)| dir.trim_end_matches('/').replace('/', "\\")).collect();
    dirs.sort_by_key(|dir| (dir.to_ascii_uppercase().contains("PBE"), dir.clone()));
    dirs
}

/// Where Riot's launcher says League is.
pub fn find_league() -> Option<String> {
    let list = PathBuf::from(std::env::var_os("ProgramData")?).join("Riot Games").join("RiotClientInstalls.json");
    installed(&std::fs::read_to_string(list).ok()?).into_iter().find(|dir| is_league(dir))
}

fn mode_in(game_cfg: &str) -> Option<WindowMode> {
    let value = game_cfg.lines().find_map(|l| {
        let (name, value) = l.split_once('=')?;
        name.trim().eq_ignore_ascii_case("WindowMode").then(|| value.trim())
    })?;
    match value {
        "0" => Some(WindowMode::Fullscreen),
        "1" => Some(WindowMode::Windowed),
        "2" => Some(WindowMode::Borderless),
        _ => None,
    }
}

pub fn window_mode(league: &str) -> Option<WindowMode> {
    mode_in(&std::fs::read_to_string(Path::new(league).join("Config").join("game.cfg")).ok()?)
}

/// `en_AU` in the client's own settings.
fn locale_in(settings: &str) -> Option<&str> {
    let value = settings.lines().find_map(|l| l.trim().strip_prefix("locale:"))?;
    Some(value.trim().trim_matches('"')).filter(|v| !v.is_empty())
}

pub fn locale(league: &str) -> Option<String> {
    locale_in(&std::fs::read_to_string(Path::new(league).join("Config").join("LeagueClientSettings.yaml")).ok()?).map(String::from)
}

#[cfg(windows)]
mod autostart {
    use windows::core::{w, PCWSTR};
    use windows::Win32::System::Registry::*;

    const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    const RUN_VALUE: PCWSTR = w!("AramMayhem");

    /// Whether the app starts with Windows.
    pub fn starts_with_windows() -> bool {
        unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_READ, &mut key).is_err() {
                return false;
            }
            let found = RegQueryValueExW(key, RUN_VALUE, None, None, None, None).is_ok();
            let _ = RegCloseKey(key);
            found
        }
    }

    pub fn start_with_windows(on: bool) {
        unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_SET_VALUE, &mut key).is_err() {
                return;
            }
            if on {
                let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
                let cmd: Vec<u16> = format!("\"{exe}\" --background").encode_utf16().chain(Some(0)).collect();
                let bytes = std::slice::from_raw_parts(cmd.as_ptr() as *const u8, cmd.len() * 2);
                let _ = RegSetValueExW(key, RUN_VALUE, 0, REG_SZ, Some(bytes));
            } else {
                let _ = RegDeleteValueW(key, RUN_VALUE);
            }
            let _ = RegCloseKey(key);
        }
    }
}
#[cfg(windows)]
pub use autostart::{start_with_windows, starts_with_windows};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn league_is_found_where_riot_says_it_is() {
        let list = r#"{"associated_client": {"D:/Games/League of Legends (PBE)/": "x", "E:/Games/VALORANT/live/": "x", "D:/Games/League of Legends/": "x"}, "rc_default": "C:/x"}"#;
        assert_eq!(installed(list), [r"D:\Games\League of Legends", r"E:\Games\VALORANT\live", r"D:\Games\League of Legends (PBE)"]);
        assert!(installed("").is_empty());
        assert!(installed("{}").is_empty());
        assert!(installed(r#"{"associated_client": []}"#).is_empty());
    }

    #[test]
    fn only_a_folder_with_the_client_in_it_is_league() {
        let dir = std::env::temp_dir().join(format!("mayhem-league-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let name = dir.to_str().unwrap();
        assert!(!is_league(name));
        assert!(!is_league(""));
        std::fs::write(dir.join("LeagueClient.exe"), "").unwrap();
        assert!(is_league(name));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn window_mode_is_read_from_the_games_settings() {
        assert_eq!(mode_in("[General]\r\nWidth=1920\r\nWindowMode=2\r\n"), Some(WindowMode::Borderless));
        assert_eq!(mode_in("windowmode = 0"), Some(WindowMode::Fullscreen));
        assert_eq!(mode_in("WindowMode=1"), Some(WindowMode::Windowed));
        assert_eq!(mode_in("WindowMode=7"), None);
        assert_eq!(mode_in("ShowWindowMode=1"), None);
        assert_eq!(mode_in(""), None);
    }

    #[test]
    fn the_clients_language_is_read_from_its_settings() {
        assert_eq!(locale_in("install:\n    globals:\n        locale: \"de_DE\"\n        region: \"EUW\""), Some("de_DE"));
        assert_eq!(locale_in("        locales:\n        - \"en_AU\""), None);
        assert_eq!(locale_in("locale: \"\""), None);
    }
}
