//! Thin, safe-ish wrappers around the Win32 APIs used by the app.
//!
//! All potentially blocking or COM-related work lives in `process` worker
//! threads; this module only contains small helpers used by the UI thread.

use crate::utils::wide;
use std::mem::size_of;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, HANDLE, HWND,
    WAIT_OBJECT_0,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::System::Registry::{
    RegDeleteValueW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    KEY_SET_VALUE, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub const WINDOW_TITLE: &str = "EndTask";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "EndTask";
const INSTANCE_MUTEX: &str = r"Local\EndTask.Instance.9B72E6F3";
const INSTANCE_EVENT: &str = r"Local\EndTask.ShowWindow.9B72E6F3";

pub fn win32_error(e: &windows::core::Error) -> String {
    let code = e.code().0 as u32;
    let text = e.message();
    if text.is_empty() {
        tr_format!("lỗi 0x{code:08X}", "error 0x{code:08X}")
    } else {
        format!("{} (0x{code:08X})", text.trim_end_matches('.'))
    }
}

/// Apply Windows 11 rounded corners and dark-mode window chrome.
/// Failures are expected (and harmless) on Windows 10.
pub fn apply_window_chrome(hwnd: HWND, dark: bool) {
    unsafe {
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &round as *const _ as *const _,
            size_of::<i32>() as u32,
        );

        let dark_value: i32 = i32::from(dark);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_value as *const _ as *const _,
            size_of::<i32>() as u32,
        );

        // Let the window manager use the system border color instead of a
        // bright 1px frame around the custom-painted surface.
        let no_border: u32 = 0xFFFF_FFFE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &no_border as *const _ as *const _,
            size_of::<u32>() as u32,
        );
    }
}

fn read_reg_string(root: HKEY, subkey: &str, value: &str) -> Option<String> {
    let subkey = wide(subkey);
    let value = wide(value);
    let mut buf = [0u16; 1024];
    let mut size = (buf.len() * size_of::<u16>()) as u32;
    let status = unsafe {
        RegGetValueW(
            root,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
    };
    if status.0 != 0 {
        return None;
    }
    let len = (size as usize / size_of::<u16>()).min(buf.len());
    Some(crate::utils::from_wide(&buf[..len]))
}

fn read_reg_dword(root: HKEY, subkey: &str, value: &str) -> Option<u32> {
    let subkey = wide(subkey);
    let value = wide(value);
    let mut data: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            root,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut _ as *mut _),
            Some(&mut size),
        )
    };
    (status.0 == 0).then_some(data)
}

pub fn windows_build_number() -> u32 {
    read_reg_string(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuildNumber",
    )
    .and_then(|s| s.parse().ok())
    .unwrap_or(0)
}

pub fn windows_version_label() -> String {
    let build = windows_build_number();
    let name = if build >= 22_000 {
        "Windows 11"
    } else {
        "Windows 10"
    };
    let ubr = read_reg_dword(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "UBR",
    )
    .unwrap_or(0);
    if build == 0 {
        name.to_owned()
    } else if ubr > 0 {
        tr_format!(
            "{name} · bản dựng {build}.{ubr}",
            "{name} · build {build}.{ubr}"
        )
    } else {
        tr_format!("{name} · bản dựng {build}", "{name} · build {build}")
    }
}

/// True when the per-user Run entry points at this executable.
pub fn is_start_with_windows_enabled() -> bool {
    let Some(value) = read_reg_string(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE) else {
        return false;
    };
    let exe = std::env::current_exe().unwrap_or_default();
    value
        .to_lowercase()
        .contains(&exe.to_string_lossy().to_lowercase())
}

pub fn set_start_with_windows(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let quoted = format!("\"{}\" --tray", exe.display());
    unsafe {
        if enabled {
            let subkey = wide(RUN_KEY);
            let mut key = HKEY::default();

            let status = windows::Win32::System::Registry::RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                None,
                PCWSTR::null(),
                windows::Win32::System::Registry::REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut key,
                None,
            );
            if status.0 != 0 {
                return Err(tr_format!(
                    "Không mở được khóa đăng ký khởi động (lỗi {})",
                    "Could not open the startup registry key (error {})",
                    status.0
                ));
            }
            let value_name = wide(RUN_VALUE);
            let data = wide(&quoted);
            let bytes = std::slice::from_raw_parts(
                data.as_ptr() as *const u8,
                data.len() * size_of::<u16>(),
            );
            let status =
                RegSetValueExW(key, PCWSTR(value_name.as_ptr()), None, REG_SZ, Some(bytes));
            let _ = windows::Win32::System::Registry::RegCloseKey(key);
            if status.0 != 0 {
                return Err(tr_format!(
                    "Không bật được khởi động cùng Windows (lỗi {})",
                    "Could not enable startup (error {})",
                    status.0
                ));
            }
        } else {
            let subkey = wide(RUN_KEY);
            let mut key = HKEY::default();
            let status = windows::Win32::System::Registry::RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                None,
                KEY_SET_VALUE,
                &mut key,
            );
            if status.0 == 0 {
                let value_name = wide(RUN_VALUE);
                let result = RegDeleteValueW(key, PCWSTR(value_name.as_ptr()));
                let _ = windows::Win32::System::Registry::RegCloseKey(key);
                if result.0 != 0 && result != ERROR_FILE_NOT_FOUND {
                    return Err(tr_format!(
                        "Không tắt được khởi động cùng Windows (lỗi {})",
                        "Could not disable startup (error {})",
                        result.0
                    ));
                }
            } else if status != ERROR_FILE_NOT_FOUND {
                return Err(tr_format!(
                    "Không mở được khóa đăng ký khởi động (lỗi {})",
                    "Could not open the startup registry key (error {})",
                    status.0
                ));
            }
        }
    }
    Ok(())
}

