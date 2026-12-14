//! Process safety checks.
//!
//! EndTask refuses to touch anything that looks like part of Windows, a
//! different user session, a critical process, or a process we cannot verify.
//! When in doubt the answer is "do not touch it".

use super::model::ProcessTarget;
use crate::utils::{from_wide, normalized_path};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, FILETIME, HANDLE};
use windows::Win32::Security::{
    Authorization::ConvertSidToStringSidW, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetProcessInformation, GetProcessTimes,
    OpenProcessToken, ProcessProtectionLevelInfo, QueryFullProcessImageNameW,
    PROCESS_PROTECTION_LEVEL_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROTECTION_LEVEL_NONE,
};
use windows::Win32::System::Threading::{IsProcessCritical, OpenProcess};
use windows::Win32::System::{
    Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
    SecurityCenter::*,
    Services::*,
    SystemInformation::GetWindowsDirectoryW,
};

/// Executables that are never valid EndTask targets, even when they happen to
/// run in the current session as the current user.
const PROTECTED_EXES: &[&str] = &[
    "system",
    "registry",
    "memory compression",
    "smss",
    "csrss",
    "wininit",
    "winlogon",
    "services",
    "lsass",
    "svchost",
    "fontdrvhost",
    "dwm",
    "wmiprvse",
    "audiodg",
    "spoolsv",
    "sihost",
    "taskhostw",
    "explorer",
    "runtimebroker",
    "searchhost",
    "searchapp",
    "searchui",
    "searchprotocolhost",
    "searchfilterhost",
    "startmenuexperiencehost",
    "shellexperiencehost",
    "textinputhost",
    "applicationframehost",
    "lockapp",
    "userinit",
    "logonui",
    "securityhealthservice",
    "securityhealthsystray",
    "msmpeng",
    "nissrv",
    "mpdefendercoreservice",
    "ctfmon",
    "tabtip",
    "widgets",
    "widgetservice",
    "phoneexperiencehost",
    "yourphone",
    "systemsettings",
    "useroobebroker",
    "wudfhost",
    "dllhost",
    "backgroundtaskhost",
    "compattelrunner",
    "splwow64",
    "consent",
    "taskmgr",
    "procexp",
    "procexp64",
    "processhacker",
    "windbg",
    "devenv", // debugger/IDE hosts are too risky to blanket-kill
    "endtask",
];

/// UWP package (“PackageFamilyName!ApplicationId”) prefixes that implement
/// Windows shell surfaces and must never be terminated by EndTask.
const PROTECTED_AUMID_PREFIXES: &[&str] = &[
    "windows.immersivecontrolpanel",
    "windows.shell",
    "windows.startmenuexperiencehost",
    "windows.search",
    "windows.cortana",
    "windows.shellexperiencehost",
    "windows.contentdeliverymanager",
    "windows.lockapp",
    "microsoft.windows.shell",
    "microsoft.windows.startmenuexperiencehost",
    "microsoft.windows.search",
    "microsoft.windows.cortana",
    "microsoft.windows.shellexperiencehost",
    "microsoft.windows.contentdeliverymanager",
    "microsoft.windows.systemsettings",
    "microsoft.lockapp",
    "microsoftwindows.client.cbs",
    "microsoftwindows.client.core",
    "microsoft.windows.devices.flow",
    "microsoft.windows.secureassessmentbrowser",
];

pub struct SafetyContext {
    pub current_pid: u32,
    shell_pid: u32,
    session: Option<u32>,
    user: Option<String>,
    windows_dir: Option<PathBuf>,
    services: Option<HashSet<u32>>,
    security_dirs: Option<Vec<PathBuf>>,
}

