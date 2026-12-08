use super::{
    Tab,
    icons::{Icon, draw as draw_icon, icon_button},
    keys::{LayoutSource, effective_layout},
    theme::{focus_ring_color, tokens},
};
use crate::{devices::Device, layouts::LayoutKind};
use eframe::egui;
use egui::{
    Align, Color32, CornerRadius, Margin, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind,
    Ui, WidgetInfo, collapsing_header::CollapsingState,
};
use omarchy_keylayers::valid_device;

const MAX_CONTENT_WIDTH: f32 = 880.0;
const COMPACT_ROW_THRESHOLD: f32 = 540.0;

#[derive(Default)]
struct DevicePageActions {
    select: Option<Device>,
    clear_draft: Option<String>,
    set_layout: Option<(String, LayoutKind)>,
    reset_layout: Option<String>,
    copy_text: Option<(String, &'static str)>,
}

struct DevicesPalette {
    card_fill: Color32,
    card_stroke: Stroke,
    active_card_stroke: Stroke,
    subtle_surface: Color32,
    subtle_stroke: Stroke,
    text_primary: Color32,
    text_secondary: Color32,
    accent: Color32,
    chip_connected_bg: Color32,
    chip_connected_fg: Color32,
    chip_warn_bg: Color32,
    chip_warn_fg: Color32,
    chip_active_bg: Color32,
    chip_active_fg: Color32,
    warn_banner_bg: Color32,
    warn_banner_stroke: Stroke,
    primary_hover_fill: Color32,
    primary_active_fill: Color32,
}

impl DevicesPalette {
    fn from_visuals(visuals: &egui::Visuals) -> Self {
        if visuals.dark_mode {
            Self {
                card_fill: tokens::DARK_SURFACE,
                card_stroke: Stroke::new(1.0, tokens::DARK_BORDER),
                active_card_stroke: Stroke::new(1.5, tokens::DARK_INK),
                subtle_surface: tokens::DARK_ELEVATED,
                subtle_stroke: Stroke::new(1.0, tokens::DARK_BORDER),
                text_primary: tokens::DARK_INK,
                text_secondary: tokens::DARK_MUTED,
                accent: tokens::DARK_INK,
                chip_connected_bg: Color32::from_rgb(23, 49, 38),
                chip_connected_fg: Color32::from_rgb(167, 227, 195),
                chip_warn_bg: Color32::from_rgb(56, 42, 20),
                chip_warn_fg: visuals.warn_fg_color,
                chip_active_bg: Color32::from_rgb(40, 47, 63),
                chip_active_fg: tokens::DARK_INK,
                warn_banner_bg: Color32::from_rgb(46, 36, 20),
                warn_banner_stroke: Stroke::new(1.0, Color32::from_rgb(112, 82, 32)),
                primary_hover_fill: Color32::WHITE,
                primary_active_fill: Color32::from_rgb(209, 215, 227),
            }
        } else {
            Self {
                card_fill: tokens::LIGHT_WHITE,
                card_stroke: Stroke::new(1.0, tokens::LIGHT_BORDER),
                active_card_stroke: Stroke::new(1.5, tokens::LIGHT_INK),
                subtle_surface: tokens::LIGHT_SURFACE,
                subtle_stroke: Stroke::new(1.0, tokens::LIGHT_BORDER),
                text_primary: tokens::LIGHT_INK,
                text_secondary: tokens::LIGHT_MUTED,
                accent: tokens::LIGHT_INK,
                chip_connected_bg: Color32::from_rgb(236, 247, 241),
                chip_connected_fg: tokens::RESERVED_GREEN_TEXT_LIGHT,
                chip_warn_bg: Color32::from_rgb(254, 243, 219),
                chip_warn_fg: visuals.warn_fg_color,
                chip_active_bg: tokens::LIGHT_SURFACE_HOVER,
                chip_active_fg: tokens::LIGHT_INK,
                warn_banner_bg: Color32::from_rgb(255, 250, 238),
                warn_banner_stroke: Stroke::new(1.0, Color32::from_rgb(240, 215, 160)),
                primary_hover_fill: Color32::from_rgb(36, 47, 74),
                primary_active_fill: Color32::from_rgb(16, 22, 36),
            }
        }
    }
}

impl super::KeylayersApp {
    /// Renders the Devices management page for attached keyboards, offline drafts,
    /// per-fingerprint diagram selection, and advanced explicit-ID draft creation.
    pub(super) fn draw_devices_page(&mut self, ui: &mut egui::Ui) {
        let locked = self.is_locked();
        let palette = DevicesPalette::from_visuals(ui.visuals());
        let list = self.devices_view();
        let mut actions = DevicePageActions::default();
        let mut refresh_clicked = false;

        ScrollArea::vertical()
            .id_salt("devices_page_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let outer_pad = if ui.available_width() >= 680.0 { 16 } else { 4 };
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(outer_pad, 8))
                    .show(ui, |ui| {
                        let col_w = ui.available_width().min(MAX_CONTENT_WIDTH);
                        ui.set_max_width(col_w);

                        refresh_clicked = self.draw_devices_header(ui, &palette);
                        ui.add_space(14.0);

                        if list.is_empty() {
                            draw_empty_devices_card(ui, &palette);
                            ui.add_space(12.0);
                        } else {
                            for d in &list {
                                self.draw_device_card(ui, d, locked, &palette, &mut actions);
                                ui.add_space(12.0);
                            }
                        }

                        ui.add_space(4.0);
                        self.draw_manual_device_section(ui, locked, &palette);
                    });
            });

