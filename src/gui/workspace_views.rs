use super::{
    CanvasState, KeyCategory, KeylayersApp, Tab, effective_layout,
    icons::{self, Icon, icon_button},
    key_name, primary_button, show_keyboard_canvas,
};
use egui::{
    Align, Align2, CornerRadius, Frame, Layout, Margin, RichText, Role, ScrollArea, Sense, Stroke,
    StrokeKind, TextStyle, Ui, Vec2, WidgetInfo,
};
use omarchy_keylayers::valid_source;

fn tab(ui: &mut Ui, icon: Icon, label: &str, selected: bool) -> bool {
    let font = TextStyle::Button.resolve(ui.style());
    let text = ui
        .painter()
        .layout_no_wrap(label.into(), font, ui.visuals().text_color());
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(text.size().x + 46.0, 36.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    if selected || response.hovered() || response.has_focus() {
        ui.painter().rect(
            rect,
            CornerRadius::same(18),
            if selected {
                ui.visuals().window_fill
            } else {
                ui.visuals().faint_bg_color
            },
            if selected || response.has_focus() {
                Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color)
            } else {
                Stroke::NONE
            },
            StrokeKind::Inside,
        );
    }
    let color = if selected {
        ui.visuals().text_color()
    } else {
        ui.visuals().weak_text_color()
    };
    icons::draw(
        ui.painter(),
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 19.0, rect.center().y),
            Vec2::splat(17.0),
        ),
        icon,
        color,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 34.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        TextStyle::Button.resolve(ui.style()),
        color,
    );
    response.clicked()
}

pub(super) fn key_chip(ui: &mut Ui, text: &str) {
    Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(Stroke::new(
            1.0,
            ui.visuals().widgets.noninteractive.bg_stroke.color,
        ))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.label(text);
        });
}

