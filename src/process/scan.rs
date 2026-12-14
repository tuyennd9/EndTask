//! Enumerates visible application windows and turns them into app rows.

use super::icon;
use super::model::{AppEntry, AppIcon, ProcessTarget, ScanOptions, Snapshot};
use super::safety::{self, SafetyContext};
use crate::utils::{from_wide, normalized_path, truncate_chars, wide};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::ffi::c_void;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use windows::core::{BOOL, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, PROPERTYKEY};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetShellWindow, GetWindow, GetWindowLongW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsHungAppWindow,
    IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WS_EX_TOOLWINDOW,
};

// PKEY_AppUserModel_ID is not exposed by the windows crate bindings.
const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
    pid: 5,
};

const VT_LPWSTR: u16 = 31;

fn children() -> HashMap<u32, Vec<u32>> {
    let mut table = HashMap::<u32, Vec<u32>>::new();
    unsafe {
        if let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut ok = Process32FirstW(snapshot, &mut entry).is_ok();
            while ok {
                table
                    .entry(entry.th32ParentProcessID)
                    .or_default()
                    .push(entry.th32ProcessID);
                ok = Process32NextW(snapshot, &mut entry).is_ok();
            }
            let _ = CloseHandle(snapshot);
        }
    }
    table
}

struct RawWindow {
    hwnd: HWND,
    title: String,
    host_pid: u32,
    not_responding: bool,
}

unsafe extern "system" fn enum_window_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = unsafe { &mut *(lparam.0 as *mut Vec<RawWindow>) };
    if let Some(window) = unsafe { inspect_window(hwnd) } {
        ctx.push(window);
    }
    BOOL(1)
}

unsafe fn inspect_window(hwnd: HWND) -> Option<RawWindow> {
    unsafe {
        // GetWindowText on our own HWND can synchronously call back into the UI.
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == std::process::id() || !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        if GetWindowTextLengthW(hwnd) <= 0 {
            return None;
        }
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        if ex_style as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return None;
        }
        // Owned windows are dialogs/popups belonging to another window that
        // will be listed separately.
        if GetWindow(hwnd, GW_OWNER).is_ok() {
            return None;
        }

        let mut title_buf = [0u16; 512];
        let title_len = GetWindowTextW(hwnd, &mut title_buf);
        if title_len <= 0 {
            return None;
        }
        let title = from_wide(&title_buf[..title_len as usize])
            .trim()
            .to_owned();
        if title.is_empty() || title == "Windows Default Lock Screen" {
            return None;
        }

        let mut class_buf = [0u16; 256];
        let class_len = GetClassNameW(hwnd, &mut class_buf);
        let class = if class_len > 0 {
            from_wide(&class_buf[..class_len as usize]).to_lowercase()
        } else {
            String::new()
        };
        const SKIPPED_CLASSES: &[&str] = &[
            "progman",
            "workerw",
            "shell_traywnd",
            "shell_secondarytraywnd",
            "applicationmanager_desktopshellwindow",
            "sysshadow",
            "tasklistthumbnailwnd",
            "foregroundstaging",
            "multitaskingviewframe",
            "xamlexplorerhostislandwindow",
            "shell_inputswitchtoplevelwindow",
            "shell_charmwindow",
            "windowstabulatorwindowgroup",
            "explorer_omnibox_host_window",
        ];
        if SKIPPED_CLASSES.iter().any(|c| class == *c) {
            return None;
        }

        let mut cloaked: u32 = 0;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut _ as *mut c_void,
            size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return None;
        }

        let mut rect = windows::Win32::Foundation::RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return None;
        }
        if rect.right - rect.left < 40 || rect.bottom - rect.top < 24 {
            return None;
        }

        if hwnd == GetShellWindow() {
            return None;
        }

        if class == "applicationframewindow" {
            pid = core_window_pid(hwnd)?;
        }
        if pid == 0 {
            return None;
        }

        Some(RawWindow {
            hwnd,
            title,
            host_pid: pid,
            not_responding: IsHungAppWindow(hwnd).as_bool(),
        })
    }
}

unsafe extern "system" fn child_window_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let found = unsafe { &mut *(lparam.0 as *mut u32) };
    let mut class_buf = [0u16; 256];
    let class_len = unsafe { GetClassNameW(hwnd, &mut class_buf) };
    if class_len > 0 {
        let class = from_wide(&class_buf[..class_len as usize]);
        if class.eq_ignore_ascii_case("Windows.UI.Core.CoreWindow") {
            let mut pid = 0u32;
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
            }
            if pid != 0 {
                *found = pid;
                return BOOL(0);
            }
        }
    }
    BOOL(1)
}

