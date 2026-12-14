use super::{
    list,
    theme::{self, Palette},
    widgets::{self, glyph_button, group, segments, setting_row, toggle, Glyph},
};
use crate::{app::EndTask, hotkeys, settings::*, utils, windows};
use egui::{self, Frame, Ui};

fn note(ui: &mut Ui, p: &Palette, text: impl Into<String>) {
    Frame::NONE
        .inner_margin(egui::Margin::symmetric(11, 3))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).color(p.muted).size(12.));
        });
}
fn general(app: &mut EndTask, ui: &mut Ui, p: &Palette) {
    group(ui, p, tr!("Chung", "General"), "", |ui| {
        setting_row(ui, p, tr!("Ngôn ngữ", "Language"), |ui| {
            segments(
                ui,
                p,
                &mut app.settings.language,
                [
                    (Language::Vietnamese, "Tiếng Việt"),
                    (Language::English, "English"),
                ],
            );
        });
        if toggle(
            ui,
            p,
            &mut app.settings.start_with_windows,
            tr!("Khởi động cùng Windows", "Start with Windows"),
        )
        .changed()
        {
            app.startup_changed();
        }
        if let Some(tray) = &app.tray {
            if toggle(
                ui,
                p,
                &mut app.settings.enable_tray,
                tr!("Chạy nền trong khay hệ thống", "Run in the system tray"),
            )
            .changed()
            {
                if let Err(e) = tray.visible(app.settings.enable_tray) {
                    app.settings.enable_tray = !app.settings.enable_tray;
                    app.notify(e);
                }
            }
        } else {
            note(
                ui,
                p,
                tr!("Khay hệ thống không khả dụng", "System tray unavailable"),
            );
        }
        ui.add_enabled_ui(app.tray_enabled(), |ui| {
            toggle(
                ui,
                p,
                &mut app.settings.minimize_to_tray,
                tr!("Thu nhỏ xuống khay hệ thống", "Minimize to tray"),
            );
            toggle(
                ui,
                p,
                &mut app.settings.hide_on_focus_loss,
                tr!("Ẩn khi nhấp chuột ra ngoài", "Hide when clicking outside"),
            );
        });
        if toggle(
            ui,
            p,
            &mut app.settings.remember_window_position,
            tr!("Ghi nhớ vị trí cửa sổ", "Remember window position"),
        )
        .changed()
            && !app.settings.remember_window_position
        {
            app.settings.window_pos = None;
        }
    });
}

fn appearance(s: &mut Settings, ui: &mut Ui, p: &Palette) {
    group(ui, p, tr!("Giao diện", "Appearance"), "", |ui| {
        setting_row(ui, p, tr!("Chế độ màu", "Theme"), |ui| {
            segments(
                ui,
                p,
                &mut s.theme,
                [
                    (ThemeMode::System, tr!("Hệ thống", "System")),
                    (ThemeMode::Light, tr!("Sáng", "Light")),
                    (ThemeMode::Dark, tr!("Tối", "Dark")),
                ],
            );
        });
        setting_row(ui, p, tr!("Kích thước", "Size"), |ui| {
            segments(
                ui,
                p,
                &mut s.ui_scale,
                UiScale::ALL.map(|size| (size, size.label())),
            );
        });
        setting_row(ui, p, tr!("Chuyển động", "Animations"), |ui| {
            segments(
                ui,
                p,
                &mut s.animation_level,
                AnimationLevel::ALL.map(|level| (level, level.label())),
            );
        });
    });
}
fn tasks(s: &mut Settings, ui: &mut Ui, p: &Palette) {
    group(
        ui,
        p,
        tr!("Quản lý tác vụ", "Task management"),
        "",
        |ui| {
            toggle(
                ui,
                p,
                &mut s.confirm_end_task,
                tr!(
                    "Xác nhận khi kết thúc ứng dụng đã chọn",
                    "Confirm before ending selected apps"
                ),
            );
            toggle(
                ui,
                p,
                &mut s.confirm_end_all,
                tr!(
                    "Xác nhận khi kết thúc tất cả",
                    "Confirm before ending all apps"
                ),
            );
            toggle(
                ui,
                p,
                &mut s.show_ram,
                tr!("Hiển thị mức sử dụng RAM", "Show RAM usage"),
            );
            toggle(
                ui,
                p,
                &mut s.show_cpu,
                tr!("Hiển thị mức sử dụng CPU", "Show CPU usage"),
            );
            toggle(
                ui,
                p,
                &mut s.show_background_apps,
                tr!("Hiển thị ứng dụng chạy nền", "Show background apps"),
            );
            note(
                ui,
                p,
                tr!(
                    "Chỉ hiện ứng dụng mà EndTask từng thấy có cửa sổ mở.",
                    "Only apps previously seen with an open window."
                ),
            );
        },
    );
}

