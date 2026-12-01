use crate::config::DockConfig;
use crate::win_utils::{exe_filename_lower, get_running_processes};
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct ShortcutItem {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub icon_url: Option<String>,
    pub accent: String,
    pub exe_path: String,
    pub running: bool,
    pub pinned: bool,
    pub is_custom: bool,
    pub folder_name: String,
}

fn to_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn file_to_data_url(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    let mime = match ext.as_str() {
        "ico" => "image/x-icon",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        _ => return None,
    };
    let bytes = fs::read(path).ok()?;
    if bytes.is_empty() || bytes.len() > 512 * 1024 {
        return None;
    }
    Some(format!("data:{};base64,{}", mime, to_base64(&bytes)))
}

fn find_icon_in_project(project_dir: &Path) -> Option<String> {
    let candidates = [
        "icons/icon.png",
        "assets/icon.png",
        "assets/icon_32.png",
        "icons/icon.ico",
        "assets/icon.ico",
        "icon.png",
        "icon.ico",
    ];
    for rel in candidates {
        let p = project_dir.join(rel);
        if p.is_file() {
            if let Some(url) = file_to_data_url(&p) {
                return Some(url);
            }
        }
    }
    for sub in ["icons", "assets"] {
        let dir = project_dir.join(sub);
        if dir.is_dir() {
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_file() {
                        if let Some(url) = file_to_data_url(&p) {
                            return Some(url);
                        }
                    }
                }
            }
        }
    }
    None
}

fn smart_defaults(folder_name: &str) -> (String, String, String) {
    let lower = folder_name.to_lowercase();
    if lower.contains("spotify") {
        return (
            "Spotify".to_string(),
            "🎵".to_string(),
            "#1DB954".to_string(),
        );
    }
    if lower.contains("barrier") {
        return (
            "Screen Barrier".to_string(),
            "🧊".to_string(),
            "#38BDF8".to_string(),
        );
    }
    if lower.contains("monitor") || lower.contains("layar") || lower.contains("screen") {
        return (
            "Layar 2".to_string(),
            "🖥️".to_string(),
            "#38BDF8".to_string(),
        );
    }
    if lower.contains("shutdown") || lower.contains("timer") || lower.contains("sleep") {
        return (
            "Timer Tidur".to_string(),
            "⏱️".to_string(),
            "#F59E0B".to_string(),
        );
    }
    if lower.contains("sound") || lower.contains("audio") || lower.contains("vol") {
        return (
            "Audio".to_string(),
            "🔊".to_string(),
            "#A855F7".to_string(),
        );
    }
    if lower.contains("note") || lower.contains("todo") {
        return (
            "Catatan".to_string(),
            "📝".to_string(),
            "#EC4899".to_string(),
        );
    }

    // Pretty title-case fallback from folder name
    let pretty = folder_name
        .split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");

    (
        if pretty.is_empty() {
            folder_name.to_string()
        } else {
            pretty
        },
        "⚡".to_string(),
        "#6366F1".to_string(),
    )
}

fn find_exe_in_project(project_dir: &Path, folder_name: &str) -> Option<PathBuf> {
    // 1. Prefer target\release\<folder_name>.exe
    let release_dir = project_dir.join("target").join("release");
    if release_dir.is_dir() {
        let exact = release_dir.join(format!("{}.exe", folder_name));
        if exact.is_file() {
            return Some(exact);
        }
        // Fallback: any .exe directly inside target\release\
        if let Ok(entries) = fs::read_dir(&release_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("exe") {
                    return Some(p);
                }
            }
        }
    }

    // 2. Check dist\<name>.exe
    let dist_dir = project_dir.join("dist");
    if dist_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&dist_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("exe") {
                    return Some(p);
                }
            }
        }
    }

    // 3. Check top-level .exe in project folder
    if let Ok(entries) = fs::read_dir(project_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("exe") {
                return Some(p);
            }
        }
    }

    None
}

pub fn discover_shortcuts(cfg: &DockConfig) -> Vec<ShortcutItem> {
    let running_procs = get_running_processes();
    let hidden_set: HashSet<&String> = cfg.hidden.iter().collect();
    let pinned_set: HashSet<&String> = cfg.pinned.iter().collect();
    let mut seen_paths: HashSet<String> = HashSet::new();
    let mut items: Vec<ShortcutItem> = Vec::new();

    let root = Path::new(&cfg.projects_dir);
    if root.is_dir() {
        if let Ok(entries) = fs::read_dir(root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let Some(folder_name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if folder_name.eq_ignore_ascii_case("widget-dock") || folder_name.starts_with('.') {
                    continue;
                }

                if let Some(exe_path) = find_exe_in_project(&path, folder_name) {
                    let exe_str = exe_path.to_string_lossy().to_string();
                    let id = format!("proj:{}", folder_name.to_lowercase());
                    if hidden_set.contains(&id) {
                        continue;
                    }
                    seen_paths.insert(exe_str.to_lowercase());

                    let (def_name, def_icon, accent) = smart_defaults(folder_name);
                    let name = cfg
                        .custom_names
                        .get(&id)
                        .cloned()
                        .unwrap_or(def_name);
                    let icon = cfg
                        .custom_icons
                        .get(&id)
                        .cloned()
                        .unwrap_or(def_icon);
                    let is_running = running_procs.contains_key(&exe_filename_lower(&exe_str));

                    let icon_url = if cfg.custom_icons.contains_key(&id) {
                        None
                    } else {
                        find_icon_in_project(&path)
                    };

                    items.push(ShortcutItem {
                        pinned: pinned_set.contains(&id),
                        id,
                        name,
                        icon,
                        icon_url,
                        accent,
                        exe_path: exe_str,
                        running: is_running,
                        is_custom: false,
                        folder_name: folder_name.to_string(),
                    });
                }
            }
        }
    }

    // Merge manual custom apps
    for app in &cfg.custom_apps {
        if hidden_set.contains(&app.id) || seen_paths.contains(&app.exe_path.to_lowercase()) {
            continue;
        }
        let is_running = running_procs.contains_key(&exe_filename_lower(&app.exe_path));
        let icon_url = Path::new(&app.exe_path)
            .parent()
            .and_then(find_icon_in_project);
        items.push(ShortcutItem {
            id: app.id.clone(),
            name: app.name.clone(),
            icon: app.icon.clone(),
            icon_url,
            accent: "#818CF8".to_string(),
            exe_path: app.exe_path.clone(),
            running: is_running,
            pinned: pinned_set.contains(&app.id),
            is_custom: true,
            folder_name: "Custom".to_string(),
        });
    }

    // Sort: pinned first, then running, then alphabetical
    items.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_discover_icons() {
        let cfg = DockConfig::default();
        let items = discover_shortcuts(&cfg);
        for item in items {
            println!(
                "ITEM: {} | id={} | icon_url_len={:?}",
                item.name,
                item.id,
                item.icon_url.as_ref().map(|s| s.len())
            );
        }
    }
}
