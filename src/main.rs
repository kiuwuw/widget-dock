#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod discovery;
mod win_utils;

use config::{load_config, save_config, CustomApp, DockConfig};
use discovery::{discover_shortcuts, ShortcutItem};
use serde::Serialize;
use std::sync::Mutex;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, LogicalPosition, LogicalSize, Manager, Position, Size, State, WebviewWindow};

const COLLAPSED_W: f64 = 18.0;
const COLLAPSED_H: f64 = 104.0;
const EXPANDED_W: f64 = 320.0;
const DEFAULT_EXPANDED_H: f64 = 380.0;

struct AppState {
    config: Mutex<DockConfig>,
    expanded: Mutex<bool>,
}

#[derive(Serialize)]
struct DockPayload {
    shortcuts: Vec<ShortcutItem>,
    edge: String,
    auto_start: bool,
    projects_dir: String,
    hidden_count: usize,
}

fn position_dock_window(win: &WebviewWindow, edge: &str, expanded: bool, height: f64) {
    let Ok(Some(monitor)) = win.primary_monitor() else {
        return;
    };
    let scale = monitor.scale_factor();
    let mon_size = monitor.size();
    let mon_pos = monitor.position();

    let screen_w = mon_size.width as f64 / scale;
    let screen_h = mon_size.height as f64 / scale;
    let origin_x = mon_pos.x as f64 / scale;
    let origin_y = mon_pos.y as f64 / scale;

    let (w, h) = if expanded {
        (EXPANDED_W, height.clamp(220.0, (screen_h - 60.0).max(260.0)))
    } else {
        (COLLAPSED_W, COLLAPSED_H)
    };

    let x = if edge == "left" {
        origin_x
    } else {
        origin_x + screen_w - w
    };
    let y = origin_y + ((screen_h - h) / 2.0).max(20.0);

    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = win.hwnd() {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
        };
        let px = (x * scale).round() as i32;
        let py = (y * scale).round() as i32;
        let pw = (w * scale).round() as i32;
        let ph = (h * scale).round() as i32;
        unsafe {
            let _ = SetWindowPos(
                HWND(hwnd.0),
                HWND(std::ptr::null_mut()),
                px,
                py,
                pw,
                ph,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
        return;
    }

    let _ = win.set_size(Size::Logical(LogicalSize {
        width: w,
        height: h,
    }));
    let _ = win.set_position(Position::Logical(LogicalPosition { x, y }));
}

#[tauri::command]
fn get_dock_data(state: State<'_, AppState>) -> Result<DockPayload, String> {
    let cfg = state.config.lock().map_err(|e| e.to_string())?.clone();
    let shortcuts = discover_shortcuts(&cfg);
    Ok(DockPayload {
        shortcuts,
        edge: cfg.edge,
        auto_start: cfg.auto_start,
        projects_dir: cfg.projects_dir,
        hidden_count: cfg.hidden.len(),
    })
}

#[tauri::command]
fn set_dock_expanded(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    expanded: bool,
    height: Option<f64>,
) -> Result<(), String> {
    let edge = state.config.lock().map_err(|e| e.to_string())?.edge.clone();
    if let Ok(mut exp) = state.expanded.lock() {
        *exp = expanded;
    }
    if let Some(win) = app.get_webview_window("main") {
        let h = height.unwrap_or(DEFAULT_EXPANDED_H);
        position_dock_window(&win, &edge, expanded, h);
    }
    Ok(())
}

#[tauri::command]
fn launch_or_focus_app(exe_path: String) -> Result<String, String> {
    win_utils::launch_or_focus(&exe_path)
}

#[tauri::command]
fn kill_running_app(exe_path: String) -> Result<(), String> {
    win_utils::kill_app(&exe_path)
}

#[tauri::command]
fn open_project_folder(exe_path: String) -> Result<(), String> {
    win_utils::open_folder_of_exe(&exe_path)
}

#[tauri::command]
fn toggle_pin_app(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut cfg = state.config.lock().map_err(|e| e.to_string())?;
    if let Some(pos) = cfg.pinned.iter().position(|x| x == &id) {
        cfg.pinned.remove(pos);
    } else {
        cfg.pinned.push(id);
    }
    save_config(&cfg);
    Ok(())
}

#[tauri::command]
fn hide_app(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut cfg = state.config.lock().map_err(|e| e.to_string())?;
    if !cfg.hidden.contains(&id) {
        cfg.hidden.push(id);
    }
    save_config(&cfg);
    Ok(())
}

#[tauri::command]
fn unhide_all_apps(state: State<'_, AppState>) -> Result<(), String> {
    let mut cfg = state.config.lock().map_err(|e| e.to_string())?;
    cfg.hidden.clear();
    save_config(&cfg);
    Ok(())
}

#[tauri::command]
fn pick_exe_dialog() -> Option<String> {
    win_utils::pick_exe_file()
}

#[tauri::command]
fn add_custom_app(
    state: State<'_, AppState>,
    name: String,
    icon: String,
    exe_path: String,
) -> Result<(), String> {
    let mut cfg = state.config.lock().map_err(|e| e.to_string())?;
    let id = format!(
        "custom:{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    );
    cfg.custom_apps.push(CustomApp {
        id,
        name: if name.trim().is_empty() {
            "App".to_string()
        } else {
            name.trim().to_string()
        },
        icon: if icon.trim().is_empty() {
            "🚀".to_string()
        } else {
            icon.trim().to_string()
        },
        exe_path,
    });
    save_config(&cfg);
    Ok(())
}

#[tauri::command]
fn remove_custom_app(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut cfg = state.config.lock().map_err(|e| e.to_string())?;
    cfg.custom_apps.retain(|a| a.id != id);
    cfg.pinned.retain(|p| p != &id);
    save_config(&cfg);
    Ok(())
}

#[tauri::command]
fn update_app_meta(
    state: State<'_, AppState>,
    id: String,
    name: String,
    icon: String,
) -> Result<(), String> {
    let mut cfg = state.config.lock().map_err(|e| e.to_string())?;
    if id.starts_with("custom:") {
        if let Some(app) = cfg.custom_apps.iter_mut().find(|a| a.id == id) {
            if !name.trim().is_empty() {
                app.name = name.trim().to_string();
            }
            if !icon.trim().is_empty() {
                app.icon = icon.trim().to_string();
            }
        }
    } else {
        if !name.trim().is_empty() {
            cfg.custom_names.insert(id.clone(), name.trim().to_string());
        }
        if !icon.trim().is_empty() {
            cfg.custom_icons.insert(id, icon.trim().to_string());
        }
    }
    save_config(&cfg);
    Ok(())
}

#[tauri::command]
fn update_settings(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    edge: Option<String>,
    auto_start: Option<bool>,
) -> Result<(), String> {
    let mut cfg = state.config.lock().map_err(|e| e.to_string())?;
    if let Some(e) = edge {
        if e == "left" || e == "right" {
            cfg.edge = e;
        }
    }
    if let Some(a) = auto_start {
        cfg.auto_start = a;
        let _ = win_utils::set_auto_start(a);
    }
    save_config(&cfg);

    let expanded = *state.expanded.lock().unwrap_or_else(|e| e.into_inner());
    let edge_now = cfg.edge.clone();
    drop(cfg);

    if let Some(win) = app.get_webview_window("main") {
        position_dock_window(&win, &edge_now, expanded, DEFAULT_EXPANDED_H);
    }
    Ok(())
}

fn main() {
    let cfg = load_config();
    let _ = win_utils::set_auto_start(cfg.auto_start);

    let initial_edge = cfg.edge.clone();
    let initial_autostart = cfg.auto_start;

    tauri::Builder::default()
        .manage(AppState {
            config: Mutex::new(cfg),
            expanded: Mutex::new(false),
        })
        .setup(move |app| {
            if let Some(win) = app.get_webview_window("main") {
                position_dock_window(&win, &initial_edge, false, DEFAULT_EXPANDED_H);
            }

            let toggle_item =
                MenuItem::with_id(app, "toggle", "Buka / Tutup Dock", true, None::<&str>)?;
            let rescan_item =
                MenuItem::with_id(app, "rescan", "Scan Ulang Project", true, None::<&str>)?;
            let flip_item = MenuItem::with_id(
                app,
                "flip_edge",
                "Pindah Sisi (Kanan / Kiri)",
                true,
                None::<&str>,
            )?;
            let autostart_item = CheckMenuItem::with_id(
                app,
                "autostart",
                "Auto-Start Windows",
                true,
                initial_autostart,
                None::<&str>,
            )?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "Keluar", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[
                    &toggle_item,
                    &rescan_item,
                    &flip_item,
                    &autostart_item,
                    &sep,
                    &quit_item,
                ],
            )?;

            let autostart_clone = autostart_item.clone();

            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Widget Dock — Projekan Ai")
                .menu(&menu)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let _ = tray.app_handle().emit("tray-toggle", ());
                    }
                })
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "toggle" => {
                        let _ = app.emit("tray-toggle", ());
                    }
                    "rescan" => {
                        let _ = app.emit("tray-rescan", ());
                    }
                    "flip_edge" => {
                        let state = app.state::<AppState>();
                        let new_edge = {
                            let mut cfg = state.config.lock().unwrap();
                            cfg.edge = if cfg.edge == "right" {
                                "left".to_string()
                            } else {
                                "right".to_string()
                            };
                            save_config(&cfg);
                            cfg.edge.clone()
                        };
                        let expanded = *state.expanded.lock().unwrap();
                        if let Some(win) = app.get_webview_window("main") {
                            position_dock_window(&win, &new_edge, expanded, DEFAULT_EXPANDED_H);
                        }
                        let _ = app.emit("tray-rescan", ());
                    }
                    "autostart" => {
                        let state = app.state::<AppState>();
                        let next = {
                            let mut cfg = state.config.lock().unwrap();
                            cfg.auto_start = !cfg.auto_start;
                            let _ = win_utils::set_auto_start(cfg.auto_start);
                            save_config(&cfg);
                            cfg.auto_start
                        };
                        let _ = autostart_clone.set_checked(next);
                        let _ = app.emit("tray-rescan", ());
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_dock_data,
            set_dock_expanded,
            launch_or_focus_app,
            kill_running_app,
            open_project_folder,
            toggle_pin_app,
            hide_app,
            unhide_all_apps,
            pick_exe_dialog,
            add_custom_app,
            remove_custom_app,
            update_app_meta,
            update_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while running widget-dock");
}
