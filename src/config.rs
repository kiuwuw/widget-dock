use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomApp {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub exe_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DockConfig {
    pub edge: String, // "right" | "left"
    pub auto_start: bool,
    pub projects_dir: String,
    pub pinned: Vec<String>,
    pub hidden: Vec<String>,
    pub custom_apps: Vec<CustomApp>,
    pub custom_names: HashMap<String, String>,
    pub custom_icons: HashMap<String, String>,
}

impl Default for DockConfig {
    fn default() -> Self {
        Self {
            edge: "right".to_string(),
            auto_start: true,
            projects_dir: r"D:\Projekan Ai".to_string(),
            pinned: Vec::new(),
            hidden: Vec::new(),
            custom_apps: Vec::new(),
            custom_names: HashMap::new(),
            custom_icons: HashMap::new(),
        }
    }
}

pub fn config_path() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let dir = PathBuf::from(appdata).join("widget-dock");
        let _ = fs::create_dir_all(&dir);
        return dir.join("config.json");
    }
    PathBuf::from("widget-dock-config.json")
}

pub fn load_config() -> DockConfig {
    let path = config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<DockConfig>(&raw) {
            return cfg;
        }
    }
    let cfg = DockConfig::default();
    save_config(&cfg);
    cfg
}

pub fn save_config(cfg: &DockConfig) {
    let path = config_path();
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(path, json);
    }
}
