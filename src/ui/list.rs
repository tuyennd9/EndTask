use super::{theme::*, widgets};
use crate::{
    app::EndTask,
    process::*,
    settings::{ExclusionEntry, Settings, SortMode},
    ui::jobs::Job,
};
use egui::{
    self, pos2, vec2, Align2, Color32, FontId, Frame, Panel, Rect, RichText, Sense, Ui, Vec2,
};

pub fn excluded(settings: &Settings, app: &AppEntry) -> bool {
    settings.is_excluded_path(&app.exe_path).is_some()
        || app
            .aumid
            .as_deref()
            .and_then(|id| settings.is_excluded_aumid(id))
            .is_some()
}

pub fn protect(settings: &mut Settings, app: &AppEntry) {
    let entry = match &app.aumid {
        Some(id) if app.targets.first().is_some_and(|t| t.app_id.is_some()) => {
            ExclusionEntry::from_aumid(id, &app.name)
        }
        _ => ExclusionEntry::from_path(&app.exe_path, &app.name),
    };
    settings.add_exclusion(entry);
}

fn item(app: &AppEntry) -> TaskItem {
    TaskItem {
        key: app.key.clone(),
        name: app.name.clone(),
        targets: app.targets.clone(),
    }
}

fn batch<'a>(apps: impl Iterator<Item = &'a AppEntry>, settings: &Settings) -> TaskRequest {
    let mut request = TaskRequest {
        items: Vec::new(),
        skipped: 0,
        kind: TaskKind::End,
    };
    for app in apps {
        if excluded(settings, app) {
            request.skipped += 1;
        } else {
            request.items.push(item(app));
        }
    }
    request
}

pub fn actions(state: &mut EndTask, ui: &mut Ui, p: &Palette) {
    Panel::bottom("controls").show_separator_line(false)
        .exact_size(42.)
        .resizable(false)
        .frame(
            Frame::NONE
                .fill(p.bg)
                .inner_margin(egui::Margin::symmetric(12, 0)),
        )
        .show(ui, |ui| {
            ui.spacing_mut().button_padding.x=8.;
            ui.horizontal_centered(|ui| {
                if let Some((done, total, name)) = &state.progress {
                    ui.add(
                        egui::ProgressBar::new(*done as f32 / (*total).max(1) as f32)
                            .text(format!("{done} / {total}   {name}")),
                    );
                    return;
                }
                let count = state.selected.len();
                let label = ui.add(
                    egui::Label::new(
                        RichText::new(tr_format!("Đã chọn {count}", "{count} selected"))
                            .color(p.muted)
                            .size(11.5),
                    )
                    .sense(Sense::click()),
                );
                if count > 0 && label.on_hover_text(tr!("Bỏ chọn tất cả", "Clear selection")).clicked() {
                    state.selected.clear();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let any = state.apps.iter().any(|a| !excluded(&state.settings, a));
                    if ui
                        .add_enabled(
                            any,
                            widgets::action_button(
                                tr!("Kết thúc tất cả", "End task all"),
                                Color32::from_rgb(182,51,71),
                                Color32::WHITE,
                                p,
                            ),
                        )
                        .on_hover_text(
                            tr!("Kết thúc mọi ứng dụng đủ điều kiện, kể cả ứng dụng ngoài kết quả tìm kiếm", "End all eligible apps, including those outside the search results"),
                        )
                        .clicked()
                    {
                        let request = batch(state.apps.iter(), &state.settings);
                        state.begin(
                            request,
                            state.settings.confirm_end_all || !state.search.is_empty(),
                        );
                    }
                    if count > 0
                        && ui
                            .add(widgets::action_button(
                                tr!("Kết thúc đã chọn", "End selected"),
                                p.accent,
                                p.accent_text,
                                p,
                            ))
                            .clicked()
                    {
                        let request = batch(
                            state
                                .apps
                                .iter()
                                .filter(|a| state.selected.contains(&a.key)),
                            &state.settings,
                        );
                        state.begin(request, state.settings.confirm_end_task);
                    }
                });
            });
        });
}

enum Action {
    Toggle,
    End,
    Close,
    Protect,
    Reveal,
    Copy(String),
}

pub fn show(state: &mut EndTask, ui: &mut Ui, p: &Palette, search_focused: bool) {
    let windows: usize = state.apps.iter().map(|a| a.window_count).sum();
    let total = if windows == 1 {
        tr!("1 cửa sổ", "1 window").to_owned()
    } else {
        tr_format!("{windows} cửa sổ", "{windows} windows")
    };
    let height = ui.available_height();
    widgets::group(
        ui,
        p,
        tr!("Ứng dụng đang chạy", "Running apps"),
        &total,
        |ui| {
            ui.set_min_height((height - 37.).max(0.));
            rows(state, ui, p, search_focused);
        },
    );
}

