//! System tray icon and menu.

use std::io::Cursor;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Settings,
    Exit,
}

pub struct TrayManager {
    tray: TrayIcon,
    _menu: Menu,
    open: MenuItem,
    settings: MenuItem,
    exit: MenuItem,
    events: Receiver<TrayAction>,
}

impl TrayManager {
    pub fn new(ctx: egui::Context) -> Result<Self, String> {
        let open = MenuItem::with_id("tray-open", tr!("Mở EndTask", "Open EndTask"), true, None);
        let settings = MenuItem::with_id("tray-settings", tr!("Cài đặt", "Settings"), true, None);
        let exit = MenuItem::with_id("tray-exit", tr!("Thoát", "Exit"), true, None);
        let menu = Menu::new();
        menu.append(&open).map_err(|e| e.to_string())?;
        menu.append(&settings).map_err(|e| e.to_string())?;
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| e.to_string())?;
        menu.append(&exit).map_err(|e| e.to_string())?;

        let icon = load_icon()?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_tooltip("EndTask")
            .with_menu_on_left_click(false)
            .with_icon(icon)
            .build()
            .map_err(|e| {
                tr_format!(
                    "Không tạo được biểu tượng khay hệ thống · {e}",
                    "Could not create tray icon · {e}"
                )
            })?;

        let (tx, rx) = mpsc::channel::<TrayAction>();
        let tx = Arc::new(Mutex::new(tx));

        let tray_tx = tx.clone();
        let tray_ctx = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            let action = match event {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
                | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => Some(TrayAction::Show),
                _ => None,
            };
            if let Some(action) = action {
                if let Ok(sender) = tray_tx.lock() {
                    let _ = sender.send(action);
                }
                tray_ctx.request_repaint();
            }
        }));

        let menu_tx = tx;
        let menu_ctx = ctx;
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let action = match event.id.0.as_str() {
                "tray-open" => Some(TrayAction::Show),
                "tray-settings" => Some(TrayAction::Settings),
                "tray-exit" => Some(TrayAction::Exit),
                _ => None,
            };
            if let Some(action) = action {
                if let Ok(sender) = menu_tx.lock() {
                    let _ = sender.send(action);
                }
                menu_ctx.request_repaint();
            }
        })));

        Ok(Self {
            tray,
            _menu: menu,
            open,
            settings,
            exit,
            events: rx,
        })
    }

    // No GL context, scanner, polling timer or render loop on logon.
    // Shell messages are dispatched on the same thread that owns the tray icon.
    pub fn wait_for_open(
        &self,
        instance: &crate::windows::InstanceGuard,
        key: &crate::settings::HotkeyConfig,
    ) -> TrayAction {
        use windows::Win32::{
            Foundation::{WAIT_FAILED, WAIT_OBJECT_0},
            UI::{
                Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey},
                WindowsAndMessaging::*,
            },
        };
        let Some((mods, vk)) = crate::hotkeys::config_to_win(key) else {
            return TrayAction::Show;
        };
        unsafe {
            if RegisterHotKey(None, 1, mods, vk).is_err() {
                return TrayAction::Show;
            }
            let action = 'wait: loop {
                let result = MsgWaitForMultipleObjects(
                    Some(&[instance.show_event()]),
                    false,
                    u32::MAX,
                    QS_ALLINPUT,
                );
                if result == WAIT_OBJECT_0 || result == WAIT_FAILED {
                    break TrayAction::Show;
                }
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        break 'wait TrayAction::Exit;
                    }
                    if msg.message == WM_HOTKEY && msg.wParam.0 == 1 {
                        break 'wait TrayAction::Show;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    if let Ok(action) = self.events.try_recv() {
                        break 'wait action;
                    }
                }
            };
            let _ = UnregisterHotKey(None, 1);
            action
        }
    }

    pub fn update_language(&self) {
        self.open.set_text(tr!("Mở EndTask", "Open EndTask"));
        self.settings.set_text(tr!("Cài đặt", "Settings"));
        self.exit.set_text(tr!("Thoát", "Exit"));
    }

    pub fn visible(&self, show: bool) -> Result<(), String> {
        self.tray.set_visible(show).map_err(|e| e.to_string())
    }

    pub fn drain(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();
        while let Ok(action) = self.events.try_recv() {
            actions.push(action);
        }
        actions
    }
}

fn load_icon() -> Result<tray_icon::Icon, String> {
    let bytes = include_bytes!("../../assets/tray.png");
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let mut reader = decoder.read_info().map_err(|e| {
        tr_format!(
            "Biểu tượng khay hệ thống không hợp lệ · {e}",
            "Invalid tray icon · {e}"
        )
    })?;
    let mut buffer = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).map_err(|e| {
        tr_format!(
            "Biểu tượng khay hệ thống không hợp lệ · {e}",
            "Invalid tray icon · {e}"
        )
    })?;
    let width = info.width;
    let height = info.height;
    let rgba = match info.color_type {
        png::ColorType::Rgba => buffer[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => buffer[..info.buffer_size()]
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        _ => {
            return Err(tr!(
                "Biểu tượng khay hệ thống phải ở định dạng RGB hoặc RGBA",
                "Tray icon must be RGB or RGBA"
            )
            .to_owned())
        }
    };
    tray_icon::Icon::from_rgba(rgba, width, height).map_err(|e| {
        tr_format!(
            "Không tải được biểu tượng khay hệ thống · {e}",
            "Could not load tray icon · {e}"
        )
    })
}
