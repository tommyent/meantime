//! Shared main timer view used in both the Full Window and the Tray Timer Panel.
//! Mirrors `Sources/MainView.swift`.

use crate::palette::Palette;
use crate::widgets;
use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Key, Layout, Margin, Modifiers, RichText, Sense,
    Stroke, StrokeKind, Ui, vec2,
};
use meantime_core::math::{
    elapsed_parts, format_hm, format_hms, notes_preview, project_completions, time_unit_value,
    today_project_total,
};
use meantime_core::{AppEngine, LocalClock, TimerDraft};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presentation {
    Window,
    Panel,
}

#[derive(Clone, Debug)]
pub enum ViewAction {
    Pull,
    OpenWindow,
    OpenSettings,
    ClosePanel,
    Push { confirmed_uncertain: bool },
}

#[derive(Clone, Debug)]
enum ConfirmDialog {
    Delete(String),
    TinyPush(String, u64),
    UncertainPush(String, u64),
}

#[derive(Default)]
pub struct TimerViewState {
    query: String,
    query_timer_id: String,
    query_pair_label: String,
    picker_open: bool,

    edit_h: String,
    edit_m: String,
    edit_s: String,
    synced_parts: (u32, u32, u32),
    synced_timer_id: String,

    pub editing_notes: bool,
    dialog: Option<ConfirmDialog>,
}

impl TimerViewState {
    pub fn reset_for_timer(&mut self, engine: &AppEngine) {
        self.editing_notes = false;
        self.picker_open = false;
        self.sync_query_from_engine(engine);
        self.sync_clock_drafts(engine, true);
    }

    fn sync_query_from_engine(&mut self, engine: &AppEngine) {
        let pair = engine.pair_label_for(engine.live()).unwrap_or_default();
        if self.query_timer_id != engine.current_id || self.query_pair_label != pair {
            self.query_timer_id = engine.current_id.clone();
            self.query_pair_label = pair.clone();
            self.query = pair;
            self.picker_open = false;
        }
    }

