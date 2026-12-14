//! Global hotkey registration through `RegisterHotKey` (no keyboard hook).

use crate::settings::HotkeyConfig;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PostThreadMessageW, MSG, WM_HOTKEY, WM_QUIT,
};

const HOTKEY_ID: i32 = 0x454E;

pub struct HotkeyHandle {
    pub config: HotkeyConfig,
    pub status: Result<(), String>,
    fired: Arc<AtomicBool>,
    thread_id: Arc<AtomicU32>,
    thread: Option<JoinHandle<()>>,
}

struct AtomicU32(std::sync::atomic::AtomicU32);

impl AtomicU32 {
    fn new(value: u32) -> Self {
        Self(std::sync::atomic::AtomicU32::new(value))
    }
    fn load(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }
    fn store(&self, value: u32) {
        self.0.store(value, Ordering::Relaxed);
    }
}

impl HotkeyHandle {
    pub fn failed(config: HotkeyConfig, status: String) -> Self {
        Self {
            config,
            status: Err(status),
            fired: Arc::new(AtomicBool::new(false)),
            thread_id: Arc::new(AtomicU32::new(0)),
            thread: None,
        }
    }

    /// `true` at most once per press.
    pub fn take_fired(&self) -> bool {
        self.fired.swap(false, Ordering::AcqRel)
    }

    fn stop(&mut self) {
        if let Some(thread) = self.thread.take() {
            let id = self.thread_id.load();
            if id != 0 {
                unsafe {
                    let _ = PostThreadMessageW(
                        id,
                        WM_QUIT,
                        windows::Win32::Foundation::WPARAM(0),
                        windows::Win32::Foundation::LPARAM(0),
                    );
                }
            }
            let _ = thread.join();
        }
    }
}

impl Drop for HotkeyHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Register `config` on a dedicated message-loop thread. The result tells the
/// settings UI whether another application already owns the combination.
pub fn register(config: HotkeyConfig, ctx: egui::Context) -> HotkeyHandle {
    let Some((modifiers, vk)) = config_to_win(&config) else {
        return HotkeyHandle::failed(
            config,
            tr!(
                "Tổ hợp phím này không được hỗ trợ.",
                "This key combination is not supported."
            )
            .to_owned(),
        );
    };

    let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
    let fired = Arc::new(AtomicBool::new(false));
    let thread_id = Arc::new(AtomicU32::new(0));
    let fired_thread = fired.clone();
    let thread_id_thread = thread_id.clone();
    let display = config.display();

    let thread = thread::Builder::new()
        .name("endtask-hotkey".to_owned())
        .spawn(move || {
            let id = unsafe { GetCurrentThreadId() };
            thread_id_thread.store(id);
            match unsafe { RegisterHotKey(None, HOTKEY_ID, modifiers, vk) } {
                Ok(()) => {
                    if ready_tx.send(Ok(id)).is_err() {
                        return;
                    }
                }
                Err(err) => {
                    let code = err.code().0 as u32;
                    let message = if code & 0xffff == 1409 {
                        tr_format!(
                            "Ứng dụng khác đang dùng {display}.",
                            "Another app is using {display}."
                        )
                    } else {
                        tr_format!(
                            "Không đăng ký được {display} ({}).",
                            "Could not register {display} ({}).",
                            crate::windows::win32_error(&err)
                        )
                    };
                    let _ = ready_tx.send(Err(message));
                    return;
                }
            }

            loop {
                let mut msg = MSG::default();
                let result = unsafe { GetMessageW(&mut msg, None, 0, 0) };
                if result.0 <= 0 {
                    break;
                }
                if msg.message == WM_HOTKEY && msg.wParam.0 == HOTKEY_ID as usize {
                    fired_thread.store(true, Ordering::Release);
                    ctx.request_repaint();
                }
            }
            unsafe {
                let _ = UnregisterHotKey(None, HOTKEY_ID);
            }
        });

    let thread = match thread {
        Ok(thread) => thread,
        Err(err) => {
            return HotkeyHandle::failed(
                config,
                tr_format!(
                    "Không khởi động được luồng xử lý phím tắt · {err}",
                    "Could not start the hotkey thread · {err}"
                ),
            );
        }
    };

    let status = match ready_rx.recv_timeout(Duration::from_millis(750)) {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(message)) => Err(message),
        Err(_) => Err(tr!(
            "Đã hết thời gian chờ đăng ký phím tắt.",
            "Hotkey registration timed out."
        )
        .to_owned()),
    };

    if status.is_err() {
        drop(ready_rx);
        let _ = unsafe {
            PostThreadMessageW(
                thread_id.load(),
                WM_QUIT,
                windows::Win32::Foundation::WPARAM(0),
                windows::Win32::Foundation::LPARAM(0),
            )
        };
        let _ = thread.join();
        return HotkeyHandle {
            config,
            status,
            fired,
            thread_id,
            thread: None,
        };
    }

    HotkeyHandle {
        config,
        status,
        fired,
        thread_id,
        thread: Some(thread),
    }
}

