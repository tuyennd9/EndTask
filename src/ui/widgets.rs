//! Small hand-painted controls shared by the window chrome and list rows.

use super::theme::{semibold, Palette, ROW_H};
use crate::process::scan::{avatar_seed, initial};
use egui::{pos2, vec2, Frame, StrokeKind};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Response, Sense, Shape, Stroke,
    Ui, Vec2,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Gear,
    Minimize,
    Close,
    Refresh,
    Search,
    Grid,
    Exit,
    ChevronDown,
    Check,
    Trash,
}

pub fn glyph_button(
    ui: &mut Ui,
    glyph: Glyph,
    size: f32,
    palette: &Palette,
    danger_hover: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        if hovered {
            let fill = if danger_hover {
                palette.danger_soft(40)
            } else {
                palette.surface_hover
            };
            ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
        }
        let color = if hovered && danger_hover {
            palette.danger
        } else if hovered {
            palette.text
        } else {
            palette.muted
        };
        paint_glyph(
            ui.painter(),
            rect.center(),
            glyph,
            color,
            (size * 0.32).clamp(4.0, 8.0),
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn paint_glyph(
    painter: &egui::Painter,
    center: Pos2,
    glyph: Glyph,
    color: Color32,
    radius: f32,
) {
    let stroke = Stroke::new(1.5, color);
    match glyph {
        Glyph::Close => {
            let d = radius * 0.72;
            painter.line_segment(
                [center + Vec2::new(-d, -d), center + Vec2::new(d, d)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(d, -d), center + Vec2::new(-d, d)],
                stroke,
            );
        }
        Glyph::Minimize => {
            painter.line_segment(
                [
                    center + Vec2::new(-radius * 0.8, 0.0),
                    center + Vec2::new(radius * 0.8, 0.0),
                ],
                stroke,
            );
        }
        Glyph::Gear => {
            painter.circle_stroke(center, radius * 0.32, stroke);
            let mut pts = Vec::with_capacity(32);
            for i in 0..8 {
                for (angle, scale) in [(-0.32, 0.73), (-0.16, 1.), (0.16, 1.), (0.32, 0.73)] {
                    let a = i as f32 * std::f32::consts::FRAC_PI_4 + angle;
                    pts.push(center + Vec2::angled(a) * radius * scale);
                }
            }
            painter.add(Shape::closed_line(pts, Stroke::new(1.2, color)));
        }
        Glyph::Refresh => {
            let mut points = Vec::new();
            for i in 0..=24 {
                let angle = 0.35 + i as f32 * 5.36 / 24.;
                points.push(center + Vec2::angled(angle) * radius * 0.77);
            }
            let tip = points[24];
            painter.add(Shape::line(points, stroke));
            painter.add(Shape::line(
                vec![tip + vec2(-4., 0.), tip, tip + vec2(0., -4.)],
                stroke,
            ));
        }
        Glyph::Search => {
            painter.circle_stroke(
                center + Vec2::new(-radius * 0.16, -radius * 0.16),
                radius * 0.52,
                stroke,
            );
            painter.line_segment(
                [
                    center + Vec2::new(radius * 0.24, radius * 0.24),
                    center + Vec2::new(radius * 0.82, radius * 0.82),
                ],
                stroke,
            );
        }
        Glyph::Grid => {
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    painter.rect_stroke(
                        Rect::from_center_size(
                            center + vec2(x, y) * radius * 0.53,
                            Vec2::splat(radius * 0.68),
                        ),
                        1,
                        stroke,
                        StrokeKind::Middle,
                    );
                }
            }
        }
        Glyph::Exit => {
            let d = radius * 0.8;
            painter.add(Shape::line(
                vec![
                    center + vec2(0., -d),
                    center + vec2(-d, -d),
                    center + vec2(-d, d),
                    center + vec2(0., d),
                ],
                stroke,
            ));
            painter.line_segment([center + vec2(-d * 0.33, 0.), center + vec2(d, 0.)], stroke);
            for sign in [-1., 1.] {
                painter.line_segment(
                    [
                        center + vec2(d, 0.),
                        center + vec2(0.53 * d, sign * 0.46 * d),
                    ],
                    stroke,
                );
            }
        }
        Glyph::ChevronDown => {
            painter.line_segment(
                [
                    center + Vec2::new(-radius * 0.6, -radius * 0.25),
                    center + Vec2::new(0.0, radius * 0.35),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    center + Vec2::new(0.0, radius * 0.35),
                    center + Vec2::new(radius * 0.6, -radius * 0.25),
                ],
                stroke,
            );
        }
        Glyph::Check => {
            painter.line_segment(
                [
                    center + Vec2::new(-radius * 0.6, 0.0),
                    center + Vec2::new(-radius * 0.12, radius * 0.48),
                ],
                Stroke::new(1.8, color),
            );
            painter.line_segment(
                [
                    center + Vec2::new(-radius * 0.12, radius * 0.48),
                    center + Vec2::new(radius * 0.7, -radius * 0.5),
                ],
                Stroke::new(1.8, color),
            );
        }
        Glyph::Trash => {
            painter.rect_stroke(
                Rect::from_center_size(
                    center + Vec2::new(0.0, radius * 0.18),
                    Vec2::new(radius * 1.15, radius * 1.3),
                ),
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    center + Vec2::new(-radius * 0.85, -radius * 0.45),
                    center + Vec2::new(radius * 0.85, -radius * 0.45),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    center + Vec2::new(-radius * 0.3, -radius * 0.7),
                    center + Vec2::new(radius * 0.3, -radius * 0.7),
                ],
                stroke,
            );
        }
    }
}