    fn sync_clock_drafts(&mut self, engine: &AppEngine, force: bool) {
        let parts = (engine.edit_hours, engine.edit_minutes, engine.edit_seconds);
        if force || self.synced_timer_id != engine.current_id || self.synced_parts != parts {
            self.synced_timer_id = engine.current_id.clone();
            self.synced_parts = parts;
            self.edit_h = parts.0.to_string();
            self.edit_m = format!("{:02}", parts.1);
            self.edit_s = format!("{:02}", parts.2);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        ui: &mut Ui,
        engine: &mut AppEngine,
        presentation: Presentation,
        palette: Palette,
        clock: &dyn LocalClock,
        now: SystemTime,
        stub_mode: bool,
    ) -> Vec<ViewAction> {
        let mut actions = Vec::new();
        self.sync_query_from_engine(engine);
        self.sync_clock_drafts(engine, false);
        // The other view can delete or switch timers or start and finish a push between frames.
        let stale = match &self.dialog {
            Some(ConfirmDialog::Delete(id)) => !engine.timers.iter().any(|t| t.id == *id),
            Some(ConfirmDialog::TinyPush(id, count) | ConfirmDialog::UncertainPush(id, count)) => {
                *id != engine.current_id || *count != engine.pushes_started
            }
            None => false,
        };
        if stale {
            self.dialog = None;
        }

        // Keyboard shortcuts inside window/panel.
        let cmd_enter = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
        let cmd_n = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::N));
        let cmd_next = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::CloseBracket));
        let cmd_prev = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::OpenBracket));
        let esc = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));

        if esc {
            if self.dialog.is_some() {
                self.dialog = None;
            } else if self.editing_notes {
                self.editing_notes = false;
                engine.persist();
            } else if self.picker_open {
                self.picker_open = false;
                self.query = self.query_pair_label.clone();
            } else if presentation == Presentation::Panel {
                actions.push(ViewAction::ClosePanel);
            }
        }
        if cmd_enter && !engine.state_recovery_blocked && self.dialog.is_none() {
            if self.editing_notes {
                self.editing_notes = false;
                engine.persist();
            }
            self.trigger_push(engine, now, &mut actions);
        }
        if cmd_n && !self.editing_notes && self.dialog.is_none() && !engine.pushing {
            engine.new_timer(now, clock);
            self.reset_for_timer(engine);
        }
        if cmd_next && !self.editing_notes && self.dialog.is_none() && !engine.pushing {
            engine.switch_to_next(now, clock);
            self.reset_for_timer(engine);
        }
        if cmd_prev && !self.editing_notes && self.dialog.is_none() && !engine.pushing {
            engine.switch_to_previous(now, clock);
            self.reset_for_timer(engine);
        }

        let panel_frame = Frame::new()
            .fill(palette.surface)
            .stroke(if presentation == Presentation::Panel {
                Stroke::new(1.0, palette.border)
            } else {
                Stroke::NONE
            })
            .inner_margin(Margin::ZERO);

        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ui, |ui| {
                ui.style_mut()
                    .text_styles
                    .insert(egui::TextStyle::Body, egui::FontId::proportional(13.5));

                if self.editing_notes {
                    self.draw_notes_editor(ui, engine, palette, now, &mut actions);
                } else {
                    self.draw_main_body(
                        ui,
                        engine,
                        presentation,
                        palette,
                        clock,
                        now,
                        stub_mode,
                        &mut actions,
                    );
                }

                if let Some(dialog) = self.dialog.clone() {
                    self.draw_dialog_overlay(ui, engine, palette, clock, now, dialog, &mut actions);
                }
            });

        actions
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_main_body(
        &mut self,
        ui: &mut Ui,
        engine: &mut AppEngine,
        presentation: Presentation,
        palette: Palette,
        clock: &dyn LocalClock,
        now: SystemTime,
        stub_mode: bool,
        actions: &mut Vec<ViewAction>,
    ) {
        let pad_x = 18;
        // Header bar
        Frame::new()
            .inner_margin(Margin {
                left: pad_x,
                right: pad_x,
                top: 14,
                bottom: 10,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Meantime")
                                    .size(16.0)
                                    .strong()
                                    .color(palette.primary),
                            );
                            if stub_mode && std::env::var_os("MEANTIME_PREVIEW").is_none() {
                                Frame::new()
                                    .fill(palette.warning_bg)
                                    .corner_radius(CornerRadius::same(4))
                                    .inner_margin(Margin::symmetric(5, 1))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new("Preview")
                                                .size(10.5)
                                                .color(palette.warning),
                                        );
                                    });
                            }
                        });
                        ui.label(
                            RichText::new(engine.today_subtitle(clock))
                                .size(12.0)
                                .color(palette.secondary),
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if widgets::toolbar_icon_button(
                            ui,
                            palette,
                            "Settings",
                            true,
                            widgets::paint_gear_icon,
                        )
                        .clicked()
                        {
                            actions.push(ViewAction::OpenSettings);
                        }
                        if presentation == Presentation::Panel
                            && widgets::toolbar_icon_button(
                                ui,
                                palette,
                                "Open Meantime window",
                                true,
                                widgets::paint_window_icon,
                            )
                            .clicked()
                        {
                            actions.push(ViewAction::OpenWindow);
                        }
                        if engine.pulling {
                            ui.add_sized(vec2(30.0, 28.0), egui::Spinner::new().size(16.0));
                        } else {
                            let tip = if engine.logged_in() {
                                "Pull clients and projects from Freshbos"
                            } else {
                                "Connect first (Settings)"
                            };
                            if widgets::toolbar_icon_button(
                                ui,
                                palette,
                                tip,
                                engine.logged_in(),
                                widgets::paint_arrow_down,
                            )
                            .clicked()
                            {
                                actions.push(ViewAction::Pull);
                            }
                        }
                    });
                });
            });

        Frame::new()
            .inner_margin(Margin::symmetric(pad_x, 0))
            .show(ui, |ui| {
                widgets::horizontal_divider(ui, palette);
            });

        // Top section: banners + live editor
        Frame::new()
            .inner_margin(Margin {
                left: pad_x,
                right: pad_x,
                top: 14,
                bottom: 14,
            })
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 11.0;

                if let Some(prompt) = engine.idle_prompt.clone() {
                    Frame::new()
                        .fill(palette.warning_bg)
                        .stroke(Stroke::new(1.0, palette.warning.gamma_multiply(0.45)))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(format!(
                                    "Idle for {} min — the timer is still running.",
                                    prompt.idle_minutes
                                ))
                                .size(13.0)
                                .color(palette.primary),
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if ui.button("Keep time").clicked() {
                                    engine.keep_idle_time();
                                }
                                let remove_label = format!(
                                    "Remove idle time (back to {})",
                                    format_hms(prompt.elapsed_before_idle)
                                );
                                if ui.button(remove_label).clicked() {
                                    engine.remove_idle_time(now);
                                    self.sync_clock_drafts(engine, true);
                                }
                            });
                        });
                }

                if let Some(err) = engine.hot_key_error.clone() {
                    draw_notice(ui, palette, &err, palette.error, palette.error_bg);
                }

                if let Some(err) = engine.persistence_error.clone() {
                    Frame::new()
                        .fill(palette.error_bg)
                        .stroke(Stroke::new(1.0, palette.error.gamma_multiply(0.5)))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(&err).size(12.5).color(palette.error));
                            ui.add_space(4.0);
                            if ui.small_button("Retry saving").clicked() {
                                engine.persist();
                            }
                        });
                }

                if !engine.state_recovery_blocked {
                    ui.add_enabled_ui(!engine.pushing, |ui| {
                        self.draw_live_editor(ui, engine, palette, clock, now, actions);
                    });
                }
            });

        if engine.state_recovery_blocked {
            return;
        }

        Frame::new()
            .inner_margin(Margin::symmetric(pad_x, 0))
            .show(ui, |ui| {
                widgets::horizontal_divider(ui, palette);
            });

        // Timers header
        Frame::new().inner_margin(Margin { left: pad_x, right: pad_x, top: 10, bottom: 6 }).show(ui, |ui| {
            ui.add_enabled_ui(!engine.pushing, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Timers").size(15.0).strong().color(palette.primary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let more = widgets::circle_icon_button(
                            ui,
                            palette,
                            "New timer from the last push, or delete the current timer",
                            true,
                            widgets::paint_dots_icon,
                        );
                        egui::Popup::menu(&more).show(|ui| {
                            if ui
                                .add_enabled(engine.last_pushed.is_some(), egui::Button::new("New Timer from Last Push"))
                                .clicked()
                            {
                                engine.reset_keeping_last_push(now, clock);
                                self.reset_for_timer(engine);
                                ui.close();
                            }
                            ui.separator();
                            if ui
                                .button(RichText::new("Delete Current Timer").color(palette.error))
                                .clicked()
                            {
                                let live = engine.live().clone();
                                self.request_delete(engine, live, now, clock);
                                ui.close();
                            }
                        });

                        let new_tip = "Pauses the current timer, keeps it in the list, and starts a blank one. (Ctrl+N)";
                        if widgets::circle_icon_button(ui, palette, new_tip, true, widgets::paint_plus_icon).clicked() {
                            engine.new_timer(now, clock);
                            self.reset_for_timer(engine);
                        }
                    });
                });
            });
        });

        // Reserve space at bottom for Undo/Flash toast if visible so the timer list never gets covered.
        let toast_height = if engine.undo_message.is_some() {
            54.0
        } else {
            8.0
        };
        let list_height = (ui.available_height() - toast_height).max(90.0);

        Frame::new()
            .inner_margin(Margin::symmetric(pad_x, 0))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(list_height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        self.draw_timer_list(ui, engine, palette, clock, now);
                    });
            });

        if let Some(msg) = engine.undo_message.clone() {
            Frame::new()
                .inner_margin(Margin {
                    left: pad_x,
                    right: pad_x,
                    top: 6,
                    bottom: 12,
                })
                .show(ui, |ui| {
                    Frame::new()
                        .fill(palette.toast_bg)
                        .stroke(Stroke::new(1.0, palette.border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&msg).size(12.5).color(palette.primary));
                                if engine.can_undo() {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .add_enabled(
                                                !engine.pushing,
                                                egui::Button::new("Undo").small(),
                                            )
                                            .clicked()
                                        {
                                            engine.undo(now, clock);
                                            self.reset_for_timer(engine);
                                        }
                                    });
                                }
                            });
                        });
                });
        }
    }

    fn draw_live_editor(
        &mut self,
        ui: &mut Ui,
        engine: &mut AppEngine,
        palette: Palette,
        clock: &dyn LocalClock,
        now: SystemTime,
        actions: &mut Vec<ViewAction>,
    ) {
        // Clock + Play/Pause + Push row
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            if widgets::play_pause_circle(ui, palette, engine.live().is_running(), !engine.pushing)
                .clicked()
            {
                engine.toggle(now, clock);
                self.sync_clock_drafts(engine, true);
            }

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                self.draw_clock_face(ui, engine, palette, clock, now);
                self.draw_clock_caption(ui, engine, palette);
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let push = widgets::push_pill_button(ui, palette, engine.pushing);
                    let tip = if engine.live().is_running() {
                        "Submit time so far and keep timing"
                    } else {
                        "Submit time and reset the clock"
                    };
                    if push.on_hover_text(tip).clicked() {
                        self.trigger_push(engine, now, actions);
                    }
                    ui.label(
                        RichText::new("Ctrl+Enter")
                            .size(10.5)
                            .color(palette.tertiary),
                    );
                });
            });
        });

        // Error / uncertain / billing notices
        if let Some(err) = engine
            .push_error
            .clone()
            .or_else(|| engine.pull_error.clone())
        {
            draw_notice(ui, palette, &err, palette.error, palette.error_bg);
        }
        if engine.live().push_uncertain == Some(true) && !engine.pushing {
            draw_notice(
                ui,
                palette,
                "This timer may already have been saved. Check Freshbos before pushing again.",
                palette.warning,
                palette.warning_bg,
            );
        }
        if let Some(notice) = engine.billing_notice.clone() {
            Frame::new()
                .fill(palette.card)
                .stroke(Stroke::new(1.0, palette.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(notice).size(12.5).color(palette.secondary));
                });
        }

        // Client / project searchable picker
        self.draw_client_project_picker(ui, engine, palette);

        // Notes pill
        self.draw_notes_pill(ui, engine, palette);

        // Service + Billable + Entry date row
        let today = clock.local_date(now);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let current_service = engine.live().service_id;
            let selected_label = current_service
                .and_then(|id| engine.catalog.services.iter().find(|s| s.id == id))
                .map_or("No service", |s| s.name.as_str())
                .to_owned();
            egui::ComboBox::from_id_salt("service_picker")
                .width(132.0)
                .selected_text(selected_label)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(current_service.is_none(), "No service")
                        .clicked()
                    {
                        engine.set_service(None);
                    }
                    let services = engine.catalog.services.clone();
                    for s in services {
                        if ui
                            .selectable_label(current_service == Some(s.id), &s.name)
                            .clicked()
                        {
                            engine.set_service(Some(s.id));
                        }
                    }
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if let Some(new_date) = widgets::entry_date_picker(
                    ui,
                    palette,
                    "entry_date",
                    engine.live().entry_date,
                    today,
                    !engine.pushing,
                ) {
                    engine.set_entry_date(new_date, today);
                }
                let mut billable = engine.live().billable;
                if widgets::toggle_switch(ui, palette, &mut billable, "Billable").changed() {
                    engine.set_billable(billable);
                }
                ui.label(RichText::new("Billable").size(13.0).color(palette.primary));
            });
        });
    }

    fn draw_clock_face(
        &mut self,
        ui: &mut Ui,
        engine: &mut AppEngine,
        palette: Palette,
        clock: &dyn LocalClock,
        now: SystemTime,
    ) {
        let font = egui::FontId::monospace(36.0);
        let colon_font = egui::FontId::proportional(34.0);
        if engine.live().is_running() {
            let (h, m, s) = elapsed_parts(engine.elapsed());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                ui.label(
                    RichText::new(h.to_string())
                        .font(font.clone())
                        .color(palette.primary),
                );
                ui.label(
                    RichText::new(":")
                        .font(colon_font.clone())
                        .color(palette.tertiary),
                );
                ui.label(
                    RichText::new(format!("{m:02}"))
                        .font(font.clone())
                        .color(palette.primary),
                );
                ui.label(RichText::new(":").font(colon_font).color(palette.tertiary));
                ui.label(
                    RichText::new(format!("{s:02}"))
                        .font(font)
                        .color(palette.primary),
                );
            });
            return;
        }

        let mut changed = false;
        let mut h = engine.edit_hours;
        let mut m = engine.edit_minutes;
        let mut s = engine.edit_seconds;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            changed |= clock_unit_input(
                ui,
                palette,
                &font,
                "clock_h",
                &mut self.edit_h,
                &mut h,
                999,
                false,
                "Hours",
            );
            ui.label(
                RichText::new(":")
                    .font(colon_font.clone())
                    .color(palette.tertiary),
            );
            changed |= clock_unit_input(
                ui,
                palette,
                &font,
                "clock_m",
                &mut self.edit_m,
                &mut m,
                59,
                true,
                "Minutes",
            );
            ui.label(RichText::new(":").font(colon_font).color(palette.tertiary));
            changed |= clock_unit_input(
                ui,
                palette,
                &font,
                "clock_s",
                &mut self.edit_s,
                &mut s,
                59,
                true,
                "Seconds",
            );
        });

        if changed {
            engine.edit_hours = h;
            engine.edit_minutes = m;
            engine.edit_seconds = s;
            self.synced_parts = (h, m, s);
            engine.commit_edit(now, clock);
        }
    }

    fn draw_clock_caption(&self, ui: &mut Ui, engine: &AppEngine, palette: Palette) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if engine.live().is_running() {
                let (dot_rect, _) = ui.allocate_exact_size(vec2(8.0, 12.0), Sense::hover());
                ui.painter()
                    .circle_filled(dot_rect.center(), 3.6, palette.running);
                ui.label(RichText::new("Running").size(12.0).color(palette.running));
            } else {
                ui.label(RichText::new("Paused").size(12.0).color(palette.secondary));
            }
            if let Some((text, warn)) = engine.push_preview() {
                ui.label(RichText::new("·").size(12.0).color(palette.secondary));
                ui.label(RichText::new(text).size(12.0).color(if warn {
                    palette.warning
                } else {
                    palette.secondary
                }));
            }
        });
    }

    fn draw_client_project_picker(
        &mut self,
        ui: &mut Ui,
        engine: &mut AppEngine,
        palette: Palette,
    ) {
        let current_label = engine.pair_label_for(engine.live()).unwrap_or_default();
        let all = project_completions(&engine.catalog);
        let filter_lower = if self.query == current_label {
            String::new()
        } else {
            self.query.trim().to_ascii_lowercase()
        };
        let matches: Vec<_> = all
            .into_iter()
            .filter(|c| {
                filter_lower.is_empty() || c.label.to_ascii_lowercase().contains(&filter_lower)
            })
            .take(12)
            .collect();

        let input_frame = Frame::new()
            .fill(palette.input_bg)
            .stroke(Stroke::new(
                1.0,
                if self.picker_open {
                    palette.accent
                } else {
                    palette.border
                },
            ))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::symmetric(12, 6));

        let resp = input_frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    widgets::paint_search_icon(ui.painter(), icon_rect.center(), palette.secondary);
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.query)
                            .frame(Frame::NONE)
                            .hint_text("Client / project")
                            .desired_width(f32::INFINITY),
                    );
                    if edit.gained_focus() || edit.changed() {
                        self.picker_open = true;
                        if edit.changed()
                            && self.query != current_label
                            && engine.select_project_completion(&self.query)
                        {
                            self.query_pair_label =
                                engine.pair_label_for(engine.live()).unwrap_or_default();
                            self.query = self.query_pair_label.clone();
                            self.picker_open = false;
                        }
                    }
                    edit
                })
                .inner
            })
            .inner;

        if self.picker_open {
            let mut dropdown_rect: Option<egui::Rect> = None;
            if !matches.is_empty() {
                let drop = Frame::new()
                    .fill(palette.card)
                    .stroke(Stroke::new(1.0, palette.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(4))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::vertical()
                            .max_height(160.0)
                            .show(ui, |ui| {
                                for m in &matches {
                                    let selected = engine.live().client_id == Some(m.client_id)
                                        && engine.live().project_id == Some(m.project_id);
                                    let btn =
                                        egui::Button::new(RichText::new(&m.completion).size(13.0))
                                            .fill(if selected {
                                                palette.card_selected
                                            } else {
                                                Color32::TRANSPARENT
                                            })
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(5))
                                            .min_size(vec2(ui.available_width(), 26.0));
                                    if ui
                                        .with_layout(
                                            Layout::top_down_justified(Align::LEFT),
                                            |ui| ui.add(btn),
                                        )
                                        .inner
                                        .clicked()
                                    {
                                        engine.set_client_project(m.client_id, m.project_id);
                                        self.query_pair_label = engine
                                            .pair_label_for(engine.live())
                                            .unwrap_or_default();
                                        self.query = self.query_pair_label.clone();
                                        self.picker_open = false;
                                    }
                                }
                            });
                    });
                dropdown_rect = Some(drop.response.rect);
            } else if !filter_lower.is_empty() {
                ui.label(
                    RichText::new("No matching projects")
                        .size(12.0)
                        .color(palette.secondary),
                );
            } else if !engine.logged_in() {
                ui.label(
                    RichText::new("Connect to Freshbos in Settings to load projects.")
                        .size(12.0)
                        .color(palette.secondary),
                );
            }
            if self.picker_open
                && ui.input(|i| i.pointer.any_pressed())
                && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
            {
                let in_input = resp.rect.expand(12.0).contains(pos);
                let in_drop = dropdown_rect.is_some_and(|r| r.contains(pos));
                if !in_input && !in_drop {
                    self.picker_open = false;
                    self.query = current_label.clone();
                }
            }
        }

        let sel = engine.selection_label_for(engine.live());
        if !sel.is_empty() && self.query != current_label {
            ui.label(
                RichText::new(format!("Selected: {sel}"))
                    .size(12.0)
                    .color(palette.secondary),
            );
        }
    }

    fn draw_notes_pill(&mut self, ui: &mut Ui, engine: &AppEngine, palette: Palette) {
        let (first_line, lines) = notes_preview(&engine.live().note);
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
        if ui.is_rect_visible(rect) {
            let fill = if response.hovered() {
                palette.control_hover
            } else {
                palette.input_bg
            };
            ui.painter().rect(
                rect,
                16.0,
                fill,
                Stroke::new(1.0, palette.border),
                StrokeKind::Inside,
            );
            let inner = rect.shrink2(vec2(12.0, 0.0));
            let icon_center = egui::pos2(inner.right() - 8.0, inner.center().y);
            widgets::paint_edit_icon(ui.painter(), icon_center, palette.secondary);

            let badge_w = if lines > 1 {
                let badge = format!("{lines} lines");
                let galley = ui.painter().layout_no_wrap(
                    badge,
                    egui::FontId::proportional(11.5),
                    palette.secondary,
                );
                let w = galley.size().x;
                ui.painter().galley(
                    egui::pos2(
                        inner.right() - 22.0 - w,
                        inner.center().y - galley.size().y / 2.0,
                    ),
                    galley,
                    palette.secondary,
                );
                w + 10.0
            } else {
                0.0
            };

            let max_text_w = (inner.width() - 24.0 - badge_w).max(20.0);
            let (text, color) = if first_line.is_empty() {
                ("Notes".to_owned(), palette.tertiary)
            } else {
                (first_line, palette.primary)
            };
            let mut job = egui::text::LayoutJob::single_section(
                text,
                egui::TextFormat::simple(egui::FontId::proportional(13.5), color),
            );
            job.wrap = egui::text::TextWrapping {
                max_width: max_text_w,
                max_rows: 1,
                break_anywhere: true,
                ..Default::default()
            };
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(
                egui::pos2(inner.left(), inner.center().y - galley.size().y / 2.0),
                galley,
                color,
            );
        }
        if response.on_hover_text("Edit notes").clicked() {
            self.picker_open = false;
            self.editing_notes = true;
        }
    }

    fn draw_notes_editor(
        &mut self,
        ui: &mut Ui,
        engine: &mut AppEngine,
        palette: Palette,
        now: SystemTime,
        actions: &mut Vec<ViewAction>,
    ) {
        Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Notes")
                        .size(16.0)
                        .strong()
                        .color(palette.primary),
                );
                ui.label(
                    RichText::new(engine.label_for(engine.live()))
                        .size(13.0)
                        .color(palette.secondary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Done").clicked() {
                        self.editing_notes = false;
                        engine.persist();
                    }
                    if ui
                        .add_enabled(!engine.pushing, egui::Button::new("Push"))
                        .clicked()
                    {
                        self.editing_notes = false;
                        engine.persist();
                        self.trigger_push(engine, now, actions);
                    }
                    ui.label(
                        RichText::new("Ctrl+Enter")
                            .size(11.0)
                            .color(palette.tertiary),
                    );
                });
            });
            ui.add_space(10.0);
            let mut note = engine.live().note.clone();
            let avail = ui.available_size();
            let resp = egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_sized(
                    vec2(avail.x, (avail.y - 4.0).max(160.0)),
                    egui::TextEdit::multiline(&mut note)
                        .hint_text("Notes")
                        .desired_width(f32::INFINITY),
                )
            });
            if resp.inner.changed() {
                engine.set_note(note);
            }
        });
    }

    fn draw_timer_list(
        &mut self,
        ui: &mut Ui,
        engine: &mut AppEngine,
        palette: Palette,
        clock: &dyn LocalClock,
        now: SystemTime,
    ) {
        let today = clock.local_date(now);
        let timers = engine.timers.clone();
        let current_id = engine.current_id.clone();

        for timer in timers {
            let is_current = timer.id == current_id;
            let running = is_current && engine.live().is_running();
            let banked = timer.elapsed(engine.now);
            let pushed = today_project_total(
                &engine.push_log,
                today,
                timer.client_id,
                timer.project_id,
                clock,
            );
            let title = engine.label_for(&timer);
            let client = engine.client_name(timer.client_id);
            let client_display = if client.is_empty() {
                "No client yet"
            } else {
                client.as_str()
            };
            let note_first = notes_preview(&timer.note).0;
            let subtitle = if note_first.is_empty() {
                client_display.to_owned()
            } else {
                format!("{client_display} · {note_first}")
            };

            let row_fill = if is_current {
                palette.card_selected
            } else {
                Color32::TRANSPARENT
            };
            let row_stroke = if is_current {
                Stroke::new(1.0, palette.border)
            } else {
                Stroke::NONE
            };

            // The row's sense registers below its widgets (egui's UiBuilder::sense), so the play
            // icon keeps its clicks; a click elsewhere selects the row, a right-click opens its menu.
            let row = ui.scope_builder(
                egui::UiBuilder::new()
                    .id_salt(("timer_row", &timer.id))
                    .sense(Sense::click()),
                |ui| {
                    Frame::new()
                        .fill(row_fill)
                        .stroke(row_stroke)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                let play = widgets::row_play_icon(
                                    ui,
                                    palette,
                                    running,
                                    is_current,
                                    &title,
                                    !engine.pushing,
                                );

                                // Middle text + click area to select timer
                                let right_text = if banked >= 1.0 {
                                    Some((format_hms(banked), false))
                                } else if pushed >= 1.0 {
                                    Some((format_hm(pushed), true))
                                } else {
                                    None
                                };
                                let right_w = if right_text.is_some() { 68.0 } else { 0.0 };
                                let text_w = (ui.available_width() - right_w - 8.0).max(80.0);

                                ui.allocate_ui_with_layout(
                                    vec2(text_w, 34.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&title)
                                                    .size(13.5)
                                                    .strong()
                                                    .color(palette.primary),
                                            )
                                            .truncate()
                                            .selectable(false),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&subtitle)
                                                    .size(12.0)
                                                    .color(palette.secondary),
                                            )
                                            .truncate()
                                            .selectable(false),
                                        );
                                    },
                                );

                                if let Some((text, is_pushed)) = right_text {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        let color = if running {
                                            palette.running
                                        } else {
                                            palette.secondary
                                        };
                                        let lbl = ui.add(
                                            egui::Label::new(
                                                RichText::new(text)
                                                    .size(13.0)
                                                    .monospace()
                                                    .color(color),
                                            )
                                            .selectable(false),
                                        );
                                        if is_pushed {
                                            lbl.on_hover_text("Pushed today");
                                            let (check_rect, check_resp) = ui.allocate_exact_size(
                                                vec2(12.0, 12.0),
                                                Sense::hover(),
                                            );
                                            let p = ui.painter();
                                            let c = check_rect.center();
                                            let s = Stroke::new(1.6, palette.secondary);
                                            p.line_segment(
                                                [
                                                    egui::pos2(c.x - 4.0, c.y + 0.3),
                                                    egui::pos2(c.x - 1.2, c.y + 3.2),
                                                ],
                                                s,
                                            );
                                            p.line_segment(
                                                [
                                                    egui::pos2(c.x - 1.2, c.y + 3.2),
                                                    egui::pos2(c.x + 4.2, c.y - 3.0),
                                                ],
                                                s,
                                            );
                                            check_resp.on_hover_text("Pushed today");
                                        }
                                    });
                                }

                                play
                            })
                            .inner
                        })
                        .inner
                },
            );

            if row.inner.clicked() {
                if is_current {
                    engine.toggle(now, clock);
                    self.sync_clock_drafts(engine, true);
                } else {
                    engine.switch_to(&timer.id, true, now, clock);
                    self.reset_for_timer(engine);
                }
            } else if row.response.clicked() && !is_current && !engine.pushing {
                engine.switch_to(&timer.id, false, now, clock);
                self.reset_for_timer(engine);
            }
            // Share one menu while letting the play icon keep its primary click.
            row.response.union(row.inner).context_menu(|ui| {
                let toggle_text = if running { "Pause" } else { "Start" };
                if ui.button(toggle_text).clicked() {
                    if is_current {
                        engine.toggle(now, clock);
                        self.sync_clock_drafts(engine, true);
                    } else {
                        engine.switch_to(&timer.id, true, now, clock);
                        self.reset_for_timer(engine);
                    }
                    ui.close();
                }
                ui.separator();
                if ui
                    .button(RichText::new("Delete Timer").color(palette.error))
                    .clicked()
                {
                    self.request_delete(engine, timer.clone(), now, clock);
                    ui.close();
                }
            });
        }
    }

    fn request_delete(
        &mut self,
        engine: &mut AppEngine,
        draft: TimerDraft,
        now: SystemTime,
        clock: &dyn LocalClock,
    ) {
        if draft.elapsed(engine.now) >= 1.0 {
            self.dialog = Some(ConfirmDialog::Delete(draft.id));
        } else {
            engine.remove_timer(&draft.id, now, clock);
            self.reset_for_timer(engine);
        }
    }

    fn trigger_push(
        &mut self,
        engine: &mut AppEngine,
        now: SystemTime,
        actions: &mut Vec<ViewAction>,
    ) {
        if let Some(why) = engine.can_push(now, true) {
            engine.push_error = Some(why);
            return;
        }
        if engine.live().push_uncertain == Some(true) {
            self.dialog = Some(ConfirmDialog::UncertainPush(
                engine.current_id.clone(),
                engine.pushes_started,
            ));
            return;
        }
        if engine.elapsed() < 60.0 {
            self.dialog = Some(ConfirmDialog::TinyPush(
                engine.current_id.clone(),
                engine.pushes_started,
            ));
            return;
        }
        actions.push(ViewAction::Push {
            confirmed_uncertain: false,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_dialog_overlay(
        &mut self,
        ui: &mut Ui,
        engine: &mut AppEngine,
        palette: Palette,
        clock: &dyn LocalClock,
        now: SystemTime,
        dialog: ConfirmDialog,
        actions: &mut Vec<ViewAction>,
    ) {
        // egui's Modal keeps the backdrop and the dialog in one layer, so the backdrop can never
        // rise above the dialog and take its clicks.
        let modal = egui::Modal::new(ui.make_persistent_id("confirm_modal"))
            .backdrop_color(Color32::from_black_alpha(120))
            .frame(
                Frame::new()
                    .fill(palette.card)
                    .stroke(Stroke::new(1.0, palette.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(16)),
            )
            .show(ui.ctx(), |ui| {
                ui.set_width(360.0);
                match dialog {
                    ConfirmDialog::Delete(id) => {
                        let Some(draft) = engine.timers.iter().find(|t| t.id == id) else {
                            return;
                        };
                        let name = engine.label_for(draft);
                        let time = format_hms(draft.elapsed(engine.now));
                        let tail = if draft.push_uncertain == Some(true) {
                            "may already have been saved to Freshbos. This only deletes the local timer."
                        } else {
                            "hasn't been pushed to Freshbos."
                        };
                        ui.label(RichText::new(format!("Delete {name}?")).size(15.0).strong());
                        ui.add_space(6.0);
                        ui.label(RichText::new(format!("{time} {tail}")).size(13.0).color(palette.secondary));
                        ui.add_space(14.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("Delete timer").color(Color32::WHITE))
                                        .fill(palette.error),
                                )
                                .clicked()
                            {
                                engine.remove_timer(&id, now, clock);
                                self.reset_for_timer(engine);
                                self.dialog = None;
                            }
                            if ui.button("Cancel").clicked() {
                                self.dialog = None;
                            }
                        });
                    }
                    ConfirmDialog::TinyPush(..) => {
                        let rounded = format_hm(engine.rounded_elapsed());
                        ui.label(RichText::new("Push short timer?").size(15.0).strong());
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "Only {} on the clock. Push {rounded} to Freshbos?",
                                format_hms(engine.elapsed())
                            ))
                            .size(13.0)
                            .color(palette.secondary),
                        );
                        ui.add_space(14.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(format!("Push {rounded}")).color(palette.accent_text))
                                        .fill(palette.accent),
                                )
                                .clicked()
                            {
                                self.dialog = None;
                                actions.push(ViewAction::Push { confirmed_uncertain: false });
                            }
                            if ui.button("Cancel").clicked() {
                                self.dialog = None;
                            }
                        });
                    }
                    ConfirmDialog::UncertainPush(..) => {
                        let rounded = format_hm(engine.rounded_elapsed());
                        ui.label(RichText::new("Push again?").size(15.0).strong());
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "Freshbos may already have saved this timer. Check Freshbos for the previous entry. Push {rounded} again only if you verified no entry was saved."
                            ))
                            .size(13.0)
                            .color(palette.secondary),
                        );
                        ui.add_space(14.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("I checked — push again").color(palette.accent_text),
                                    )
                                    .fill(palette.accent),
                                )
                                .clicked()
                            {
                                self.dialog = None;
                                actions.push(ViewAction::Push { confirmed_uncertain: true });
                            }
                            if ui.button("Cancel").clicked() {
                                self.dialog = None;
                            }
                        });
                    }
                }
            });
        if modal.backdrop_response.clicked() {
            self.dialog = None;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn clock_unit_input(
    ui: &mut Ui,
    palette: Palette,
    font: &egui::FontId,
    id_salt: &str,
    draft: &mut String,
    value: &mut u32,
    upper_bound: u32,
    pad_two: bool,
    name: &str,
) -> bool {
    let min_chars = if pad_two { 2 } else { 1 };
    let width = (draft.len().max(min_chars) as f32) * 21.5 + 8.0;
    let resp = ui.add(
        egui::TextEdit::singleline(draft)
            .id_salt(id_salt)
            .font(font.clone())
            .frame(Frame::NONE)
            .align(egui::Align2::RIGHT_CENTER)
            .desired_width(width),
    );
    if resp.hovered() || resp.has_focus() {
        let stroke = Stroke::new(
            1.0,
            if resp.has_focus() {
                palette.accent
            } else {
                palette.border
            },
        );
        ui.painter().rect_stroke(
            resp.rect.expand2(vec2(2.0, 0.0)),
            4.0,
            stroke,
            StrokeKind::Outside,
        );
    }
    let resp = resp.on_hover_text(format!("Click to edit {}", name.to_ascii_lowercase()));

    let mut changed = false;
    if resp.gained_focus() {
        *draft = if *value == 0 {
            String::new()
        } else {
            value.to_string()
        };
    }
    if resp.changed() {
        let cleaned: String = draft.chars().filter(char::is_ascii_digit).collect();
        let next = time_unit_value(&cleaned, *value, upper_bound);
        if cleaned != *draft || cleaned.parse::<u32>().unwrap_or(0) != next {
            *draft = if cleaned.is_empty() {
                String::new()
            } else {
                next.to_string()
            };
        }
        if next != *value {
            *value = next;
            changed = true;
        }
    }
    if resp.lost_focus() {
        *draft = if pad_two {
            format!("{:02}", *value)
        } else {
            value.to_string()
        };
    }
    changed
}

fn draw_notice(ui: &mut Ui, _palette: Palette, text: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, fg.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).size(12.5).color(fg));
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Context, Event, PointerButton, Pos2, RawInput, Rect, accesskit};
    use meantime_core::{FixedClock, StubScenario};
    use std::time::Duration;

    const CLOCK: FixedClock = FixedClock { offset_secs: 0 };

    /// One headless frame; returns the AccessKit nodes so tests find widgets by their text.
    fn run_frame(
        ctx: &Context,
        events: Vec<Event>,
        draw: impl FnMut(&mut Ui),
    ) -> Vec<accesskit::Node> {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(460.0, 560.0))),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, draw);
        out.textures_delta.clear();
        out.platform_output
            .accesskit_update
            .map(|u| u.nodes.into_iter().map(|(_, n)| n).collect())
            .unwrap_or_default()
    }

    fn center_of(nodes: &[accesskit::Node], text: &str) -> Pos2 {
        let node = nodes
            .iter()
            .find(|n| n.label() == Some(text) || n.value() == Some(text))
            .unwrap_or_else(|| panic!("no widget reads {text:?}"));
        let b = node.bounds().expect("widget has bounds");
        Pos2::new(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
    }

    /// Move, press, release, then one quiet frame.
    fn click_events(pos: Pos2) -> [Vec<Event>; 4] {
        button_events(pos, PointerButton::Primary)
    }

    fn button_events(pos: Pos2, button: PointerButton) -> [Vec<Event>; 4] {
        let button = |pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        [
            vec![Event::PointerMoved(pos)],
            vec![button(true)],
            vec![button(false)],
            vec![],
        ]
    }

    fn new_ctx() -> Context {
        let ctx = Context::default();
        ctx.enable_accesskit();
        ctx
    }

    struct Harness {
        ctx: Context,
        state: TimerViewState,
        engine: AppEngine,
        now: SystemTime,
        actions: Vec<ViewAction>,
        nodes: Vec<accesskit::Node>,
    }

    impl Harness {
        fn new() -> Self {
            let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
            let mut h = Self {
                ctx: new_ctx(),
                state: TimerViewState::default(),
                engine: StubScenario::Empty.build_engine(now, &CLOCK),
                now,
                actions: Vec::new(),
                nodes: Vec::new(),
            };
            h.frames(2);
            h
        }

        fn frame(&mut self, events: Vec<Event>) {
            self.nodes = run_frame(&self.ctx, events, |ui| {
                let acts = self.state.draw(
                    ui,
                    &mut self.engine,
                    Presentation::Window,
                    Palette::of(false),
                    &CLOCK,
                    self.now,
                    false,
                );
                self.actions.extend(acts);
            });
        }

        fn frames(&mut self, n: usize) {
            for _ in 0..n {
                self.frame(vec![]);
            }
        }

        fn click(&mut self, pos: Pos2) {
            for events in click_events(pos) {
                self.frame(events);
            }
        }

        fn right_click(&mut self, pos: Pos2) {
            for events in button_events(pos, PointerButton::Secondary) {
                self.frame(events);
            }
        }

        fn open_tiny_push(&mut self) {
            self.state.dialog = Some(ConfirmDialog::TinyPush(
                self.engine.current_id.clone(),
                self.engine.pushes_started,
            ));
            self.frames(3);
        }

        fn open_delete(&mut self) {
            self.engine = StubScenario::Typical.build_engine(self.now, &CLOCK);
            let draft = self.engine.live().clone();
            self.state
                .request_delete(&mut self.engine, draft, self.now, &CLOCK);
            self.frames(3);
            center_of(&self.nodes, "1:12:54 hasn't been pushed to Freshbos.");
        }

        fn pushes(&self) -> usize {
            self.actions
                .iter()
                .filter(|a| matches!(a, ViewAction::Push { .. }))
                .count()
        }
    }

    #[test]
    fn confirm_dialog_buttons_get_clicks_after_a_backdrop_dismissal() {
        let mut h = Harness::new();
        h.open_tiny_push();
        h.click(center_of(&h.nodes, "Push short timer?"));
        assert!(
            h.state.dialog.is_some(),
            "a click on the dialog's text keeps it open"
        );

        h.click(Pos2::new(8.0, 8.0));
        assert!(h.state.dialog.is_none(), "a click outside dismisses");
        assert_eq!(h.pushes(), 0);

        // A backdrop click once moved the backdrop above the dialog for every later dialog.
        h.open_tiny_push();
        let push = format!("Push {}", format_hm(h.engine.rounded_elapsed()));
        h.click(center_of(&h.nodes, &push));
        assert_eq!(
            h.pushes(),
            1,
            "the dialog's Push button, not the backdrop, got the click"
        );
        assert!(h.state.dialog.is_none());
    }

    #[test]
    fn a_push_confirmation_left_open_never_pushes_another_timer() {
        let mut h = Harness::new();
        h.open_tiny_push();
        let push = format!("Push {}", format_hm(h.engine.rounded_elapsed()));
        let at = center_of(&h.nodes, &push);

        // The tray panel shares the engine: its Ctrl+N (or picking a recent) switches timers.
        h.engine.new_timer(h.now, &CLOCK);
        h.frames(2);
        h.click(at);
        assert_eq!(
            h.pushes(),
            0,
            "a Push confirmed for one timer must not push the timer another view switched to"
        );
        assert!(h.state.dialog.is_none(), "the stale confirmation closes");
    }

    #[test]
    fn a_push_confirmation_left_open_never_pushes_the_same_timer_twice() {
        let mut h = Harness::new();
        h.engine = StubScenario::Typical.build_engine(h.now, &CLOCK);
        h.engine.live_mut().accumulated = 40.0;
        h.state.trigger_push(&mut h.engine, h.now, &mut h.actions);
        h.frames(3);
        let push = format!("Push {}", format_hm(h.engine.rounded_elapsed()));
        let at = center_of(&h.nodes, &push);

        // The tray can finish a push between window frames. The running timer is billable again.
        let sub = h.engine.begin_push(h.now, false).unwrap();
        h.now += Duration::from_secs(40);
        h.engine.finish_push_ok(sub, 402, 60.0, h.now, &CLOCK);
        assert!(h.engine.can_push(h.now, false).is_none());
        h.frames(2);
        h.click(at);
        assert_eq!(h.pushes(), 0, "the stale confirmation must not push again");
        assert!(h.state.dialog.is_none(), "the stale confirmation closes");
    }

    #[test]
    fn a_delete_confirmation_shows_only_time_since_the_other_view_pushed() {
        let mut h = Harness::new();
        h.open_delete();
        let sub = h.engine.begin_push(h.now, false).unwrap();
        h.now += Duration::from_secs(40);
        let id = sub.timer_id.clone();
        h.engine.finish_push_ok(sub, 402, 4500.0, h.now, &CLOCK);
        h.engine.switch_to_next(h.now, &CLOCK);
        let current = h.engine.current_id.clone();
        assert_ne!(current, id);
        h.frames(2);
        center_of(&h.nodes, "0:00:40 hasn't been pushed to Freshbos.");
        h.click(center_of(&h.nodes, "Delete timer"));
        assert!(!h.engine.timers.iter().any(|t| t.id == id));
        assert_eq!(h.engine.current_id, current);
    }

    #[test]
    fn a_delete_confirmation_warns_when_the_other_views_push_is_uncertain() {
        let mut h = Harness::new();
        h.open_delete();
        let sub = h.engine.begin_push(h.now, false).unwrap();
        h.engine.finish_push_err(
            sub,
            meantime_core::FbError::SubmissionUncertain("timeout".into()),
        );
        h.frames(2);
        center_of(
            &h.nodes,
            "1:12:54 may already have been saved to Freshbos. This only deletes the local timer.",
        );
    }

    #[test]
    fn a_delete_confirmation_closes_when_the_other_view_removes_its_timer() {
        let mut h = Harness::new();
        h.open_delete();
        assert!(h.ctx.memory(|m| m.top_modal_layer()).is_some());
        let id = h.engine.current_id.clone();
        h.engine.remove_timer(&id, h.now, &CLOCK);
        h.frames(1);
        assert!(h.state.dialog.is_none());
        assert!(
            h.ctx.memory(|m| m.top_modal_layer()).is_none(),
            "the frame that closes it must not draw an empty dialog"
        );
    }

    #[test]
    fn an_uncertain_push_confirmation_closes_when_a_retry_starts() {
        let mut h = Harness::new();
        h.engine = StubScenario::Typical.build_engine(h.now, &CLOCK);
        h.engine.live_mut().push_uncertain = Some(true);
        h.state.trigger_push(&mut h.engine, h.now, &mut h.actions);
        h.frames(3);
        assert!(h.state.dialog.is_some());
        h.engine.begin_push(h.now, true).unwrap();
        h.frames(2);
        assert!(
            h.state.dialog.is_none(),
            "a retry invalidates the old confirmation"
        );
    }

    #[test]
    fn a_timer_row_passes_clicks_to_its_play_icon_its_text_and_its_menu() {
        let mut h = Harness::new();
        h.engine.live_mut().note = "Design review".into();
        let first = h.engine.current_id.clone();
        h.engine.new_timer(h.now, &CLOCK);
        h.frames(2);
        // The row's right-click area once sat above its widgets and took their clicks.
        h.click(center_of(&h.nodes, "Start New timer"));
        assert!(
            h.engine.live().is_running(),
            "the row's play icon starts it"
        );

        h.click(center_of(&h.nodes, "Design review"));
        assert_eq!(
            h.engine.current_id, first,
            "a click on a row's text switches to it"
        );
        assert!(
            !h.engine.live().is_running(),
            "switching by row click doesn't start it"
        );

        // Switching away removed the blank timer, so the row moved up.
        h.right_click(center_of(&h.nodes, "Design review"));
        assert!(
            h.nodes.iter().any(|n| n.label() == Some("Delete Timer")),
            "a right-click on the row opens its menu"
        );
    }

    #[test]
    fn right_clicking_a_timer_rows_play_icon_opens_its_menu() {
        let mut h = Harness::new();
        h.right_click(center_of(&h.nodes, "Start New timer"));
        assert!(
            h.nodes.iter().any(|n| n.label() == Some("Delete Timer")),
            "right-clicking the play icon opens the row menu"
        );
        assert!(!h.engine.live().is_running());
    }

    #[test]
    fn the_elapsed_time_label_clicks_through_to_its_row() {
        let mut h = Harness::new();
        h.engine.live_mut().accumulated = 120.0;
        let first = h.engine.current_id.clone();
        h.engine.new_timer(h.now, &CLOCK);
        h.frames(2);

        h.engine.pushing = true;
        h.frames(2);
        h.click(center_of(&h.nodes, "0:02:00"));
        assert_ne!(h.engine.current_id, first, "a push blocks row selection");
        h.engine.pushing = false;
        h.frames(2);

        h.click(center_of(&h.nodes, "0:02:00"));
        assert_eq!(
            h.engine.current_id, first,
            "clicking the time selects its timer"
        );
        assert!(!h.engine.live().is_running());

        h.right_click(center_of(&h.nodes, "0:02:00"));
        assert!(
            h.nodes.iter().any(|n| n.label() == Some("Delete Timer")),
            "right-clicking the time opens the row menu"
        );
    }

    #[test]
    fn pasting_too_many_digits_clamps_and_rewrites_the_clock_field() {
        let ctx = new_ctx();
        let font = egui::FontId::proportional(30.0);
        let (mut draft, mut value) = ("05".to_owned(), 5);
        let mut frame = |events: Vec<Event>| {
            run_frame(&ctx, events, |ui| {
                clock_unit_input(
                    ui,
                    Palette::of(false),
                    &font,
                    "m",
                    &mut draft,
                    &mut value,
                    59,
                    true,
                    "Minutes",
                );
            })
        };
        let nodes = frame(vec![]);
        for events in click_events(center_of(&nodes, "05")) {
            frame(events);
        }
        frame(vec![Event::Paste("9999999999999".into())]);
        drop(frame);
        assert_eq!((draft.as_str(), value), ("59", 59));
    }
}