fn rows(state: &mut EndTask, ui: &mut Ui, p: &Palette, search_focused: bool) {
    let query = state.search.trim().to_lowercase();
    let mut apps: Vec<_> = state
        .apps
        .iter()
        .filter(|a| {
            query.is_empty()
                || a.name.to_lowercase().contains(&query)
                || a.exe_name.to_lowercase().contains(&query)
        })
        .collect();
    match state.settings.sort_mode {
        SortMode::Name => apps.sort_by_cached_key(|a| a.name.to_lowercase()),
        SortMode::Windows => apps.sort_by_key(|a| std::cmp::Reverse(a.window_count)),
        SortMode::Memory => apps.sort_by_key(|a| std::cmp::Reverse(a.memory_bytes)),
        SortMode::Cpu => apps.sort_by(|a, b| b.cpu_percent.total_cmp(&a.cpu_percent)),
    }
    if apps.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.36);
            ui.strong(if state.scanning {
                tr!("Đang tìm ứng dụng…", "Looking for apps…")
            } else if query.is_empty() {
                tr!("Không có ứng dụng đủ điều kiện", "No eligible apps")
            } else {
                tr!("Không tìm thấy ứng dụng phù hợp", "No matching apps")
            });
            if !query.is_empty() && ui.button(tr!("Xóa từ khóa", "Clear search")).clicked() {
                state.search.clear();
            }
        });
        return;
    }
    if !search_focused
        && state.pending.is_none()
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::A))
    {
        state.selected.extend(
            apps.iter()
                .filter(|a| !excluded(&state.settings, a))
                .map(|a| a.key.clone()),
        );
    }
    let mut action = None;
    ui.spacing_mut().item_spacing.y = 0.;
    let height = if state.settings.show_cpu
        || state.settings.show_ram
        || apps.iter().any(|a| a.not_responding)
    {
        46.
    } else {
        ROW_H
    };
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .id_salt("apps")
        .show_rows(ui, height, apps.len(), |ui, range| {
            for i in range {
                let app = apps[i];
                let texture = app.icon.as_ref().map(|icon| {
                    state
                        .textures
                        .entry(app.key.clone())
                        .or_insert_with(|| {
                            ui.ctx().load_texture(
                                &app.key,
                                egui::ColorImage::from_rgba_unmultiplied(
                                    [icon.width, icon.height],
                                    &icon.rgba,
                                ),
                                egui::TextureOptions::LINEAR,
                            )
                        })
                        .id()
                });
                let selected = state.selected.contains(&app.key);
                let response = ui
                    .push_id((&app.key, app.pid(), app.targets[0].creation_time), |ui| {
                        ui.add_enabled_ui(state.progress.is_none(), |ui| {
                            row(ui, p, app, texture, &state.settings, selected, height)
                        })
                        .inner
                    })
                    .inner;
                if let Some(a) = response {
                    action = Some((i, a));
                }
            }
        });
    let Some((index, action)) = action else {
        return;
    };
    let app = apps[index];
    match action {
        Action::Toggle => {
            if !state.selected.remove(&app.key) {
                state.selected.insert(app.key.clone());
            }
        }
        Action::End | Action::Close => {
            let kind = if matches!(action, Action::End) {
                TaskKind::End
            } else {
                TaskKind::Close
            };
            let ask = kind == TaskKind::End
                && (state.settings.confirm_end_task || excluded(&state.settings, app));
            state.begin(
                TaskRequest {
                    kind,
                    items: vec![item(app)],
                    skipped: 0,
                },
                ask,
            );
        }
        Action::Protect => {
            protect(&mut state.settings, app);
            state.selected.retain(|key| {
                !state
                    .apps
                    .iter()
                    .any(|a| a.key == *key && excluded(&state.settings, a))
            });
            state.save_settings();
        }
        Action::Reveal => state.jobs.send(Job::Reveal(app.exe_path.clone())),
        Action::Copy(text) => {
            ui.ctx().copy_text(text);
            state.notify(tr!("Đã sao chép", "Copied to clipboard"));
        }
    }
}

