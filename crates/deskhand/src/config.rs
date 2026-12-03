//! `~/.config/deskhand/config.toml`: accounts (URL and login, never the token) and window state.

use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    /// One account in the MVP; a list so more can be added without changing the format.
    pub accounts: Vec<AccountConfig>,
    pub window: WindowState,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AccountConfig {
    /// As typed by the agent, normalized (no trailing slash).
    pub url: String,
    /// The agent's login, for the account menu. The keyring entry is keyed by the URL.
    pub login: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    /// Widths of the views pane and the ticket list, in logical pixels.
    pub views_width: f32,
    pub list_width: f32,
    /// The ticket's sidebar, right of the thread: its width and whether it is shown.
    pub sidebar_width: f32,
    pub sidebar_open: bool,
    /// The overview open when the app was closed (its `link`).
    pub last_view: Option<String>,
    /// Height of the open reply editor under the thread.
    pub reply_height: f32,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: 1280.0,
            height: 800.0,
            views_width: 220.0,
            list_width: 480.0,
            sidebar_width: 280.0,
            sidebar_open: true,
            last_view: None,
            reply_height: 300.0,
        }
    }
}

impl Config {
    pub fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("deskhand").join("config.toml"))
    }

    /// The saved config, or the default one if there is none yet. A file that does not parse is an error rather
    /// than silently replaced, so the agent's settings are not lost.
    pub fn load() -> io::Result<Self> {
        let Some(path) = Self::path() else {
            return Ok(Self::default());
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).map_err(|e| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{}: {e}", path.display()),
                )
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// Written to a temporary file and renamed, so a crash never leaves half a config.
    pub fn save(&self) -> io::Result<()> {
        let path = Self::path().ok_or_else(|| io::Error::other("no config directory"))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string_pretty(self).map_err(io::Error::other)?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, path)
    }

    pub fn account(&self) -> Option<&AccountConfig> {
        self.accounts.first()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_accounts_and_window() {
        let mut config = Config::default();
        config.accounts.push(AccountConfig {
            url: "https://zammad.example.com".into(),
            login: "agent".into(),
        });
        config.window.last_view = Some("my_assigned".into());
        let text = toml::to_string_pretty(&config).unwrap();
        assert!(!text.contains("token"));
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.account().unwrap().login, "agent");
        assert_eq!(back.window.last_view.as_deref(), Some("my_assigned"));
    }

    #[test]
    fn missing_fields_take_defaults() {
        let config: Config = toml::from_str("[window]\nwidth = 900.0\n").unwrap();
        assert_eq!(config.window.width, 900.0);
        assert_eq!(config.window.views_width, 220.0);
        assert!(config.accounts.is_empty());
    }
}