fn active_services() -> Option<HashSet<u32>> {
    unsafe {
        let manager =
            OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_ENUMERATE_SERVICE).ok()?;
        let mut storage = vec![0usize; 256 * 1024 / size_of::<usize>()];
        let bytes = std::slice::from_raw_parts_mut(
            storage.as_mut_ptr().cast(),
            std::mem::size_of_val(storage.as_slice()),
        );
        let (mut needed, mut count) = (0, 0);
        let result = EnumServicesStatusExW(
            manager,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_ACTIVE,
            Some(bytes),
            &mut needed,
            &mut count,
            None,
            PCWSTR::null(),
        );
        let _ = CloseServiceHandle(manager);
        result.ok()?;
        let entries = std::slice::from_raw_parts(
            storage.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
            count as usize,
        );
        Some(
            entries
                .iter()
                .map(|e| e.ServiceStatusProcess.dwProcessId)
                .collect(),
        )
    }
}

// Query registered providers as well as kernel protection and service status.
// Their remediation command may also contain quotes and arguments.
fn security_dirs() -> Option<Vec<PathBuf>> {
    let mut dirs = Vec::new();
    unsafe {
        for provider in [
            WSC_SECURITY_PROVIDER_ANTIVIRUS,
            WSC_SECURITY_PROVIDER_FIREWALL,
        ] {
            let list: IWSCProductList =
                CoCreateInstance(&WSCProductList, None, CLSCTX_INPROC_SERVER).ok()?;
            list.Initialize(provider).ok()?;
            for i in 0..list.Count().ok()? {
                let product = list.get_Item(i as u32).ok()?;
                let command = product
                    .RemediationPath()
                    .ok()?
                    .display()
                    .to_string()
                    .to_lowercase();
                let command = command.trim().trim_start_matches('"');
                if let Some(dir) = command
                    .split_once(".exe")
                    .and_then(|(base, _)| Path::new(base).parent())
                    .filter(|d| d.is_absolute() && d.parent().is_some())
                {
                    dirs.push(dir.to_owned());
                }
            }
        }
    }
    Some(dirs)
}

impl SafetyContext {
    pub fn new() -> Self {
        let mut buf = [0u16; 1024];
        let n = unsafe { GetWindowsDirectoryW(Some(&mut buf)) } as usize;
        let current_pid = unsafe { GetCurrentProcessId() };
        let mut shell_pid = 0;
        unsafe {
            use windows::Win32::UI::WindowsAndMessaging::{
                GetShellWindow, GetWindowThreadProcessId,
            };
            let shell = GetShellWindow();
            if !shell.0.is_null() {
                GetWindowThreadProcessId(shell, Some(&mut shell_pid));
            }
        }
        Self {
            current_pid,
            shell_pid,
            session: process_session(current_pid).filter(|v| *v > 0),
            user: sid_from_process(unsafe { GetCurrentProcess() }),
            windows_dir: (n > 0 && n < buf.len()).then(|| PathBuf::from(from_wide(&buf[..n]))),
            services: active_services(),
            security_dirs: security_dirs(),
        }
    }

    pub fn available(&self) -> bool {
        self.user.is_some()
            && self.session.is_some()
            && self.windows_dir.is_some()
            && self.services.is_some()
            && self.security_dirs.is_some()
    }