fn row(
    ui: &mut Ui,
    p: &Palette,
    app: &AppEntry,
    texture: Option<egui::TextureId>,
    settings: &Settings,
    selected: bool,
    height: f32,
) -> Option<Action> {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());

    let y = area.center().y;
    let button = Rect::from_center_size(pos2(area.right() - 47., y), vec2(72., 25.));
    let response = ui.interact(
        area.with_max_x(button.left() - 3.),
        ui.scope_id().with("select"),
        Sense::click(),
    );
    let locked = excluded(settings, app);
    let mut action = None;
    if response.clicked() && !locked {
        action = Some(Action::Toggle);
    }
    response.context_menu(|ui| {
        ui.set_width(215.);
        widgets::popup_title(ui, p, &app.name);
        for (name, cmd, enabled) in [
            (tr!("Kết thúc", "End task"), Action::End, true),
            (
                tr!("Đóng bình thường", "Close normally"),
                Action::Close,
                !app.background,
            ),
            (
                tr!("Mở thư mục chứa tệp", "Open file location"),
                Action::Reveal,
                true,
            ),
            (
                tr!("Sao chép tên tiến trình", "Copy process name"),
                Action::Copy(app.exe_name.clone()),
                true,
            ),
            (
                tr!("Sao chép PID", "Copy PID"),
                Action::Copy(app.pid().to_string()),
                true,
            ),
            (
                tr!("Thêm vào danh sách ngoại lệ", "Add to exclusion list"),
                Action::Protect,
                !locked,
            ),
        ] {
            if ui.add_enabled(enabled, egui::Button::new(name)).clicked() {
                action = Some(cmd);
                ui.close();
            }
        }
    });
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("hover"), response.hovered());
    let bg = if selected {
        p.selection
    } else if response.is_pointer_button_down_on() {
        p.input
    } else {
        p.surface.lerp_to_gamma(p.surface_hover, hover)
    };
    let painter = ui.painter();
    painter.rect_filled(area, 0, bg);
    if selected || response.has_focus() {
        painter.rect_filled(area.with_max_x(area.left() + 2.), 0, p.accent);
    }
    let check = Rect::from_center_size(pos2(area.left() + 18., y), Vec2::splat(15.));
    if locked {
        painter.circle_stroke(check.center_top() + vec2(0., 5.), 4., (1.5, p.muted));
        painter.rect_filled(check.shrink2(vec2(1., 0.)).with_min_y(y - 1.), 2, p.muted);
    } else {
        widgets::paint_checkbox(painter, check, selected, p);
    }
    let icon = Rect::from_center_size(pos2(area.left() + 46., y), Vec2::splat(21.));
    if let Some(id) = texture {
        painter.image(
            id,
            icon,
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            Color32::WHITE,
        );
    } else {
        widgets::paint_avatar(painter, icon, &app.name);
    }
    let left = area.left() + 64.;
    let right = button.left() - 12.;
    let text_area = area.with_min_x(left).with_max_x(right);
    let window_label = if app.background {
        tr!("Chạy nền", "Background").to_owned()
    } else if app.window_count == 1 {
        tr!("1 cửa sổ", "1 window").to_owned()
    } else {
        tr_format!("{} cửa sổ", "{} windows", app.window_count)
    };
    let extended = height > ROW_H;
    let first = if extended {
        text_area.with_max_y(y + 4.)
    } else {
        text_area
    };
    let status_font = FontId::proportional(12.);
    let width = painter
        .layout_no_wrap(window_label.clone(), status_font.clone(), p.muted)
        .size()
        .x;
    painter.text(
        first.right_center(),
        Align2::RIGHT_CENTER,
        window_label,
        status_font,
        p.muted,
    );
    widgets::ellipsis(
        painter,
        first.with_max_x(right - width - 6.),
        &app.name,
        FontId::proportional(13.5),
        p.text,
    );
    if extended {
        let mut details = Vec::new();
        if app.not_responding {
            details.push(tr!("Không phản hồi", "Not responding").to_owned());
        }
        if settings.show_ram {
            details.push(app.memory_label());
        }
        if settings.show_cpu {
            details.push(format!("CPU {}", app.cpu_label()));
        }
        widgets::ellipsis(
            painter,
            text_area.with_min_y(y - 4.),
            &details.join("  ·  "),
            FontId::proportional(11.5),
            if app.not_responding {
                p.warning
            } else {
                p.muted
            },
        );
    }
    let tip = tr_format!(
        "{}\n{} tiến trình · PID {}\n{}\n{}",
        "{}\nProcesses: {} · PID {}\n{}\n{}",
        app.name,
        app.process_count(),
        app.pid(),
        app.exe_path.display(),
        if locked {
            tr!(
                "Được bỏ qua khi kết thúc hàng loạt",
                "Excluded from group actions"
            )
        } else {
            tr!(
                "Nhấp chuột phải để xem thêm thao tác",
                "Right-click for more actions"
            )
        }
    );
    response.on_hover_text(tip);
    let end = ui.interact(button, ui.scope_id().with("end"), Sense::click());
    let fill = if end.is_pointer_button_down_on() {
        p.danger_soft(70)
    } else if end.hovered() {
        p.danger_fill
    } else {
        p.input
    };
    painter.rect_filled(button, 5, fill);
    painter.rect_stroke(
        button,
        5,
        (1., if end.has_focus() { p.accent } else { p.border }),
        egui::StrokeKind::Inside,
    );
    painter.text(
        button.center(),
        Align2::CENTER_CENTER,
        tr!("Kết thúc", "End task"),
        semibold(12.),
        if end.hovered() { p.danger } else { p.text },
    );
    if end
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        action = Some(Action::End);
    }
    action
}

