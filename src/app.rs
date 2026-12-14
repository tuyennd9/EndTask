use crate::{
    hotkeys::{self, HotkeyHandle},
    process::*,
    settings::*,
    tray::{TrayAction, TrayManager},
    ui::{
        jobs::{Job, Jobs, Update},
        list, preferences, theme, titlebar,
    },
    windows,
};
use ::windows::Win32::Foundation::HWND;
use egui::{CentralPanel, Context, Frame, Panel, TextureHandle, Ui, ViewportCommand as Cmd};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

pub struct EndTask {
    pub settings: Settings,
    pub jobs: Jobs,
    pub version: String,
    pub store: SettingsStore,
    instance: windows::InstanceGuard,
    hwnd: HWND,
    dark: bool,
    pub tray: Option<TrayManager>,
    pub hotkey: HotkeyHandle,
    pub recording: bool,
    worker: WorkerHandle,
    pub apps: Vec<AppEntry>,
    pub textures: HashMap<String, TextureHandle>,
    pub selected: HashSet<String>,
    pub search: String,
    pub settings_view: bool,
    pub scan_ms: u64,
    windows: usize,
    next: Instant,
    pub scanning: bool,
    hidden: bool,
    was_focused: bool,
    pub pending: Option<TaskRequest>,
    pub progress: Option<(usize, usize, String)>,
    result: String,
    pub toast: Option<(String, Instant)>,
}