pub(crate) fn config_to_win(config: &HotkeyConfig) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mask = MOD_CONTROL.0 | MOD_ALT.0 | MOD_SHIFT.0 | MOD_WIN.0;
    let mut modifiers = MOD_NOREPEAT.0;
    if config.ctrl {
        modifiers |= MOD_CONTROL.0;
    }
    if config.alt {
        modifiers |= MOD_ALT.0;
    }
    if config.shift {
        modifiers |= MOD_SHIFT.0;
    }
    if config.win {
        modifiers |= MOD_WIN.0;
    }
    if modifiers & mask == 0 || !(config.ctrl || config.alt || config.win) {
        return None;
    }
    let vk = key_to_vk(&config.key)?;
    Some((HOT_KEY_MODIFIERS(modifiers), vk))
}

/// Canonical key names accepted by the settings UI and persisted in JSON.
pub fn key_to_vk(name: &str) -> Option<u32> {
    let upper = name.trim().to_uppercase();
    if upper.len() == 1 {
        let ch = upper.chars().next()?;
        if ch.is_ascii_alphanumeric() {
            return Some(ch as u32);
        }
    }
    if let Some(rest) = upper.strip_prefix('F') {
        if let Ok(number) = rest.parse::<u32>() {
            if (1..=24).contains(&number) {
                return Some(0x70 + number - 1);
            }
        }
    }
    let vk = match upper.as_str() {
        "SPACE" => 0x20,
        "TAB" => 0x09,
        "ENTER" => 0x0D,
        "ESC" | "ESCAPE" => 0x1B,
        "BACKSPACE" => 0x08,
        "INSERT" => 0x2D,
        "DELETE" | "DEL" => 0x2E,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" | "PAGE UP" => 0x21,
        "PAGEDOWN" | "PAGE DOWN" => 0x22,
        "LEFT" => 0x25,
        "UP" => 0x26,
        "RIGHT" => 0x27,
        "DOWN" => 0x28,
        "PAUSE" => 0x13,
        "PRINTSCREEN" | "PRTSC" => 0x2C,
        "CAPSLOCK" => 0x14,
        "NUMLOCK" => 0x90,
        "SCROLLLOCK" => 0x91,
        "SEMICOLON" => 0xBA,
        "EQUALS" | "PLUS" => 0xBB,
        "COMMA" => 0xBC,
        "MINUS" => 0xBD,
        "PERIOD" => 0xBE,
        "SLASH" => 0xBF,
        "BACKTICK" | "GRAVE" => 0xC0,
        "LBRACKET" => 0xDB,
        "BACKSLASH" => 0xDC,
        "RBRACKET" => 0xDD,
        "APOSTROPHE" | "QUOTE" => 0xDE,
        _ => return None,
    };
    Some(vk)
}

/// Convert a captured egui key press into a settings hotkey. Returns `None`
/// for keys that are not safe/possible as global shortcuts.
pub fn capture_key(key: egui::Key, modifiers: egui::Modifiers) -> Option<HotkeyConfig> {
    let name = egui_key_name(key)?;
    let config = HotkeyConfig {
        ctrl: modifiers.ctrl,
        alt: modifiers.alt,
        shift: modifiers.shift,
        win: modifiers.mac_cmd || modifiers.command && !modifiers.ctrl,
        key: name.to_owned(),
    };
    if !config.ctrl && !config.alt && !config.win {
        return None;
    }
    Some(config)
}

fn egui_key_name(key: egui::Key) -> Option<&'static str> {
    use egui::Key;
    let name = match key {
        Key::A => "A",
        Key::B => "B",
        Key::C => "C",
        Key::D => "D",
        Key::E => "E",
        Key::F => "F",
        Key::G => "G",
        Key::H => "H",
        Key::I => "I",
        Key::J => "J",
        Key::K => "K",
        Key::L => "L",
        Key::M => "M",
        Key::N => "N",
        Key::O => "O",
        Key::P => "P",
        Key::Q => "Q",
        Key::R => "R",
        Key::S => "S",
        Key::T => "T",
        Key::U => "U",
        Key::V => "V",
        Key::W => "W",
        Key::X => "X",
        Key::Y => "Y",
        Key::Z => "Z",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        Key::Space => "Space",
        Key::Tab => "Tab",
        Key::Enter => "Enter",
        Key::Escape => "Escape",
        Key::Backspace => "Backspace",
        Key::Insert => "Insert",
        Key::Delete => "Delete",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::ArrowLeft => "Left",
        Key::ArrowUp => "Up",
        Key::ArrowRight => "Right",
        Key::ArrowDown => "Down",

        _ => return None,
    };
    Some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names_map_to_virtual_keys() {
        assert_eq!(key_to_vk("E"), Some(0x45));
        assert_eq!(key_to_vk("f9"), Some(0x78));
        assert_eq!(key_to_vk("Space"), Some(0x20));
        assert_eq!(key_to_vk("F25"), None);
        assert_eq!(key_to_vk("nope"), None);
    }

    #[test]
    fn hotkey_requires_modifier() {
        let config = HotkeyConfig {
            ctrl: false,
            alt: false,
            shift: true,
            win: false,
            key: "E".to_owned(),
        };
        assert!(config_to_win(&config).is_none());
    }

    #[test]
    fn default_config_is_registrable() {
        assert!(config_to_win(&HotkeyConfig::default()).is_some());
    }

    #[test]
    fn detects_conflict_and_releases_registration() {
        let config = HotkeyConfig {
            key: "F24".into(),
            shift: true,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let first = register(config.clone(), ctx.clone());
        assert!(first.status.is_ok(), "{:?}", first.status);
        assert!(register(config.clone(), ctx.clone()).status.is_err());
        drop(first);
        assert!(register(config, ctx).status.is_ok());
    }
}