fn exceptions(app: &mut EndTask, ui: &mut Ui, p: &Palette) {
    group(
        ui,
        p,
        tr!("Danh sách ngoại lệ", "Exclusion list"),
        &app.settings.exclusion_list.len().to_string(),
        |ui| {
            note(
                ui,
                p,
                tr!(
                    "Bỏ qua các ứng dụng này khi kết thúc hàng loạt.",
                    "End selected and End task all skip these apps."
                ),
            );
            let mut remove = None;
            for entry in &app.settings.exclusion_list {
                let (r, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), theme::ROW_H),
                    egui::Sense::hover(),
                );
                let name = r.shrink2(egui::vec2(11., 0.)).with_max_x(r.right() - 45.);
                widgets::ellipsis(
                    ui.painter(),
                    name,
                    &entry.label,
                    egui::FontId::proportional(13.),
                    p.text,
                );
                ui.interact(name, ui.scope_id().with(&entry.id), egui::Sense::hover())
                    .on_hover_text(&entry.id);
                let mut buttons = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt(&entry.id)
                        .max_rect(r.shrink2(egui::vec2(11., 0.)))
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                if glyph_button(&mut buttons, Glyph::Trash, 24., p, true)
                    .on_hover_text(tr!("Xóa khỏi danh sách", "Remove from list"))
                    .clicked()
                {
                    remove = Some(entry.id.clone());
                }
            }
            if let Some(id) = remove {
                app.settings.remove_exclusion(&id);
            }
            Frame::NONE
                .inner_margin(egui::Margin::symmetric(11, 4))
                .show(ui, |ui| {
                    let add = ui.add(widgets::action_button(
                        tr!("Thêm ứng dụng", "Add app"),
                        p.accent,
                        p.accent_text,
                        p,
                    ));
                    egui::Popup::menu(&add).show(|ui| {
                        ui.set_width(220.);
                        widgets::popup_title(ui, p, tr!("Thêm ngoại lệ", "Add exclusion"));
                        egui::ScrollArea::vertical()
                            .max_height(150.)
                            .show(ui, |ui| {
                                let mut any = false;
                                for a in &app.apps {
                                    if list::excluded(&app.settings, a) {
                                        continue;
                                    }
                                    any = true;
                                    if ui
                                        .add(egui::Button::new(&a.name).truncate())
                                        .on_hover_text(a.exe_path.display().to_string())
                                        .clicked()
                                    {
                                        list::protect(&mut app.settings, a);
                                        app.selected.retain(|key| {
                                            !app.apps.iter().any(|a| {
                                                a.key == *key && list::excluded(&app.settings, a)
                                            })
                                        });
                                        ui.close();
                                        break;
                                    }
                                }
                                if !any {
                                    ui.weak(tr!(
                                        "Không còn ứng dụng nào để thêm",
                                        "No more apps to add"
                                    ));
                                }
                            });
                    });
                });
        },
    );
}

