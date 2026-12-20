//! Settings window mirroring `Sources/SettingsView.swift` (Windows Solid appearance, no Glass).

use crate::palette::Palette;
use crate::platform;
use crate::widgets;
use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Key, Layout, Margin, Modifiers, RichText, Stroke,
    Ui, vec2,
};
use meantime_core::freshbos::scrub;
use meantime_core::{AppEngine, ColorMode, KeyCombo, RoundDirection, ShortcutAction};

#[derive(Clone, Debug)]
pub enum SettingsAction {
    Connect {
        server: String,
        token: String,
    },
    Disconnect,
    ChangeHotKey {
        action: ShortcutAction,
        combo: KeyCombo,
    },
    ClearHotKey(ShortcutAction),
    ColorModeChanged(ColorMode),
    Close,
}

pub struct SettingsState {
    pub server_input: String,
    pub token_input: String,
    pub busy: bool,
    pub banner: Option<(String, bool)>,
    pub confirm_disconnect: bool,
    pub recording: Option<ShortcutAction>,
    pub launch_at_login: bool,
    pub login_item_error: Option<String>,
}

impl SettingsState {
    pub fn new(engine: &AppEngine) -> Self {
        Self {
            server_input: engine.secrets.server().unwrap_or("").to_owned(),
            token_input: String::new(),
            busy: false,
            banner: None,
            confirm_disconnect: false,
            recording: None,
            launch_at_login: platform::launch_enabled(),
            login_item_error: None,
        }
    }

    pub fn set_banner(&mut self, text: String, is_error: bool) {
        self.banner = Some((text, is_error));
    }

