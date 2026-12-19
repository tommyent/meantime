//! Custom painted icons, Windows-style toggle switch, segmented control, and calendar date picker.

use crate::palette::Palette;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Margin, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, Ui, pos2, vec2,
};
use meantime_core::time::{CivilDate, days_in_month};

pub fn toggle_switch(ui: &mut Ui, palette: Palette, value: &mut bool, label: &str) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(38.0, 20.0), Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), *value, label)
    });
    if ui.is_rect_visible(rect) {
        let track_fill = if *value {
            palette.accent
        } else {
            Color32::TRANSPARENT
        };
        let track_stroke = Stroke::new(
            1.2,
            if *value {
                palette.accent
            } else {
                palette.secondary
            },
        );
        ui.painter()
            .rect(rect, 10, track_fill, track_stroke, StrokeKind::Inside);
        let knob_x = if *value {
            rect.right() - 10.0
        } else {
            rect.left() + 10.0
        };
        let radius = if response.hovered() { 6.8 } else { 6.0 };
        let knob_color = if *value {
            palette.toggle_knob
        } else {
            palette.secondary
        };
        ui.painter()
            .circle_filled(pos2(knob_x, rect.center().y), radius, knob_color);
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect.expand(2.5),
                12,
                Stroke::new(1.5, palette.accent),
                StrokeKind::Outside,
            );
        }
    }
    response
}

pub fn play_pause_circle(ui: &mut Ui, palette: Palette, running: bool, enabled: bool) -> Response {
    let size = vec2(44.0, 44.0);
    let (rect, response) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if ui.is_rect_visible(rect) {
        let fill = if response.hovered() && enabled {
            palette.control_hover
        } else {
            palette.control
        };
        let stroke = Stroke::new(
            1.0,
            if running {
                palette.running.gamma_multiply(0.55)
            } else {
                palette.border
            },
        );
        ui.painter().circle(rect.center(), 21.0, fill, stroke);
        let ink = if !enabled {
            palette.tertiary
        } else {
            palette.primary
        };
        let c = rect.center();
        if running {
            let bar_w = 3.8;
            let bar_h = 13.0;
            let left = Rect::from_center_size(c + vec2(-3.8, 0.0), vec2(bar_w, bar_h));
            let right = Rect::from_center_size(c + vec2(3.8, 0.0), vec2(bar_w, bar_h));
            ui.painter().rect_filled(left, 1.5, ink);
            ui.painter().rect_filled(right, 1.5, ink);
        } else {
            let pts = vec![
                c + vec2(-4.0, -7.0),
                c + vec2(-4.0, 7.0),
                c + vec2(7.5, 0.0),
            ];
            ui.painter()
                .add(egui::Shape::convex_polygon(pts, ink, Stroke::NONE));
        }
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            enabled,
            if running {
                "Pause timer"
            } else {
                "Start timer"
            },
        )
    });
    response.on_hover_text(if running { "Pause" } else { "Start" })
}

pub fn row_play_icon(
    ui: &mut Ui,
    palette: Palette,
    running: bool,
    is_current: bool,
    title: &str,
    enabled: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(26.0, 26.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if ui.is_rect_visible(rect) {
        let c = rect.center();
        let r = 11.0;
        if running {
            ui.painter().circle_filled(c, r, palette.running);
            let ink = if palette.dark {
                Color32::from_rgb(16, 20, 16)
            } else {
                Color32::WHITE
            };
            ui.painter().rect_filled(
                Rect::from_center_size(c + vec2(-2.5, 0.0), vec2(2.6, 8.5)),
                1.0,
                ink,
            );
            ui.painter().rect_filled(
                Rect::from_center_size(c + vec2(2.5, 0.0), vec2(2.6, 8.5)),
                1.0,
                ink,
            );
        } else {
            let color = if response.hovered() && enabled {
                palette.primary
            } else {
                palette.secondary
            };
            ui.painter().circle_stroke(c, r, Stroke::new(1.4, color));
            let pts = vec![
                c + vec2(-2.6, -4.5),
                c + vec2(-2.6, 4.5),
                c + vec2(4.8, 0.0),
            ];
            ui.painter()
                .add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
    }
    let label = if running {
        format!("Pause {title}")
    } else if is_current {
        format!("Start {title}")
    } else {
        format!("Switch to {title} and start")
    };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label.clone()));
    response.on_hover_text(if is_current {
        "Start or pause this timer"
    } else {
        "Switch to this timer and start it"
    })
}

