//! Only act on handles matching the frozen, user-approved snapshot.
use super::model::{ProcessTarget, TaskItem, TaskKind, TaskOutcome};
use super::{safety::SafetyContext, scan};
use windows::Win32::{
    Foundation::*,
    System::Threading::*,
    UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE},
};

struct Process(HANDLE);
impl Drop for Process {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub fn perform(item: &TaskItem, kind: TaskKind, safety: &SafetyContext) -> TaskOutcome {
    let mut verified = Vec::new();
    // Preflight the whole group before changing anything. Hold each handle
    // through the action so a recycled PID can never become a new target.
    for t in &item.targets {
        let mut access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
        if kind == TaskKind::End {
            access |= PROCESS_TERMINATE;
        }
        let handle = match unsafe { OpenProcess(access, false, t.pid) } {
            Ok(h) => Process(h),
            Err(e) if e.code() == ERROR_INVALID_PARAMETER.to_hresult() => continue,
            Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => {
                return TaskOutcome::Failed(
                    tr!("Windows từ chối quyền truy cập", "Access denied by Windows").into(),
                )
            }
            Err(e) => return TaskOutcome::Failed(crate::windows::win32_error(&e)),
        };
        match handle.exited(0) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(message) => return TaskOutcome::Failed(message),
        }
        if let Err(reason) = safety.verify(handle.0, t) {
            return TaskOutcome::Skipped(reason);
        }
        verified.push((t, handle));
    }
    if verified.is_empty() {
        return TaskOutcome::NotRunning;
    }
    if kind == TaskKind::Close {
        return close(&verified);
    }
    for (_, process) in verified {
        if let Err(message) = process.end(2_000) {
            return TaskOutcome::Failed(message);
        }
    }
    TaskOutcome::Ended
}

impl Process {
    fn exited(&self, timeout_ms: u32) -> Result<bool, String> {
        match unsafe { WaitForSingleObject(self.0, timeout_ms) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(crate::windows::win32_error(
                &windows::core::Error::from_thread(),
            )),
        }
    }

    fn end(&self, timeout_ms: u32) -> Result<(), String> {
        if self.exited(0)? {
            return Ok(());
        }
        // A child may already be shutting down after its parent exited. Even
        // if Windows rejects the request, wait on the same verified handle.
        let request = unsafe { TerminateProcess(self.0, 1) };
        if self.exited(timeout_ms)? {
            return Ok(());
        }
        Err(match request {
            Err(e) => crate::windows::win32_error(&e),
            Ok(()) => tr!(
                "Chưa xác nhận được tiến trình đã thoát",
                "Exit could not be confirmed"
            )
            .into(),
        })
    }
}

fn close(verified: &[(&ProcessTarget, Process)]) -> TaskOutcome {
    let mut sent = false;
    for (hwnd, pid) in scan::visible_windows() {
        if verified
            .iter()
            .any(|(t, h)| t.pid == pid && unsafe { WaitForSingleObject(h.0, 0) } == WAIT_TIMEOUT)
            && scan::window_owner(hwnd) == Some(pid)
        {
            if let Err(e) = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) } {
                return TaskOutcome::Failed(crate::windows::win32_error(&e));
            }
            sent = true;
        }
    }
    if sent {
        TaskOutcome::Closed
    } else {
        TaskOutcome::Skipped(
            tr!(
                "Không có cửa sổ nào đang hiển thị để đóng",
                "No visible window to close"
            )
            .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    #[test]
    #[ignore = "Launched with piped stdin by the exit race test"]
    fn delayed_exit() {
        if std::env::var_os("ENDTASK_DELAYED_EXIT").is_none() {
            return;
        }
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).unwrap();
        std::thread::sleep(Duration::from_millis(100));
    }

    #[test]
    fn denied_request_succeeds_only_after_confirmed_exit() {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "process::terminate::tests::delayed_exit",
            ])
            .env("ENDTASK_DELAYED_EXIT", "1")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        // A wait-only handle forces a real access denial without terminating the fixture.
        let process =
            Process(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, child.id()) }.unwrap());
        let error = process.end(10).unwrap_err();
        assert!(error.contains("0x80070005"), "{error}");
        assert!(child.try_wait().unwrap().is_none());

        drop(child.stdin.take());
        process.end(2_000).unwrap();
        assert!(child.try_wait().unwrap().unwrap().success());
        process.end(0).unwrap();
    }
}