        if refresh_clicked {
            self.trigger_device_scan(ui.ctx());
        }
        if let Some(d) = actions.select {
            self.select_device(&d);
            self.active_layer = 0;
            self.tab = Tab::Keyboard;
        }
        if let Some(id) = actions.clear_draft {
            self.remove_device_assignment(&id);
        }
        if let Some((fp, kind)) = actions.set_layout {
            self.set_layout_preference(ui.ctx(), &fp, kind);
        }
        if let Some(fp) = actions.reset_layout {
            self.clear_layout_preference(ui.ctx(), &fp);
        }
        if let Some((text, label)) = actions.copy_text {
            ui.ctx().copy_text(text);
            self.set_status(format!("Copied {label}."), false);
        }
    }

    fn draw_devices_header(&self, ui: &mut Ui, palette: &DevicesPalette) -> bool {
        let mut refresh_clicked = false;
        let can_refresh = !self.device_scan_in_flight && !self.demo;

        let draw_title = |ui: &mut Ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Devices")
                        .heading()
                        .color(palette.text_primary),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Choose the keyboard to use across Keyboard, Layers and Test.",
                        )
                        .color(palette.text_secondary),
                    )
                    .wrap(),
                );
            });
        };

        let mut draw_refresh = |ui: &mut Ui| {
            if self.device_scan_in_flight {
                ui.spinner();
                ui.label(
                    RichText::new("Scanning...")
                        .small()
                        .color(palette.text_secondary),
                );
            }
            let btn = ui
                .add_enabled_ui(can_refresh, |ui| {
                    icon_button(ui, Icon::Refresh, "Refresh devices")
                })
                .inner;
            if self.demo {
                btn.on_disabled_hover_text("Refresh disabled in demo mode.");
            } else if self.device_scan_in_flight {
                btn.on_disabled_hover_text("Scanning attached keyboards...");
            } else if btn.clicked() {
                refresh_clicked = true;
            }
        };

        if ui.available_width() >= 420.0 {
            egui::Sides::new().show(ui, draw_title, |ui| draw_refresh(ui));
        } else {
            draw_title(ui);
            ui.add_space(6.0);
            ui.horizontal(|ui| draw_refresh(ui));
        }

        refresh_clicked
    }

    fn draw_device_card(
        &self,
        ui: &mut Ui,
        device: &Device,
        locked: bool,
        palette: &DevicesPalette,
        actions: &mut DevicePageActions,
    ) {
        let is_active = self.selected_device_fingerprint.as_ref() == Some(&device.fingerprint);
        let same_id_count = self
            .connected_devices
            .iter()
            .filter(|other| other.id == device.id)
            .count();
        let assignment = self
            .config
            .assignments
            .iter()
            .find(|a| a.device == device.id);
        let (layout, layout_source) = effective_layout(Some(device), &self.preferences, self.demo);
        let has_saved_pref = self.preferences.contains_key(&device.fingerprint);

        let draft_summary = match assignment {
            Some(a) => {
                let remaps = a.profile.mappings.len();
                let layers = a.profile.layers.len();
                format!(
                    "{remaps} {} · {layers} {}",
                    if remaps == 1 { "remap" } else { "remaps" },
                    if layers == 1 { "layer" } else { "layers" },
                )
            }
            None => "No draft remaps".to_string(),
        };

        let card_stroke = if is_active {
            palette.active_card_stroke
        } else {
            palette.card_stroke
        };

        ui.push_id(&device.fingerprint, |ui| {
            egui::Frame::new()
                .fill(palette.card_fill)
                .stroke(card_stroke)
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(18, 16))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());

                    let compact = ui.available_width() < COMPACT_ROW_THRESHOLD;
                    if compact {
                        draw_device_identity(ui, device, is_active, &draft_summary, palette);
                        ui.add_space(10.0);
                        draw_device_actions(
                            ui,
                            device,
                            assignment.is_some(),
                            locked,
                            palette,
                            actions,
                        );
                    } else {
                        let actions_reserve = if assignment.is_some() { 200.0 } else { 158.0 };
                        let left_w = (ui.available_width() - actions_reserve).max(200.0);
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(left_w, 0.0),
                                egui::Layout::top_down(Align::Min),
                                |ui| {
                                    draw_device_identity(
                                        ui,
                                        device,
                                        is_active,
                                        &draft_summary,
                                        palette,
                                    );
                                },
                            );
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                draw_device_actions_rtl(
                                    ui,
                                    device,
                                    assignment.is_some(),
                                    locked,
                                    palette,
                                    actions,
                                );
                            });
                        });
                    }

                    if same_id_count > 1 {
                        ui.add_space(10.0);
                        egui::Frame::new()
                            .fill(palette.warn_banner_bg)
                            .stroke(palette.warn_banner_stroke)
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "{same_id_count} connected units share {} — remaps apply to all of them.",
                                            device.id
                                        ))
                                        .small()
                                        .color(palette.chip_warn_fg),
                                    )
                                    .wrap(),
                                );
                            });
                    }

                    ui.add_space(12.0);
                    draw_hairline(ui, palette.subtle_stroke);
                    ui.add_space(10.0);

                    draw_layout_selector(
                        ui,
                        device,
                        layout,
                        layout_source,
                        has_saved_pref,
                        palette,
                        actions,
                    );

                    ui.add_space(8.0);
                    draw_details_disclosure(ui, device, palette, actions);
                });
        });
    }

    fn draw_manual_device_section(&mut self, ui: &mut Ui, locked: bool, palette: &DevicesPalette) {
        egui::Frame::new()
            .fill(palette.card_fill)
            .stroke(palette.card_stroke)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(18, 14))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());

                let adv_id = ui.make_persistent_id("devices_advanced_add");
                let mut state = CollapsingState::load_with_default_open(ui.ctx(), adv_id, false);
                if draw_disclosure_header(
                    ui,
                    &mut state,
                    "Advanced: Add device by ID",
                    palette.text_secondary,
                ) {
                    state.toggle(ui);
                }

                state.show_body_unindented(ui, |ui| {
                    ui.add_space(8.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Enter vendor:product (046d:c52b) or vendor:product:hash to edit an offline draft.",
                            )
                            .small()
                            .color(palette.text_secondary),
                        )
                        .wrap(),
                    );
                    ui.add_space(8.0);

                    let mut submitted = false;
                    ui.horizontal_wrapped(|ui| {
                        let id_lbl =
                            ui.label(RichText::new("Device ID").color(palette.text_secondary));
                        let input_w = (ui.available_width() - 160.0).clamp(160.0, 260.0);
                        let edit_resp = ui
                            .add_enabled(
                                !locked,
                                egui::TextEdit::singleline(&mut self.manual_device_id)
                                    .id(ui.make_persistent_id("manual_device_id_input"))
                                    .hint_text("046d:c52b or 046d:c52b:deadbeef")
                                    .desired_width(input_w),
                            )
                            .labelled_by(id_lbl.id);

                        let add_btn = ui
                            .add_enabled_ui(!locked, |ui| {
                                icon_text_button(ui, Icon::Plus, "Add draft device", false, palette)
                            })
                            .inner;
                        if locked {
                            add_btn.clone().on_disabled_hover_text(
                                "Editor locked while an operation is pending.",
                            );
                        }

                        if !locked
                            && (add_btn.clicked()
                                || (edit_resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter))))
                        {
                            submitted = true;
                        }
                    });

                    if submitted {
                        let id = self.manual_device_id.trim().to_ascii_lowercase();
                        if !valid_device(&id) {
                            self.manual_device_error = Some(
                                "Use lowercase hex vendor:product or vendor:product:8-hex-hash."
                                    .into(),
                            );
                        } else {
                            self.manual_device_error = None;
                            self.checkpoint();
                            self.selected_device_id = Some(id.clone());
                            self.selected_device_fingerprint = Some(format!("disconnected:{id}"));
                            self.ensure_assignment();
                            self.manual_device_id.clear();
                            self.reconcile_selection();
                            self.set_status(format!("Added draft entry for {id}."), false);
                        }
                    }

                    if let Some(err) = &self.manual_device_error {
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(err)
                                    .small()
                                    .color(ui.visuals().error_fg_color),
                            )
                            .wrap(),
                        );
                    }
                });
            });
    }
}