pub fn brand(painter: &egui::Painter, rect: Rect, p: &Palette) {
    painter.rect_filled(rect, 8, p.selection);
    painter.rect_stroke(rect, 8, (1., p.accent_soft(92)), StrokeKind::Inside);
    let c = rect.center();
    let ink = if p.dark {
        Color32::from_rgb(175, 140, 255)
    } else {
        p.accent
    };
    for quad in [
        [(-9., -9.), (11., -9.), (9., -4.), (-11., -4.)],
        [(-2., -3.), (4., -3.), (0., 10.), (-6., 10.)],
    ] {
        painter.add(Shape::convex_polygon(
            quad.map(|(x, y)| c + vec2(x, y)).to_vec(),
            ink,
            Stroke::NONE,
        ));
    }
}

/// Fallback avatar for apps whose icon cannot be loaded.
pub fn paint_avatar(painter: &egui::Painter, rect: Rect, name: &str) {
    let seed = avatar_seed(name);
    let hue = (seed % 360) as f32 / 360.0;
    let fill: Color32 = egui::ecolor::Hsva::new(hue, 0.48, 0.62, 1.0).into();
    painter.rect_filled(rect, CornerRadius::same((rect.width() * 0.28) as u8), fill);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial(name),
        FontId::proportional((rect.height() * 0.46).max(10.0)),
        Color32::WHITE,
    );
}

pub fn paint_checkbox(painter: &egui::Painter, rect: Rect, selected: bool, palette: &Palette) {
    if selected {
        painter.rect_filled(rect, CornerRadius::same(4), palette.accent);
        paint_glyph(
            painter,
            rect.center(),
            Glyph::Check,
            palette.accent_text,
            rect.width() * 0.28,
        );
    } else {
        painter.rect_filled(rect, CornerRadius::same(4), Color32::TRANSPARENT);
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.2, palette.muted),
            egui::StrokeKind::Inside,
        );
    }
}

pub fn group(ui: &mut Ui, p: &Palette, title: &str, subtitle: &str, body: impl FnOnce(&mut Ui)) {
    Frame::NONE
        .fill(p.surface)
        .stroke((1., p.border))
        .corner_radius(7)
        .inner_margin(egui::Margin {
            left: 0,
            right: 0,
            top: 0,
            bottom: 4,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.;
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::hover());
            let painter = ui.painter();
            let heading = painter.layout_no_wrap(title.into(), semibold(13.), p.text);
            let end = heading.size().x + 33.;
            // Rounded top left corner, with a short sloping edge at the end of the tint.
            let points = [
                (0., 6.),
                (0.6, 3.4),
                (2., 1.6),
                (4., 0.3),
                (6., 0.),
                (end, 0.),
                (end - 12., 24.),
                (end - 14., 27.),
                (end - 17., 28.),
                (0., 28.),
            ];
            painter.add(Shape::convex_polygon(
                points.iter().map(|&(x, y)| r.min + vec2(x, y)).collect(),
                p.selection,
                Stroke::NONE,
            ));
            painter.galley(
                pos2(r.left() + 11., r.center().y - heading.size().y / 2.),
                heading,
                p.text,
            );
            if !subtitle.is_empty() {
                painter.text(
                    r.right_center() - vec2(11., 0.),
                    Align2::RIGHT_CENTER,
                    subtitle,
                    FontId::proportional(12.),
                    p.muted,
                );
            }
            ui.add_space(3.);
            ui.scope_builder(egui::UiBuilder::new().id_salt(title), body);
        });
}

