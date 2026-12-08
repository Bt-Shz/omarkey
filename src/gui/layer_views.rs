use super::{
    icons::{Icon, draw, icon_button},
    keys::{effective_layout, key_name, short_cap_label},
    theme::{focus_ring_color, primary_button, tokens},
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, Margin, RichText, Role, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo,
};
use omarchy_keylayers::{Layer, presets};

#[derive(Default)]
pub(super) struct LayerViewState {
    pub(super) editing_layer_id: Option<String>,
    pub(super) add_modal_open: bool,
    pub(super) settings_modal_open: bool,
    add_modal_error: Option<String>,
    settings_modal_error: Option<String>,
}

struct LayerPalette {
    card_bg: Color32,
    card_border: Color32,
    strip_bg: Color32,
    divider: Color32,
    badge_bg: Color32,
    badge_border: Color32,
    badge_fg: Color32,
    pill_bg: Color32,
    pill_border: Color32,
    pill_fg: Color32,
    warn_bg: Color32,
    warn_border: Color32,
    warn_fg: Color32,
    muted: Color32,
}

impl LayerPalette {
    fn from_ui(ui: &Ui) -> Self {
        let visuals = ui.visuals();
        if visuals.dark_mode {
            Self {
                card_bg: tokens::DARK_SURFACE,
                card_border: tokens::DARK_BORDER,
                strip_bg: tokens::DARK_ELEVATED,
                divider: tokens::DARK_BORDER,
                badge_bg: tokens::DARK_ELEVATED,
                badge_border: tokens::DARK_BORDER_STRONG,
                badge_fg: tokens::DARK_INK,
                pill_bg: Color32::from_rgb(35, 30, 52),
                pill_border: Color32::from_rgb(92, 76, 145),
                pill_fg: Color32::from_rgb(221, 214, 254),
                warn_bg: Color32::from_rgb(56, 39, 14),
                warn_border: Color32::from_rgb(146, 94, 20),
                warn_fg: visuals.warn_fg_color,
                muted: tokens::DARK_MUTED,
            }
        } else {
            Self {
                card_bg: tokens::LIGHT_WHITE,
                card_border: tokens::LIGHT_BORDER,
                strip_bg: tokens::LIGHT_SURFACE,
                divider: tokens::LIGHT_BORDER,
                badge_bg: tokens::LIGHT_SURFACE,
                badge_border: tokens::LIGHT_BORDER,
                badge_fg: tokens::LIGHT_INK,
                pill_bg: Color32::from_rgb(246, 243, 253),
                pill_border: Color32::from_rgb(219, 210, 246),
                pill_fg: tokens::QUIET_VIOLET_TEXT_LIGHT,
                warn_bg: Color32::from_rgb(254, 243, 199),
                warn_border: Color32::from_rgb(245, 158, 11),
                warn_fg: Color32::from_rgb(146, 64, 14),
                muted: tokens::LIGHT_MUTED,
            }
        }
    }
}

