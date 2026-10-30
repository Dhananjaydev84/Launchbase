//! Saved lists, stored as JSON in %APPDATA%\Launchbase\config.json.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AppKind {
    Exe,
    Store,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub kind: AppKind,
    /// Full .exe path for `Exe`, AppUserModelID for `Store`.
    pub target: String,
    pub enabled: bool,
    /// If the app is still running after the gentle close, Close all ends it.
    #[serde(default)]
    pub force_stop: bool,
    /// PNG data URL, extracted when the app is added.
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppList {
    pub id: String,
    pub name: String,
    pub apps: Vec<AppEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub version: u32,
    pub lists: Vec<AppList>,
    pub selected_list_id: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        let list = AppList { id: new_id(), name: "Default".into(), apps: Vec::new() };
        Config { version: 1, selected_list_id: Some(list.id.clone()), lists: vec![list] }
    }
}

impl Config {
    /// Keeps the invariants the UI relies on: at least one list, and a valid selection.
    fn normalize(mut self) -> Self {
        if self.lists.is_empty() {
            return Config::default();
        }
        let valid = self
            .selected_list_id
            .as_ref()
            .is_some_and(|id| self.lists.iter().any(|l| &l.id == id));
        if !valid {
            self.selected_list_id = Some(self.lists[0].id.clone());
        }
        self
    }

    pub fn selected_list(&self) -> Option<&AppList> {
        let id = self.selected_list_id.as_ref()?;
        self.lists.iter().find(|l| &l.id == id)
    }
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

fn config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Launchbase")
}

fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn load() -> Config {
    let path = config_path();
    let Ok(text) = fs::read_to_string(&path) else {
        return Config::default();
    };
    match serde_json::from_str::<Config>(&text) {
        Ok(cfg) => cfg.normalize(),
        Err(_) => {
            // Keep the unreadable file around instead of silently losing the user's lists.
            let _ = fs::copy(&path, path.with_extension("json.bak"));
            Config::default()
        }
    }
}

pub fn save(cfg: &Config) -> Result<(), String> {
    let dir = config_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    // Write to a temp file then rename, so a crash mid-write never corrupts the config.
    let tmp = dir.join("config.json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("Could not save settings: {e}"))?;
    fs::rename(&tmp, config_path()).map_err(|e| format!("Could not save settings: {e}"))
}