pub fn setting_row(ui: &mut Ui, p: &Palette, label: &str, content: impl FnOnce(&mut Ui)) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let r = area.shrink2(vec2(11., 0.));
    ui.painter().text(
        r.left_center(),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.),
        p.text,
    );
    let mut right = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(label)
            .max_rect(r)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    content(&mut right);
}

pub fn toggle(ui: &mut Ui, p: &Palette, value: &mut bool, label: &str) -> Response {
    let (area, mut response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *value, label)
    });
    if ui.is_rect_visible(area) {
        let painter = ui.painter();
        if response.hovered() || response.has_focus() {
            painter.rect_filled(area, 0, p.surface_hover);
        }
        let r = area.shrink2(vec2(11., 0.));
        let track = Rect::from_center_size(r.right_center() - vec2(16., 0.), vec2(32., 18.));
        let t = ui.ctx().animate_bool_responsive(response.id, *value);
        painter.rect_filled(track, 9, p.toggle_off.lerp_to_gamma(p.accent, t));
        painter.circle_filled(
            track.left_center() + vec2(9. + 14. * t, 0.),
            6.5,
            Color32::WHITE,
        );
        if response.has_focus() {
            painter.rect_stroke(track.expand(2.), 11, (1., p.highlight), StrokeKind::Outside);
        }
        painter.text(
            r.left_center(),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.),
            p.text,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn segments<T: Copy + PartialEq, const N: usize>(
    ui: &mut Ui,
    p: &Palette,
    value: &mut T,
    options: [(T, &str); N],
) {
    let (area, _) = ui.allocate_exact_size(vec2(188., 26.), Sense::hover());
    ui.painter().rect_filled(area, 6, p.input);
    ui.painter()
        .rect_stroke(area, 6, (1., p.border), StrokeKind::Inside);
    let width = (area.width() - 4.) / N as f32;
    for (i, (mode, label)) in options.into_iter().enumerate() {
        let r = Rect::from_min_size(area.min + vec2(2. + i as f32 * width, 2.), vec2(width, 22.));
        let response = ui
            .interact(r, ui.scope_id().with(i), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if response.clicked() {
            *value = mode;
        }
        let active = *value == mode;
        if active || response.hovered() || response.has_focus() {
            ui.painter()
                .rect_filled(r, 4, if active { p.accent } else { p.surface_hover });
        }
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.),
            if active { p.accent_text } else { p.text },
        );
    }
}

pub fn popup_title(ui: &mut Ui, p: &Palette, title: &str) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [ui.available_width() - 32., 26.],
            egui::Label::new(
                egui::RichText::new(title)
                    .font(semibold(13.))
                    .color(p.highlight),
            )
            .truncate(),
        );
        if glyph_button(ui, Glyph::Close, 24., p, true)
            .on_hover_text(tr!("Đóng", "Close"))
            .clicked()
        {
            ui.close();
        }
    });
}

pub fn action_button<'a>(
    text: impl Into<String>,
    fill: Color32,
    text_color: Color32,
    p: &Palette,
) -> egui::Button<'a> {
    egui::Button::new(
        egui::RichText::new(text)
            .font(semibold(12.5))
            .color(text_color),
    )
    .fill(fill)
    .stroke((1., if fill == p.input { p.border } else { fill }))
    .corner_radius(6)
    .min_size(vec2(0., 28.))
}

pub fn ellipsis(painter: &egui::Painter, rect: Rect, label: &str, font: FontId, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width().max(1.));
    let galley = painter.layout_job(job);
    painter.galley(
        rect.left_center() - vec2(0., galley.size().y / 2.),
        galley,
        color,
    );
}