pub fn toolbar_icon_button(
    ui: &mut Ui,
    palette: Palette,
    tooltip: &str,
    enabled: bool,
    paint: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(30.0, 28.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if ui.is_rect_visible(rect) {
        let fill = if response.hovered() && enabled {
            palette.control_hover
        } else {
            palette.control
        };
        let stroke = Stroke::new(1.0, palette.border);
        ui.painter().rect(rect, 6, fill, stroke, StrokeKind::Inside);
        let ink = if enabled {
            palette.primary
        } else {
            palette.tertiary
        };
        paint(ui.painter(), rect.center(), ink);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tooltip));
    response.on_hover_text(tooltip)
}

pub fn circle_icon_button(
    ui: &mut Ui,
    palette: Palette,
    tooltip: &str,
    enabled: bool,
    paint: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(26.0, 26.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if ui.is_rect_visible(rect) {
        let fill = if response.hovered() && enabled {
            palette.control_hover
        } else {
            palette.control
        };
        ui.painter()
            .circle(rect.center(), 12.5, fill, Stroke::new(1.0, palette.border));
        let ink = if enabled {
            palette.primary
        } else {
            palette.tertiary
        };
        paint(ui.painter(), rect.center(), ink);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tooltip));
    response.on_hover_text(tooltip)
}

pub fn paint_arrow_down(p: &egui::Painter, c: egui::Pos2, ink: Color32) {
    let s = Stroke::new(1.5, ink);
    p.line_segment([c + vec2(0.0, -5.5), c + vec2(0.0, 5.0)], s);
    p.line(
        vec![c + vec2(-4.0, 1.5), c + vec2(0.0, 5.5), c + vec2(4.0, 1.5)],
        s,
    );
}

pub fn paint_window_icon(p: &egui::Painter, c: egui::Pos2, ink: Color32) {
    let s = Stroke::new(1.4, ink);
    let r = Rect::from_center_size(c, vec2(14.0, 11.0));
    p.rect_stroke(r, 2.0, s, StrokeKind::Middle);
    p.line_segment(
        [
            pos2(r.left(), r.top() + 3.5),
            pos2(r.right(), r.top() + 3.5),
        ],
        s,
    );
}

pub fn paint_gear_icon(p: &egui::Painter, c: egui::Pos2, ink: Color32) {
    let s = Stroke::new(1.4, ink);
    let mut teeth = Vec::with_capacity(32);
    for tooth in 0..8 {
        for (offset, radius) in [(-0.40, 4.9), (-0.22, 6.4), (0.22, 6.4), (0.40, 4.9)] {
            let angle = (tooth as f32 + offset) * std::f32::consts::FRAC_PI_4;
            teeth.push(c + egui::Vec2::angled(angle) * radius);
        }
    }
    p.add(egui::Shape::closed_line(teeth, s));
    p.circle_stroke(c, 1.9, s);
}

pub fn paint_plus_icon(p: &egui::Painter, c: egui::Pos2, ink: Color32) {
    let s = Stroke::new(1.5, ink);
    p.line_segment([c + vec2(-4.5, 0.0), c + vec2(4.5, 0.0)], s);
    p.line_segment([c + vec2(0.0, -4.5), c + vec2(0.0, 4.5)], s);
}

pub fn paint_dots_icon(p: &egui::Painter, c: egui::Pos2, ink: Color32) {
    for dx in [-4.2, 0.0, 4.2] {
        p.circle_filled(c + vec2(dx, 0.0), 1.3, ink);
    }
}

pub fn paint_search_icon(p: &egui::Painter, c: egui::Pos2, ink: Color32) {
    let s = Stroke::new(1.4, ink);
    p.circle_stroke(c + vec2(-1.5, -1.5), 4.5, s);
    p.line_segment([c + vec2(1.8, 1.8), c + vec2(5.2, 5.2)], s);
}