impl KeylayersApp {
    pub(super) fn draw_shell_header(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        let mut next_tab = self.tab;
        let brand = |ui: &mut Ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
            icons::draw(
                ui.painter(),
                rect,
                Icon::Keyboard,
                ui.visuals().text_color(),
            );
            ui.label(RichText::new("Keyboard Studio").size(18.0).strong());
            if self.demo {
                ui.label(
                    RichText::new("Demo")
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            }
        };
        let mut nav = |ui: &mut Ui| {
            Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .corner_radius(24)
                .inner_margin(4)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 1.0;
                        for (value, icon, label) in [
                            (Tab::Keyboard, Icon::Keyboard, "Keyboard"),
                            (Tab::Layers, Icon::Layers, "Layers"),
                            (Tab::Devices, Icon::Devices, "Devices"),
                            (Tab::Test, Icon::Test, "Test"),
                        ] {
                            if tab(ui, icon, label, next_tab == value) {
                                next_tab = value;
                            }
                        }
                    });
                });
        };
        let mut review = false;
        let mut save = false;
        let mut undo = false;
        let mut theme = false;
        let mut help = false;
        let locked = self.is_locked();
        let dirty = self.dirty();
        let can_undo = !self.undo_stack.is_empty();
        let mut actions = |ui: &mut Ui| {
            let more = icon_button(ui, Icon::More, "More options");
            egui::Popup::menu(&more).show(|ui| {
                ui.set_min_width(190.0);
                if ui
                    .add_enabled(
                        !locked && dirty,
                        egui::Button::new("Save draft").shortcut_text("Ctrl+S"),
                    )
                    .clicked()
                {
                    save = true;
                    ui.close();
                }
                if ui
                    .add_enabled(
                        !locked && can_undo,
                        egui::Button::new("Undo").shortcut_text("Ctrl+Z"),
                    )
                    .clicked()
                {
                    undo = true;
                    ui.close();
                }
                ui.separator();
                if ui
                    .button(if ui.visuals().dark_mode {
                        "Light appearance"
                    } else {
                        "Dark appearance"
                    })
                    .on_hover_text(format!("Current appearance: {}", self.theme.label()))
                    .clicked()
                {
                    theme = true;
                    ui.close();
                }
                if ui.button("Help & recovery").clicked() {
                    help = true;
                    ui.close();
                }
            });
            if ui
                .add_enabled(!locked, primary_button(ui, "Review changes"))
                .clicked()
            {
                review = true;
            }
        };
        if width >= 1070.0 {
            egui::Sides::new().show(
                ui,
                |ui| {
                    brand(ui);
                    ui.add_space(20.0);
                    nav(ui);
                },
                |ui| actions(ui),
            );
        } else {
            egui::Sides::new().show(ui, |ui| brand(ui), |ui| actions(ui));
            ui.add_space(14.0);
            ui.horizontal_wrapped(|ui| {
                nav(ui);
            });
        }
        if next_tab != self.tab {
            self.tab = next_tab;
            self.tester_active = false;
            self.live_keys.clear();
            self.assignment_popup_open = false;
            if matches!(next_tab, Tab::Keyboard | Tab::Test) {
                self.active_layer = 0;
            }
        }
        if review {
            self.trigger_review(ui.ctx());
        }
        if save {
            self.trigger_save(ui.ctx(), false);
        }
        if undo {
            self.undo();
        }
        if theme {
            self.theme = self.theme.toggle();
            ui.ctx().set_theme(self.theme.to_egui());
        }
        if help {
            self.tab = Tab::Help;
            self.tester_active = false;
            self.live_keys.clear();
        }
    }

    pub(super) fn draw_shell_status(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            if let Some(task) = &self.active_task {
                ui.spinner();
                ui.label(task.kind.label());
            } else if self.status_is_error {
                ui.colored_label(ui.visuals().error_fg_color, &self.status_message);
            } else {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                icons::draw(
                    ui.painter(),
                    rect,
                    if self.dirty() {
                        Icon::Edit
                    } else {
                        Icon::Check
                    },
                    ui.visuals().weak_text_color(),
                );
                ui.weak(if self.dirty() {
                    "Unsaved draft"
                } else {
                    "Draft saved"
                });
                if self.demo {
                    ui.weak("Demo: system changes disabled.");
                }
            }
        });
    }

    fn device_picker(&mut self, ui: &mut Ui) {
        let devices = self.devices_view();
        let selected = self.selected_device();
        let mut choose = None;
        let response = egui::ComboBox::from_id_salt("workspace_device")
            .selected_text(
                selected
                    .as_ref()
                    .map(|d| d.name.as_str())
                    .unwrap_or("Choose keyboard"),
            )
            .width(260.0)
            .truncate()
            .show_ui(ui, |ui| {
                for device in &devices {
                    if ui
                        .selectable_label(
                            selected
                                .as_ref()
                                .is_some_and(|d| d.fingerprint == device.fingerprint),
                            &device.name,
                        )
                        .clicked()
                    {
                        choose = Some(device.clone());
                    }
                }
            })
            .response;
        response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, "Keyboard device"));
        if let Some(device) = choose {
            self.select_device(&device);
        }
    }

    pub(super) fn draw_keyboard_page(&mut self, ui: &mut Ui) {
        self.active_layer = 0;
        if ui.available_width() >= 820.0 {
            egui::Sides::new().show(
                ui,
                |ui| {
                    ui.vertical(|ui| {
                        ui.heading("Make it your keyboard");
                        ui.weak("Select a key to change what it sends.");
                    });
                },
                |ui| self.device_picker(ui),
            );
        } else {
            ui.heading("Make it your keyboard");
            ui.weak("Select a key to change what it sends.");
            ui.add_space(10.0);
            self.device_picker(ui);
        }
        ui.add_space(28.0);
        if self.selected_device_id.is_none() {
            ui.heading("Connect a keyboard");
            if ui.button("Open Devices").clicked() {
                self.tab = Tab::Devices;
            }
            return;
        }
        let device = self.selected_device();
        let (layout, _) = effective_layout(device.as_ref(), &self.preferences, self.demo);
        ScrollArea::vertical()
            .id_salt("keyboard_workspace_scroll")
            .show(ui, |ui| {
                if self.draw_keyboard_canvas_section(ui, layout) {
                    self.assignment_popup_open = true;
                }
                ui.add_space(28.0);
                let mappings = self
                    .current_assignment()
                    .map(|a| a.profile.mappings.clone())
                    .unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Key remaps").strong());
                    ui.weak(mappings.len().to_string());
                });
                ui.add_space(10.0);
                if mappings.is_empty() {
                    ui.weak("No remaps yet. Pick any key above.");
                }
                for (source, output) in &mappings {
                    ui.push_id(("remap_row", source), |ui| {
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            key_chip(ui, &key_name(source));
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                            icons::draw(
                                ui.painter(),
                                rect,
                                Icon::ArrowRight,
                                ui.visuals().weak_text_color(),
                            );
                            key_chip(ui, &key_name(output));
                            if icon_button(ui, Icon::Edit, &format!("Edit {}", key_name(source)))
                                .clicked()
                            {
                                self.selected_key = source.clone();
                                self.assignment_popup_open = true;
                            }
                            if ui
                                .add_enabled_ui(!self.is_locked(), |ui| {
                                    icon_button(
                                        ui,
                                        Icon::Trash,
                                        &format!("Restore {}", key_name(source)),
                                    )
                                })
                                .inner
                                .clicked()
                            {
                                self.selected_key = source.clone();
                                self.restore_selected_key();
                            }
                        });
                        ui.add_space(8.0);
                        ui.separator();
                    });
                }
            });
    }

    pub(super) fn draw_test_page(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                ui.heading("Test your keys");
                ui.weak("See the input this window receives.");
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button(if self.tester_active {
                        "Stop testing"
                    } else {
                        "Start testing"
                    })
                    .clicked()
                {
                    self.tester_active = !self.tester_active;
                    self.live_keys.clear();
                    self.last_tested_key = None;
                }
            });
        });
        ui.add_space(24.0);
        if self.tester_active {
            ui.horizontal_wrapped(|ui| {
                if self.live_keys.is_empty() {
                    ui.weak("Press any key. Escape stops the test.");
                }
                for key in &self.live_keys {
                    key_chip(ui, &key_name(key));
                }
            });
        } else {
            ui.weak("Start the test, then press a few keys.");
        }
        ui.add_space(20.0);
        let device = self.selected_device();
        let (layout, _) = effective_layout(device.as_ref(), &self.preferences, self.demo);
        ScrollArea::vertical().id_salt("test_workspace_scroll").show(ui, |ui| {
            show_keyboard_canvas(ui, CanvasState { layout, profile: None, active_layer: 0,
                selected_key: &mut self.selected_key, live_keys: &self.live_keys, tester_active: self.tester_active });
            ui.add_space(18.0);
            if let Some(key) = &self.last_tested_key { ui.label(format!("Last key: {}", key_name(key))); }
            ui.weak("Live input after system remapping. Draft edits are not simulated; input is not device-specific.");
            if self.tester_active && !self.tester_focused { ui.label("Focus this window to test keys."); }
        });
    }

    pub(super) fn draw_assignment_dialog(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let response = egui::Modal::new(egui::Id::unique("assign_key_popup")).show(&ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 80.0).clamp(260.0, 500.0));
            egui::Sides::new().show(
                ui,
                |ui| {
                    ui.heading("Remap key");
                },
                |ui| {
                    if icon_button(ui, Icon::Close, "Close key picker").clicked() {
                        self.assignment_popup_open = false;
                    }
                },
            );
            ui.add_space(12.0);
            ScrollArea::vertical()
                .id_salt("assignment_popup_scroll")
                .max_height((ctx.content_rect().height() - 180.0).max(160.0))
                .show(ui, |ui| self.draw_key_picker(ui));
        });
        if response.should_close() {
            self.assignment_popup_open = false;
        }
    }

    fn draw_key_picker(&mut self, ui: &mut Ui) {
        let mut source = self.selected_key.clone();
        ui.horizontal(|ui| {
            ui.weak("When I press");
            let response = egui::ComboBox::from_id_salt("source_key_picker")
                .selected_text(key_name(&source))
                .show_ui(ui, |ui| {
                    for choice in &self.all_outputs {
                        ui.selectable_value(&mut source, choice.code.clone(), &choice.name);
                    }
                })
                .response;
            response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, "Source key"));
        });
        if source != self.selected_key {
            self.selected_key = source;
        }
        if !valid_source(&self.selected_key) {
            ui.add_space(14.0);
            ui.label("This recovery key stays unchanged.");
            ui.weak("Escape, Enter and Backspace are reserved for emergency recovery.");
            return;
        }
        if let Some(layer) = self.current_assignment().and_then(|a| {
            a.profile
                .layers
                .iter()
                .find(|l| l.hold == self.selected_key)
        }) {
            ui.add_space(14.0);
            ui.label(format!("This key activates {}.", layer.name));
            ui.weak("Choose another trigger in Layers before remapping it.");
            return;
        }
        let current = self
            .current_assignment()
            .and_then(|assignment| {
                if self.active_layer == 0 {
                    assignment.profile.mappings.get(&self.selected_key)
                } else {
                    assignment
                        .profile
                        .layers
                        .get(self.active_layer - 1)
                        .and_then(|layer| layer.mappings.get(&self.selected_key))
                }
            })
            .cloned();
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.weak("Send");
            key_chip(
                ui,
                &current
                    .as_deref()
                    .map(key_name)
                    .unwrap_or_else(|| "Original key".into()),
            );
            if current.is_some() && icon_button(ui, Icon::Undo, "Restore original").clicked() {
                self.restore_selected_key();
            }
        });
        ui.add_space(18.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.output_search)
                .id_salt("key_output_search")
                .hint_text("Search keys or modifiers")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(8.0);
        let response = egui::ComboBox::from_id_salt("output_key_category")
            .selected_text(if self.output_category == KeyCategory::All {
                "All keys"
            } else {
                self.output_category.label()
            })
            .show_ui(ui, |ui| {
                for category in KeyCategory::ALL {
                    ui.selectable_value(&mut self.output_category, category, category.label());
                }
            })
            .response;
        response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, "Key category"));
        ui.add_space(10.0);
        let query = self.output_search.trim().to_ascii_lowercase();
        let choices: Vec<_> = self
            .all_outputs
            .iter()
            .filter(|choice| {
                (self.output_category == KeyCategory::All
                    || choice.category == self.output_category)
                    && (query.is_empty()
                        || choice.name.to_ascii_lowercase().contains(&query)
                        || choice.code.contains(&query))
            })
            .cloned()
            .collect();
        let mut chosen = None;
        let enabled = !self.is_locked() && self.selected_device_id.is_some();
        for choice in &choices {
            ui.push_id(&choice.code, |ui| {
                let response = ui.add_enabled(
                    enabled,
                    egui::Button::selectable(current.as_ref() == Some(&choice.code), &choice.name)
                        .min_size(egui::vec2(ui.available_width(), 36.0)),
                );
                if response.clicked() {
                    chosen = Some(choice.code.clone());
                }
                response.on_hover_text(if choice.is_modifier {
                    format!("Modifier: {}", choice.code)
                } else {
                    choice.code.clone()
                });
            });
        }
        if choices.is_empty() {
            ui.weak("No matching keys.");
        }
        if let Some(output) = chosen {
            self.assign_selected_key_output(&output);
            if !self.status_is_error {
                self.assignment_popup_open = false;
                self.output_search.clear();
            }
        }
    }
}
