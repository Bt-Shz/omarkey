use crate::{
    gui::{
        icons::{self, Icon},
        keys::{key_name, short_cap_label},
        theme::{KeycapPalette, focus_ring_color},
    },
    layouts::LayoutKind,
};
use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo,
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
    let mut has_mapped = false;
    let mut has_hold = false;

    let keys = state.layout.keys();
    let max_x = keys.iter().map(|k| k.x + k.w).max().unwrap_or(60) as f32;
    let max_y = keys.iter().map(|k| k.y + k.h).max().unwrap_or(20) as f32;

    let palette = KeycapPalette::from_visuals(ui.visuals());
    let focus_color = focus_ring_color(ui.visuals());
    let pad = 16.0;
    let avail_w = ui.available_width().max(320.0);
    let min_qu = 8.75; // 1U keycap >= 35x35 pt: never unreadable tiny scaling
    let max_qu = 14.0; // 1U keycap <= 56x56 pt
    let qu = ((avail_w - pad * 2.0) / max_x).clamp(min_qu, max_qu);

    let board_size = Vec2::new(max_x * qu + pad * 2.0, max_y * qu + pad * 2.0);
    let needs_hscroll = board_size.x > avail_w + 1.0;

    let mut draw_board = |ui: &mut Ui| {
        let (space, _) = ui.allocate_exact_size(
            Vec2::new(avail_w.max(board_size.x), board_size.y),
            Sense::hover(),
        );
        let board_rect = Rect::from_center_size(space.center(), board_size);
        let painter = ui.painter();

        painter.rect(
            board_rect,
            CornerRadius::same(14),
            palette.tray_fill,
            Stroke::new(1.0, palette.tray_stroke),
            StrokeKind::Inside,
        );

        let origin = board_rect.min + Vec2::splat(pad);
        let legend_size = (qu * 1.06).clamp(9.2, 13.0);
        let badge_size = (qu * 0.85).clamp(8.5, 10.5);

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

            if hold_layer_name.is_some() {
                has_hold = true;
            }
            if mapped_output.is_some() {
                has_mapped = true;
            }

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
                (palette.live_fill, Stroke::new(1.8, palette.live_stroke))
            } else if hold_layer_name.is_some() {
                (palette.hold_fill, Stroke::new(1.4, palette.hold_stroke))
            } else if let Some((_, inherited)) = mapped_output {
                if inherited {
                    (
                        palette.cap_fill,
                        Stroke::new(1.0, palette.remapped_stroke.gamma_multiply(0.45)),
                    )
                } else {
                    (
                        palette.remapped_fill,
                        Stroke::new(1.4, palette.remapped_stroke),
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
                    Stroke::new(1.2, palette.selected_stroke.gamma_multiply(0.45)),
                )
            } else if response.hovered() {
                (
                    palette.cap_hover_fill,
                    Stroke::new(1.2, palette.selected_stroke.gamma_multiply(0.45)),
                )
            } else {
                (palette.cap_fill, Stroke::new(1.0, palette.cap_stroke))
            };

            // Tactile keycap skirt + raised cap face
            painter.rect_filled(outer, CornerRadius::same(7), palette.cap_skirt);
            let face = Rect::from_min_max(outer.min, Pos2::new(outer.max.x, outer.max.y - 2.5));
            painter.rect(
                face,
                CornerRadius::same(6),
                fill,
                stroke,
                StrokeKind::Inside,
            );

            if is_selected {
                painter.rect_stroke(
                    outer.expand(1.5),
                    CornerRadius::same(8),
                    Stroke::new(2.2, palette.selected_stroke),
                    StrokeKind::Outside,
                );
            }
            if response.has_focus() {
                painter.rect_stroke(
                    outer.expand(3.4),
                    CornerRadius::same(9),
                    Stroke::new(1.5, focus_color),
                    StrokeKind::Outside,
                );
            }

            let cap_painter = painter.with_clip_rect(face.shrink(1.0));
            cap_painter.text(
                face.min + Vec2::new(3.5, 2.2),
                Align2::LEFT_TOP,
                key.label,
                FontId::proportional(legend_size),
                palette.legend_text,
            );

            if is_live {
                cap_painter.circle_filled(
                    Pos2::new(face.max.x - 5.5, face.min.y + 6.0),
                    2.6,
                    palette.live_badge_fg,
                );
            }

            if hold_layer_name.is_some() {
                draw_cap_badge(
                    &cap_painter,
                    face,
                    "Hold",
                    badge_size,
                    palette.hold_badge_bg,
                    palette.hold_badge_fg,
                );
            } else if let Some((out, inherited)) = mapped_output {
                let (bg, fg) = if inherited {
                    (
                        palette.remapped_badge_bg.gamma_multiply(0.6),
                        palette.remapped_badge_fg.gamma_multiply(0.8),
                    )
                } else {
                    (palette.remapped_badge_bg, palette.remapped_badge_fg)
                };
                draw_cap_badge(
                    &cap_painter,
                    face,
                    &short_cap_label(out),
                    badge_size,
                    bg,
                    fg,
                );
            } else if is_protected {
                let lock_rect = Rect::from_min_size(
                    Pos2::new(face.max.x - 14.5, face.max.y - 14.0),
                    Vec2::splat(10.5),
                );
                icons::draw(
                    &cap_painter,
                    lock_rect,
                    Icon::Lock,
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

    if has_mapped || has_hold || state.tester_active || needs_hscroll {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(((avail_w - board_size.x) * 0.5).max(0.0));
            ui.spacing_mut().item_spacing.x = 14.0;
            if has_mapped {
                quiet_legend_item(ui, "Remapped", palette.remapped_stroke);
            }
            if has_hold {
                quiet_legend_item(ui, "Layer hold", palette.hold_stroke);
            }
            if state.tester_active {
                quiet_legend_item(ui, "Pressed key", palette.live_stroke);
            }
            if needs_hscroll {
                ui.label(
                    egui::RichText::new("Scroll horizontally for full keyboard")
                        .small()
                        .weak(),
                );
            }
        });
    }

    clicked
}

fn draw_cap_badge(
    painter: &egui::Painter,
    face: Rect,
    text: &str,
    font_size: f32,
    bg: Color32,
    fg: Color32,
) {
    let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(font_size), fg);
    let max_w = (face.width() - 5.0).max(12.0);
    let badge_w = (galley.size().x + 7.0).min(max_w);
    let badge_h = (galley.size().y + 1.5).clamp(10.0, 12.5);
    let badge_rect = Rect::from_min_size(
        Pos2::new(face.min.x + 2.5, face.max.y - badge_h - 2.0),
        Vec2::new(badge_w, badge_h),
    );
    painter.rect_filled(badge_rect, CornerRadius::same(4), bg);
    painter.with_clip_rect(badge_rect.shrink(1.0)).galley(
        Pos2::new(
            badge_rect.center().x - galley.size().x * 0.5,
            badge_rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        fg,
    );
}

fn quiet_legend_item(ui: &mut Ui, label: &str, dot_color: Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(9.0, 9.0), Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), dot_color);
        ui.label(egui::RichText::new(label).small().weak());
    });
}