pub(crate) fn core_window_pid(frame: HWND) -> Option<u32> {
    let mut pid = 0u32;
    unsafe {
        let _ = EnumChildWindows(
            Some(frame),
            Some(child_window_callback),
            LPARAM(&mut pid as *mut u32 as isize),
        );
    }
    (pid != 0).then_some(pid)
}

pub fn window_owner(hwnd: HWND) -> Option<u32> {
    unsafe { inspect_window(hwnd) }.map(|w| w.host_pid)
}
pub fn visible_windows() -> Vec<(HWND, u32)> {
    windows()
        .into_iter()
        .map(|w| (w.hwnd, w.host_pid))
        .collect()
}
fn windows() -> Vec<RawWindow> {
    let mut raw = Vec::<RawWindow>::new();
    unsafe {
        let _ = EnumWindows(
            Some(enum_window_callback),
            LPARAM((&mut raw as *mut Vec<RawWindow>) as isize),
        );
    }
    raw
}

#[derive(Clone)]
struct Owner {
    path: PathBuf,
    target: ProcessTarget,
    aumid: Option<String>,
    title: String,
}
pub struct Scanner {
    safety: SafetyContext,
    checked: Instant,
    owners: HashMap<u32, Owner>,
    icons: HashMap<String, Option<Arc<AppIcon>>>,
    names: HashMap<String, String>,
    cpu_prev: HashMap<(u32, u64), (u64, Instant)>,
    cpu_count: f32,
}

impl Scanner {
    pub fn new() -> Self {
        let mut info = SYSTEM_INFO::default();
        unsafe {
            GetSystemInfo(&mut info);
        }
        Self {
            safety: SafetyContext::new(),
            checked: Instant::now(),
            owners: HashMap::new(),
            icons: HashMap::new(),
            names: HashMap::new(),
            cpu_prev: HashMap::new(),
            cpu_count: info.dwNumberOfProcessors.max(1) as f32,
        }
    }

    pub fn scan(&mut self, options: ScanOptions) -> Result<Snapshot, String> {
        if self.checked.elapsed().as_secs() >= 30 || !self.safety.available() {
            self.safety = SafetyContext::new();
            self.checked = Instant::now();
        }
        if !self.safety.available() {
            return Err(tr!(
                "Không xác minh được dịch vụ hoặc Trung tâm bảo mật Windows. Tạm khóa thao tác.",
                "Cannot verify services or Security Center. Actions disabled."
            )
            .into());
        }
        let started = Instant::now();
        let mut windows_by_pid = BTreeMap::<u32, Vec<RawWindow>>::new();
        for w in windows() {
            if w.host_pid != self.safety.current_pid {
                windows_by_pid.entry(w.host_pid).or_default().push(w);
            }
        }
        // Background mode only follows previously observed window owners.
        for &pid in self.owners.keys() {
            windows_by_pid.entry(pid).or_default();
        }
        let mut owners = HashMap::new();
        let mut groups = BTreeMap::<String, AppEntry>::new();
        let mut ambiguous = HashSet::new();
        for (pid, rows) in windows_by_pid {
            let Some((path, target)) = safety::inspect(pid, &self.safety) else {
                continue;
            };
            let owner = if let Some(first) = rows.first() {
                let ids = rows
                    .iter()
                    .filter_map(|w| window_aumid(w.hwnd))
                    .collect::<HashSet<_>>();
                if ids.len() > 1 {
                    ambiguous.insert(pid);
                    continue;
                }
                let aumid = target.app_id.clone().or_else(|| ids.into_iter().next());
                Owner {
                    path,
                    target,
                    aumid,
                    title: first.title.clone(),
                }
            } else {
                let Some(old) = self.owners.get(&pid).filter(|old| old.target == target) else {
                    continue;
                };
                old.clone()
            };
            owners.insert(pid, owner.clone());
            if rows.is_empty() && !options.background {
                continue;
            }
            let key = format!(
                "{}|{}",
                owner.target.path,
                owner.aumid.as_deref().unwrap_or_default().to_lowercase()
            );
            let entry = groups.entry(key.clone()).or_insert_with(|| AppEntry {
                key,
                name: self.friendly_name(&owner.path, owner.aumid.as_deref(), &owner.title),
                exe_name: owner
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                exe_path: owner.path.clone(),
                aumid: owner.aumid.clone(),
                targets: Vec::new(),
                window_count: 0,
                not_responding: false,
                memory_bytes: 0,
                cpu_percent: 0.,
                background: true,
                icon: if options.icons {
                    self.icon_for(
                        &owner.target.path,
                        &owner.path,
                        rows.first().map(|w| w.hwnd),
                    )
                } else {
                    None
                },
            });
            entry.window_count += rows.len();
            entry.background = entry.window_count == 0;
            entry.not_responding |= rows.iter().any(|w| w.not_responding);
            entry.targets.push(owner.target);
        }
        self.owners = owners;
        let table = if groups.is_empty() {
            HashMap::new()
        } else {
            children()
        };
        let mut claimed: HashSet<_> = self.owners.keys().copied().chain(ambiguous).collect();
        for app in groups.values_mut() {
            let mut queue: VecDeque<_> = app.targets.iter().cloned().collect();
            while let Some(parent) = queue.pop_front() {
                for &pid in table.get(&parent.pid).into_iter().flatten() {
                    if claimed.contains(&pid) {
                        continue;
                    }
                    let Some((_, child)) = safety::inspect(pid, &self.safety) else {
                        continue;
                    };
                    if child.path == parent.path
                        && child.creation_time >= parent.creation_time
                        && child.app_id == parent.app_id
                    {
                        claimed.insert(pid);
                        queue.push_back(child.clone());
                        app.targets.push(child);
                    }
                }
            }
            if options.ram || options.cpu {
                (app.memory_bytes, app.cpu_percent) = self.metrics(options, &app.targets, started);
            }
        }
        self.cpu_prev.retain(|_, (_, at)| *at == started);
        self.icons
            .retain(|key, _| self.owners.values().any(|o| o.target.path == *key));
        self.names.retain(|key, _| self.icons.contains_key(key));
        Ok(Snapshot {
            window_count: groups.values().map(|a| a.window_count).sum(),
            apps: groups.into_values().collect(),
            scan_ms: started.elapsed().as_millis() as u64,
        })
    }