    pub fn verify(&self, handle: HANDLE, target: &ProcessTarget) -> Result<(), String> {
        let pid = target.pid;
        if !self.available() {
            return Err(tr!(
                "Không xác minh được dịch vụ hoặc trạng thái bảo mật Windows",
                "Unable to verify Windows security or services"
            )
            .into());
        }
        if pid <= 4
            || pid == self.current_pid
            || pid == self.shell_pid
            || self.services.as_ref().is_none_or(|s| s.contains(&pid))
            || process_session(pid) != self.session
            || sid_from_process(handle) != self.user
        {
            return Err(tr!(
                "Đây là dịch vụ hệ thống hoặc tiến trình thuộc phiên hay người dùng khác",
                "System service, session or owner mismatch"
            )
            .into());
        }
        let path = process_path(handle).ok_or(tr!(
            "Không xác minh được đường dẫn tiến trình",
            "Cannot verify process path"
        ))?;
        let lower = normalized_path(&path);
        if process_creation_time(handle) != Some(target.creation_time)
            || lower != target.path
            || super::scan::process_aumid(handle)? != target.app_id
        {
            return Err(tr!(
                "Định danh tiến trình đã thay đổi",
                "Process identity changed"
            )
            .into());
        }
        if !path.is_absolute()
            || !lower.ends_with(".exe")
            || lower.starts_with(r"\\")
            || PROTECTED_EXES.contains(&crate::utils::exe_stem(&path).as_str())
            || self
                .windows_dir
                .as_ref()
                .is_none_or(|dir| crate::utils::path_is_under(&path, dir))
            || target.app_id.as_ref().is_some_and(|id| {
                PROTECTED_AUMID_PREFIXES
                    .iter()
                    .any(|prefix| id.to_lowercase().starts_with(prefix))
            })
            || self.security_dirs.as_ref().is_none_or(|dirs| {
                dirs.iter()
                    .any(|dir| crate::utils::path_is_under(&path, dir))
            })
            || [
                "defender",
                "antivirus",
                "security",
                "firewall",
                "antimalware",
                "safeguard",
                "endpoint",
                "malwarebytes",
                "bitdefender",
                "kaspersky",
                "avast",
                "norton",
                "mcafee",
                "eset",
                "crowdstrike",
                "sophos",
                "sentinelone",
                "windowsapps\\microsoft.sechealth",
            ]
            .iter()
            .any(|word| lower.contains(word))
        {
            return Err(tr!(
                "Ứng dụng Windows hoặc phần mềm bảo mật được bảo vệ",
                "Protected Windows or security application"
            )
            .into());
        }
        let mut critical = windows::core::BOOL::default();
        let mut level = PROCESS_PROTECTION_LEVEL_INFORMATION::default();
        unsafe {
            if IsProcessCritical(handle, &mut critical).is_err()
                || critical.as_bool()
                || GetProcessInformation(
                    handle,
                    ProcessProtectionLevelInfo,
                    (&mut level as *mut PROCESS_PROTECTION_LEVEL_INFORMATION).cast(),
                    size_of::<PROCESS_PROTECTION_LEVEL_INFORMATION>() as u32,
                )
                .is_err()
                || level.ProtectionLevel != PROTECTION_LEVEL_NONE
            {
                return Err(tr!(
                    "Tiến trình quan trọng hoặc được bảo vệ",
                    "Critical or protected process"
                )
                .into());
            }
        }
        Ok(())
    }
}

pub fn open_query(pid: u32) -> Option<HANDLE> {
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok() }
}

pub fn process_creation_time(handle: HANDLE) -> Option<u64> {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe {
        GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user).ok()?;
    }
    Some(((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64)
}

pub fn process_path(handle: HANDLE) -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            handle,
            windows::Win32::System::Threading::PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .ok()?;
    }
    Some(PathBuf::from(from_wide(&buf[..len as usize])))
}

pub fn inspect(pid: u32, safety: &SafetyContext) -> Option<(PathBuf, ProcessTarget)> {
    let handle = open_query(pid)?;
    let result = (|| {
        let path = process_path(handle)?;
        let target = ProcessTarget {
            pid,
            creation_time: process_creation_time(handle)?,
            path: normalized_path(&path),
            app_id: super::scan::process_aumid(handle).ok()?,
        };
        safety.verify(handle, &target).ok()?;
        Some((path, target))
    })();
    unsafe {
        let _ = CloseHandle(handle);
    }
    result
}

pub fn process_session(pid: u32) -> Option<u32> {
    let mut session = 0u32;
    unsafe {
        ProcessIdToSessionId(pid, &mut session)
            .ok()
            .map(|_| session)
    }
}

fn sid_from_process(process: HANDLE) -> Option<String> {
    let mut token = HANDLE::default();
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
    }
    let result = sid_from_token(token);
    unsafe {
        let _ = CloseHandle(token);
    }
    result
}

fn sid_from_token(token: HANDLE) -> Option<String> {
    let mut needed = 0u32;
    unsafe {
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
    }
    if needed == 0 {
        return None;
    }
    let mut buf = vec![0usize; (needed as usize).div_ceil(size_of::<usize>())];
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr() as *mut _),
            needed,
            &mut needed,
        )
        .ok()?;
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text).ok()?;
        let value = text.to_string().ok();
        let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(text.0 as *mut _)));
        value
    }
}
