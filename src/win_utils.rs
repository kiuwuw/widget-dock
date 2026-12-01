use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
use windows::core::{PCWSTR, PWSTR};
#[cfg(target_os = "windows")]
use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM};
#[cfg(target_os = "windows")]
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
#[cfg(target_os = "windows")]
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};
#[cfg(target_os = "windows")]
use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
#[cfg(target_os = "windows")]
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow,
    ShowWindow, SW_RESTORE, SW_SHOW,
};

#[cfg(target_os = "windows")]
pub fn get_running_processes() -> HashMap<String, Vec<u32>> {
    let mut map: HashMap<String, Vec<u32>> = HashMap::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return map;
        };
        let mut entry = PROCESSENTRY32W::default();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
                map.entry(name).or_default().push(entry.th32ProcessID);

                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    map
}

#[cfg(not(target_os = "windows"))]
pub fn get_running_processes() -> HashMap<String, Vec<u32>> {
    HashMap::new()
}

pub fn exe_filename_lower(exe_path: &str) -> String {
    Path::new(exe_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase()
}

#[cfg(target_os = "windows")]
struct FocusData {
    pids: Vec<u32>,
    focused: bool,
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn enum_windows_focus_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let data = &mut *(lparam.0 as *mut FocusData);
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if data.pids.contains(&pid) && IsWindowVisible(hwnd).as_bool() {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = SetForegroundWindow(hwnd);
        data.focused = true;
        return BOOL(0);
    }
    BOOL(1)
}

pub fn launch_or_focus(exe_path: &str) -> Result<String, String> {
    let path = Path::new(exe_path);
    if !path.exists() {
        return Err(format!("File tidak ditemukan: {}", exe_path));
    }

    let name_lower = exe_filename_lower(exe_path);
    let procs = get_running_processes();

    #[cfg(target_os = "windows")]
    if let Some(pids) = procs.get(&name_lower) {
        if !pids.is_empty() {
            let mut data = FocusData {
                pids: pids.clone(),
                focused: false,
            };
            unsafe {
                let _ = EnumWindows(
                    Some(enum_windows_focus_cb),
                    LPARAM(&mut data as *mut FocusData as isize),
                );
            }
            if data.focused {
                return Ok("focused".to_string());
            }
            // Headless / background toggle app (no visible window): clicking again toggles it OFF
            kill_app(exe_path)?;
            return Ok("toggled_off".to_string());
        }
    }

    let mut cmd = Command::new(path);
    if let Some(parent) = path.parent() {
        cmd.current_dir(parent);
    }
    #[cfg(target_os = "windows")]
    {
        const DETACHED_PROCESS: u32 = 0x00000008;
        cmd.creation_flags(DETACHED_PROCESS);
    }
    cmd.spawn()
        .map_err(|e| format!("Gagal menjalankan {}: {}", exe_path, e))?;
    Ok("launched".to_string())
}

#[cfg(target_os = "windows")]
pub fn kill_app(exe_path: &str) -> Result<(), String> {
    let name_lower = exe_filename_lower(exe_path);
    let procs = get_running_processes();
    let Some(pids) = procs.get(&name_lower) else {
        return Ok(());
    };

    for &pid in pids {
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(handle, 1);
                let _ = CloseHandle(handle);
            }
        }
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn kill_app(_exe_path: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn set_auto_start(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_str = format!("\"{}\"", exe.to_string_lossy());

    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = "WidgetDock\0".encode_utf16().collect();

    unsafe {
        let mut hkey = HKEY::default();
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if status.is_err() {
            return Err(format!("Gagal membuka registry Run: {:?}", status));
        }

        let res = if enabled {
            let mut val_utf16: Vec<u16> = exe_str.encode_utf16().collect();
            val_utf16.push(0);
            let bytes = std::slice::from_raw_parts(
                val_utf16.as_ptr() as *const u8,
                val_utf16.len() * 2,
            );
            RegSetValueExW(hkey, PCWSTR(value_name.as_ptr()), 0, REG_SZ, Some(bytes))
        } else {
            RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr()))
        };

        let _ = RegCloseKey(hkey);
        if res.is_err() && enabled {
            return Err(format!("Gagal menulis registry Run: {:?}", res));
        }
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn set_auto_start(_enabled: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn pick_exe_file() -> Option<String> {
    let mut file_buf = vec![0u16; 1024];
    let filter: Vec<u16> = "Executable (*.exe)\0*.exe\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Pilih Aplikasi / Widget (.exe)\0"
        .encode_utf16()
        .collect();

    let mut ofn = OPENFILENAMEW::default();
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.lpstrFilter = PCWSTR(filter.as_ptr());
    ofn.lpstrFile = PWSTR(file_buf.as_mut_ptr());
    ofn.nMaxFile = file_buf.len() as u32;
    ofn.lpstrTitle = PCWSTR(title.as_ptr());
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

    unsafe {
        if GetOpenFileNameW(&mut ofn).as_bool() {
            let len = file_buf
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(file_buf.len());
            let selected = String::from_utf16_lossy(&file_buf[..len]);
            if !selected.is_empty() {
                return Some(selected);
            }
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
pub fn pick_exe_file() -> Option<String> {
    None
}

pub fn open_folder_of_exe(exe_path: &str) -> Result<(), String> {
    let path = Path::new(exe_path);
    let folder = path.parent().unwrap_or(path);
    Command::new("explorer")
        .arg(folder)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