impl super::KeylayersApp {
    pub(super) fn draw_layers_page(&mut self, ui: &mut Ui) {
        let Some(device) = self.selected_device() else {
            let palette = LayerPalette::from_ui(ui);
            card_frame(&palette, Margin::same(24)).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("No keyboard selected").heading().strong());
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Open Devices to select or add a keyboard before managing layers.",
                    )
                    .color(palette.muted),
                );
            });
            return;
        };

        // Respect "Use as layer hold..." handoff from the Keyboard tab by opening Add layer on demand.
        if !self.new_layer_hold.is_empty() && !self.layer_view.add_modal_open {
            self.layer_view.editing_layer_id = None;
            self.layer_view.settings_modal_open = false;
            self.layer_view.add_modal_error = None;
            self.layer_view.add_modal_open = true;
        }

        let layers: Vec<Layer> = self
            .current_assignment()
            .map(|a| a.profile.layers.clone())
            .unwrap_or_default();

        let editing_target = self
            .layer_view
            .editing_layer_id
            .as_ref()
            .and_then(|id| layers.iter().position(|l| &l.id == id));

        if let Some(layer_idx) = editing_target {
            self.active_layer = layer_idx + 1;
            let layer = layers[layer_idx].clone();
            self.draw_layer_editor(ui, &device, layer_idx, &layer);
        } else {
            self.layer_view.editing_layer_id = None;
            self.layer_view.settings_modal_open = false;
            self.draw_layers_overview(ui, &device, &layers);
        }

        // Render layer modals only when no higher-priority root modal or key assignment popup is active.
        let root_modal_active = self.confirm_close_open
            || self.pending_preview.is_some()
            || self.review_modal.is_some()
            || self.confirm_disable_open
            || self.assignment_popup_open;

        if !root_modal_active {
            if self.layer_view.add_modal_open {
                self.draw_add_layer_modal(ui.ctx(), layers.len());
            } else if self.layer_view.settings_modal_open
                && let Some(layer_idx) = self.layer_view.editing_layer_id.as_ref().and_then(|id| {
                    self.current_assignment()
                        .and_then(|a| a.profile.layers.iter().position(|l| &l.id == id))
                })
                && let Some(layer) = self
                    .current_assignment()
                    .and_then(|a| a.profile.layers.get(layer_idx))
                    .cloned()
            {
                self.draw_layer_settings_modal(ui.ctx(), layer_idx, &layer);
            }
        }
    }

    fn draw_layers_overview(
        &mut self,
        ui: &mut Ui,
        device: &crate::devices::Device,
        layers: &[Layer],
    ) {
        let locked = self.is_locked();
        let palette = LayerPalette::from_ui(ui);
        let at_limit = layers.len() >= 8;

        let mut open_add_modal = false;
        let mut edit_layer: Option<(usize, String)> = None;
        let mut delete_layer_idx: Option<usize> = None;

        // Clean Agora-inspired page header: bold heading, single-line caption, primary action button.
        let compact_header = ui.available_width() < 520.0;
        let draw_title = |ui: &mut Ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new("Layers").heading().strong());
                ui.label(
                    RichText::new(format!(
                        "Optional hold-activated keymaps for {}.",
                        device.name
                    ))
                    .color(palette.muted),
                );
            });
        };
        let mut draw_add_btn = |ui: &mut Ui| {
            let can_add = !locked && !at_limit;
            let btn = ui.add_enabled(can_add, primary_button(ui, "Add layer"));
            if locked {
                btn.on_disabled_hover_text("Wait for the active operation or test to finish.");
            } else if at_limit {
                btn.on_disabled_hover_text("At most 8 optional layers per keyboard are supported.");
            } else if btn.clicked() {
                open_add_modal = true;
            }
        };

        if compact_header {
            draw_title(ui);
            ui.add_space(6.0);
            draw_add_btn(ui);
        } else {
            egui::Sides::new().show(ui, draw_title, draw_add_btn);
        }

        ui.add_space(12.0);

        // Main overview card container.
        card_frame(&palette, Margin::same(0)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());

            // Subtle table sub-header strip.
            egui::Frame::new()
                .fill(palette.strip_bg)
                .inner_margin(Margin::symmetric(16, 10))
                .corner_radius(CornerRadius {
                    nw: 12,
                    ne: 12,
                    sw: 0,
                    se: 0,
                })
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let summary = if layers.is_empty() {
                        "No optional layers configured".to_string()
                    } else if layers.len() == 1 {
                        "1 of 8 optional layers".to_string()
                    } else {
                        format!("{} of 8 optional layers", layers.len())
                    };
                    egui::Sides::new().show(
                        ui,
                        |ui| {
                            ui.label(RichText::new(summary).small().color(palette.muted));
                        },
                        |ui| {
                            if !layers.is_empty() && ui.available_width() >= 220.0 {
                                ui.label(
                                    RichText::new("Trigger · Bindings")
                                        .small()
                                        .color(palette.muted),
                                );
                            }
                        },
                    );
                });

            paint_hairline(ui, palette.divider);

            if layers.is_empty() {
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(20, 28))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            icon_badge(ui, &palette, Icon::Layers, 32.0);
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.label(RichText::new("No optional layers yet").strong());
                                ui.label(
                                    RichText::new(
                                        "Normal remaps live in Keyboard. Add a layer or preset when you want keys active only while holding a trigger.",
                                    )
                                    .color(palette.muted),
                                );
                            });
                        });
                    });
                return;
            }

            let narrow = ui.available_width() < 560.0;

            ScrollArea::vertical()
                .id_salt("layers_overview_scroll")
                .show(ui, |ui| {
                    for (idx, layer) in layers.iter().enumerate() {
                        if idx > 0 {
                            paint_hairline(ui, palette.divider);
                        }

                        ui.push_id(&layer.id, |ui| {
                            egui::Frame::new()
                                .inner_margin(Margin::symmetric(16, 12))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());

                                    let bindings_text = if layer.mappings.len() == 1 {
                                        "1 binding".to_string()
                                    } else {
                                        format!("{} bindings", layer.mappings.len())
                                    };

                                    let draw_name_part = |ui: &mut Ui| {
                                        ui.horizontal(|ui| {
                                            icon_badge(ui, &palette, Icon::Layers, 28.0);
                                            ui.add_space(4.0);
                                            ui.label(RichText::new(&layer.name).strong());
                                        });
                                    };

                                    let draw_meta_pills = |ui: &mut Ui| {
                                        if layer.hold.is_empty() {
                                            draw_pill(
                                                ui,
                                                "Needs trigger",
                                                palette.warn_bg,
                                                palette.warn_border,
                                                palette.warn_fg,
                                                Some("Assign a hold trigger in layer settings before applying."),
                                            );
                                        } else {
                                            let label = format!("Hold: {}", key_name(&layer.hold));
                                            let tip = format!(
                                                "Activates while holding {} ({})",
                                                key_name(&layer.hold),
                                                layer.hold
                                            );
                                            draw_pill(
                                                ui,
                                                &label,
                                                palette.pill_bg,
                                                palette.pill_border,
                                                palette.pill_fg,
                                                Some(&tip),
                                            );
                                        }
                                        ui.label(
                                            RichText::new(&bindings_text)
                                                .small()
                                                .color(palette.muted),
                                        );
                                    };

                                    let mut draw_row_actions = |ui: &mut Ui| {
                                        let edit_resp = action_icon_button(
                                            ui,
                                            true,
                                            Icon::Edit,
                                            &format!("Edit layer {}", layer.name),
                                        );
                                        if edit_resp.clicked() {
                                            edit_layer = Some((idx, layer.id.clone()));
                                        }

                                        let del_resp = action_icon_button(
                                            ui,
                                            !locked,
                                            Icon::Trash,
                                            &format!("Delete layer {}", layer.name),
                                        );
                                        if locked {
                                            del_resp.on_disabled_hover_text(
                                                "Wait for the active operation or test to finish.",
                                            );
                                        } else if del_resp.clicked() {
                                            delete_layer_idx = Some(idx);
                                        }
                                    };

                                    if narrow {
                                        egui::Sides::new().show(
                                            ui,
                                            draw_name_part,
                                            |ui| draw_row_actions(ui),
                                        );
                                        ui.add_space(4.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.add_space(36.0);
                                            draw_meta_pills(ui);
                                        });
                                    } else {
                                        egui::Sides::new().show(
                                            ui,
                                            draw_name_part,
                                            |ui| {
                                                draw_meta_pills(ui);
                                                ui.add_space(6.0);
                                                draw_row_actions(ui);
                                            },
                                        );
                                    }
                                });
                        });
                    }
                });
        });

        if open_add_modal {
            self.layer_view.add_modal_error = None;
            self.layer_view.add_modal_open = true;
        }
        if let Some((idx, id)) = edit_layer {
            self.layer_view.editing_layer_id = Some(id);
            self.layer_view.settings_modal_open = false;
            self.layer_view.settings_modal_error = None;
            self.active_layer = idx + 1;
        }
        if let Some(idx) = delete_layer_idx {
            self.delete_layer(idx);
        }
    }

    fn draw_layer_editor(
        &mut self,
        ui: &mut Ui,
        device: &crate::devices::Device,
        layer_idx: usize,
        layer: &Layer,
    ) {
        let locked = self.is_locked();
        let palette = LayerPalette::from_ui(ui);
        let (layout, _layout_source) = effective_layout(Some(device), &self.preferences, self.demo);

        let mut go_back = false;
        let mut open_settings = false;
        let mut clicked_canvas = false;
        let mut select_and_assign_key: Option<String> = None;
        let mut remove_mapping_src: Option<String> = None;

        ui.horizontal_wrapped(|ui| {
            if draw_back_button(ui, &palette).clicked() {
                go_back = true;
            }
            paint_icon(ui, Icon::ChevronRight, 14.0, palette.muted);
            ui.heading(&layer.name);
            let hold_label = if layer.hold.is_empty() {
                "Needs trigger".into()
            } else {
                format!("Hold: {}", key_name(&layer.hold))
            };
            if draw_clickable_pill(
                ui,
                &hold_label,
                palette.pill_bg,
                palette.pill_border,
                palette.pill_fg,
                "Change the layer trigger",
            )
            .clicked()
            {
                open_settings = true;
            }
            if action_icon_button(
                ui,
                true,
                Icon::Settings,
                &format!("Layer settings for {}", layer.name),
            )
            .clicked()
            {
                open_settings = true;
            }
        });

        if layer.hold.is_empty() {
            ui.label(
                RichText::new(
                    "Assign a hold trigger in Layer settings before applying. Click any key below to add overrides.",
                )
                .small()
                .color(palette.warn_fg),
            );
        } else {
            ui.label(
                RichText::new(format!(
                    "Click any key to set its action while holding {}. Unmapped keys inherit Normal keys.",
                    key_name(&layer.hold)
                ))
                .small()
                .color(palette.muted),
            );
        }

        ui.add_space(8.0);

        ScrollArea::vertical()
            .id_salt(("layer_editor_scroll", &layer.id))
            .show(ui, |ui| {
                // Interactive keyboard diagram card.
                card_frame(&palette, Margin::same(12)).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    if self.draw_keyboard_canvas_section(ui, layout) {
                        clicked_canvas = true;
                    }
                });

                ui.add_space(12.0);

                // Current mappings summary card.
                card_frame(&palette, Margin::same(0)).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());

                    egui::Frame::new()
                        .fill(palette.strip_bg)
                        .inner_margin(Margin::symmetric(16, 10))
                        .corner_radius(CornerRadius {
                            nw: 12,
                            ne: 12,
                            sw: 0,
                            se: 0,
                        })
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            let count = layer.mappings.len();
                            let count_label = if count == 1 {
                                "1 mapping".to_string()
                            } else {
                                format!("{count} mappings")
                            };
                            egui::Sides::new().show(
                                ui,
                                |ui| {
                                    ui.label(RichText::new("Current mappings").text_style(egui::TextStyle::Name("Section".into())));
                                },
                                |ui| {
                                    ui.label(
                                        RichText::new(count_label).small().color(palette.muted),
                                    );
                                },
                            );
                        });

                    paint_hairline(ui, palette.divider);

                    if layer.mappings.is_empty() {
                        egui::Frame::new()
                            .inner_margin(Margin::symmetric(16, 18))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(
                                    RichText::new(
                                        "No overrides in this layer yet. Click any key on the diagram above to map it.",
                                    )
                                    .color(palette.muted),
                                );
                            });
                    } else {
                        for (row_idx, (src, out)) in layer.mappings.iter().enumerate() {
                            if row_idx > 0 {
                                paint_hairline(ui, palette.divider);
                            }
                            ui.push_id(src, |ui| {
                                egui::Frame::new()
                                    .inner_margin(Margin::symmetric(16, 10))
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        egui::Sides::new().show(
                                            ui,
                                            |ui| {
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.label(
                                                        RichText::new(key_name(src)).strong(),
                                                    )
                                                    .on_hover_text(format!("{src} -> {out}"));
                                                    paint_icon(
                                                        ui,
                                                        Icon::ArrowRight,
                                                        14.0,
                                                        palette.muted,
                                                    );
                                                    ui.label(RichText::new(key_name(out)))
                                                        .on_hover_text(format!("{src} -> {out}"));
                                                });
                                            },
                                            |ui| {
                                                let edit_resp = action_icon_button(
                                                    ui,
                                                    !locked,
                                                    Icon::Edit,
                                                    &format!(
                                                        "Change mapping for {}",
                                                        key_name(src)
                                                    ),
                                                );
                                                if !locked && edit_resp.clicked() {
                                                    select_and_assign_key = Some(src.clone());
                                                }

                                                let rem_resp = action_icon_button(
                                                    ui,
                                                    !locked,
                                                    Icon::Close,
                                                    &format!(
                                                        "Remove mapping for {}",
                                                        key_name(src)
                                                    ),
                                                );
                                                if locked {
                                                    rem_resp.on_disabled_hover_text(
                                                        "Wait for the active operation or test to finish.",
                                                    );
                                                } else if rem_resp.clicked() {
                                                    remove_mapping_src = Some(src.clone());
                                                }
                                            },
                                        );
                                    });
                            });
                        }
                    }
                });
            });

        if go_back {
            self.layer_view.editing_layer_id = None;
            self.layer_view.settings_modal_open = false;
            self.layer_view.settings_modal_error = None;
        }
        if open_settings {
            self.rename_layer_for_id = Some(layer.id.clone());
            self.rename_layer_input = layer.name.clone();
            self.hold_search.clear();
            self.layer_view.settings_modal_error = None;
            self.layer_view.settings_modal_open = true;
        }
        if clicked_canvas && !self.tester_active {
            // Close local modals before opening root's shared assignment dialog.
            self.layer_view.settings_modal_open = false;
            self.layer_view.add_modal_open = false;
            self.assignment_popup_open = true;
        }
        if let Some(src) = select_and_assign_key {
            self.selected_key = src;
            self.layer_view.settings_modal_open = false;
            self.layer_view.add_modal_open = false;
            self.assignment_popup_open = true;
        }
        if let Some(src) = remove_mapping_src {
            self.remove_layer_mapping(layer_idx, &src);
        }
    }

    fn draw_add_layer_modal(&mut self, ctx: &egui::Context, current_layer_count: usize) {
        let locked = self.is_locked();
        let mut close_modal = false;
        let mut submit_empty = false;
        let mut chosen_preset: Option<usize> = None;
        let mut clear_prefill_hold = false;

        let modal_w = (ctx.content_rect().width() - 48.0).clamp(260.0, 500.0);
        let modal_max_h = (ctx.content_rect().height() - 120.0).max(150.0);

        let response = egui::Modal::new(egui::Id::unique("add_layer_modal")).show(ctx, |ui| {
            ui.set_width(modal_w);
            let palette = LayerPalette::from_ui(ui);

            egui::Sides::new().show(
                ui,
                |ui| {
                    ui.heading("Add layer");
                },
                |ui| {
                    if action_icon_button(ui, true, Icon::Close, "Close Add layer dialog").clicked()
                    {
                        close_modal = true;
                    }
                },
            );
            ui.label(
                RichText::new("Create an empty layer or start from a navigation preset.")
                    .small()
                    .color(palette.muted),
            );
            ui.add_space(8.0);

            ScrollArea::vertical()
                .id_salt("add_layer_modal_scroll")
                .max_height(modal_max_h)
                .show(ui, |ui| {
                    if let Some(err) = &self.layer_view.add_modal_error {
                        egui::Frame::new()
                            .fill(palette.warn_bg)
                            .stroke(Stroke::new(1.0, palette.warn_border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(RichText::new(err).color(ui.visuals().error_fg_color));
                            });
                        ui.add_space(8.0);
                    }

                    if !self.new_layer_hold.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            draw_pill(
                                ui,
                                &format!("Trigger: {}", key_name(&self.new_layer_hold)),
                                palette.pill_bg,
                                palette.pill_border,
                                palette.pill_fg,
                                Some(&format!(
                                    "Pre-selected hold key: {} ({})",
                                    key_name(&self.new_layer_hold),
                                    self.new_layer_hold
                                )),
                            );
                            if ui.button("Clear trigger").clicked() {
                                clear_prefill_hold = true;
                            }
                        });
                        ui.add_space(6.0);
                    }

                    // Blank layer section
                    card_frame(&palette, Margin::same(14)).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new("Custom layer").strong());
                        ui.add_space(4.0);

                        let name_lbl = ui.label("Layer name");
                        let field_w = (ui.available_width() - 124.0).max(140.0);
                        ui.horizontal_wrapped(|ui| {
                            let name_resp = ui
                                .add_enabled(
                                    !locked,
                                    egui::TextEdit::singleline(&mut self.new_layer_name)
                                        .hint_text("e.g. Navigation or Symbols")
                                        .desired_width(field_w),
                                )
                                .labelled_by(name_lbl.id);
                            if !locked
                                && name_resp.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            {
                                submit_empty = true;
                            }

                            let create_btn =
                                ui.add_enabled(!locked, primary_button(ui, "Create layer"));
                            if create_btn.clicked() {
                                submit_empty = true;
                            }
                        });
                        ui.label(
                            RichText::new(
                                "You can pick or change the hold trigger in Layer settings.",
                            )
                            .small()
                            .color(palette.muted),
                        );
                    });

                    ui.add_space(12.0);
                    ui.label(RichText::new("Or start from a preset").strong());
                    ui.add_space(6.0);

                    // Presets section: ESDF, Vim, WASD
                    card_frame(&palette, Margin::same(0)).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        let all_presets = presets();
                        let compact_preset = ui.available_width() < 380.0;
                        for (idx, preset) in all_presets.iter().enumerate() {
                            if idx > 0 {
                                paint_hairline(ui, palette.divider);
                            }
                            let summary = preset
                                .layers
                                .first()
                                .map(|l| {
                                    l.mappings
                                        .iter()
                                        .map(|(src, out)| {
                                            format!(
                                                "{} -> {}",
                                                short_cap_label(src),
                                                short_cap_label(out)
                                            )
                                        })
                                        .collect::<Vec<_>>()
                                        .join("  ·  ")
                                })
                                .unwrap_or_default();

                            ui.push_id(("preset_card", idx), |ui| {
                                egui::Frame::new()
                                    .inner_margin(Margin::symmetric(14, 10))
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        let draw_preset_info = |ui: &mut Ui| {
                                            ui.horizontal(|ui| {
                                                icon_badge(ui, &palette, Icon::Layers, 26.0);
                                                ui.add_space(4.0);
                                                ui.vertical(|ui| {
                                                    ui.spacing_mut().item_spacing.y = 1.0;
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{} navigation",
                                                            preset.name
                                                        ))
                                                        .strong(),
                                                    );
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&summary)
                                                                .small()
                                                                .color(palette.muted),
                                                        )
                                                        .wrap(),
                                                    );
                                                });
                                            });
                                        };
                                        let mut draw_preset_btn = |ui: &mut Ui| {
                                            let btn = ui.add_enabled(
                                                !locked,
                                                egui::Button::new(format!("Use {}", preset.name)),
                                            );
                                            if btn.clicked() {
                                                chosen_preset = Some(idx);
                                            }
                                        };

                                        if compact_preset {
                                            draw_preset_info(ui);
                                            ui.add_space(4.0);
                                            draw_preset_btn(ui);
                                        } else {
                                            egui::Sides::new().show(
                                                ui,
                                                draw_preset_info,
                                                draw_preset_btn,
                                            );
                                        }
                                    });
                            });
                        }
                    });
                });

            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Cancel").clicked() {
                    close_modal = true;
                }
            });
        });

        if response.should_close() {
            close_modal = true;
        }

        if clear_prefill_hold {
            self.new_layer_hold.clear();
        }

        if submit_empty {
            let name = self.new_layer_name.clone();
            let hold = self.new_layer_hold.clone();
            self.add_empty_layer(name, hold);
            let new_count = self
                .current_assignment()
                .map_or(0, |a| a.profile.layers.len());
            if new_count > current_layer_count {
                self.layer_view.add_modal_open = false;
                self.layer_view.add_modal_error = None;
                self.layer_view.editing_layer_id = self
                    .current_assignment()
                    .and_then(|a| a.profile.layers.last())
                    .map(|l| l.id.clone());
            } else if self.status_is_error {
                self.layer_view.add_modal_error = Some(self.status_message.clone());
            }
            return;
        }

        if let Some(idx) = chosen_preset {
            self.add_preset_as_layer(idx);
            let new_count = self
                .current_assignment()
                .map_or(0, |a| a.profile.layers.len());
            if new_count > current_layer_count {
                self.new_layer_hold.clear();
                self.layer_view.add_modal_open = false;
                self.layer_view.add_modal_error = None;
                self.layer_view.editing_layer_id = self
                    .current_assignment()
                    .and_then(|a| a.profile.layers.last())
                    .map(|l| l.id.clone());
            } else if self.status_is_error {
                self.layer_view.add_modal_error = Some(self.status_message.clone());
            }
            return;
        }

        if close_modal {
            self.layer_view.add_modal_open = false;
            self.layer_view.add_modal_error = None;
            self.new_layer_hold.clear();
        }
    }

    fn draw_layer_settings_modal(&mut self, ctx: &egui::Context, layer_idx: usize, layer: &Layer) {
        let locked = self.is_locked();
        if self.rename_layer_for_id.as_deref() != Some(layer.id.as_str()) {
            self.rename_layer_for_id = Some(layer.id.clone());
            self.rename_layer_input = layer.name.clone();
        }

        let mut close_modal = false;
        let mut submit_rename = false;
        let mut chosen_hold: Option<String> = None;
        let mut clear_hold = false;
        let mut delete_this_layer = false;

        let modal_w = (ctx.content_rect().width() - 48.0).clamp(260.0, 520.0);
        let modal_max_h = (ctx.content_rect().height() - 120.0).max(150.0);
        let list_max_h = (ctx.content_rect().height() * 0.34).clamp(110.0, 200.0);

        let response = egui::Modal::new(egui::Id::unique("layer_settings_modal")).show(ctx, |ui| {
            ui.set_width(modal_w);
            let palette = LayerPalette::from_ui(ui);

            egui::Sides::new().show(
                ui,
                |ui| {
                    ui.heading("Layer settings");
                },
                |ui| {
                    if action_icon_button(ui, true, Icon::Close, "Close layer settings").clicked() {
                        close_modal = true;
                    }
                },
            );
            ui.add_space(6.0);

            ScrollArea::vertical()
                .id_salt("layer_settings_modal_scroll")
                .max_height(modal_max_h)
                .show(ui, |ui| {
                    if let Some(err) = &self.layer_view.settings_modal_error {
                        egui::Frame::new()
                            .fill(palette.warn_bg)
                            .stroke(Stroke::new(1.0, palette.warn_border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(
                                    RichText::new(err).color(ui.visuals().error_fg_color),
                                );
                            });
                        ui.add_space(8.0);
                    }

                    // Rename card
                    card_frame(&palette, Margin::same(14)).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        let name_lbl = ui.label(RichText::new("Layer name").strong());
                        ui.add_space(4.0);
                        let changed = self.rename_layer_input.trim() != layer.name;
                        let field_w = (ui.available_width() - 96.0).max(140.0);
                        ui.horizontal_wrapped(|ui| {
                            let name_resp = ui
                                .add_enabled(
                                    !locked,
                                    egui::TextEdit::singleline(&mut self.rename_layer_input)
                                        .hint_text("Layer name")
                                        .desired_width(field_w),
                                )
                                .labelled_by(name_lbl.id);
                            if !locked
                                && changed
                                && name_resp.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            {
                                submit_rename = true;
                            }
                            if ui
                                .add_enabled(!locked && changed, egui::Button::new("Rename"))
                                .clicked()
                            {
                                submit_rename = true;
                            }
                        });
                    });

                    ui.add_space(10.0);

                    // Hold trigger chooser card
                    card_frame(&palette, Margin::same(14)).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Hold trigger key").strong());
                            if layer.hold.is_empty() {
                                draw_pill(
                                    ui,
                                    "Needs trigger",
                                    palette.warn_bg,
                                    palette.warn_border,
                                    palette.warn_fg,
                                    Some("Choose a hold key below before applying."),
                                );
                            } else {
                                draw_pill(
                                    ui,
                                    &key_name(&layer.hold),
                                    palette.pill_bg,
                                    palette.pill_border,
                                    palette.pill_fg,
                                    Some(&format!(
                                        "Current trigger: {} ({})",
                                        key_name(&layer.hold),
                                        layer.hold
                                    )),
                                );
                                if ui
                                    .add_enabled(!locked, egui::Button::new("Clear trigger"))
                                    .clicked()
                                {
                                    clear_hold = true;
                                }
                            }
                        });

                        ui.label(
                            RichText::new(
                                "Holding this key activates the layer. Cannot overlap Normal remaps or other layer triggers.",
                            )
                            .small()
                            .color(palette.muted),
                        );
                        ui.add_space(6.0);

                        let search_lbl = ui.label("Filter hold keys");
                        ui.horizontal(|ui| {
                            paint_icon(ui, Icon::Search, 14.0, palette.muted);
                            let search_w = (ui.available_width() - 72.0).max(130.0);
                            ui.add_enabled(
                                !locked,
                                egui::TextEdit::singleline(&mut self.hold_search)
                                    .hint_text("Search keys...")
                                    .desired_width(search_w),
                            )
                            .labelled_by(search_lbl.id);
                            if ui
                                .add_enabled(!self.hold_search.is_empty(), egui::Button::new("Clear"))
                                .clicked()
                            {
                                self.hold_search.clear();
                            }
                        });

                        ui.add_space(6.0);

                        let q = self.hold_search.trim().to_ascii_lowercase();
                        let mut any_match = false;
                        ScrollArea::vertical()
                            .id_salt("layer_hold_picker_scroll")
                            .max_height(list_max_h)
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                for choice in &self.hold_choices {
                                    if !q.is_empty()
                                        && !choice.name.to_ascii_lowercase().contains(&q)
                                        && !choice.code.contains(&q)
                                    {
                                        continue;
                                    }
                                    any_match = true;
                                    let conflict =
                                        self.hold_conflict_reason(layer_idx, &choice.code);
                                    let is_cur = layer.hold == choice.code;
                                    let display_text = if let Some(reason) = &conflict {
                                        format!("{} — {reason}", choice.name)
                                    } else {
                                        choice.name.clone()
                                    };
                                    let tooltip = if let Some(reason) = &conflict {
                                        format!(
                                            "{} ({}) — {reason}",
                                            choice.name, choice.code
                                        )
                                    } else {
                                        format!("{} ({})", choice.name, choice.code)
                                    };
                                    let enabled = !locked && conflict.is_none();
                                    let btn = ui
                                        .add_enabled(
                                            enabled,
                                            egui::Button::selectable(is_cur, display_text),
                                        )
                                        .on_hover_text(&tooltip)
                                        .on_disabled_hover_text(&tooltip);
                                    if enabled && btn.clicked() {
                                        chosen_hold = Some(choice.code.clone());
                                    }
                                }
                                if !any_match {
                                    ui.label(
                                        RichText::new("No matching hold keys.")
                                            .small()
                                            .color(palette.muted),
                                    );
                                }
                            });
                    });
                });

            ui.add_space(10.0);
            egui::Sides::new().show(
                ui,
                |ui| {
                    let del_btn = ui.add_enabled(
                        !locked,
                        egui::Button::new(
                            RichText::new("Delete layer").color(ui.visuals().error_fg_color),
                        ),
                    );
                    if del_btn.clicked() {
                        delete_this_layer = true;
                    }
                },
                |ui| {
                    if ui.add(primary_button(ui, "Done")).clicked() {
                        close_modal = true;
                    }
                },
            );
        });

        if response.should_close() {
            close_modal = true;
        }

        if delete_this_layer {
            self.delete_layer(layer_idx);
            self.layer_view.settings_modal_open = false;
            self.layer_view.settings_modal_error = None;
            self.layer_view.editing_layer_id = None;
            return;
        }

        if submit_rename {
            let name = self.rename_layer_input.clone();
            self.rename_layer(layer_idx, &name);
            if self.status_is_error {
                self.layer_view.settings_modal_error = Some(self.status_message.clone());
            } else {
                self.layer_view.settings_modal_error = None;
                self.rename_layer_for_id = Some(layer.id.clone());
                self.rename_layer_input = name.trim().to_string();
            }
        }

        if clear_hold {
            self.set_layer_hold(layer_idx, "");
            self.layer_view.settings_modal_error = if self.status_is_error {
                Some(self.status_message.clone())
            } else {
                None
            };
        } else if let Some(hold_key) = chosen_hold {
            self.set_layer_hold(layer_idx, &hold_key);
            self.layer_view.settings_modal_error = if self.status_is_error {
                Some(self.status_message.clone())
            } else {
                None
            };
        }

        if close_modal {
            self.layer_view.settings_modal_open = false;
            self.layer_view.settings_modal_error = None;
        }
    }
}