fn draw_empty_devices_card(ui: &mut Ui, palette: &DevicesPalette) {
    egui::Frame::new()
        .fill(palette.card_fill)
        .stroke(palette.card_stroke)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(20, 22))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                draw_keyboard_badge(ui, false, palette);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("No keyboards found")
                            .strong()
                            .color(palette.text_primary),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Connect a keyboard and refresh, or add a device ID below.",
                            )
                            .small()
                            .color(palette.text_secondary),
                        )
                        .wrap(),
                    );
                });
            });
        });
}

fn draw_device_identity(
    ui: &mut Ui,
    device: &Device,
    is_active: bool,
    draft_summary: &str,
    palette: &DevicesPalette,
) {
    ui.horizontal_top(|ui| {
        draw_keyboard_badge(ui, is_active, palette);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(&device.name)
                        .size(15.5)
                        .strong()
                        .color(palette.text_primary),
                );
                if device.connected {
                    draw_chip(
                        ui,
                        "Connected",
                        palette.chip_connected_bg,
                        palette.chip_connected_fg,
                    );
                } else {
                    draw_chip(
                        ui,
                        "Disconnected",
                        palette.chip_warn_bg,
                        palette.chip_warn_fg,
                    )
                    .on_hover_text("Offline draft — editable until the keyboard reconnects.");
                }
                if is_active {
                    draw_chip(
                        ui,
                        "Selected",
                        palette.chip_active_bg,
                        palette.chip_active_fg,
                    );
                }
            });
            ui.add_space(2.0);
            ui.label(
                RichText::new(draft_summary)
                    .small()
                    .color(palette.text_secondary),
            );
        });
    });
}