    /// Settings closed, by Done, Esc or the title bar's close button. Each showing starts without the
    /// last one's note, as on the Mac.
    pub fn closed(&mut self) {
        self.recording = None;
        self.banner = None;
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        engine: &mut AppEngine,
        palette: Palette,
    ) -> Vec<SettingsAction> {
        let mut actions = Vec::new();

        // Capture global shortcut recording before normal key handling.
        if let Some(recording_action) = self.recording {
            let mut captured: Option<Option<KeyCombo>> = None;
            ui.input(|i| {
                for ev in &i.events {
                    if let egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } = ev
                    {
                        if *key == Key::Escape {
                            captured = Some(None);
                            break;
                        }
                        if let Some(combo) = platform::combo_from_egui_key(*key, *modifiers) {
                            captured = Some(Some(combo));
                            break;
                        }
                    }
                }
            });
            if let Some(result) = captured {
                self.recording = None;
                if let Some(combo) = result {
                    actions.push(SettingsAction::ChangeHotKey {
                        action: recording_action,
                        combo,
                    });
                }
            }
        } else if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if self.confirm_disconnect {
                self.confirm_disconnect = false;
            } else {
                actions.push(SettingsAction::Close);
            }
        }

        let panel_frame = Frame::new()
            .fill(palette.surface)
            .inner_margin(Margin::ZERO);
        let footer_frame = Frame::new().fill(palette.surface).inner_margin(Margin {
            left: 18,
            right: 18,
            top: 8,
            bottom: 14,
        });
        egui::Panel::bottom("settings_footer")
            .frame(footer_frame)
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.style_mut()
                    .text_styles
                    .insert(egui::TextStyle::Body, egui::FontId::proportional(13.5));
                if let Some((msg, is_error)) = &self.banner {
                    let fg = if *is_error {
                        palette.error
                    } else {
                        palette.primary
                    };
                    let bg = if *is_error {
                        palette.error_bg
                    } else {
                        palette.card
                    };
                    Frame::new()
                        .fill(bg)
                        .stroke(Stroke::new(
                            1.0,
                            if *is_error {
                                palette.error.gamma_multiply(0.5)
                            } else {
                                palette.border
                            },
                        ))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(msg).size(12.5).color(fg));
                        });
                    ui.add_space(8.0);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new("Done").min_size(vec2(76.0, 28.0)))
                        .clicked()
                    {
                        self.recording = None;
                        actions.push(SettingsAction::Close);
                    }
                });
            });

        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ui, |ui| {
                ui.style_mut()
                    .text_styles
                    .insert(egui::TextStyle::Body, egui::FontId::proportional(13.5));

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 12.0;
                            self.draw_freshbos_section(ui, engine, palette, &mut actions);
                            self.draw_timer_section(ui, engine, palette, &mut actions);
                            self.draw_appearance_section(ui, engine, palette, &mut actions);
                        });
                    });
            });

        actions
    }

    fn draw_freshbos_section(
        &mut self,
        ui: &mut Ui,
        engine: &AppEngine,
        palette: Palette,
        actions: &mut Vec<SettingsAction>,
    ) {
        section_card(ui, palette, "Freshbos", |ui| {
            if engine.logged_in() {
                ui.horizontal(|ui| {
                    let (dot_r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                    ui.painter()
                        .circle_filled(dot_r.center(), 5.5, palette.running);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let title = if engine.account_label().is_empty() {
                            "Connected".to_owned()
                        } else {
                            format!("Connected to {}", engine.account_label())
                        };
                        ui.label(RichText::new(title).size(13.5).strong());
                        ui.label(
                            RichText::new(engine.catalog_summary())
                                .size(12.0)
                                .color(palette.secondary),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let busy = engine.pushing || engine.pulling;
                        if ui
                            .add_enabled(
                                !busy,
                                egui::Button::new(RichText::new("Disconnect").color(palette.error)),
                            )
                            .clicked()
                        {
                            self.confirm_disconnect = true;
                        }
                    });
                });

                if self.confirm_disconnect {
                    ui.add_space(8.0);
                    widgets::horizontal_divider(ui, palette);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Disconnect from Freshbos? Your timers are kept.")
                                .size(12.5)
                                .color(palette.secondary),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Confirm").color(Color32::WHITE),
                                    )
                                    .fill(palette.error)
                                    .small(),
                                )
                                .clicked()
                            {
                                self.confirm_disconnect = false;
                                actions.push(SettingsAction::Disconnect);
                            }
                            if ui.small_button("Cancel").clicked() {
                                self.confirm_disconnect = false;
                            }
                        });
                    });
                }
            } else {
                ui.label(
                    RichText::new(
                        "In Freshbos, open Settings > AI Assistants & MCP > Personal Access Tokens and create a token for Meantime. Paste it here with your Freshbos address.",
                    )
                    .size(12.5)
                    .color(palette.secondary),
                );
                ui.add_space(8.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.server_input)
                        .hint_text("Freshbos address, like https://books.example.com")
                        .margin(Margin::symmetric(10, 8))
                        .min_size(vec2(0.0, 34.0))
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(6.0);
                let token_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.token_input)
                        .password(true)
                        .hint_text("Personal access token (fbos_…)")
                        .margin(Margin::symmetric(10, 8))
                        .min_size(vec2(0.0, 34.0))
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(8.0);
                let can_connect = !scrub(&self.server_input).is_empty()
                    && !scrub(&self.token_input).is_empty()
                    && !self.busy;
                let enter_submit =
                    token_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let (label, fill) = connect_colors(palette, can_connect);
                let btn = ui.add_enabled(
                    can_connect,
                    egui::Button::new(
                        RichText::new(if self.busy {
                            "Connecting…"
                        } else {
                            "Connect"
                        })
                        .color(label),
                    )
                    .fill(fill)
                    .min_size(vec2(96.0, 28.0)),
                );
                if (btn.clicked() || (enter_submit && can_connect)) && !self.busy {
                    self.busy = true;
                    actions.push(SettingsAction::Connect {
                        server: self.server_input.clone(),
                        token: self.token_input.clone(),
                    });
                }
            }
        });
    }

    fn draw_timer_section(
        &mut self,
        ui: &mut Ui,
        engine: &mut AppEngine,
        palette: Palette,
        actions: &mut Vec<SettingsAction>,
    ) {
        section_card(ui, palette, "Timer", |ui| {
            // Idle warning stepper
            ui.horizontal(|ui| {
                let text = if engine.idle_minutes > 0 {
                    format!("Idle warning after {} min", engine.idle_minutes)
                } else {
                    "Idle warning off".to_owned()
                };
                ui.label(text);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            engine.idle_minutes < 60,
                            egui::Button::new("+").min_size(vec2(26.0, 24.0)),
                        )
                        .clicked()
                    {
                        engine.idle_minutes = (engine.idle_minutes + 1).min(60);
                        engine.persist();
                    }
                    if ui
                        .add_enabled(
                            engine.idle_minutes > 0,
                            egui::Button::new("−").min_size(vec2(26.0, 24.0)),
                        )
                        .clicked()
                    {
                        engine.idle_minutes = engine.idle_minutes.saturating_sub(1);
                        engine.persist();
                    }
                });
            });

            ui.add_space(6.0);
            widgets::horizontal_divider(ui, palette);
            ui.add_space(6.0);

            // Round on push
            ui.horizontal(|ui| {
                ui.label("Round on push");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let selected = match engine.round_minutes {
                        15 => "15 minutes",
                        30 => "30 minutes",
                        _ => "No extra rounding",
                    };
                    egui::ComboBox::from_id_salt("round_minutes")
                        .width(150.0)
                        .selected_text(selected)
                        .show_ui(ui, |ui| {
                            for (mins, label) in [
                                (0, "No extra rounding"),
                                (15, "15 minutes"),
                                (30, "30 minutes"),
                            ] {
                                if ui
                                    .selectable_label(engine.round_minutes == mins, label)
                                    .clicked()
                                {
                                    engine.round_minutes = mins;
                                    engine.persist();
                                }
                            }
                        });
                });
            });

            if engine.round_minutes > 0 {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Direction");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut dir = engine.round_direction;
                        if widgets::segmented(
                            ui,
                            palette,
                            &mut dir,
                            &[
                                (RoundDirection::Nearest, "Nearest"),
                                (RoundDirection::Up, "Always up"),
                                (RoundDirection::Down, "Always down"),
                            ],
                        ) {
                            engine.round_direction = dir;
                            engine.persist();
                        }
                    });
                });
            }

            ui.add_space(4.0);
            ui.label(
                RichText::new(engine.round_caption())
                    .size(12.0)
                    .color(palette.secondary),
            );

            ui.add_space(8.0);
            widgets::horizontal_divider(ui, palette);
            ui.add_space(8.0);

            // Global shortcuts
            for action in ShortcutAction::ALL {
                let is_recording = self.recording == Some(action);
                let combo = engine.shortcuts.get(&action).cloned();
                ui.horizontal(|ui| {
                    ui.label(format!("{}:", action.title()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if combo.is_some() && !is_recording && ui.small_button("Clear").clicked() {
                            actions.push(SettingsAction::ClearHotKey(action));
                        }
                        let btn_text = if is_recording {
                            "Press keys… (Esc cancels)"
                        } else if combo.is_some() {
                            "Change"
                        } else {
                            "Set"
                        };
                        if ui.small_button(btn_text).clicked() {
                            self.recording = if is_recording { None } else { Some(action) };
                        }
                        if let Some(c) = &combo {
                            ui.label(RichText::new(&c.label).monospace().color(palette.primary));
                        } else {
                            ui.label(RichText::new("None").color(palette.secondary));
                        }
                    });
                });
                ui.add_space(4.0);
            }
            ui.label(
                RichText::new(
                    "Shortcuts work from any app. Click Set, then press a combination with Ctrl, Alt, or Win.",
                )
                .size(12.0)
                .color(palette.secondary),
            );
            if let Some(err) = &engine.hot_key_error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).size(12.5).color(palette.error));
            }

            ui.add_space(8.0);
            widgets::horizontal_divider(ui, palette);
            ui.add_space(8.0);

            // Launch at login
            ui.horizontal(|ui| {
                ui.label("Launch at login");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::toggle_switch(
                        ui,
                        palette,
                        &mut self.launch_at_login,
                        "Launch at login",
                    )
                    .changed()
                    {
                        self.login_item_error = None;
                        if let Err(err) = platform::launch_at_login(self.launch_at_login) {
                            self.login_item_error =
                                Some(format!("Couldn't change launch at login. {err}"));
                        }
                        #[cfg(windows)]
                        {
                            self.launch_at_login = platform::launch_enabled();
                        }
                    }
                });
            });
            if let Some(err) = &self.login_item_error {
                ui.label(RichText::new(err).size(12.5).color(palette.error));
            }
        });
    }

    fn draw_appearance_section(
        &mut self,
        ui: &mut Ui,
        engine: &mut AppEngine,
        palette: Palette,
        actions: &mut Vec<SettingsAction>,
    ) {
        section_card(ui, palette, "Appearance", |ui| {
            ui.horizontal(|ui| {
                ui.label("Mode");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut mode = engine.color_mode;
                    if widgets::segmented(
                        ui,
                        palette,
                        &mut mode,
                        &[
                            (ColorMode::System, "System"),
                            (ColorMode::Light, "Light"),
                            (ColorMode::Dark, "Dark"),
                        ],
                    ) {
                        engine.color_mode = mode;
                        engine.persist();
                        actions.push(SettingsAction::ColorModeChanged(mode));
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("System follows Windows' light or dark setting.")
                    .size(12.0)
                    .color(palette.secondary),
            );
        });
    }
}

fn section_card(ui: &mut Ui, palette: Palette, title: &str, body: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.label(
            RichText::new(title)
                .size(14.5)
                .strong()
                .color(palette.primary),
        );
        Frame::new()
            .fill(palette.card)
            .stroke(Stroke::new(1.0, palette.border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                body(ui);
            });
    });
}