pub fn paint_edit_icon(p: &egui::Painter, c: egui::Pos2, ink: Color32) {
    let s = Stroke::new(1.3, ink);
    let r = Rect::from_center_size(c + vec2(-0.5, 0.5), vec2(11.0, 11.0));
    p.line(
        vec![
            pos2(r.center().x, r.top()),
            pos2(r.left(), r.top()),
            pos2(r.left(), r.bottom()),
            pos2(r.right(), r.bottom()),
            pos2(r.right(), r.center().y),
        ],
        s,
    );
    p.line_segment([c + vec2(-1.0, 1.0), c + vec2(5.5, -5.5)], s);
}

pub fn push_pill_button(ui: &mut Ui, palette: Palette, pushing: bool) -> Response {
    let label = if pushing { "Pushing…" } else { "Push" };
    let size = vec2(96.0, 38.0);
    let (rect, response) = ui.allocate_exact_size(
        size,
        if pushing {
            Sense::hover()
        } else {
            Sense::click()
        },
    );
    if ui.is_rect_visible(rect) {
        let fill = if pushing {
            palette.accent.gamma_multiply(0.6)
        } else if response.hovered() {
            palette.accent_hover
        } else {
            palette.accent
        };
        ui.painter().rect_filled(rect, 19.0, fill);
        let ink = palette.accent_text;
        let s = Stroke::new(1.7, ink);
        let arrow_c = pos2(rect.left() + 24.0, rect.center().y);
        if !pushing {
            ui.painter()
                .line_segment([arrow_c + vec2(0.0, 5.0), arrow_c + vec2(0.0, -5.0)], s);
            ui.painter().line(
                vec![
                    arrow_c + vec2(-3.8, -1.5),
                    arrow_c + vec2(0.0, -5.3),
                    arrow_c + vec2(3.8, -1.5),
                ],
                s,
            );
        }
        let text_pos = if pushing {
            rect.center()
        } else {
            pos2(rect.center().x + 8.0, rect.center().y)
        };
        ui.painter().text(
            text_pos,
            Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(14.5),
            ink,
        );
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !pushing, "Push hours"));
    response
}

pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    palette: Palette,
    current: &mut T,
    items: &[(T, &str)],
) -> bool {
    let mut changed = false;
    let btn_w = 82.0;
    let gap = 2.0;
    let total_w = items.len() as f32 * btn_w + (items.len().saturating_sub(1) as f32) * gap + 6.0;
    ui.allocate_ui_with_layout(
        vec2(total_w, 28.0),
        egui::Layout::left_to_right(Align::Center),
        |ui| {
            Frame::new()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0, palette.border))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for &(value, label) in items {
                            let selected = *current == value;
                            let fill = if selected {
                                palette.accent
                            } else {
                                Color32::TRANSPARENT
                            };
                            let text_color = if selected {
                                palette.accent_text
                            } else {
                                palette.primary
                            };
                            let btn = egui::Button::new(
                                RichText::new(label).size(12.5).color(text_color),
                            )
                            .fill(fill)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(4))
                            .min_size(vec2(btn_w, 24.0));
                            if ui.add(btn).clicked() && !selected {
                                *current = value;
                                changed = true;
                            }
                        }
                    });
                });
        },
    );
    changed
}

pub fn horizontal_divider(ui: &mut Ui, palette: Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, palette.divider),
    );
}