/// Open Explorer with the given file selected.
pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(tr!(
            "Tệp ứng dụng không còn tồn tại.",
            "The application file no longer exists."
        )
        .to_owned());
    }
    let params = format!("/select,\"{}\"", path.display());
    let verb = wide("open");
    let file = wide("explorer.exe");
    let params = wide(&params);
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR(params.as_ptr()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        Err(tr!(
            "Không mở được File Explorer.",
            "Could not open File Explorer."
        )
        .to_owned())
    } else {
        Ok(())
    }
}

pub enum InstanceResult {
    Primary(InstanceGuard),
    /// Another instance was already running; it has been asked to show itself.
    Secondary,
}

/// Keep this guard alive for the entire process lifetime.
pub struct InstanceGuard {
    mutex: HANDLE,
    show_event: HANDLE,
    listener: Option<std::thread::JoinHandle<()>>,
    signal: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl InstanceGuard {
    pub fn show_event(&self) -> HANDLE {
        self.show_event
    }
    pub fn listen(&mut self, ctx: egui::Context) {
        let handle = self.show_event.0 as usize;
        let signal = self.signal.clone();
        self.listener = Some(std::thread::spawn(move || {
            while unsafe { WaitForSingleObject(HANDLE(handle as *mut _), u32::MAX) }
                == WAIT_OBJECT_0
            {
                if std::sync::Arc::strong_count(&signal) == 1 {
                    break;
                }
                signal.store(true, std::sync::atomic::Ordering::Release);
                ctx.request_repaint();
            }
        }));
    }
    pub fn take_show_signal(&self) -> bool {
        self.signal.swap(false, std::sync::atomic::Ordering::AcqRel)
    }
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        unsafe {
            self.signal = Default::default();
            let _ = SetEvent(self.show_event);
            if let Some(thread) = self.listener.take() {
                let _ = thread.join();
            }
            let _ = CloseHandle(self.show_event);
            let _ = CloseHandle(self.mutex);
        }
    }
}

pub fn acquire_single_instance() -> Result<InstanceResult, String> {
    let mutex_name = wide(INSTANCE_MUTEX);
    let event_name = wide(INSTANCE_EVENT);
    unsafe {
        let mutex =
            CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr())).map_err(|e| win32_error(&e))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(mutex);
            if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(event_name.as_ptr())) {
                let _ = SetEvent(event);
                let _ = CloseHandle(event);
            }
            return Ok(InstanceResult::Secondary);
        }

        let show_event =
            CreateEventW(None, false, false, PCWSTR(event_name.as_ptr())).map_err(|e| {
                let _ = CloseHandle(mutex);
                win32_error(&e)
            })?;
        Ok(InstanceResult::Primary(InstanceGuard {
            mutex,
            show_event,
            listener: None,
            signal: Default::default(),
        }))
    }
}

/// Self-reported memory usage, used by the About section.
pub fn own_memory_bytes() -> Option<u64> {
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let mut counters = PROCESS_MEMORY_COUNTERS::default();
        let ok = K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        );
        ok.as_bool().then_some(counters.WorkingSetSize as u64)
    }
}

pub fn restore_position(hwnd: HWND, (x, y): (f32, f32)) {
    use windows::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONULL},
        UI::WindowsAndMessaging::*,
    };
    let (x, y) = (x as i32, y as i32);
    unsafe {
        if !MonitorFromPoint(
            POINT {
                x: x.saturating_add(48),
                y: y.saturating_add(16),
            },
            MONITOR_DEFAULTTONULL,
        )
        .0
        .is_null()
        {
            let _ = SetWindowPos(
                hwnd,
                None,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}
pub fn position(hwnd: HWND) -> Option<(f32, f32)> {
    let mut rect = Default::default();
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rect).ok()?;
    }
    Some((rect.left as f32, rect.top as f32))
}
