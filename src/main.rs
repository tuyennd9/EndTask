#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
mod i18n;
mod app;
mod hotkeys;
mod process;
mod settings;
mod tray;
mod ui;
mod utils;
mod windows;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let windows::InstanceResult::Primary(instance) = windows::acquire_single_instance()? else {
        return Ok(());
    };
    let store = settings::SettingsStore::new();
    let mut settings = store.load();
    settings.language.apply();
    settings.start_with_windows = windows::is_start_with_windows_enabled();
    let ctx = egui::Context::default();
    let tray = tray::TrayManager::new(ctx.clone());
    let mut initial = tray::TrayAction::Show;
    if settings.enable_tray && std::env::args().any(|a| a == "--tray") {
        if let Ok(manager) = &tray {
            initial = manager.wait_for_open(&instance, &settings.hotkey);
            if initial == tray::TrayAction::Exit {
                return Ok(());
            }
        }
    }
    ui::theme::install_font(&ctx);
    let size = settings.window_size.unwrap_or((410., 516.));
    let viewport = egui::ViewportBuilder::default()
        .with_title(windows::WINDOW_TITLE)
        .with_inner_size([size.0, size.1])
        .with_min_inner_size([390., 400.])
        .with_decorations(false)
        .with_resizable(true)
        .with_clamp_size_to_monitor_size(true)
        .with_icon(eframe::icon_data::from_png_bytes(include_bytes!(
            "../assets/app.png"
        ))?);
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native_ext(
        windows::WINDOW_TITLE,
        options,
        Some(ctx),
        Box::new(move |cc| {
            Ok(Box::new(app::EndTask::new(
                cc, settings, store, instance, tray, initial,
            )?))
        }),
    )?;
    Ok(())
}