impl EndTask {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        settings: Settings,
        store: SettingsStore,
        mut instance: windows::InstanceGuard,
        tray: Result<TrayManager, String>,
        initial: TrayAction,
    ) -> Result<Self, String> {
        let ctx = &cc.egui_ctx;
        theme::install(ctx, &settings);
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let RawWindowHandle::Win32(raw) = cc.window_handle().map_err(|e| e.to_string())?.as_raw()
        else {
            return Err(tr!(
                "Cần môi trường máy tính để bàn Windows",
                "Expected a Windows desktop"
            )
            .into());
        };
        let hwnd = HWND(raw.hwnd.get() as *mut _);
        let dark = theme::Palette::current(ctx).dark;
        windows::apply_window_chrome(hwnd, dark);
        if let Some(pos) = settings
            .window_pos
            .filter(|_| settings.remember_window_position)
        {
            windows::restore_position(hwnd, pos);
        }
        instance.listen(ctx.clone());

        let hotkey = hotkeys::register(settings.hotkey.clone(), ctx.clone());
        let error = tray
            .as_ref()
            .err()
            .or(hotkey.status.as_ref().err())
            .cloned();
        let tray = tray.ok();
        if !settings.enable_tray {
            if let Some(t) = &tray {
                t.visible(false)?;
            }
        }
        let worker = WorkerHandle::spawn(ctx.clone())?;
        let jobs = Jobs::new(ctx.clone())?;
        jobs.send(Job::Version);
        let mut app = Self {
            jobs,
            version: String::new(),
            settings,
            store,
            instance,
            hwnd,
            dark,
            hotkey,
            tray,
            worker,
            recording: false,
            apps: Vec::new(),
            textures: HashMap::new(),
            selected: HashSet::new(),
            search: String::new(),
            settings_view: initial == TrayAction::Settings,
            scan_ms: 0,
            windows: 0,
            next: Instant::now(),
            scanning: false,
            hidden: false,
            was_focused: false,
            pending: None,
            progress: None,
            result: String::new(),
            toast: None,
        };
        if let Some(error) = error {
            app.notify(error);
        }
        Ok(app)
    }

    pub fn notify(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now() + Duration::from_secs(5)));
    }
    pub fn save_settings(&self) {
        self.jobs.send(Job::Save(self.settings.clone()));
    }
    pub fn startup_changed(&self) {
        self.jobs
            .send(Job::Startup(self.settings.start_with_windows));
    }
    pub fn change_hotkey(&self, config: HotkeyConfig) {
        self.jobs.send(Job::Register(config));
    }
    pub fn refresh(&mut self) {
        self.next = Instant::now();
    }
    pub fn tray_enabled(&self) -> bool {
        self.settings.enable_tray && self.tray.is_some()
    }

    fn show(&mut self, ctx: &Context, settings: bool) {
        self.hidden = false;

        self.was_focused = false;
        self.settings_view = settings;
        self.recording = false;
        ctx.send_viewport_cmd(Cmd::Visible(true));
        ctx.send_viewport_cmd(Cmd::Minimized(false));
        ctx.send_viewport_cmd(Cmd::Focus);
        self.refresh();
        ctx.request_repaint();
    }
    fn hide(&mut self, ctx: &Context) {
        self.hidden = true;
        self.was_focused = false;
        self.recording = false;
        ctx.send_viewport_cmd(Cmd::Visible(false));
        self.save_settings();
    }

    pub fn begin(&mut self, request: TaskRequest, confirm: bool) {
        if self.pending.is_some() || self.progress.is_some() {
            return;
        }
        if request.items.is_empty() {
            self.notify(tr!("Không có ứng dụng đủ điều kiện", "No eligible apps"));
            return;
        }
        if confirm {
            self.pending = Some(request);
        } else {
            self.progress = Some((0, request.items.len(), String::new()));
            self.result.clear();
            self.worker.run_task(request);
        }
    }

    fn receive(&mut self) {
        while let Some(update) = self.jobs.next() {
            match update {
                Update::Error(msg) => self.notify(msg),
                Update::StartupFailed(enabled, msg) => {
                    if self.settings.start_with_windows == enabled {
                        self.settings.start_with_windows = !enabled;
                        self.save_settings();
                    }
                    self.notify(msg);
                }
                Update::Shortcut(next) => {
                    if next.status.is_ok() {
                        self.settings.hotkey = next.config.clone();
                        self.hotkey = next;
                        self.save_settings();
                    } else if self.hotkey.status.is_err() {
                        self.hotkey = next;
                    } else if let Err(reason) = &next.status {
                        self.notify(reason.clone());
                    }
                }
                Update::Version(version) => self.version = version,
            }
        }
        for event in self.worker.drain() {
            match event {
                WorkerEvent::Snapshot(s) => {
                    self.scanning = false;
                    self.scan_ms = s.scan_ms;
                    self.windows = s.window_count;
                    self.selected.retain(|k| {
                        self.apps.iter().find(|a| &a.key == k).is_some_and(|old| {
                            s.apps.iter().any(|a| {
                                &a.key == k
                                    && a.targets.first() == old.targets.first()
                                    && !list::excluded(&self.settings, a)
                            })
                        })
                    });
                    self.textures
                        .retain(|key, _| s.apps.iter().any(|a| a.key == *key));
                    self.apps = s.apps;
                }
                WorkerEvent::ScanFailed(msg) => {
                    self.scanning = false;
                    self.apps.clear();
                    self.windows = 0;
                    self.selected.clear();
                    self.notify(msg);
                }
                WorkerEvent::TaskProgress { done, total, name } => {
                    self.progress = Some((done, total, name))
                }
                WorkerEvent::TaskItemDone { key, name, outcome } => {
                    self.selected.remove(&key);
                    if self.result.is_empty()
                        || matches!(outcome, TaskOutcome::Failed(_) | TaskOutcome::Skipped(_))
                    {
                        self.result = format!("{name} · {}", outcome.message());
                    }
                }
                WorkerEvent::TaskFinished {
                    kind,
                    ended,
                    failed,
                    skipped,
                } => {
                    self.progress = None;
                    if ended + failed + skipped == 1 || kind == TaskKind::Close {
                        self.notify(self.result.clone());
                    } else {
                        let detail = if failed > 0 {
                            format!(" · {}", self.result)
                        } else {
                            String::new()
                        };
                        self.notify(tr_format!(
                            "Đã kết thúc {ended} · Thất bại {failed} · Bỏ qua {skipped}{detail}",
                            "{ended} ended · {failed} failed · {skipped} skipped{detail}"
                        ));
                    }
                    self.refresh();
                }
            }
        }
    }
}

