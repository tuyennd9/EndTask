//! Custom titlebar, search field and list toolbar.

use super::theme::{semibold, Palette, FOOTER_H, PAD, SEARCH_H, TAB_H, TITLEBAR_H};
use super::widgets::{self, Glyph};
use crate::app::EndTask;
use crate::settings::SortMode;
use egui::{
    Align2, CornerRadius, FontId, Key, Margin, Modifiers, Pos2, Rect, Sense, Stroke, TextEdit, Ui,
    Vec2,
};

#[derive(Default)]
pub struct HeaderOutput {
    pub settings: bool,
    pub back: bool,
    pub minimize: bool,
    pub close: bool,
    pub refresh: bool,
    pub sort: Option<SortMode>,
    pub search_focused: bool,
}

pub fn height() -> f32 {
    TITLEBAR_H + TAB_H + SEARCH_H
}

pub fn settings_height() -> f32 {
    TITLEBAR_H + TAB_H
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    palette: &Palette,
    settings_view: bool,
    app_count: usize,
    window_count: usize,
    scanning: bool,
    search: &mut String,
    sort: SortMode,
    ram: bool,
    cpu: bool,
) -> HeaderOutput {
    let mut out = HeaderOutput::default();
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0, palette.bg);

    let titlebar = Rect::from_min_size(full.min, Vec2::new(full.width(), TITLEBAR_H));
    let drag = ui.interact(
        titlebar.with_max_x(full.right() - PAD - 64.),
        ui.scope_id().with("drag"),
        Sense::click_and_drag(),
    );
    if drag.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    let y = titlebar.center().y;
    let left = full.left() + PAD;
    let right = full.right() - PAD;
    let painter = ui.painter();
    widgets::brand(
        painter,
        Rect::from_center_size(Pos2::new(left + 18., y), Vec2::splat(36.)),
        palette,
    );
    painter.text(
        Pos2::new(left + 46., y - 9.),
        Align2::LEFT_CENTER,
        "TUYNNF",
        semibold(16.),
        palette.text,
    );
    painter.text(
        Pos2::new(left + 46., y + 10.),
        Align2::LEFT_CENTER,
        if full.width() >= 365. {
            tr!("EndTask · Bảng điều khiển", "EndTask · Control Panel")
        } else {
            "EndTask"
        },
        FontId::proportional(11.5),
        palette.muted,
    );
    let count = if app_count == 1 {
        tr!("1 ứng dụng", "1 app").to_owned()
    } else {
        tr_format!("{app_count} ứng dụng", "{app_count} apps")
    };
    let badge = Rect::from_center_size(Pos2::new(right - 108., y), Vec2::new(78., 23.));
    painter.rect_filled(badge, 6, palette.input);
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        count,
        semibold(11.5),
        palette.muted,
    );
    ui.interact(badge, ui.scope_id().with("count"), Sense::hover())
        .on_hover_text(tr_format!(
            "{window_count} cửa sổ",
            "Windows: {window_count}"
        ));
    let mut bx = right;
    let size = 30.;
    let close_rect = Rect::from_center_size(Pos2::new(bx - size * 0.5, y), Vec2::splat(size));
    out.close = glyph_at(ui, close_rect, Glyph::Close, palette, true)
        .on_hover_text(tr!("Đóng", "Close"))
        .clicked();
    bx -= size + 2.;
    let min_rect = Rect::from_center_size(Pos2::new(bx - size * 0.5, y), Vec2::splat(size));
    out.minimize = glyph_at(ui, min_rect, Glyph::Minimize, palette, false)
        .on_hover_text(tr!("Thu nhỏ", "Minimize"))
        .clicked();

    let width = (right - left - 6.) / 2.;
    for (i, (text, glyph)) in [
        (tr!("Ứng dụng", "Apps"), Glyph::Grid),
        (tr!("Cài đặt", "Settings"), Glyph::Gear),
    ]
    .into_iter()
    .enumerate()
    {
        let active = settings_view == (i == 1);
        let rect = Rect::from_min_size(
            Pos2::new(left + i as f32 * (width + 6.), titlebar.bottom()),
            Vec2::new(width, TAB_H),
        );
        let response = ui
            .interact(rect, ui.scope_id().with(("tab", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() && !active {
            out.settings = i == 1;
            out.back = i == 0;
        }
        let painter = ui.painter();
        let hovered = response.hovered() || response.has_focus();
        let fill = if active {
            palette.selection
        } else if hovered {
            palette.surface_hover
        } else {
            palette.surface
        };
        painter.rect_filled(rect, 6, fill);
        if active {
            painter.rect_filled(
                Rect::from_min_size(
                    rect.left_bottom() + egui::vec2(5., -2.),
                    egui::vec2(width - 10., 2.),
                ),
                1,
                palette.accent,
            );
        }
        if response.has_focus() {
            painter.rect_stroke(rect, 6, (1., palette.accent), egui::StrokeKind::Inside);
        }
        let color = if active {
            palette.highlight
        } else if hovered {
            palette.text
        } else {
            palette.muted
        };
        let g = painter.layout_no_wrap(text.into(), semibold(13.5), color);
        let x = rect.center().x - (g.size().x + 22.) / 2.;
        widgets::paint_glyph(
            painter,
            Pos2::new(x + 7., rect.center().y),
            glyph,
            color,
            7.,
        );
        painter.galley(
            Pos2::new(x + 22., rect.center().y - g.size().y / 2.),
            g,
            color,
        );
    }
    if settings_view {
        return out;
    }
    let search_row = Rect::from_min_size(
        Pos2::new(full.left(), full.top() + TITLEBAR_H + TAB_H),
        Vec2::new(full.width(), SEARCH_H),
    );
    let inner = search_row
        .shrink2(Vec2::new(PAD, 5.))
        .translate(egui::vec2(0., 3.));
    let refresh_size = 30.0;
    let sort_width = 80.0;
    let search_rect = Rect::from_min_max(
        inner.min,
        Pos2::new(
            inner.right() - refresh_size - sort_width - 12.0,
            inner.bottom(),
        ),
    );

    ui.painter()
        .rect_filled(search_rect, CornerRadius::same(6), palette.input);
    ui.painter().rect_stroke(
        search_rect,
        CornerRadius::same(6),
        Stroke::new(1.0, palette.border),
        egui::StrokeKind::Inside,
    );

    let search_response = ui
        .put(
            search_rect,
            TextEdit::singleline(search)
                .hint_text(tr!("Tìm ứng dụng", "Search apps"))
                .align(Align2::LEFT_CENTER)
                .frame(egui::Frame::NONE.inner_margin(Margin {
                    left: 28,
                    right: 26,
                    top: 6,
                    bottom: 6,
                }))
                .text_color(palette.text)
                .font(FontId::proportional(13.)),
        )
        .on_hover_text(tr!(
            "Tìm theo tên ứng dụng hoặc tệp thực thi",
            "Search by app name or executable"
        ));
    let focused = search_response.has_focus();
    if focused {
        ui.painter().rect_stroke(
            search_rect,
            CornerRadius::same(6),
            Stroke::new(1.0, palette.accent),
            egui::StrokeKind::Inside,
        );
    }
    widgets::paint_glyph(
        ui.painter(),
        Pos2::new(search_rect.left() + 15.0, search_rect.center().y),
        Glyph::Search,
        if focused {
            palette.accent
        } else {
            palette.muted
        },
        8.0,
    );

    if !search.is_empty() {
        let clear_rect = Rect::from_center_size(
            Pos2::new(search_rect.right() - 15.0, search_rect.center().y),
            Vec2::splat(20.0),
        );
        let clear = glyph_at(ui, clear_rect, Glyph::Close, palette, false);
        if clear.clicked() {
            search.clear();
            search_response.request_focus();
        }
        clear.on_hover_text(tr!("Xóa từ khóa", "Clear search"));
    } else if focused
        && ui
            .ctx()
            .input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
    {
        search_response.surrender_focus();
    }
    out.search_focused = search_response.has_focus();

    let sort_rect = Rect::from_center_size(
        Pos2::new(
            search_rect.right() + 6.0 + sort_width * 0.5,
            inner.center().y,
        ),
        Vec2::new(sort_width, inner.height()),
    );
    let sort_response = ui.interact(sort_rect, ui.scope_id().with("sort"), Sense::click());
    ui.painter().rect_filled(
        sort_rect,
        CornerRadius::same(6),
        if sort_response.hovered() {
            palette.surface_hover
        } else {
            palette.input
        },
    );
    ui.painter().rect_stroke(
        sort_rect,
        CornerRadius::same(6),
        Stroke::new(1.0, palette.border),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        Pos2::new(sort_rect.left() + 10.0, sort_rect.center().y),
        Align2::LEFT_CENTER,
        sort.label(),
        FontId::proportional(12.5),
        palette.text,
    );
    widgets::paint_glyph(
        ui.painter(),
        Pos2::new(sort_rect.right() - 11.0, sort_rect.center().y),
        Glyph::ChevronDown,
        palette.muted,
        4.0,
    );
    egui::Popup::menu(&sort_response).show(|ui| {
        ui.set_width(136.);
        widgets::popup_title(ui, palette, tr!("Sắp xếp", "Sort by"));
        for mode in [
            SortMode::Name,
            SortMode::Windows,
            SortMode::Memory,
            SortMode::Cpu,
        ] {
            if (mode == SortMode::Memory && !ram) || (mode == SortMode::Cpu && !cpu) {
                continue;
            }
            if ui.selectable_label(mode == sort, mode.label()).clicked() {
                out.sort = Some(mode);
                ui.close();
            }
        }
    });
    sort_response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tr!("Sắp xếp ứng dụng", "Sort apps"));
    let refresh_rect = Rect::from_center_size(
        Pos2::new(inner.right() - refresh_size * 0.5, inner.center().y),
        Vec2::splat(refresh_size),
    );
    ui.painter().rect_filled(refresh_rect, 6, palette.input);
    ui.painter().rect_stroke(
        refresh_rect,
        6,
        (1., palette.border),
        egui::StrokeKind::Inside,
    );
    if scanning {
        ui.put(
            refresh_rect,
            egui::Spinner::new().size(14.0).color(palette.accent),
        );
    } else {
        let refresh = glyph_at(ui, refresh_rect, Glyph::Refresh, palette, false);
        if refresh.clicked() {
            out.refresh = true;
        }
        refresh.on_hover_text(tr!("Làm mới", "Refresh now"));
    }

    out
}

fn glyph_at(
    ui: &mut Ui,
    rect: Rect,
    glyph: Glyph,
    palette: &Palette,
    danger: bool,
) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.scope_id().with(("glyph", glyph as u8, danger)),
        Sense::click(),
    );
    if ui.is_rect_visible(rect) {
        let color = if response.hovered() && danger {
            palette.danger
        } else if response.hovered() {
            palette.text
        } else {
            palette.muted
        };
        if response.hovered() || response.has_focus() {
            let fill = if danger {
                palette.danger_soft(40)
            } else {
                palette.surface_hover
            };
            ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
        }
        widgets::paint_glyph(ui.painter(), rect.center(), glyph, color, 8.0);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn footer(state: &EndTask, ui: &mut Ui, p: &Palette) {
    egui::Panel::bottom("footer")
        .exact_size(FOOTER_H)
        .frame(egui::Frame::NONE.fill(p.bg))
        .resizable(false)
        .show(ui, |ui| {
            let area = ui.max_rect().shrink2(egui::vec2(PAD, 0.));
            let y = area.center().y;
            let key = state.hotkey.config.display();
            let good = state.hotkey.status.is_ok();
            let exit =
                Rect::from_center_size(Pos2::new(area.right() - 39., y), Vec2::new(78., 28.));
            let resp = ui
                .interact(exit, ui.scope_id().with("exit"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
            let painter = ui.painter();
            painter.rect_filled(
                exit,
                6,
                if resp.hovered() {
                    p.danger_fill
                } else {
                    p.input
                },
            );
            painter.rect_stroke(
                exit,
                6,
                (1., if resp.has_focus() { p.accent } else { p.border }),
                egui::StrokeKind::Inside,
            );
            let color = if resp.hovered() { p.danger } else { p.text };
            widgets::paint_glyph(
                painter,
                Pos2::new(exit.left() + 17., y),
                Glyph::Exit,
                color,
                8.,
            );
            painter.text(
                exit.center() + egui::vec2(9., 0.),
                Align2::CENTER_CENTER,
                tr!("Thoát", "Exit"),
                semibold(13.),
                color,
            );
            let key_w = painter
                .layout_no_wrap(key.clone(), FontId::proportional(12.), p.text)
                .size()
                .x
                + 16.;
            let badge = Rect::from_min_size(
                Pos2::new(area.left(), y - 12.),
                Vec2::new(key_w.min(area.width() - 96.), 24.),
            );
            painter.rect_filled(badge, 5, p.surface);
            painter.rect_stroke(badge, 5, (1., p.border), egui::StrokeKind::Inside);
            widgets::ellipsis(
                painter,
                badge.shrink2(egui::vec2(8., 0.)),
                &key,
                FontId::proportional(12.),
                if good { p.text } else { p.warning },
            );
            let explanation = if good {
                tr!("Mở EndTask", "Open EndTask")
            } else {
                tr!("Chưa đăng ký", "Unavailable")
            };
            let gap = exit.left() - badge.right();
            if gap > 98. {
                painter.text(
                    Pos2::new(badge.right() + 8., y),
                    Align2::LEFT_CENTER,
                    explanation,
                    FontId::proportional(12.),
                    p.muted,
                );
            }
            ui.interact(badge, ui.scope_id().with("hotkey"), Sense::hover())
                .on_hover_text(
                    state
                        .hotkey
                        .status
                        .as_ref()
                        .err()
                        .cloned()
                        .unwrap_or_else(|| format!("{explanation} · {key}")),
                );
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, PointerButton, RawInput};

    #[test]
    fn titlebar_controls_receive_clicks_without_dragging() {
        let ctx = Context::default();
        super::super::theme::install_font(&ctx);
        let p = Palette::current(&ctx);
        let mut search = String::new();
        let mut frame = |events: Vec<Event>| {
            let mut out = HeaderOutput::default();
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(410., 516.))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                egui::Panel::top("title")
                    .show_separator_line(false)
                    .exact_size(height())
                    .resizable(false)
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        out = show(
                            ui,
                            &p,
                            false,
                            2,
                            3,
                            false,
                            &mut search,
                            SortMode::Name,
                            false,
                            false,
                        );
                    });
            });
            output.textures_delta.clear();
            out
        };
        frame(vec![]);
        let mut click = |x, y| {
            let pos = Pos2::new(x, y);
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(vec![Event::PointerMoved(pos), button(true)]);
            frame(vec![button(false)])
        };
        assert!(click(300., 75.).settings);
        assert!(click(354., 23.).minimize);
        assert!(click(384., 23.).close);
        assert!(click(110., 114.).search_focused);
        frame(vec![Event::Text("abc".into())]);
        assert_eq!(search, "abc");
    }
}
