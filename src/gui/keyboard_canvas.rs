use crate::{
    gui::{
        keys::{key_name, short_cap_label},
        theme::KeycapPalette,
    },
    layouts::LayoutKind,
};
use egui::{
    Align2, CornerRadius, FontId, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
};
use omarchy_keylayers::{Profile, valid_source};
use std::collections::BTreeSet;

pub struct CanvasState<'a> {
    pub layout: LayoutKind,
    pub profile: Option<&'a Profile>,
    /// 0 = Normal keys, 1.. = 1-based layer index
    pub active_layer: usize,
    pub selected_key: &'a mut String,
    pub live_keys: &'a BTreeSet<String>,
    pub tester_active: bool,
}

pub fn show_keyboard_canvas(ui: &mut Ui, state: CanvasState<'_>) -> bool {
    let mut clicked = false;
    let keys = state.layout.keys();
    let max_x = keys.iter().map(|k| k.x + k.w).max().unwrap_or(60) as f32;
    let max_y = keys.iter().map(|k| k.y + k.h).max().unwrap_or(20) as f32;

    let palette = KeycapPalette::from_visuals(ui.visuals());
    let pad = 12.0;
    let avail_w = ui.available_width().max(320.0);
    let min_qu = 8.75; // 1U keycap >= 35x35 pt: never unreadable tiny scaling
    let max_qu = 13.5; // 1U keycap <= 54x54 pt
    let qu = ((avail_w - pad * 2.0) / max_x).clamp(min_qu, max_qu);

    let board_size = Vec2::new(max_x * qu + pad * 2.0, max_y * qu + pad * 2.0);
    let needs_hscroll = board_size.x > avail_w + 1.0;

    let mut draw_board = |ui: &mut Ui| {
        let (board_rect, _) = ui.allocate_exact_size(board_size, Sense::hover());
        let painter = ui.painter();

        painter.rect(
            board_rect,
            CornerRadius::same(10),
            palette.tray_fill,
            Stroke::new(1.0, palette.tray_stroke),
            StrokeKind::Inside,
        );

        let origin = board_rect.min + Vec2::splat(pad);
        let legend_size = (qu * 1.16).clamp(10.5, 13.0);
        let badge_size = (qu * 0.96).clamp(9.5, 11.0);

        let editing_layer = state
            .active_layer
            .checked_sub(1)
            .and_then(|idx| state.profile.and_then(|p| p.layers.get(idx)));

        for key in &keys {
            let raw_rect = Rect::from_min_size(
                origin + Vec2::new(key.x as f32 * qu, key.y as f32 * qu),
                Vec2::new(key.w as f32 * qu, key.h as f32 * qu),
            );
            let outer = raw_rect.shrink(1.8);
            let key_id = ui.scope_id().with(("keycap", key.code));
            let response = ui.interact(outer, key_id, Sense::click());

            let is_selected = state.selected_key == key.code;
            let is_protected = !valid_source(key.code);
            let is_live = state.tester_active && state.live_keys.contains(key.code);

            let hold_layer_name = state.profile.and_then(|p| {
                p.layers
                    .iter()
                    .find(|l| l.hold == key.code)
                    .map(|l| l.name.as_str())
            });

            let mapped_output: Option<(&str, bool)> = if let Some(layer) = editing_layer {
                if let Some(out) = layer.mappings.get(key.code) {
                    Some((out.as_str(), false))
                } else {
                    state
                        .profile
                        .and_then(|p| p.mappings.get(key.code))
                        .map(|out| (out.as_str(), true))
                }
            } else {
                state
                    .profile
                    .and_then(|p| p.mappings.get(key.code))
                    .map(|out| (out.as_str(), false))
            };

            let state_desc = if is_protected {
                "protected recovery key".to_string()
            } else if let Some(layer_name) = hold_layer_name {
                format!("holds layer {layer_name}")
            } else if let Some((out, inherited)) = mapped_output {
                if inherited {
                    format!("inherits normal remap to {}", key_name(out))
                } else {
                    format!("sends {}", key_name(out))
                }
            } else {
                "unchanged".to_string()
            };

            let accessible_name = format!("Keycap {}: {}", key_name(key.code), state_desc);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &accessible_name));

            if response.clicked() {
                clicked = true;
                *state.selected_key = key.code.to_string();
            }

            let (fill, stroke) = if is_live {
                (palette.live_fill, Stroke::new(2.0, palette.live_stroke))
            } else if hold_layer_name.is_some() {
                (palette.hold_fill, Stroke::new(1.5, palette.hold_stroke))
            } else if let Some((_, inherited)) = mapped_output {
                if inherited {
                    (
                        palette.remapped_fill.gamma_multiply(0.75),
                        Stroke::new(1.0, palette.remapped_stroke.gamma_multiply(0.8)),
                    )
                } else {
                    (
                        palette.remapped_fill,
                        Stroke::new(1.5, palette.remapped_stroke),
                    )
                }
            } else if is_protected {
                (
                    palette.protected_fill,
                    Stroke::new(1.0, palette.protected_stroke),
                )
            } else if is_selected {
                (
                    palette.selected_fill,
                    Stroke::new(2.0, palette.selected_stroke),
                )
            } else if response.hovered() {
                (
                    palette.cap_hover_fill,
                    Stroke::new(1.0, palette.selected_stroke.gamma_multiply(0.7)),
                )
            } else {
                (palette.cap_fill, Stroke::new(1.0, palette.cap_stroke))
            };

            // Tactile keycap skirt + raised cap face
            painter.rect_filled(outer, CornerRadius::same(5), palette.cap_skirt);
            let face = Rect::from_min_max(outer.min, Pos2::new(outer.max.x, outer.max.y - 2.5));
            painter.rect(
                face,
                CornerRadius::same(5),
                fill,
                stroke,
                StrokeKind::Inside,
            );

            if is_selected {
                painter.rect_stroke(
                    outer.expand(1.2),
                    CornerRadius::same(6),
                    Stroke::new(2.2, palette.selected_stroke),
                    StrokeKind::Outside,
                );
            }
            if response.has_focus() {
                painter.rect_stroke(
                    outer.expand(2.5),
                    CornerRadius::same(7),
                    Stroke::new(1.5, ui.visuals().selection.stroke.color),
                    StrokeKind::Outside,
                );
            }

            let cap_painter = painter.with_clip_rect(face.shrink(1.0));
            cap_painter.text(
                face.min + Vec2::new(3.0, 3.0),
                Align2::LEFT_TOP,
                key.label,
                FontId::proportional(legend_size),
                palette.legend_text,
            );

            if is_live {
                cap_painter.text(
                    Pos2::new(face.max.x - 4.0, face.min.y + 3.5),
                    Align2::RIGHT_TOP,
                    "LIVE",
                    FontId::proportional(10.0),
                    palette.live_badge_fg,
                );
            }

            if hold_layer_name.is_some() {
                let badge_rect = Rect::from_min_max(
                    Pos2::new(face.min.x + 3.0, face.max.y - 14.5),
                    Pos2::new(face.max.x - 3.0, face.max.y - 2.5),
                );
                cap_painter.rect_filled(badge_rect, CornerRadius::same(3), palette.hold_badge_bg);
                cap_painter.text(
                    badge_rect.center(),
                    Align2::CENTER_CENTER,
                    "HOLD",
                    FontId::proportional(badge_size),
                    palette.hold_badge_fg,
                );
            } else if let Some((out, inherited)) = mapped_output {
                let badge_text = if inherited {
                    format!("({})", short_cap_label(out))
                } else {
                    format!("-> {}", short_cap_label(out))
                };
                let badge_rect = Rect::from_min_max(
                    Pos2::new(face.min.x + 3.0, face.max.y - 14.5),
                    Pos2::new(face.max.x - 3.0, face.max.y - 2.5),
                );
                cap_painter.rect_filled(
                    badge_rect,
                    CornerRadius::same(3),
                    palette.remapped_badge_bg,
                );
                cap_painter.text(
                    badge_rect.center(),
                    Align2::CENTER_CENTER,
                    badge_text,
                    FontId::proportional(badge_size),
                    palette.remapped_badge_fg,
                );
            } else if is_protected {
                cap_painter.text(
                    Pos2::new(face.max.x - 4.0, face.max.y - 3.0),
                    Align2::RIGHT_BOTTOM,
                    "SAFE",
                    FontId::proportional(10.0),
                    palette.protected_badge_fg,
                );
            }

            response.on_hover_text(format!("{}: {}", key_name(key.code), state_desc));
        }
    };

    if needs_hscroll {
        egui::ScrollArea::horizontal()
            .id_salt("keyboard_canvas_hscroll")
            .show(ui, |ui| {
                draw_board(ui);
            });
    } else {
        draw_board(ui);
    }

    // Legend strip beneath keyboard (color + label, never color alone)
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        legend_chip(
            ui,
            "Selected",
            palette.selected_fill,
            palette.selected_stroke,
        );
        legend_chip(
            ui,
            "Remapped (->)",
            palette.remapped_fill,
            palette.remapped_stroke,
        );
        legend_chip(
            ui,
            "Layer hold (HOLD)",
            palette.hold_fill,
            palette.hold_stroke,
        );
        legend_chip(
            ui,
            "Protected (SAFE)",
            palette.protected_fill,
            palette.protected_stroke,
        );
        if state.tester_active {
            legend_chip(
                ui,
                "Live input (LIVE)",
                palette.live_fill,
                palette.live_stroke,
            );
        }
        if needs_hscroll {
            ui.label(
                egui::RichText::new("Scroll horizontally to inspect full-size keys")
                    .small()
                    .weak(),
            );
        }
    });
    clicked
}

fn legend_chip(ui: &mut Ui, label: &str, fill: egui::Color32, stroke_color: egui::Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
        ui.painter().rect(
            rect,
            CornerRadius::same(3),
            fill,
            Stroke::new(1.5, stroke_color),
            StrokeKind::Inside,
        );
        ui.label(egui::RichText::new(label).small());
    });
}
