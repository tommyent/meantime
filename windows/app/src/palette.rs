//! Windows 11 Solid Light and Dark color palettes for Meantime.

use eframe::egui::{self, Color32, Stroke};

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub surface: Color32,
    pub card: Color32,
    pub card_selected: Color32,
    pub border: Color32,
    pub divider: Color32,
    pub primary: Color32,
    pub secondary: Color32,
    pub tertiary: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub input_bg: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_text: Color32,
    pub running: Color32,
    pub warning: Color32,
    pub warning_bg: Color32,
    pub error: Color32,
    pub error_bg: Color32,
    pub toggle_knob: Color32,
    pub toast_bg: Color32,
}

const DARK: Palette = Palette {
    dark: true,
    surface: Color32::from_rgb(30, 30, 32),
    card: Color32::from_rgb(41, 41, 45),
    card_selected: Color32::from_rgb(52, 53, 59),
    border: Color32::from_rgb(62, 62, 68),
    divider: Color32::from_rgb(52, 52, 56),
    primary: Color32::from_rgb(244, 244, 246),
    secondary: Color32::from_rgb(168, 168, 176),
    tertiary: Color32::from_rgb(122, 122, 130),
    control: Color32::from_rgb(52, 52, 56),
    control_hover: Color32::from_rgb(64, 64, 70),
    input_bg: Color32::from_rgb(38, 38, 42),
    accent: Color32::from_rgb(10, 132, 255),
    accent_hover: Color32::from_rgb(36, 148, 255),
    accent_text: Color32::WHITE,
    running: Color32::from_rgb(48, 209, 88),
    warning: Color32::from_rgb(255, 179, 64),
    warning_bg: Color32::from_rgb(56, 44, 24),
    error: Color32::from_rgb(255, 99, 97),
    error_bg: Color32::from_rgb(60, 30, 32),
    toggle_knob: Color32::WHITE,
    toast_bg: Color32::from_rgb(46, 46, 52),
};

const LIGHT: Palette = Palette {
    dark: false,
    surface: Color32::from_rgb(245, 245, 247),
    card: Color32::from_rgb(255, 255, 255),
    card_selected: Color32::from_rgb(232, 240, 252),
    border: Color32::from_rgb(220, 222, 228),
    divider: Color32::from_rgb(228, 228, 232),
    primary: Color32::from_rgb(24, 24, 27),
    secondary: Color32::from_rgb(98, 100, 108),
    tertiary: Color32::from_rgb(142, 144, 152),
    control: Color32::from_rgb(255, 255, 255),
    control_hover: Color32::from_rgb(240, 241, 245),
    input_bg: Color32::from_rgb(255, 255, 255),
    accent: Color32::from_rgb(0, 103, 192),
    accent_hover: Color32::from_rgb(16, 118, 208),
    accent_text: Color32::WHITE,
    running: Color32::from_rgb(22, 142, 62),
    warning: Color32::from_rgb(180, 95, 0),
    warning_bg: Color32::from_rgb(255, 244, 224),
    error: Color32::from_rgb(188, 36, 32),
    error_bg: Color32::from_rgb(253, 236, 236),
    toggle_knob: Color32::WHITE,
    toast_bg: Color32::from_rgb(255, 255, 255),
};

pub fn tray_ink(light_taskbar: bool) -> u8 {
    if light_taskbar { 24 } else { 255 }
}

pub const TRAY_RUNNING_DOT: [u8; 4] = [48, 209, 88, 255];

impl Palette {
    pub const fn of(dark: bool) -> Self {
        if dark { DARK } else { LIGHT }
    }

    pub fn install(ctx: &egui::Context) {
        ctx.all_styles_mut(|style| Self::of(style.visuals.dark_mode).apply(&mut style.visuals));
    }

    #[cfg(windows)]
    pub fn inactive_caption_text(self) -> Color32 {
        let button_ink = if self.dark { 255 } else { 0 };
        let blend = |c| ((3 * u16::from(c) + 2 * button_ink + 2) / 5) as u8;
        Color32::from_rgb(
            blend(self.surface.r()),
            blend(self.surface.g()),
            blend(self.surface.b()),
        )
    }

    fn apply(self, v: &mut egui::Visuals) {
        v.override_text_color = Some(self.primary);
        v.weak_text_color = Some(self.secondary);
        v.hyperlink_color = self.accent;
        v.panel_fill = self.surface;
        v.window_fill = self.card;
        v.window_stroke = Stroke::new(1.0, self.border);
        v.faint_bg_color = self.card;
        v.extreme_bg_color = self.input_bg;
        v.text_edit_bg_color = Some(self.input_bg);
        v.warn_fg_color = self.warning;
        v.error_fg_color = self.error;
        v.selection.bg_fill = self
            .accent
            .gamma_multiply(if self.dark { 0.35 } else { 0.22 });
        v.selection.stroke = Stroke::new(1.0, self.accent);
        v.widgets.noninteractive.bg_fill = self.surface;
        v.widgets.noninteractive.weak_bg_fill = self.surface;
        v.widgets.noninteractive.fg_stroke.color = self.primary;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border);
        for (widget, fill, outline) in [
            (&mut v.widgets.inactive, self.control, self.border),
            (&mut v.widgets.open, self.control, self.border),
            (&mut v.widgets.hovered, self.control_hover, self.border),
            (&mut v.widgets.active, self.control_hover, self.accent),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = Stroke::new(1.0, outline);
            widget.fg_stroke.color = self.primary;
        }
    }
}
