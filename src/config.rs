use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

const CONFIG_FILE: &str = "config.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub overlay_pos: Option<[f32; 2]>,
    pub opacity: f32,
    pub history_count: usize,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            overlay_pos: None,
            opacity: 0.88,
            history_count: 5,
        }
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let Some(path) = config_path() else {
            return Self::default();
        };
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}

fn config_path() -> Option<PathBuf> {
    ProjectDirs::from("com", "newgamer62", "valotrack-rs")
        .map(|dirs| dirs.config_dir().join(CONFIG_FILE))
}