impl eframe::App for EndTask {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.receive();
        if self.instance.take_show_signal() || self.hotkey.take_fired() {
            self.show(ctx, false);
            return;
        }
        for action in self
            .tray
            .as_ref()
            .map(TrayManager::drain)
            .unwrap_or_default()
        {
            match action {
                TrayAction::Show => {
                    self.show(ctx, false);
                    return;
                }
                TrayAction::Settings => {
                    self.show(ctx, true);
                    return;
                }
                TrayAction::Exit => ctx.send_viewport_cmd(Cmd::Close),
            }
        }
        if self.hidden {
            return;
        }
        let (minimized, focused) = ctx.input(|i| {
            (
                i.viewport().minimized == Some(true),
                i.viewport().focused == Some(true),
            )
        });
        if self.tray_enabled()
            && ((minimized && self.settings.minimize_to_tray)
                || (self.was_focused
                    && !focused
                    && self.settings.hide_on_focus_loss
                    && self.pending.is_none()))
        {
            self.hide(ctx);
            return;
        }
        self.was_focused = focused;
        if minimized {
            return;
        }
        if let Some((_, until)) = &self.toast {
            if Instant::now() >= *until {
                self.toast = None;
            } else {
                ctx.request_repaint_after(until.saturating_duration_since(Instant::now()));
            }
        }
        if self.pending.is_none()
            && self.progress.is_none()
            && !self.scanning
            && (!self.settings_view || self.apps.is_empty())
            && !egui::Popup::is_any_open(ctx)
        {
            if Instant::now() >= self.next {
                self.worker.request_scan(ScanOptions {
                    icons: true,
                    cpu: self.settings.show_cpu,
                    ram: self.settings.show_ram,
                    background: self.settings.show_background_apps,
                });
                self.next = Instant::now() + Duration::from_secs(3);
                self.scanning = true;
            } else {
                ctx.request_repaint_after(self.next.saturating_duration_since(Instant::now()));
            }
        }
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        if self.hidden {
            return;
        }
        let ctx = ui.ctx().clone();
        let p = theme::Palette::current(&ctx);
        if p.dark != self.dark {
            self.dark = p.dark;
            windows::apply_window_chrome(self.hwnd, p.dark);
        }
        if ctx
            .input(|i| i.viewport().minimized != Some(true) && i.viewport().maximized != Some(true))
        {
            if self.settings.remember_window_position {
                self.settings.window_pos = windows::position(self.hwnd);
            }
            let size = ui.max_rect().size() * ctx.zoom_factor();
            if size.x >= 320. && size.y >= 350. {
                self.settings.window_size = Some((size.x, size.y));
            }
        }
        let height = if self.settings_view {
            titlebar::settings_height()
        } else {
            titlebar::height()
        };
        let header = Panel::top("title")
            .show_separator_line(false)
            .exact_size(height)
            .resizable(false)
            .frame(Frame::NONE.fill(p.bg))
            .show(ui, |ui| {
                titlebar::show(
                    ui,
                    &p,
                    self.settings_view,
                    self.apps.len(),
                    self.windows,
                    self.scanning,
                    &mut self.search,
                    self.settings.sort_mode,
                    self.settings.show_ram,
                    self.settings.show_cpu,
                )
            })
            .inner;
        if header.close {
            ctx.send_viewport_cmd(Cmd::Close);
        }
        if header.minimize {
            if self.tray_enabled() && self.settings.minimize_to_tray {
                self.hide(&ctx);
            } else {
                ctx.send_viewport_cmd(Cmd::Minimized(true));
            }
        }
        if header.settings || header.back {
            egui::Popup::close_all(&ctx);
            self.settings_view = header.settings;
            self.recording = false;
            ctx.request_repaint();
        }
        if header.back || header.refresh {
            self.refresh();
            ctx.request_repaint();
        }
        if let Some(mode) = header.sort {
            self.settings.sort_mode = mode;
            self.save_settings();
        }
        titlebar::footer(self, ui, &p);
        if !self.settings_view {
            list::actions(self, ui, &p);
        }
        if let Some((text, _)) = &self.toast {
            Panel::bottom("notice")
                .resizable(false)
                .frame(Frame::NONE.fill(p.selection).inner_margin(10))
                .show(ui, |ui| {
                    ui.label(text);
                });
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(p.bg).inner_margin(egui::Margin {
                left: 12,
                right: 12,
                top: 8,
                bottom: 0,
            }))
            .show(ui, |ui| {
                if self.settings_view {
                    preferences::show(self, ui, &p);
                } else {
                    list::show(self, ui, &p, header.search_focused);
                }
            });
        list::confirm(self, &ctx, &p);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.save_settings();
    }
}