    fn friendly_name(&mut self, path: &Path, aumid: Option<&str>, title: &str) -> String {
        let key = normalized_path(path);
        let description = self
            .names
            .entry(key)
            .or_insert_with(|| file_description(path).unwrap_or_default())
            .clone();

        let description_ok = !description.trim().is_empty()
            && !description.eq_ignore_ascii_case("application")
            && !description.eq_ignore_ascii_case("setup");

        if description_ok {
            return truncate_chars(description.trim(), 64);
        }
        if aumid.is_some() && !title.trim().is_empty() {
            return truncate_chars(title.trim(), 64);
        }
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let name = humanize(&stem);
        if name.is_empty() {
            truncate_chars(title.trim(), 64)
        } else {
            name
        }
    }

    fn icon_for(
        &mut self,
        path_key: &str,
        path: &Path,
        hwnd: Option<HWND>,
    ) -> Option<Arc<AppIcon>> {
        if let Some(cached) = self.icons.get(path_key) {
            return cached.clone();
        }
        let mut icon = icon::icon_from_path(path);
        if icon.is_none() {
            if let Some(hwnd) = hwnd {
                icon = icon::icon_from_window(hwnd);
            }
        }
        let value = icon.map(Arc::new);
        self.icons.insert(path_key.to_owned(), value.clone());
        value
    }

    fn metrics(
        &mut self,
        options: ScanOptions,
        targets: &[ProcessTarget],
        now: Instant,
    ) -> (u64, f32) {
        let mut memory = 0u64;
        let mut percent = 0f32;
        for t in targets {
            let access = if options.ram {
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ
            } else {
                PROCESS_QUERY_LIMITED_INFORMATION
            };
            unsafe {
                let Ok(h) = OpenProcess(access, false, t.pid) else {
                    continue;
                };
                if options.ram {
                    let mut counters = PROCESS_MEMORY_COUNTERS::default();
                    if K32GetProcessMemoryInfo(
                        h,
                        &mut counters,
                        size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                    )
                    .as_bool()
                    {
                        memory = memory.saturating_add(counters.WorkingSetSize as u64);
                    }
                }
                if options.cpu {
                    let [mut birth, mut exit, mut kernel, mut user] = [Default::default(); 4];
                    if GetProcessTimes(h, &mut birth, &mut exit, &mut kernel, &mut user).is_ok()
                        && filetime_value(birth) == t.creation_time
                    {
                        let time = filetime_value(kernel) + filetime_value(user);
                        if let Some((previous, at)) =
                            self.cpu_prev.insert((t.pid, t.creation_time), (time, now))
                        {
                            let elapsed = now.duration_since(at).as_secs_f32();
                            if elapsed > 0.01 {
                                percent += time.saturating_sub(previous) as f32
                                    / 100_000.0
                                    / elapsed
                                    / self.cpu_count;
                            }
                        }
                    }
                }
                let _ = CloseHandle(h);
            }
        }
        (memory, percent.clamp(0., 100.))
    }
}

fn filetime_value(time: windows::Win32::Foundation::FILETIME) -> u64 {
    ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64
}