fn draw_device_actions(
    ui: &mut Ui,
    device: &Device,
    has_draft: bool,
    locked: bool,
    palette: &DevicesPalette,
    actions: &mut DevicePageActions,
) {
    ui.horizontal(|ui| {
        if icon_text_button(ui, Icon::Check, "Select keyboard", true, palette).clicked() {
            actions.select = Some(device.clone());
        }
        if has_draft {
            draw_clear_draft_button(ui, device, locked, actions);
        }
    });
}

fn draw_device_actions_rtl(
    ui: &mut Ui,
    device: &Device,
    has_draft: bool,
    locked: bool,
    palette: &DevicesPalette,
    actions: &mut DevicePageActions,
) {
    if icon_text_button(ui, Icon::Check, "Select keyboard", true, palette).clicked() {
        actions.select = Some(device.clone());
    }
    if has_draft {
        draw_clear_draft_button(ui, device, locked, actions);
    }
}

fn draw_clear_draft_button(
    ui: &mut Ui,
    device: &Device,
    locked: bool,
    actions: &mut DevicePageActions,
) {
    let trash_btn = ui
        .add_enabled_ui(!locked, |ui| {
            icon_button(ui, Icon::Trash, "Clear draft remaps (Ctrl+Z to undo)")
        })
        .inner;
    if locked {
        trash_btn.on_disabled_hover_text("Editor locked while an operation is pending.");
    } else if trash_btn.clicked() {
        actions.clear_draft = Some(device.id.clone());
    }
}