fn card_frame(palette: &LayerPalette, inner_margin: Margin) -> egui::Frame {
    egui::Frame::new()
        .fill(palette.card_bg)
        .stroke(Stroke::new(1.0, palette.card_border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(inner_margin)
}

fn paint_hairline(ui: &mut Ui, color: Color32) {
    let width = ui.available_width().max(1.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0, color),
    );
}

fn paint_icon(ui: &mut Ui, icon: Icon, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    draw(ui.painter(), rect, icon, color);
}

fn action_icon_button(ui: &mut Ui, enabled: bool, icon: Icon, label: &str) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| icon_button(ui, icon, label))
        .inner
}

fn icon_badge(ui: &mut Ui, palette: &LayerPalette, icon: Icon, box_size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(box_size), Sense::hover());
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(7),
        palette.badge_bg,
        Stroke::new(1.0, palette.badge_border),
        StrokeKind::Inside,
    );
    let icon_rect = rect.shrink((box_size * 0.24).max(3.0));
    draw(painter, icon_rect, icon, palette.badge_fg);
}

fn draw_back_button(ui: &mut Ui, palette: &LayerPalette) -> egui::Response {
    let text_galley = ui.painter().layout_no_wrap(
        "Back".to_string(),
        egui::TextStyle::Button.resolve(ui.style()),
        ui.visuals().text_color(),
    );
    let icon_size = 14.0;
    let gap = 5.0;
    let pad_x = 10.0;
    let total_w = pad_x * 2.0 + icon_size + gap + text_galley.size().x;
    let total_h = ui.spacing().interact_size.y.clamp(32.0, 36.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, total_h), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Back"));
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&resp);
        if resp.hovered() || resp.is_pointer_button_down_on() {
            ui.painter().rect(
                rect,
                CornerRadius::same(9),
                visuals.weak_bg_fill,
                visuals.bg_stroke,
                StrokeKind::Inside,
            );
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(
                rect.expand(1.5),
                CornerRadius::same(10),
                Stroke::new(1.5, focus_ring_color(ui.visuals())),
                StrokeKind::Outside,
            );
        }
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.min.x + pad_x + icon_size * 0.5, rect.center().y),
            Vec2::splat(icon_size),
        );
        let fg = if resp.hovered() {
            visuals.text_color()
        } else {
            palette.muted
        };
        draw(ui.painter(), icon_rect, Icon::ArrowLeft, fg);
        ui.painter().galley(
            egui::pos2(
                rect.min.x + pad_x + icon_size + gap,
                rect.center().y - text_galley.size().y * 0.5,
            ),
            text_galley,
            fg,
        );
    }
    resp.on_hover_text("Back to Layers overview")
}

fn draw_pill(
    ui: &mut Ui,
    text: &str,
    fill: Color32,
    border: Color32,
    fg: Color32,
    tooltip: Option<&str>,
) {
    let resp = egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(10, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().color(fg));
        })
        .response;
    if let Some(tip) = tooltip {
        resp.on_hover_text(tip);
    }
}

fn draw_clickable_pill(
    ui: &mut Ui,
    text: &str,
    fill: Color32,
    border: Color32,
    fg: Color32,
    tooltip: &str,
) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).small().color(fg))
            .fill(fill)
            .stroke(Stroke::new(1.0, border))
            .corner_radius(CornerRadius::same(12)),
    )
    .on_hover_text(tooltip)
}