/// Connect's label and fill colors. Disabled uses the primary text color, as other disabled
/// buttons do: Light's control fill is white, like `accent_text`.
fn connect_colors(palette: Palette, enabled: bool) -> (Color32, Color32) {
    if enabled {
        (palette.accent_text, palette.accent)
    } else {
        (palette.primary, palette.control)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast ratio of two opaque colors.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let lum = |c: Color32| {
            let lin = |v: u8| {
                let v = f32::from(v) / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
        };
        let (hi, lo) = (lum(a).max(lum(b)), lum(a).min(lum(b)));
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn disabled_connect_label_is_readable_in_both_modes() {
        for dark in [false, true] {
            let (label, fill) = connect_colors(Palette::of(dark), false);
            let ratio = contrast(label, fill);
            // Before egui's disabled fade, so the faded label still reads.
            assert!(
                ratio >= 4.5,
                "dark={dark}: disabled Connect label {ratio:.2}:1"
            );
        }
    }

    #[test]
    fn closing_settings_drops_its_note() {
        let mut s = SettingsState {
            server_input: "https://books.example.com".into(),
            token_input: String::new(),
            busy: false,
            banner: None,
            confirm_disconnect: false,
            recording: Some(ShortcutAction::Panel),
            launch_at_login: false,
            login_item_error: None,
        };
        s.set_banner("Connected to Northwind Studio.".into(), false);
        s.closed();
        // The note sits in the footer, so a kept one hid Appearance on every later open at 640.
        assert_eq!(s.banner, None, "the next open starts without the last note");
        assert_eq!(s.recording, None);
    }
}