/// Compact date control (`‹  MM/DD/YYYY  ›`) with a clickable month-grid calendar popup.
/// Prevents selecting future dates (`date <= today`).
pub fn entry_date_picker(
    ui: &mut Ui,
    palette: Palette,
    id_salt: &str,
    date: CivilDate,
    today: CivilDate,
    enabled: bool,
) -> Option<CivilDate> {
    let mut picked: Option<CivilDate> = None;
    let popup_id = ui.make_persistent_id(id_salt).with("calendar_popup");
    let view_month_id = ui.make_persistent_id(id_salt).with("calendar_month");

    ui.allocate_ui_with_layout(
        vec2(138.0, 26.0),
        egui::Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let prev = ui.add_enabled(
                enabled,
                egui::Button::new(RichText::new("‹").size(14.0))
                    .min_size(vec2(22.0, 26.0))
                    .corner_radius(CornerRadius::same(5)),
            );
            if prev.clicked() {
                picked = Some(date.add_days(-1));
            }

            let date_btn = ui.add_enabled(
                enabled,
                egui::Button::new(RichText::new(date.format_mdy()).size(13.0).monospace())
                    .min_size(vec2(88.0, 26.0))
                    .corner_radius(CornerRadius::same(5)),
            );
            if date_btn.clicked() && !egui::Popup::is_id_open(ui.ctx(), popup_id) {
                ui.ctx()
                    .data_mut(|d| d.insert_temp(view_month_id, (date.year, date.month)));
            }

            let next = ui.add_enabled(
                enabled && date < today,
                egui::Button::new(RichText::new("›").size(14.0))
                    .min_size(vec2(22.0, 26.0))
                    .corner_radius(CornerRadius::same(5)),
            );
            if next.clicked() {
                let next_day = date.add_days(1);
                picked = Some(if next_day > today { today } else { next_day });
            }

            egui::Popup::from_toggle_button_response(&date_btn)
                .id(popup_id)
                .align(egui::RectAlign::BOTTOM_END)
                .gap(4.0)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    let (mut vy, mut vm) = ui
                        .ctx()
                        .data(|d| d.get_temp::<(i64, u32)>(view_month_id))
                        .unwrap_or((date.year, date.month));
                    ui.set_width(224.0);
                    ui.horizontal(|ui| {
                        let can_prev_month = (vy, vm) > (1970, 1);
                        if ui
                            .add_enabled(can_prev_month, egui::Button::new("‹").small())
                            .clicked()
                        {
                            if vm == 1 {
                                vy -= 1;
                                vm = 12;
                            } else {
                                vm -= 1;
                            }
                        }
                        ui.with_layout(
                            egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                            |ui| {
                                ui.label(
                                    RichText::new(format!("{} {vy}", month_name(vm))).strong(),
                                );
                            },
                        );
                        let can_next_month = (vy, vm) < (today.year, today.month);
                        if ui
                            .add_enabled(can_next_month, egui::Button::new("›").small())
                            .clicked()
                        {
                            if vm == 12 {
                                vy += 1;
                                vm = 1;
                            } else {
                                vm += 1;
                            }
                        }
                    });
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(view_month_id, (vy, vm)));
                    ui.add_space(4.0);

                    // Weekday headers
                    egui::Grid::new((id_salt, "cal_grid"))
                        .spacing(vec2(2.0, 2.0))
                        .show(ui, |ui| {
                            for wd in ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"] {
                                ui.allocate_ui_with_layout(
                                    vec2(28.0, 18.0),
                                    egui::Layout::centered_and_justified(
                                        egui::Direction::LeftToRight,
                                    ),
                                    |ui| {
                                        ui.label(
                                            RichText::new(wd).size(11.0).color(palette.secondary),
                                        )
                                    },
                                );
                            }
                            ui.end_row();

                            let first = CivilDate::new(vy, vm, 1).unwrap_or(today);
                            let start_wd = first.weekday();
                            let total_days = days_in_month(vy, vm);
                            for _ in 0..start_wd {
                                ui.allocate_exact_size(vec2(28.0, 24.0), Sense::hover());
                            }
                            let mut col = start_wd;
                            for day in 1..=total_days {
                                let Some(d) = CivilDate::new(vy, vm, day) else {
                                    continue;
                                };
                                let future = d > today;
                                let selected = d == date;
                                let fill = if selected {
                                    palette.accent
                                } else {
                                    Color32::TRANSPARENT
                                };
                                let color = if selected {
                                    palette.accent_text
                                } else if future {
                                    palette.tertiary
                                } else {
                                    palette.primary
                                };
                                let btn = egui::Button::new(
                                    RichText::new(day.to_string()).size(12.0).color(color),
                                )
                                .fill(fill)
                                .stroke(if d == today && !selected {
                                    Stroke::new(1.0, palette.accent)
                                } else {
                                    Stroke::NONE
                                })
                                .corner_radius(CornerRadius::same(4))
                                .min_size(vec2(28.0, 24.0));
                                if ui.add_enabled(!future, btn).clicked() {
                                    picked = Some(d);
                                    egui::Popup::close_id(ui.ctx(), popup_id);
                                }
                                col += 1;
                                if col == 7 {
                                    col = 0;
                                    ui.end_row();
                                }
                            }
                        });
                    ui.add_space(4.0);
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Today").clicked() {
                            picked = Some(today);
                            egui::Popup::close_id(ui.ctx(), popup_id);
                        }
                    });
                });
        },
    );

    picked
}

fn month_name(m: u32) -> &'static str {
    match m {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "",
    }
}
