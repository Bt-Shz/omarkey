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

const TABS: [(Tab, Icon, &str); 4] = [
    (Tab::Keyboard, Icon::Keyboard, "Keyboard"),
    (Tab::Layers, Icon::Layers, "Layers"),
    (Tab::Devices, Icon::Devices, "Devices"),
    (Tab::Test, Icon::Test, "Test"),
];

fn navigation_width(ui: &Ui) -> f32 {
    TABS.iter()
        .map(|(_, _, label)| {
            ui.painter()
                .layout_no_wrap(
                    (*label).into(),
                    TextStyle::Button.resolve(ui.style()),
                    ui.visuals().text_color(),
                )
                .size()
                .x
                + 46.0
        })
        .sum::<f32>()
        + 11.0
}

fn navigation(ui: &mut Ui, selected: Tab, reduced: bool) -> Option<Tab> {
    let mut next = None;
    Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .corner_radius(24)
        .inner_margin(4)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                let fill = ui.painter().add(egui::Shape::Noop);
                let outline = ui.painter().add(egui::Shape::Noop);
                let mut target = None;
                for (value, icon, label) in TABS {
                    let font = TextStyle::Button.resolve(ui.style());
                    let text =
                        ui.painter()
                            .layout_no_wrap(label.into(), font, ui.visuals().text_color());
                    let (rect, response) = ui
                        .allocate_exact_size(Vec2::new(text.size().x + 46.0, 36.0), Sense::click());
                    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
                    if value == selected {
                        target = Some(rect);
                    } else if response.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(18),
                            ui.visuals().widgets.hovered.weak_bg_fill,
                        );
                    }
                    if response.has_focus() {
                        ui.painter().rect_stroke(
                            rect,
                            CornerRadius::same(18),
                            Stroke::new(2.0, ui.visuals().selection.stroke.color),
                            StrokeKind::Inside,
                        );
                    }
                    let color = if value == selected {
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
                    if response.clicked() {
                        next = Some(value);
                    }
                }
                if let Some(target) = target {
                    let duration = if reduced { 0.0 } else { 0.16 };
                    let x = ui.ctx().animate_value_with_time(
                        ui.scope_id().with("tab_pill_x"),
                        target.left(),
                        duration,
                    );
                    let width = ui.ctx().animate_value_with_time(
                        ui.scope_id().with("tab_pill_width"),
                        target.width(),
                        duration,
                    );
                    let rect = egui::Rect::from_min_size(
                        egui::pos2(x, target.top()),
                        Vec2::new(width, target.height()),
                    );
                    ui.painter().set(
                        fill,
                        egui::Shape::rect_filled(
                            rect,
                            CornerRadius::same(18),
                            ui.visuals().window_fill,
                        ),
                    );
                    ui.painter().set(
                        outline,
                        egui::Shape::rect_stroke(
                            rect,
                            CornerRadius::same(18),
                            Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
                            StrokeKind::Inside,
                        ),
                    );
                }
            });
        });
    next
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
        let nav_width = navigation_width(ui);
        let action_width = ui
            .painter()
            .layout_no_wrap(
                "Review changes".into(),
                TextStyle::Button.resolve(ui.style()),
                ui.visuals().text_color(),
            )
            .size()
            .x
            + ui.spacing().button_padding.x * 2.0
            + 64.0;
        let single_row = ui.available_width() >= nav_width + action_width * 2.0 + 16.0;
        let (row, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
        let nav_rect = egui::Rect::from_center_size(row.center(), Vec2::new(nav_width, 44.0));
        let next_tab = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(nav_rect)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| navigation(ui, self.tab, self.reduce_motion),
            )
            .inner;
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
                if ui
                    .checkbox(&mut self.reduce_motion, "Reduce motion")
                    .changed()
                {
                    let duration = if self.reduce_motion { 0.0 } else { 0.16 };
                    ui.ctx()
                        .all_styles_mut(|style| style.animation_time = duration);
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

        if single_row {
            let action_rect = egui::Rect::from_min_max(
                egui::pos2(row.right() - action_width, row.top()),
                row.max,
            );
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(action_rect)
                    .layout(Layout::right_to_left(Align::Center)),
                |ui| actions(ui),
            );
        } else {
            ui.add_space(8.0);
            let (actions_rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::hover());
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(actions_rect)
                    .layout(Layout::right_to_left(Align::Center)),
                |ui| actions(ui),
            );
        }
        if let Some(next_tab) = next_tab.filter(|tab| *tab != self.tab) {
            self.tab = next_tab;
            self.tester_active = false;
            self.live_keys.clear();
            self.assignment_popup_open = false;
            if matches!(next_tab, Tab::Keyboard | Tab::Test) {
                self.active_layer = 0;
            }
            ui.ctx().request_repaint();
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

    pub(super) fn draw_keyboard_page(&mut self, ui: &mut Ui) {
        let available = ui.available_rect_before_wrap();
        let width = available.width().min(1120.0);
        let rect = egui::Rect::from_min_size(
            egui::pos2(available.center().x - width * 0.5, available.top()),
            Vec2::new(width, available.height()),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ScrollArea::vertical()
                .id_salt("keyboard_workspace_scroll")
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.heading("Make it your keyboard");
                        ui.weak("Select a key to change what it sends.");
                    });
                    ui.add_space(28.0);
                    if self.selected_device_id.is_none() {
                        ui.heading("Connect a keyboard");
                        if ui.button("Open Devices").clicked() {
                            self.tab = Tab::Devices;
                        }
                        return;
                    }
                    let device = self.selected_device();
                    let (layout, _) =
                        effective_layout(device.as_ref(), &self.preferences, self.demo);
                    let layers = self
                        .current_assignment()
                        .map(|a| a.profile.layers.clone())
                        .unwrap_or_default();
                    self.active_layer = self.active_layer.min(layers.len());
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let selected =
                                self.active_layer.checked_sub(1).and_then(|i| layers.get(i));
                            let response = egui::ComboBox::from_id_salt("keyboard_layer_selector")
                                .selected_text(
                                    selected.map_or("Normal keys", |layer| layer.name.as_str()),
                                )
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.active_layer, 0, "Normal keys");
                                    for (index, layer) in layers.iter().enumerate() {
                                        ui.selectable_value(
                                            &mut self.active_layer,
                                            index + 1,
                                            &layer.name,
                                        );
                                    }
                                })
                                .response;
                            response.widget_info(|| {
                                WidgetInfo::labeled(Role::ComboBox, true, "View layer")
                            });
                            ui.weak("View layer");
                        });
                    });
                    if let Some(layer) =
                        self.active_layer.checked_sub(1).and_then(|i| layers.get(i))
                    {
                        ui.horizontal_wrapped(|ui| {
                            ui.weak(format!("Editing {}", layer.name));
                            if !layer.hold.is_empty() {
                                key_chip(ui, &format!("Hold {}", key_name(&layer.hold)));
                            }
                            ui.weak("Other keys inherit Normal keys. Preview only until applied.");
                        });
                    }
                    ui.add_space(12.0);
                    if self.draw_keyboard_canvas_section(ui, layout) {
                        self.assignment_popup_open = true;
                    }
                    ui.add_space(28.0);
                    let mappings = self
                        .current_assignment()
                        .map(|a| {
                            self.active_layer
                                .checked_sub(1)
                                .and_then(|i| a.profile.layers.get(i))
                                .map_or_else(
                                    || a.profile.mappings.clone(),
                                    |layer| layer.mappings.clone(),
                                )
                        })
                        .unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(if self.active_layer == 0 {
                                "Key remaps"
                            } else {
                                "Layer overrides"
                            })
                            .text_style(TextStyle::Name("Section".into())),
                        );
                        ui.weak(mappings.len().to_string());
                    });
                    ui.add_space(10.0);
                    if mappings.is_empty() {
                        ui.weak(if self.active_layer == 0 {
                            "No remaps yet. Pick any key above."
                        } else {
                            "No overrides yet. Keys inherit Normal keys."
                        });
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
                                if icon_button(
                                    ui,
                                    Icon::Edit,
                                    &format!("Edit {}", key_name(source)),
                                )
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
        });
    }

    pub(super) fn draw_test_page(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("test_workspace_scroll").show(ui, |ui| {
        if ui.available_width() >= 680.0 {
            egui::Sides::new().show(
                ui,
                |ui| {
                    ui.vertical(|ui| {
                        ui.heading("Test your keys");
                        ui.weak("See the input this window receives.");
                    });
                },
                |ui| self.draw_test_toggle(ui),
            );
        } else {
            ui.heading("Test your keys");
            ui.weak("See the input this window receives.");
            ui.add_space(12.0);
            self.draw_test_toggle(ui);
        }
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
            show_keyboard_canvas(ui, CanvasState { layout, profile: None, active_layer: 0,
                selected_key: &mut self.selected_key, live_keys: &self.live_keys, tester_active: self.tester_active });
            ui.add_space(18.0);
            if let Some(key) = &self.last_tested_key { ui.label(format!("Last key: {}", key_name(key))); }
            ui.weak("Live input after system remapping. Draft edits are not simulated; input is not device-specific.");
            if self.tester_active && !self.tester_focused { ui.label("Focus this window to test keys."); }
        });
    }

    fn draw_test_toggle(&mut self, ui: &mut Ui) {
        let label = if self.tester_active {
            "Stop testing"
        } else {
            "Start testing"
        };
        let font = TextStyle::Button.resolve(ui.style());
        let width = ui
            .painter()
            .layout_no_wrap(label.into(), font.clone(), ui.visuals().text_color())
            .size()
            .x
            + 70.0;
        let button = if self.tester_active {
            egui::Button::new("")
        } else {
            primary_button(ui, "")
        };
        let response = ui.add(button.corner_radius(22).min_size(Vec2::new(width, 44.0)));
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
        let color = if self.tester_active {
            ui.visuals().text_color()
        } else {
            ui.visuals().selection.stroke.color
        };
        icons::draw(
            ui.painter(),
            egui::Rect::from_center_size(
                egui::pos2(response.rect.left() + 23.0, response.rect.center().y),
                Vec2::splat(18.0),
            ),
            if self.tester_active {
                Icon::Close
            } else {
                Icon::Test
            },
            color,
        );
        ui.painter().text(
            egui::pos2(response.rect.left() + 46.0, response.rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            color,
        );
        if response.clicked() {
            self.tester_active = !self.tester_active;
            self.live_keys.clear();
            self.last_tested_key = None;
        }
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
        let inherited = self.active_layer > 0 && current.is_none();
        let effective = current.clone().or_else(|| {
            inherited
                .then(|| {
                    self.current_assignment()
                        .and_then(|a| a.profile.mappings.get(&self.selected_key))
                        .cloned()
                })
                .flatten()
        });
        if let Some(layer) = self
            .active_layer
            .checked_sub(1)
            .and_then(|i| self.current_assignment()?.profile.layers.get(i))
        {
            ui.weak(format!("Layer: {}", layer.name));
        }
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.weak(if inherited {
                "Inherits Normal keys"
            } else {
                "Send"
            });
            key_chip(
                ui,
                &effective
                    .as_deref()
                    .map(key_name)
                    .unwrap_or_else(|| key_name(&self.selected_key)),
            );
            if current.is_some()
                && icon_button(
                    ui,
                    Icon::Undo,
                    if self.active_layer > 0 {
                        "Use Normal keys"
                    } else {
                        "Restore original"
                    },
                )
                .clicked()
            {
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