pub fn confirm(state: &mut EndTask, ctx: &egui::Context, p: &Palette) {
    let Some(request) = state.pending.as_ref() else {
        return;
    };
    let mut go = false;
    let mut cancel = false;
    let modal = egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
        ui.set_width(288.);
        let count = request.items.len();
        let question = if count == 1 {
            tr!("Kết thúc 1 ứng dụng?", "End 1 app?").to_owned()
        } else {
            tr_format!("Kết thúc {count} ứng dụng?", "End {count} apps?")
        };
        ui.horizontal(|ui| {
            ui.heading(question);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                cancel = widgets::glyph_button(ui, widgets::Glyph::Close, 24., p, true).clicked();
            });
        });
        ui.colored_label(
            p.warning,
            tr!(
                "Bạn có thể mất các thay đổi chưa lưu.",
                "Unsaved changes may be lost."
            ),
        );
        egui::ScrollArea::vertical()
            .max_height((ctx.content_rect().height() - 206.).clamp(36., 122.))
            .show(ui, |ui| {
                for item in &request.items {
                    ui.label(&item.name);
                }
            });
        if request.skipped > 0 {
            ui.weak(tr_format!(
                "Bỏ qua {} ứng dụng trong danh sách ngoại lệ",
                "Excluded apps: {}",
                request.skipped
            ));
        }
        ui.add_space(5.);
        ui.horizontal(|ui| {
            cancel |= ui
                .add(widgets::action_button(
                    tr!("Hủy", "Cancel"),
                    p.input,
                    p.text,
                    p,
                ))
                .clicked();
            go = ui
                .add(widgets::action_button(
                    tr!("Kết thúc ngay", "End now"),
                    Color32::from_rgb(196, 48, 59),
                    Color32::WHITE,
                    p,
                ))
                .clicked();
        });
    });
    if cancel || modal.should_close() {
        state.pending = None;
    } else if go {
        let request = state.pending.take().unwrap();
        state.begin(request, false);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::model::ProcessTarget;
    fn app(path: &str, pid: u32) -> AppEntry {
        AppEntry {
            key: path.into(),
            name: "Example".into(),
            exe_path: path.into(),
            exe_name: "app.exe".into(),
            aumid: None,
            targets: vec![ProcessTarget {
                pid,
                creation_time: 123,
                path: path.into(),
                app_id: None,
            }],
            window_count: 1,
            not_responding: false,
            memory_bytes: 0,
            cpu_percent: 0.,
            background: false,
            icon: None,
        }
    }

    #[test]
    fn batch_freezes_identities_and_respects_both_exclusion_types() {
        let mut settings = Settings::default();
        let one = app(r"C:\First\app.exe", 100);
        let mut two = app(r"C:\Second\app.exe", 200);
        let mut store = app(r"C:\Version1\app.exe", 300);
        store.aumid = Some("Pkg!Example".into());
        store.targets[0].app_id = store.aumid.clone();
        protect(&mut settings, &one);
        protect(&mut settings, &store);
        store.exe_path = r"C:\Version2\app.exe".into();
        let all = batch([&one, &two, &store].into_iter(), &settings);
        let selected = batch([&one, &store].into_iter(), &settings);
        two.targets[0].creation_time += 1;
        assert_eq!(all.skipped, 2);
        assert_eq!(all.items.len(), 1);
        assert_eq!(all.items[0].targets[0].pid, 200);
        assert_ne!(
            all.items[0].targets[0].creation_time,
            two.targets[0].creation_time
        );
        assert!(selected.items.is_empty());
    }
}