fn humanize(stem: &str) -> String {
    if stem.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(stem.len() + 4);
    let mut new_word = true;
    for ch in stem.chars() {
        if ch == '_' || ch == '-' || ch == '.' {
            if !out.ends_with(' ') {
                out.push(' ');
            }
            new_word = true;
            continue;
        }
        if ch.is_uppercase() && !new_word {
            out.push(' ');
        }
        if new_word {
            for upper in ch.to_uppercase() {
                out.push(upper);
            }
            new_word = false;
        } else {
            out.push(ch);
        }
    }
    out.trim().to_owned()
}

pub fn process_aumid(handle: HANDLE) -> Result<Option<String>, &'static str> {
    use windows::Win32::Foundation::{
        APPMODEL_ERROR_NO_APPLICATION, APPMODEL_ERROR_NO_PACKAGE, ERROR_INSUFFICIENT_BUFFER,
    };
    let mut len = 0;
    let status = unsafe { GetApplicationUserModelId(handle, &mut len, None) };
    if matches!(
        status,
        APPMODEL_ERROR_NO_APPLICATION | APPMODEL_ERROR_NO_PACKAGE
    ) {
        return Ok(None);
    }
    if status != ERROR_INSUFFICIENT_BUFFER || !(2..=1024).contains(&len) {
        return Err(tr!(
            "Không xác minh được định danh ứng dụng",
            "Cannot verify application identity"
        ));
    }
    let mut buf = vec![0u16; len as usize];
    let status =
        unsafe { GetApplicationUserModelId(handle, &mut len, Some(PWSTR(buf.as_mut_ptr()))) };
    let value = from_wide(&buf);
    if status.0 != 0 || value.is_empty() {
        return Err(tr!(
            "Không đọc được định danh ứng dụng",
            "Cannot read application identity"
        ));
    }
    Ok(Some(value))
}

fn window_aumid(hwnd: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let mut value = store.GetValue(&PKEY_APP_USER_MODEL_ID).ok()?;
        let inner = &value.Anonymous.Anonymous;
        let aumid = if inner.vt.0 == VT_LPWSTR {
            let ptr = inner.Anonymous.pwszVal;
            let text = if ptr.0.is_null() {
                None
            } else {
                Some(crate::utils::from_wide_ptr(ptr.0))
            };
            text.filter(|t| !t.is_empty())
        } else {
            None
        };
        let _ = windows::Win32::System::Com::StructuredStorage::PropVariantClear(&mut value);
        aumid
    }
}

fn file_description(path: &Path) -> Option<String> {
    let path_wide = wide(&path.to_string_lossy());
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(path_wide.as_ptr()), None);
        if size == 0 || size > 8 * 1024 * 1024 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(
            PCWSTR(path_wide.as_ptr()),
            None,
            size,
            data.as_mut_ptr() as *mut c_void,
        )
        .ok()?;

        let query = wide(r"\VarFileInfo\Translation");
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if !VerQueryValueW(
            data.as_ptr() as *const c_void,
            PCWSTR(query.as_ptr()),
            &mut ptr,
            &mut len,
        )
        .as_bool()
            || len < 4
            || ptr.is_null()
        {
            return None;
        }
        let lang = ptr.cast::<u16>().read_unaligned();
        let codepage = ptr.cast::<u16>().add(1).read_unaligned();
        let query = wide(&format!(
            r"\StringFileInfo\{lang:04x}{codepage:04x}\FileDescription"
        ));
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if !VerQueryValueW(
            data.as_ptr() as *const c_void,
            PCWSTR(query.as_ptr()),
            &mut ptr,
            &mut len,
        )
        .as_bool()
            || ptr.is_null()
            || len == 0
        {
            return None;
        }
        let text = from_wide(std::slice::from_raw_parts(ptr.cast::<u16>(), len as usize));
        let text = text.trim().to_owned();
        (!text.is_empty()).then_some(text)
    }
}

/// Letter used for the fallback avatar when an app has no icon.
pub fn initial(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".to_owned())
}

/// Deterministic accent color seed for fallback avatars.
pub fn avatar_seed(name: &str) -> u32 {
    let mut hash = 2166136261u32;
    for byte in name.bytes() {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(16777619);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn humanizes_file_stems() {
        assert_eq!(humanize("chrome"), "Chrome");
        assert_eq!(humanize("Code"), "Code");
        assert_eq!(humanize("my_cool-app"), "My Cool App");
    }

    #[test]
    fn avatar_initial_is_safe() {
        assert_eq!(initial("Chrome"), "C");
        assert_eq!(initial("  visual studio"), "V");
        assert_eq!(initial(""), "?");
    }
}