fn draw_layout_selector(
    ui: &mut Ui,
    device: &Device,
    layout: LayoutKind,
    layout_source: LayoutSource,
    has_saved_pref: bool,
    palette: &DevicesPalette,
    actions: &mut DevicePageActions,
) {
    ui.horizontal_wrapped(|ui| {
        let layout_lbl = ui.label(RichText::new("Layout").color(palette.text_secondary));
        let combo_w = (ui.available_width() - 120.0).clamp(150.0, 220.0);
        egui::ComboBox::from_id_salt(("dev_layout", &device.fingerprint))
            .width(combo_w)
            .selected_text(layout.label())
            .show_ui(ui, |ui| {
                for &kind in LayoutKind::all() {
                    if ui.selectable_label(kind == layout, kind.label()).clicked() {
                        actions.set_layout = Some((device.fingerprint.clone(), kind));
                    }
                }
            })
            .response
            .labelled_by(layout_lbl.id);

        if has_saved_pref {
            let reset_btn = ui
                .button(RichText::new("Use suggestion").small())
                .on_hover_text("Clear saved preference for this device fingerprint.");
            if reset_btn.clicked() {
                actions.reset_layout = Some(device.fingerprint.clone());
            }
        }
    });

    let note = match layout_source {
        LayoutSource::UserSelected => "Saved per device fingerprint · Diagram is approximate",
        LayoutSource::GenericSuggestion => {
            "Approximate capability suggestion · Saved per device fingerprint"
        }
        LayoutSource::DemoTemplate => "Demo diagram · Saved per device fingerprint",
    };
    ui.add_space(3.0);
    ui.add(egui::Label::new(RichText::new(note).small().color(palette.text_secondary)).wrap());
}

fn draw_details_disclosure(
    ui: &mut Ui,
    device: &Device,
    palette: &DevicesPalette,
    actions: &mut DevicePageActions,
) {
    let details_id = ui.make_persistent_id(("device_details", &device.fingerprint));
    let mut state = CollapsingState::load_with_default_open(ui.ctx(), details_id, false);
    if draw_disclosure_header(ui, &mut state, "Details", palette.text_secondary) {
        state.toggle(ui);
    }

    state.show_body_unindented(ui, |ui| {
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(palette.subtle_surface)
            .stroke(palette.subtle_stroke)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                draw_detail_row(
                    ui,
                    "Device ID",
                    &device.id,
                    Some(("Copy device ID", "device ID")),
                    palette,
                    actions,
                );
                ui.add_space(4.0);
                draw_detail_row(
                    ui,
                    "Attachment",
                    if device.phys.is_empty() {
                        "-"
                    } else {
                        &device.phys
                    },
                    None,
                    palette,
                    actions,
                );
                ui.add_space(4.0);
                draw_detail_row(
                    ui,
                    "Serial",
                    if device.uniq.is_empty() {
                        "-"
                    } else {
                        &device.uniq
                    },
                    None,
                    palette,
                    actions,
                );
                ui.add_space(4.0);
                draw_detail_row(
                    ui,
                    "Fingerprint",
                    &device.fingerprint,
                    Some(("Copy fingerprint", "fingerprint")),
                    palette,
                    actions,
                );
            });
    });
}

fn draw_detail_row(
    ui: &mut Ui,
    label: &str,
    value: &str,
    copy_meta: Option<(&'static str, &'static str)>,
    palette: &DevicesPalette,
    actions: &mut DevicePageActions,
) {
    ui.push_id(label, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(86.0, 0.0),
                egui::Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(RichText::new(label).small().color(palette.text_secondary));
                },
            );
            ui.add(
                egui::Label::new(
                    RichText::new(value)
                        .small()
                        .monospace()
                        .color(palette.text_primary),
                )
                .wrap()
                .selectable(true),
            );
            if let Some((tooltip, status_label)) = copy_meta
                && icon_button(ui, Icon::Copy, tooltip).clicked()
            {
                actions.copy_text = Some((value.to_string(), status_label));
            }
        });
    });
}