fn binding(app: &mut EndTask, ui: &mut Ui, p: &Palette) {
    group(ui, p, tr!("Phím tắt", "Hotkeys"), "", |ui| {
        setting_row(ui, p, tr!("Mở EndTask", "Open EndTask"), |ui| {
            let label = if app.recording {
                tr!("Nhấn tổ hợp phím…", "Press a shortcut…").to_owned()
            } else {
                app.hotkey.config.display()
            };
            let button = egui::Button::new(label)
                .fill(if app.recording { p.selection } else { p.input })
                .stroke((1., if app.recording { p.accent } else { p.border }))
                .corner_radius(5);
            if ui.add_sized([188., 26.], button).clicked() {
                app.recording = !app.recording;
            }
        });
        if let Err(e) = &app.hotkey.status {
            ui.colored_label(p.warning, e);
        }
        if app.recording {
            note(
                ui,
                p,
                tr!(
                    "Nhấn Ctrl hoặc Alt cùng một phím khác. Nhấn Esc để hủy.",
                    "Use Ctrl or Alt with a key. Press Esc to cancel."
                ),
            );
            let event = ui.input(|i| {
                i.events.iter().find_map(|event| match event {
                    egui::Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        repeat: false,
                        ..
                    } => Some((*key, *modifiers)),
                    _ => None,
                })
            });
            if let Some((key, modifiers)) = event {
                if key == egui::Key::Escape {
                    app.recording = false;
                } else if let Some(config) = hotkeys::capture_key(key, modifiers) {
                    app.recording = false;
                    if config != app.hotkey.config || app.hotkey.status.is_err() {
                        app.change_hotkey(config);
                    }
                }
            }
        }
    });
}

pub fn show(app: &mut EndTask, ui: &mut Ui, p: &Palette) {
    let before = app.settings.clone();
    egui::ScrollArea::vertical()
        .id_salt("preferences")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            general(app, ui, p);
            appearance(&mut app.settings, ui, p);
            tasks(&mut app.settings, ui, p);
            exceptions(app, ui, p);
            binding(app, ui, p);
            group(
                ui,
                p,
                tr!("Giới thiệu", "About"),
                concat!("EndTask  ", env!("CARGO_PKG_VERSION")),
                |ui| {
                    note(
                        ui,
                        p,
                        tr!(
                            "Windows 10 22H2 và Windows 11 · x64",
                            "Windows 10 22H2 and Windows 11 · x64"
                        ),
                    );
                    note(ui, p, &app.version);
                    if let Some(bytes) = windows::own_memory_bytes() {
                        note(
                            ui,
                            p,
                            tr_format!(
                                "RAM đang dùng {} · Lần quét gần nhất {} ms",
                                "Working set {} · Last scan {} ms",
                                utils::format_bytes(bytes),
                                app.scan_ms
                            ),
                        );
                    }
                    note(ui, p, app.store.path().display().to_string());
                },
            );
        });
    if app.settings != before {
        app.settings.sanitize();
        if before.language != app.settings.language {
            app.settings.language.apply();
            app.jobs.send(super::jobs::Job::Version);
            if let Some(tray) = &app.tray {
                tray.update_language();
            }
            if app.hotkey.status.is_err() {
                app.change_hotkey(app.settings.hotkey.clone());
            }
            app.toast = None;
            ui.ctx().request_repaint();
        }
        if app.settings.ui_scale != before.ui_scale
            || app.settings.theme != before.theme
            || app.settings.animation_level != before.animation_level
        {
            theme::install(ui.ctx(), &app.settings);
        }
        app.save_settings();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2, Event, RawInput, Rect, ViewportId};

    #[test]
    fn narrow_settings_scroll_vertically_at_multiple_dpi_levels() {
        for dpi in [1., 1.25, 1.5, 2.] {
            let ctx = egui::Context::default();
            let mut settings = Settings::default();
            theme::install_font(&ctx);
            theme::install(&ctx, &settings);
            let mut offset = 0.;
            for frame in 0..4 {
                let mut input = RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(315., 190.))),
                    events: vec![Event::PointerMoved(pos2(100., 100.))],
                    ..Default::default()
                };
                input
                    .viewports
                    .get_mut(&ViewportId::ROOT)
                    .unwrap()
                    .native_pixels_per_point = Some(dpi);
                if frame == 2 {
                    input.events.push(Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0., -90.),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                ctx.run_ui(input, |ui| {
                    let p = Palette::current(&ctx);
                    let area = egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            appearance(&mut settings, ui, &p);
                            tasks(&mut settings, ui, &p);
                        });
                    assert!(area.content_size.x <= area.inner_rect.width() + 1.);
                    assert!(area.content_size.y > area.inner_rect.height());
                    offset = area.state.clamped_offset().y;
                })
                .drop_without_applying_deltas();
            }
            assert!(offset > 0., "scroll did not move at scale {dpi}");
        }
    }
}
