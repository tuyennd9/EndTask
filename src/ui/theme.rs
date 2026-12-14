//! Color palette and egui style for the EndTask window.

use crate::settings::{Settings, ThemeMode};
use egui::{
    Color32, Context, CornerRadius, FontId, Stroke, Style, TextStyle, Theme, ThemePreference, Vec2,
    Visuals,
};

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub input: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub toggle_off: Color32,
    pub highlight: Color32,
    pub accent_text: Color32,
    pub danger: Color32,
    pub danger_fill: Color32,
    pub warning: Color32,
    pub selection: Color32,
}

fn rgb(code: u32) -> Color32 {
    let [_, r, g, b] = code.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("Semibold".into()))
}

impl Palette {
    pub fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::Dark => Self {
                dark: true,
                bg: rgb(0x111214),
                surface: rgb(0x191A1E),
                surface_hover: rgb(0x292633),
                input: rgb(0x25262C),
                border: rgb(0x35353F),
                text: rgb(0xF1F1F5),
                muted: rgb(0xA6A7B3),
                accent: rgb(0x8B5CF6),
                highlight: rgb(0xC6ABFF),
                toggle_off: rgb(0x353640),
                accent_text: Color32::WHITE,
                danger: rgb(0xFF808F),
                danger_fill: rgb(0x40232D),
                warning: rgb(0xFFC074),
                selection: rgb(0x302344),
            },
            Theme::Light => Self {
                dark: false,
                bg: Color32::from_rgb(0xF4, 0xF5, 0xF8),
                surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                surface_hover: Color32::from_rgb(0xEC, 0xEF, 0xF4),
                input: Color32::from_rgb(0xED, 0xF0, 0xF5),
                border: Color32::from_rgb(0xDF, 0xE3, 0xEA),
                text: Color32::from_rgb(0x17, 0x1A, 0x21),
                muted: Color32::from_rgb(0x69, 0x70, 0x80),
                accent: rgb(0x7642D9),
                highlight: rgb(0x622EBD),
                toggle_off: rgb(0x9493A3),
                accent_text: Color32::WHITE,
                danger: Color32::from_rgb(0xD9, 0x3D, 0x43),
                danger_fill: Color32::from_rgb(0xFD, 0xE9, 0xEA),
                warning: Color32::from_rgb(0xA9, 0x64, 0x0B),
                selection: Color32::from_rgb(0xEC, 0xE4, 0xFF),
            },
        }
    }

    pub fn accent_soft(&self, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(self.accent.r(), self.accent.g(), self.accent.b(), alpha)
    }

    pub fn danger_soft(&self, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(self.danger.r(), self.danger.g(), self.danger.b(), alpha)
    }

    pub fn current(ctx: &Context) -> Self {
        Self::for_theme(ctx.theme())
    }
}

pub fn theme_preference(mode: ThemeMode) -> ThemePreference {
    match mode {
        ThemeMode::System => ThemePreference::System,
        ThemeMode::Light => ThemePreference::Light,
        ThemeMode::Dark => ThemePreference::Dark,
    }
}

/// Segoe UI covers the full Vietnamese alphabet on Windows 10 and 11.
pub fn install_font(ctx: &Context) {
    let mut fonts = egui::FontDefinitions::default();
    let body = egui::FontFamily::Proportional;
    let directory =
        std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default()).join("Fonts");
    if let Ok(bytes) = std::fs::read(directory.join("segoeui.ttf")) {
        fonts
            .font_data
            .insert("Segoe UI".into(), egui::FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(body.clone())
            .or_default()
            .insert(0, "Segoe UI".into());
    }
    let mut bold = fonts.families[&body].clone();
    if let Ok(bytes) = std::fs::read(directory.join("seguisb.ttf")) {
        fonts.font_data.insert(
            "Segoe UI Semibold".into(),
            egui::FontData::from_owned(bytes).into(),
        );
        bold.insert(0, "Segoe UI Semibold".into());
    }
    fonts.families.insert(semibold(14.).family, bold);
    ctx.set_fonts(fonts);
}

/// Install the application font sizes, spacing and light/dark visuals.
pub fn install(ctx: &Context, settings: &Settings) {
    ctx.set_theme(theme_preference(settings.theme));
    ctx.set_zoom_factor(settings.ui_scale.factor());

    let light = palette_of(Theme::Light);
    let dark = palette_of(Theme::Dark);
    ctx.set_style_of(Theme::Light, style_for(&light, settings));
    ctx.set_style_of(Theme::Dark, style_for(&dark, settings));
}

fn palette_of(theme: Theme) -> Palette {
    Palette::for_theme(theme)
}

fn style_for(palette: &Palette, settings: &Settings) -> Style {
    let mut style = Style::default();
    let mut visuals = if palette.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = palette.bg;
    visuals.window_fill = palette.surface;
    visuals.extreme_bg_color = palette.input;
    visuals.faint_bg_color = palette.surface_hover;
    visuals.override_text_color = None;
    visuals.weak_text_color = Some(palette.muted);
    visuals.selection.bg_fill = palette.selection;
    visuals.selection.stroke = Stroke::new(1.0, palette.accent);
    visuals.hyperlink_color = palette.accent;
    visuals.warn_fg_color = palette.warning;
    visuals.error_fg_color = palette.danger;
    visuals.window_stroke = Stroke::new(1.0, palette.border);
    visuals.text_cursor.stroke = Stroke::new(1.4, palette.accent);

    visuals.widgets.noninteractive.bg_fill = palette.surface;
    visuals.widgets.noninteractive.weak_bg_fill = palette.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.bg_stroke = Stroke::NONE;
        widget.corner_radius = CornerRadius::same(6);
        widget.fg_stroke = Stroke::new(1.0, palette.text);
    }
    visuals.widgets.inactive.weak_bg_fill = palette.input;
    visuals.widgets.inactive.bg_fill = palette.input;
    visuals.widgets.hovered.weak_bg_fill = palette.surface_hover;
    visuals.widgets.hovered.bg_fill = palette.surface_hover;
    visuals.widgets.active.weak_bg_fill = palette.selection;
    visuals.widgets.active.bg_fill = palette.surface_hover;
    visuals.widgets.open.weak_bg_fill = palette.surface_hover;
    visuals.widgets.open.bg_fill = palette.surface_hover;

    style.visuals = visuals;
    style.animation_time = settings.animation_level.animation_time().min(0.15);
    style.spacing.item_spacing = Vec2::new(6.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.interact_size = Vec2::new(30.0, 28.0);
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.window_margin = egui::Margin::same(10);
    style.spacing.scroll.bar_width = 5.0;
    style.spacing.scroll.floating = true;

    style.text_styles.insert(TextStyle::Heading, semibold(16.0));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(13.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(13.0));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(12.0));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(11.0));

    style
}

// Layout constants used by the composed window.
pub const TITLEBAR_H: f32 = 58.;
pub const TAB_H: f32 = 34.;
pub const SEARCH_H: f32 = 40.;
pub const ROW_H: f32 = 32.;
pub const FOOTER_H: f32 = 46.;
pub const PAD: f32 = 12.;