fn draw_disclosure_header(
    ui: &mut Ui,
    state: &mut CollapsingState,
    label: &str,
    fg: Color32,
) -> bool {
    let icon = if state.is_open() {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::TextStyle::Small.resolve(ui.style()),
        fg,
    );
    let icon_size = 14.0;
    let gap = 5.0;
    let desired = egui::vec2(
        icon_size + gap + galley.size().x + 8.0,
        galley.size().y.max(icon_size) + 6.0,
    );
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));

    if ui.is_rect_visible(rect) {
        let color = if response.hovered() {
            ui.visuals().text_color()
        } else {
            fg
        };
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect.expand(1.5),
                CornerRadius::same(6),
                Stroke::new(1.5, focus_ring_color(ui.visuals())),
                StrokeKind::Outside,
            );
        }
        let icon_rect = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 2.0, rect.center().y - icon_size * 0.5),
            egui::vec2(icon_size, icon_size),
        );
        draw_icon(ui.painter(), icon_rect, icon, color);
        let text_pos = egui::pos2(
            icon_rect.right() + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, color);
    }

    response.clicked()
}

fn draw_keyboard_badge(ui: &mut Ui, is_active: bool, palette: &DevicesPalette) {
    let (fill, stroke, icon_color) = if is_active {
        (
            palette.chip_active_bg,
            Stroke::new(1.0, palette.accent),
            palette.chip_active_fg,
        )
    } else {
        (
            palette.subtle_surface,
            palette.subtle_stroke,
            palette.text_secondary,
        )
    };
    egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), Sense::hover());
            if ui.is_rect_visible(rect) {
                draw_icon(ui.painter(), rect, Icon::Keyboard, icon_color);
            }
        });
}

fn draw_chip(ui: &mut Ui, label: &str, bg: Color32, fg: Color32) -> egui::Response {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(label).small().strong().color(fg))
                    .wrap_mode(egui::TextWrapMode::Extend),
            );
        })
        .response
}

fn draw_hairline(ui: &mut Ui, stroke: Stroke) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter()
            .line_segment([rect.left_center(), rect.right_center()], stroke);
    }
}

fn icon_text_button(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    primary: bool,
    palette: &DevicesPalette,
) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::TextStyle::Button.resolve(ui.style()),
        Color32::PLACEHOLDER,
    );
    let icon_size = 15.0;
    let gap = 7.0;
    let pad_x = 14.0;
    let pad_y = 6.0;
    let desired = egui::vec2(
        pad_x * 2.0 + icon_size + gap + galley.size().x,
        (galley.size().y.max(icon_size) + pad_y * 2.0).max(32.0),
    );
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));

    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        let corner = if primary {
            CornerRadius::same(18)
        } else {
            CornerRadius::same(9)
        };
        let (fill, stroke, fg) = if !ui.is_enabled() {
            (
                visuals.bg_fill,
                visuals.bg_stroke,
                ui.visuals().weak_text_color(),
            )
        } else if primary {
            let fill = if response.is_pointer_button_down_on() {
                palette.primary_active_fill
            } else if response.hovered() {
                palette.primary_hover_fill
            } else {
                ui.visuals().selection.bg_fill
            };
            (
                fill,
                Stroke::new(1.0, fill),
                ui.visuals().selection.stroke.color,
            )
        } else {
            let fill = if response.hovered() {
                visuals.bg_fill
            } else {
                palette.subtle_surface
            };
            (fill, visuals.bg_stroke, visuals.text_color())
        };

        ui.painter()
            .rect(rect, corner, fill, stroke, StrokeKind::Inside);
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect.expand(1.5),
                corner,
                Stroke::new(1.5, focus_ring_color(ui.visuals())),
                StrokeKind::Outside,
            );
        }

        let icon_rect = egui::Rect::from_min_size(
            egui::pos2(rect.left() + pad_x, rect.center().y - icon_size * 0.5),
            egui::vec2(icon_size, icon_size),
        );
        draw_icon(ui.painter(), icon_rect, icon, fg);
        let text_pos = egui::pos2(
            icon_rect.right() + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, fg);
    }

    response
}
