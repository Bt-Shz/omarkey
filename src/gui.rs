mod backend;
mod keyboard_canvas;
mod keys;
mod modals;
mod theme;
#[cfg(test)]
mod visual_tests;

use crate::{
    devices::{self, Device},
    layouts::LayoutKind,
    service::Preview,
    storage,
};
use backend::{ActiveTask, ActiveTaskKind, Backend, RealBackend, WorkerResult, spawn_worker};
use eframe::egui;
use egui::{Key, KeyboardShortcut, Modifiers, RichText, ScrollArea, Ui};
use keyboard_canvas::{CanvasState, show_keyboard_canvas};
use keys::{
    KeyCategory, KeyChoice, all_key_choices, effective_layout, egui_key_to_keyd, hold_key_choices,
    key_name,
};
use modals::{
    ModalAction, PendingPreview, ReviewModal, show_disable_confirm_modal, show_pending_modal,
    show_review_modal, show_unsaved_close_modal,
};
use omarchy_keylayers::{
    Assignment, Config, FORMAT_VERSION, Layer, Profile, presets, valid_device, valid_hold,
    valid_key, valid_source,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};
use theme::{AppTheme, install_theme_and_styles, primary_button};

const SAVE_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const UNDO_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);
const REDO_SHIFT_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(
    Modifiers {
        shift: true,
        command: true,
        ..Modifiers::NONE
    },
    Key::Z,
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Keyboard,
    Layers,
    Devices,
    Help,
}

/// Launches the native GUI editor.
///
/// Loading errors open a locked editor so desktop launches can explain the failure.
pub fn launch(demo: bool) -> Result<(), String> {
    let loaded = storage::load(demo).and_then(|config| {
        storage::load_preferences(demo).map(|preferences| (config, preferences))
    });
    let (config, preferences, startup_error) = match loaded {
        Ok((config, preferences)) => (config, preferences, None),
        Err(error) => (Config::default(), BTreeMap::new(), Some(error)),
    };
    let title = if demo {
        "Keyboard Studio (Demo)"
    } else {
        "Keyboard Studio"
    };
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_app_id("omarchy-keylayers")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([800.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        title,
        native_options,
        Box::new(move |cc| {
            let backend: Arc<dyn Backend> = Arc::new(RealBackend);
            let mut app = KeylayersApp::new(cc, config, preferences, demo, backend);
            app.startup_error = startup_error;
            if !demo && app.startup_error.is_none() {
                app.trigger_device_scan(&cc.egui_ctx);
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| format!("Failed to start GUI: {e}"))
}

pub struct KeylayersApp {
    backend: Arc<dyn Backend>,
    demo: bool,
    tab: Tab,
    theme: AppTheme,

    config: Config,
    saved_config: Config,
    preferences: BTreeMap<String, String>,
    undo_stack: Vec<Config>,
    redo_stack: Vec<Config>,

    connected_devices: Vec<Device>,
    selected_device_id: Option<String>,
    selected_device_fingerprint: Option<String>,
    /// 0 = Normal keys, 1.. = 1-based layer index
    active_layer: usize,
    selected_key: String,
    assignment_popup_open: bool,

    output_search: String,
    output_category: KeyCategory,
    all_outputs: Vec<KeyChoice>,
    hold_choices: Vec<KeyChoice>,

    // Layer tab state
    new_layer_name: String,
    new_layer_hold: String,
    rename_layer_input: String,
    rename_layer_for_id: Option<String>,
    hold_search: String,

    // Device tab state
    manual_device_id: String,
    manual_device_error: Option<String>,

    // Key tester state (post-remap logical input in focused window only)
    tester_active: bool,
    tester_focused: bool,
    live_keys: BTreeSet<String>,
    last_tested_key: Option<String>,

    // Async worker state
    worker_tx: Sender<WorkerResult>,
    worker_rx: Receiver<WorkerResult>,
    next_request_id: u64,
    active_task: Option<ActiveTask>,
    latest_device_scan_id: u64,
    latest_prefs_save_id: u64,
    prefs_save_in_flight: bool,
    prefs_save_pending: bool,
    last_device_scan_started: Instant,
    device_scan_in_flight: bool,
    latest_status_poll_id: u64,
    status_poll_in_flight: bool,

    // Modals & status
    startup_error: Option<String>,
    review_modal: Option<ReviewModal>,
    pending_preview: Option<PendingPreview>,
    confirm_close_open: bool,
    allow_close: bool,
    confirm_disable_open: bool,
    status_message: String,
    status_is_error: bool,
    last_title: String,
}

impl KeylayersApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: Config,
        preferences: BTreeMap<String, String>,
        demo: bool,
        backend: Arc<dyn Backend>,
    ) -> Self {
        install_theme_and_styles(&cc.egui_ctx);
        let theme = AppTheme::Dark;
        cc.egui_ctx.set_theme(theme.to_egui());

        let (worker_tx, worker_rx) = mpsc::channel();
        let connected_devices = if demo {
            devices::demo_devices()
        } else {
            Vec::new()
        };

        let mut app = Self {
            backend,
            demo,
            tab: Tab::Keyboard,
            theme,
            saved_config: config.clone(),
            config,
            preferences,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            connected_devices,
            selected_device_id: None,
            selected_device_fingerprint: None,
            active_layer: 0,
            selected_key: "capslock".into(),
            assignment_popup_open: false,
            output_search: String::new(),
            output_category: KeyCategory::All,
            all_outputs: all_key_choices(),
            hold_choices: hold_key_choices(),
            new_layer_name: String::new(),
            new_layer_hold: String::new(),
            rename_layer_input: String::new(),
            rename_layer_for_id: None,
            hold_search: String::new(),
            manual_device_id: String::new(),
            manual_device_error: None,
            tester_active: false,
            tester_focused: true,
            live_keys: BTreeSet::new(),
            last_tested_key: None,
            worker_tx,
            worker_rx,
            next_request_id: 1,
            active_task: None,
            latest_device_scan_id: 0,
            latest_prefs_save_id: 0,
            prefs_save_in_flight: false,
            prefs_save_pending: false,
            last_device_scan_started: Instant::now(),
            device_scan_in_flight: false,
            latest_status_poll_id: 0,
            status_poll_in_flight: false,
            startup_error: None,
            review_modal: None,
            pending_preview: None,
            confirm_close_open: false,
            allow_close: false,
            confirm_disable_open: false,
            status_message: if demo {
                "Demo sandbox ready. Edits stay isolated and cannot change system keyd settings."
                    .into()
            } else {
                "Select a key to edit its Normal mapping. Changes stay local drafts until applied."
                    .into()
            },
            status_is_error: false,
            last_title: String::new(),
        };
        app.reconcile_selection();
        app
    }

    #[cfg(test)]
    pub(crate) fn for_tests(
        cc: &eframe::CreationContext<'_>,
        config: Config,
        devices: Vec<Device>,
        preferences: BTreeMap<String, String>,
        demo: bool,
        backend: Arc<dyn Backend>,
    ) -> Self {
        let mut app = Self::new(cc, config, preferences, demo, backend);
        app.connected_devices = devices;
        app.reconcile_selection();
        app
    }

    fn dirty(&self) -> bool {
        self.config != self.saved_config
    }

    fn is_locked(&self) -> bool {
        self.startup_error.is_some() || self.active_task.is_some() || self.pending_preview.is_some()
    }

    fn set_status(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_message = msg.into();
        self.status_is_error = is_error;
    }

    fn next_id(&mut self) -> u64 {
        let id = self.next_request_id;
        self.next_request_id = self.next_request_id.saturating_add(1);
        id
    }

    fn devices_view(&self) -> Vec<Device> {
        let mut list = self.connected_devices.clone();
        for assignment in &self.config.assignments {
            if !list.iter().any(|d| d.id == assignment.device) {
                list.push(Device {
                    id: assignment.device.clone(),
                    name: format!("{} (disconnected)", assignment.profile.name),
                    fingerprint: format!("disconnected:{}", assignment.device),
                    connected: false,
                    keys: BTreeSet::new(),
                    phys: String::new(),
                    uniq: String::new(),
                });
            }
        }
        list
    }

    fn reconcile_selection(&mut self) {
        let list = self.devices_view();
        if list.is_empty() {
            self.selected_device_id = None;
            self.selected_device_fingerprint = None;
            self.active_layer = 0;
            return;
        }
        let found = self
            .selected_device_fingerprint
            .as_ref()
            .and_then(|fp| list.iter().find(|d| &d.fingerprint == fp))
            .or_else(|| {
                self.selected_device_id
                    .as_ref()
                    .and_then(|id| list.iter().find(|d| &d.id == id))
            })
            .unwrap_or(&list[0]);
        self.selected_device_id = Some(found.id.clone());
        self.selected_device_fingerprint = Some(found.fingerprint.clone());
        self.clamp_layer_selection();
    }

    fn selected_device(&self) -> Option<Device> {
        let list = self.devices_view();
        self.selected_device_fingerprint
            .as_ref()
            .and_then(|fp| list.iter().find(|d| &d.fingerprint == fp).cloned())
            .or_else(|| {
                self.selected_device_id
                    .as_ref()
                    .and_then(|id| list.iter().find(|d| &d.id == id).cloned())
            })
    }

    fn select_device(&mut self, device: &Device) {
        self.selected_device_id = Some(device.id.clone());
        self.selected_device_fingerprint = Some(device.fingerprint.clone());
        self.active_layer = 0;
        self.rename_layer_for_id = None;
        self.clamp_layer_selection();
    }

    fn current_assignment(&self) -> Option<&Assignment> {
        let id = self.selected_device_id.as_ref()?;
        self.config.assignments.iter().find(|a| &a.device == id)
    }

    fn current_assignment_mut(&mut self) -> Option<&mut Assignment> {
        let id = self.selected_device_id.as_ref()?.clone();
        self.config.assignments.iter_mut().find(|a| a.device == id)
    }

    fn ensure_assignment(&mut self) -> Option<&mut Assignment> {
        let id = self.selected_device_id.clone()?;
        if !self.config.assignments.iter().any(|a| a.device == id) {
            let name = self
                .selected_device()
                .map(|d| d.name)
                .unwrap_or_else(|| "My keyboard".into());
            self.config.assignments.push(Assignment {
                device: id.clone(),
                profile: Profile {
                    version: FORMAT_VERSION,
                    name,
                    mappings: BTreeMap::new(),
                    layers: Vec::new(),
                },
            });
        }
        self.config.assignments.iter_mut().find(|a| a.device == id)
    }

    fn prune_empty_assignment(&mut self, device_id: &str) {
        self.config.assignments.retain(|a| {
            a.device != device_id || !a.profile.mappings.is_empty() || !a.profile.layers.is_empty()
        });
    }

    fn clamp_layer_selection(&mut self) {
        let count = self
            .current_assignment()
            .map(|a| a.profile.layers.len())
            .unwrap_or(0);
        if self.active_layer > count {
            self.active_layer = count;
        }
    }

    fn checkpoint(&mut self) {
        self.undo_stack.push(self.config.clone());
        if self.undo_stack.len() > 100 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn undo(&mut self) {
        if self.is_locked() {
            return;
        }
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.config.clone());
            self.config = prev;
            self.reconcile_selection();
            self.set_status("Undid last draft change.", false);
        }
    }

    fn redo(&mut self) {
        if self.is_locked() {
            return;
        }
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.config.clone());
            self.config = next;
            self.reconcile_selection();
            self.set_status("Redid draft change.", false);
        }
    }

    fn assign_selected_key_output(&mut self, output: &str) {
        if self.is_locked() {
            return;
        }
        let source = self.selected_key.clone();
        if !valid_source(&source) {
            self.set_status(
                "Escape, Enter, and Backspace are reserved for emergency recovery.",
                true,
            );
            return;
        }
        if !valid_key(output) {
            self.set_status(format!("Unsupported output key: {output}"), true);
            return;
        }
        if let Some(a) = self.current_assignment()
            && let Some(layer) = a.profile.layers.iter().find(|l| l.hold == source)
        {
            self.set_status(
                format!(
                    "{} holds layer \"{}\". Change or clear its hold key in Layers before remapping it.",
                    key_name(&source),
                    layer.name
                ),
                true,
            );
            return;
        }
        let Some(device_id) = self.selected_device_id.clone() else {
            self.set_status("Select a keyboard first.", true);
            return;
        };

        let active_layer = self.active_layer;
        if active_layer == 0 {
            let current = self
                .current_assignment()
                .and_then(|a| a.profile.mappings.get(&source));
            if current.map(String::as_str) == Some(output) {
                return;
            }
            if let Some(a) = self.current_assignment()
                && a.profile.mappings.len() >= 256
                && !a.profile.mappings.contains_key(&source)
            {
                self.set_status("At most 256 normal remaps per device are supported.", true);
                return;
            }
            self.checkpoint();
            if let Some(a) = self.ensure_assignment() {
                a.profile
                    .mappings
                    .insert(source.clone(), output.to_string());
            }
            self.set_status(
                format!(
                    "Normal key: {} -> {} (draft)",
                    key_name(&source),
                    key_name(output)
                ),
                false,
            );
        } else {
            let layer_idx = active_layer - 1;
            let Some(layer) = self
                .current_assignment()
                .and_then(|a| a.profile.layers.get(layer_idx))
            else {
                return;
            };
            if layer.mappings.get(&source).map(String::as_str) == Some(output) {
                return;
            }
            if layer.mappings.len() >= 64 && !layer.mappings.contains_key(&source) {
                self.set_status("At most 64 mappings per layer are supported.", true);
                return;
            }
            let layer_name = layer.name.clone();
            self.checkpoint();
            if let Some(layer) = self
                .current_assignment_mut()
                .and_then(|a| a.profile.layers.get_mut(layer_idx))
            {
                layer.mappings.insert(source.clone(), output.to_string());
            }
            self.set_status(
                format!(
                    "Layer \"{}\": {} -> {} (draft)",
                    layer_name,
                    key_name(&source),
                    key_name(output)
                ),
                false,
            );
        }
        let _ = device_id;
    }

    fn restore_selected_key(&mut self) {
        if self.is_locked() {
            return;
        }
        let source = self.selected_key.clone();
        let Some(device_id) = self.selected_device_id.clone() else {
            return;
        };
        let active_layer = self.active_layer;
        if active_layer == 0 {
            let exists = self
                .current_assignment()
                .is_some_and(|a| a.profile.mappings.contains_key(&source));
            if !exists {
                return;
            }
            self.checkpoint();
            if let Some(a) = self.current_assignment_mut() {
                a.profile.mappings.remove(&source);
            }
            self.prune_empty_assignment(&device_id);
            self.reconcile_selection();
            self.set_status(
                format!("Restored {} to original behavior.", key_name(&source)),
                false,
            );
        } else {
            let layer_idx = active_layer - 1;
            let exists = self
                .current_assignment()
                .and_then(|a| a.profile.layers.get(layer_idx))
                .is_some_and(|l| l.mappings.contains_key(&source));
            if !exists {
                return;
            }
            self.checkpoint();
            if let Some(layer) = self
                .current_assignment_mut()
                .and_then(|a| a.profile.layers.get_mut(layer_idx))
            {
                layer.mappings.remove(&source);
            }
            self.set_status(
                format!(
                    "Removed layer override for {}; inherits Normal keys.",
                    key_name(&source)
                ),
                false,
            );
        }
    }

    fn hold_conflict_reason(&self, layer_idx: usize, hold_key: &str) -> Option<String> {
        if hold_key.is_empty() {
            return None;
        }
        if !valid_hold(hold_key) {
            return Some("Reserved recovery or unsupported key".into());
        }
        let a = self.current_assignment()?;
        if a.profile.mappings.contains_key(hold_key) {
            return Some("Remapped in Normal keys".into());
        }
        for (i, layer) in a.profile.layers.iter().enumerate() {
            if i != layer_idx && layer.hold == hold_key {
                return Some(format!("Used as hold key by \"{}\"", layer.name));
            }
            if layer.mappings.contains_key(hold_key) {
                return Some(format!("Remapped inside layer \"{}\"", layer.name));
            }
        }
        None
    }

    fn new_layer_hold_conflict(&self, hold_key: &str) -> Option<String> {
        if hold_key.is_empty() {
            return None;
        }
        if !valid_hold(hold_key) {
            return Some("Reserved recovery or unsupported key".into());
        }
        let a = self.current_assignment()?;
        if a.profile.mappings.contains_key(hold_key) {
            return Some("Remapped in Normal keys".into());
        }
        for layer in &a.profile.layers {
            if layer.hold == hold_key {
                return Some(format!("Used as hold key by \"{}\"", layer.name));
            }
            if layer.mappings.contains_key(hold_key) {
                return Some(format!("Remapped inside layer \"{}\"", layer.name));
            }
        }
        None
    }

    fn add_empty_layer(&mut self, name: String, hold: String) {
        if self.is_locked() {
            return;
        }
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() || trimmed.len() > 64 || trimmed.chars().any(char::is_control) {
            self.set_status(
                "Layer name must be 1-64 characters without control characters.",
                true,
            );
            return;
        }
        if let Some(reason) = self.new_layer_hold_conflict(&hold) {
            self.set_status(
                format!("Cannot use {} as hold key: {reason}", key_name(&hold)),
                true,
            );
            return;
        }
        if self.selected_device_id.is_none() {
            self.set_status("Select a keyboard first.", true);
            return;
        }
        if self
            .current_assignment()
            .is_some_and(|a| a.profile.layers.len() >= 8)
        {
            self.set_status("At most 8 optional layers per device are supported.", true);
            return;
        }
        self.checkpoint();
        if let Some(a) = self.ensure_assignment() {
            let id = next_layer_id(&a.profile.layers);
            a.profile.layers.push(Layer {
                id,
                name: trimmed.clone(),
                hold: hold.clone(),
                mappings: BTreeMap::new(),
            });
            self.active_layer = a.profile.layers.len();
        }
        self.new_layer_name.clear();
        self.new_layer_hold.clear();
        if hold.is_empty() {
            self.set_status(
                format!("Added layer \"{trimmed}\". Assign a hold key before applying."),
                false,
            );
        } else {
            self.set_status(
                format!("Added layer \"{trimmed}\" (Hold: {}).", key_name(&hold)),
                false,
            );
        }
    }

    fn add_preset_as_layer(&mut self, preset_idx: usize) {
        if self.is_locked() {
            return;
        }
        let Some(preset) = presets().get(preset_idx).cloned() else {
            return;
        };
        if let Some(hold) = self.current_assignment().and_then(|assignment| {
            assignment
                .profile
                .layers
                .iter()
                .find(|layer| preset.layers[0].mappings.contains_key(&layer.hold))
                .map(|layer| layer.hold.clone())
        }) {
            self.set_status(
                format!(
                    "Preset would remap an existing layer hold ({}). Change that hold key first.",
                    key_name(&hold)
                ),
                true,
            );
            return;
        }
        if self.selected_device_id.is_none() {
            self.set_status("Select a keyboard first.", true);
            return;
        }
        if self
            .current_assignment()
            .is_some_and(|a| a.profile.layers.len() >= 8)
        {
            self.set_status("At most 8 optional layers per device are supported.", true);
            return;
        }
        let mut layer = preset.layers.into_iter().next().unwrap_or(Layer {
            id: "nav".into(),
            name: preset.name.clone(),
            hold: String::new(),
            mappings: BTreeMap::new(),
        });
        layer.name = format!("{} navigation", preset.name);

        // Do not blindly force rightalt if it conflicts with existing remaps/layers;
        // if user chose a non-conflicting hold in new_layer_hold, prefer that, else check rightalt.
        if !self.new_layer_hold.is_empty()
            && self.new_layer_hold_conflict(&self.new_layer_hold).is_none()
            && !layer.mappings.contains_key(&self.new_layer_hold)
        {
            layer.hold = self.new_layer_hold.clone();
        } else if self.new_layer_hold_conflict(&layer.hold).is_some()
            || layer.mappings.contains_key(&layer.hold)
        {
            layer.hold.clear();
        }

        self.checkpoint();
        if let Some(a) = self.ensure_assignment() {
            layer.id = next_layer_id(&a.profile.layers);
            let hold_copy = layer.hold.clone();
            let name_copy = layer.name.clone();
            a.profile.layers.push(layer);
            self.active_layer = a.profile.layers.len();
            if hold_copy.is_empty() {
                self.set_status(
                    format!("Added preset layer \"{name_copy}\". Pick a safe hold key below."),
                    false,
                );
            } else {
                self.set_status(
                    format!(
                        "Added preset layer \"{name_copy}\" (Hold: {}). You can change its hold key anytime.",
                        key_name(&hold_copy)
                    ),
                    false,
                );
            }
        }
    }

    fn set_layer_hold(&mut self, layer_idx: usize, hold_key: &str) {
        if self.is_locked() {
            return;
        }
        if let Some(reason) = self.hold_conflict_reason(layer_idx, hold_key) {
            self.set_status(format!("Cannot assign hold key: {reason}"), true);
            return;
        }
        let current = self
            .current_assignment()
            .and_then(|a| a.profile.layers.get(layer_idx))
            .map(|l| l.hold.as_str());
        if current == Some(hold_key) {
            return;
        }
        self.checkpoint();
        if let Some(layer) = self
            .current_assignment_mut()
            .and_then(|a| a.profile.layers.get_mut(layer_idx))
        {
            layer.hold = hold_key.to_string();
            let msg = if hold_key.is_empty() {
                format!("Cleared hold key for \"{}\".", layer.name)
            } else {
                format!(
                    "Layer \"{}\" now activates while holding {}.",
                    layer.name,
                    key_name(hold_key)
                )
            };
            self.set_status(msg, false);
        }
    }

    fn rename_layer(&mut self, layer_idx: usize, new_name: &str) {
        if self.is_locked() {
            return;
        }
        let trimmed = new_name.trim();
        if trimmed.is_empty() || trimmed.len() > 64 || trimmed.chars().any(char::is_control) {
            self.set_status(
                "Layer name must be 1-64 characters without control characters.",
                true,
            );
            return;
        }
        let current = self
            .current_assignment()
            .and_then(|a| a.profile.layers.get(layer_idx))
            .map(|l| l.name.as_str());
        if current == Some(trimmed) {
            return;
        }
        self.checkpoint();
        if let Some(layer) = self
            .current_assignment_mut()
            .and_then(|a| a.profile.layers.get_mut(layer_idx))
        {
            layer.name = trimmed.to_string();
        }
        self.rename_layer_for_id = None;
        self.set_status(format!("Renamed layer to \"{trimmed}\"."), false);
    }

    fn delete_layer(&mut self, layer_idx: usize) {
        if self.is_locked() {
            return;
        }
        let Some(device_id) = self.selected_device_id.clone() else {
            return;
        };
        let Some(layer_name) = self
            .current_assignment()
            .and_then(|a| a.profile.layers.get(layer_idx))
            .map(|l| l.name.clone())
        else {
            return;
        };
        self.checkpoint();
        if let Some(a) = self.current_assignment_mut()
            && layer_idx < a.profile.layers.len()
        {
            a.profile.layers.remove(layer_idx);
        }
        self.prune_empty_assignment(&device_id);
        self.rename_layer_for_id = None;
        self.reconcile_selection();
        self.set_status(
            format!("Deleted layer \"{layer_name}\" (Ctrl+Z to undo)."),
            false,
        );
    }

    fn remove_layer_mapping(&mut self, layer_idx: usize, source: &str) {
        if self.is_locked() {
            return;
        }
        let exists = self
            .current_assignment()
            .and_then(|a| a.profile.layers.get(layer_idx))
            .is_some_and(|l| l.mappings.contains_key(source));
        if !exists {
            return;
        }
        self.checkpoint();
        if let Some(layer) = self
            .current_assignment_mut()
            .and_then(|a| a.profile.layers.get_mut(layer_idx))
        {
            layer.mappings.remove(source);
        }
        self.set_status(format!("Removed {} from layer.", key_name(source)), false);
    }

    fn remove_device_assignment(&mut self, device_id: &str) {
        if self.is_locked() {
            return;
        }
        if !self
            .config
            .assignments
            .iter()
            .any(|a| a.device == device_id)
        {
            return;
        }
        self.checkpoint();
        self.config.assignments.retain(|a| a.device != device_id);
        self.reconcile_selection();
        self.set_status(
            format!("Cleared draft remaps for {device_id} (Ctrl+Z to undo)."),
            false,
        );
    }

    fn set_layout_preference(
        &mut self,
        ctx: &egui::Context,
        fingerprint: &str,
        layout: LayoutKind,
    ) {
        self.preferences
            .insert(fingerprint.to_string(), layout.id().to_string());
        self.trigger_save_preferences(ctx);
        self.set_status(
            format!(
                "Saving diagram preference: {} (mappings unchanged).",
                layout.label()
            ),
            false,
        );
    }

    fn clear_layout_preference(&mut self, ctx: &egui::Context, fingerprint: &str) {
        if self.preferences.remove(fingerprint).is_some() {
            self.trigger_save_preferences(ctx);
            self.set_status(
                "Cleared saved diagram preference; using generic suggestion.",
                false,
            );
        }
    }

    // ---- Async worker triggers ----

    fn trigger_save(&mut self, ctx: &egui::Context, close_after: bool) {
        if self.is_locked() {
            return;
        }
        let req_id = self.next_id();
        self.active_task = Some(ActiveTask {
            id: req_id,
            kind: ActiveTaskKind::Save,
        });
        let cfg = self.config.clone();
        let demo = self.demo;
        spawn_worker(
            ctx.clone(),
            self.worker_tx.clone(),
            self.backend.clone(),
            move |b| WorkerResult::Save {
                request_id: req_id,
                result: b.save(&cfg, demo),
                saved_cfg: cfg,
                close_after,
            },
        );
    }

    fn trigger_save_preferences(&mut self, ctx: &egui::Context) {
        if self.prefs_save_in_flight {
            self.prefs_save_pending = true;
            return;
        }
        self.prefs_save_in_flight = true;
        let req_id = self.next_id();
        self.latest_prefs_save_id = req_id;
        let prefs = self.preferences.clone();
        let demo = self.demo;
        spawn_worker(
            ctx.clone(),
            self.worker_tx.clone(),
            self.backend.clone(),
            move |b| WorkerResult::SavePreferences {
                request_id: req_id,
                result: b.save_preferences(&prefs, demo),
            },
        );
    }

    pub fn trigger_device_scan(&mut self, ctx: &egui::Context) {
        if self.device_scan_in_flight {
            return;
        }
        let req_id = self.next_id();
        self.latest_device_scan_id = req_id;
        self.last_device_scan_started = Instant::now();
        self.device_scan_in_flight = true;
        let demo = self.demo;
        spawn_worker(
            ctx.clone(),
            self.worker_tx.clone(),
            self.backend.clone(),
            move |b| WorkerResult::DeviceScan {
                request_id: req_id,
                result: b.devices(demo),
            },
        );
    }

    fn trigger_review(&mut self, ctx: &egui::Context) {
        if self.is_locked() {
            return;
        }
        let req_id = self.next_id();
        self.active_task = Some(ActiveTask {
            id: req_id,
            kind: ActiveTaskKind::Review,
        });
        let cfg = self.config.clone();
        let demo = self.demo;
        spawn_worker(
            ctx.clone(),
            self.worker_tx.clone(),
            self.backend.clone(),
            move |b| WorkerResult::Review {
                request_id: req_id,
                result: b.review(&cfg, demo),
            },
        );
    }

    fn trigger_apply(&mut self, ctx: &egui::Context) {
        if self.demo || self.is_locked() {
            return;
        }
        let req_id = self.next_id();
        self.active_task = Some(ActiveTask {
            id: req_id,
            kind: ActiveTaskKind::Apply,
        });
        let cfg = self.config.clone();
        spawn_worker(
            ctx.clone(),
            self.worker_tx.clone(),
            self.backend.clone(),
            move |b| WorkerResult::Apply {
                request_id: req_id,
                result: b.apply(&cfg),
                applied_cfg: cfg,
            },
        );
    }

    fn trigger_confirm(&mut self, ctx: &egui::Context) {
        if self.active_task.is_some() || self.status_poll_in_flight {
            return;
        }
        let Some(token) = self.pending_preview.as_ref().map(|p| p.token.clone()) else {
            return;
        };
        let req_id = self.next_id();
        self.active_task = Some(ActiveTask {
            id: req_id,
            kind: ActiveTaskKind::Confirm,
        });
        spawn_worker(
            ctx.clone(),
            self.worker_tx.clone(),
            self.backend.clone(),
            move |b| WorkerResult::Confirm {
                request_id: req_id,
                result: b.confirm(&token),
                token,
            },
        );
    }

    fn trigger_revert(&mut self, ctx: &egui::Context) {
        if self.active_task.is_some() || self.status_poll_in_flight {
            return;
        }
        let Some(token) = self.pending_preview.as_ref().map(|p| p.token.clone()) else {
            return;
        };
        let req_id = self.next_id();
        self.active_task = Some(ActiveTask {
            id: req_id,
            kind: ActiveTaskKind::Revert,
        });
        spawn_worker(
            ctx.clone(),
            self.worker_tx.clone(),
            self.backend.clone(),
            move |b| WorkerResult::Revert {
                request_id: req_id,
                result: b.revert(&token),
                token,
            },
        );
    }

    fn trigger_status_poll(&mut self, ctx: &egui::Context) {
        if self.status_poll_in_flight || self.active_task.is_some() {
            return;
        }
        let Some(token) = self.pending_preview.as_ref().map(|p| p.token.clone()) else {
            return;
        };
        let req_id = self.next_id();
        self.latest_status_poll_id = req_id;
        self.status_poll_in_flight = true;
        spawn_worker(
            ctx.clone(),
            self.worker_tx.clone(),
            self.backend.clone(),
            move |b| WorkerResult::StatusPoll {
                request_id: req_id,
                result: b.status(&token),
                token,
            },
        );
    }

    fn trigger_disable(&mut self, ctx: &egui::Context) {
        if self.demo || self.is_locked() {
            return;
        }
        let req_id = self.next_id();
        self.active_task = Some(ActiveTask {
            id: req_id,
            kind: ActiveTaskKind::Disable,
        });
        spawn_worker(
            ctx.clone(),
            self.worker_tx.clone(),
            self.backend.clone(),
            move |b| WorkerResult::Disable {
                request_id: req_id,
                result: b.disable(),
            },
        );
    }

    fn drain_worker_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.worker_rx.try_recv() {
            match event {
                WorkerResult::Save {
                    request_id,
                    saved_cfg,
                    close_after,
                    result,
                } => {
                    if self.active_task.as_ref().is_none_or(|t| t.id != request_id) {
                        continue;
                    }
                    self.active_task = None;
                    match result {
                        Ok(()) => {
                            self.saved_config = saved_cfg;
                            self.set_status(
                                "Draft saved; active system mappings unchanged.",
                                false,
                            );
                            if close_after {
                                self.allow_close = true;
                                self.confirm_close_open = false;
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }
                        Err(err) => {
                            self.set_status(format!("Failed to save draft: {err}"), true);
                        }
                    }
                }
                WorkerResult::SavePreferences { request_id, result } => {
                    if request_id != self.latest_prefs_save_id {
                        continue;
                    }
                    self.prefs_save_in_flight = false;
                    if let Err(err) = result {
                        self.set_status(format!("Failed to save layout preference: {err}"), true);
                    }
                    if self.prefs_save_pending {
                        self.prefs_save_pending = false;
                        self.trigger_save_preferences(ctx);
                    }
                }
                WorkerResult::DeviceScan { request_id, result } => {
                    if request_id != self.latest_device_scan_id {
                        continue;
                    }
                    self.device_scan_in_flight = false;
                    match result {
                        Ok(list) => self.connected_devices = list,
                        Err(error) => {
                            self.connected_devices.clear();
                            self.set_status(format!("Cannot read attached keyboards: {error}. Retry Refresh devices."), true);
                        }
                    }
                    self.reconcile_selection();
                }
                WorkerResult::Review { request_id, result } => {
                    if self.active_task.as_ref().is_none_or(|t| t.id != request_id) {
                        continue;
                    }
                    self.active_task = None;
                    if result.is_err() {
                        self.set_status("Review found blockers before applying.", true);
                    }
                    self.review_modal = Some(ReviewModal { content: result });
                }
                WorkerResult::Apply {
                    request_id,
                    applied_cfg,
                    result,
                } => {
                    if self.active_task.as_ref().is_none_or(|t| t.id != request_id) {
                        continue;
                    }
                    self.active_task = None;
                    match result {
                        Ok(Preview {
                            token,
                            remaining,
                            state,
                        }) => {
                            self.saved_config = applied_cfg;
                            self.review_modal = None;
                            if state == "confirmed" {
                                self.pending_preview = None;
                                self.set_status(
                                    "Helper reports this transaction confirmed.",
                                    false,
                                );
                            } else {
                                self.pending_preview = Some(PendingPreview {
                                    token,
                                    remaining,
                                    state,
                                    last_error: None,
                                    last_polled: Instant::now(),
                                });
                                self.set_status(
                                    "45-second test active. Confirm to keep changes or revert.",
                                    false,
                                );
                            }
                        }
                        Err(err) => {
                            self.set_status(format!("Apply failed: {err}"), true);
                            self.review_modal = Some(ReviewModal { content: Err(err) });
                        }
                    }
                }
                WorkerResult::Confirm {
                    request_id,
                    token,
                    result,
                } => {
                    if self.active_task.as_ref().is_none_or(|t| t.id != request_id) {
                        continue;
                    }
                    self.active_task = None;
                    match result {
                        Ok(()) => {
                            if self
                                .pending_preview
                                .as_ref()
                                .is_some_and(|p| p.token == token)
                            {
                                self.pending_preview = None;
                            }
                            self.set_status("Changes confirmed and kept active.", false);
                        }
                        Err(err) => {
                            // Preserve token after errors so user can retry or revert
                            if let Some(p) = self.pending_preview.as_mut()
                                && p.token == token
                            {
                                p.last_error = Some(err.clone());
                            }
                            self.set_status(
                                format!("Confirm failed (token preserved): {err}"),
                                true,
                            );
                        }
                    }
                }
                WorkerResult::Revert {
                    request_id,
                    token,
                    result,
                } => {
                    if self.active_task.as_ref().is_none_or(|t| t.id != request_id) {
                        continue;
                    }
                    self.active_task = None;
                    match result {
                        Ok(()) => {
                            if self
                                .pending_preview
                                .as_ref()
                                .is_some_and(|p| p.token == token)
                            {
                                self.pending_preview = None;
                            }
                            self.set_status("Test reverted; previous mappings restored.", false);
                        }
                        Err(err) => {
                            // Preserve token after errors
                            if let Some(p) = self.pending_preview.as_mut()
                                && p.token == token
                            {
                                p.last_error = Some(err.clone());
                            }
                            self.set_status(
                                format!("Revert failed (token preserved): {err}"),
                                true,
                            );
                        }
                    }
                }
                WorkerResult::Disable { request_id, result } => {
                    if self.active_task.as_ref().is_none_or(|t| t.id != request_id) {
                        continue;
                    }
                    self.active_task = None;
                    self.confirm_disable_open = false;
                    match result {
                        Ok(()) => {
                            self.set_status("Tool-owned active mappings disabled.", false);
                        }
                        Err(err) => {
                            self.set_status(format!("Disable failed: {err}"), true);
                        }
                    }
                }
                WorkerResult::StatusPoll {
                    request_id,
                    token,
                    result,
                } => {
                    if request_id != self.latest_status_poll_id {
                        continue;
                    }
                    self.status_poll_in_flight = false;
                    let Some(pending) = self.pending_preview.as_mut() else {
                        continue;
                    };
                    if pending.token != token {
                        continue;
                    }
                    pending.last_polled = Instant::now();
                    match result {
                        Ok(preview) => {
                            if preview.state == "confirmed" {
                                self.pending_preview = None;
                                self.set_status("Helper reports transaction confirmed.", false);
                            } else if preview.state == "reverted" || preview.state == "rolled_back"
                            {
                                self.pending_preview = None;
                                self.set_status(
                                    "Helper reports test rolled back to previous mappings.",
                                    false,
                                );
                            } else {
                                pending.remaining = preview.remaining;
                                pending.state = preview.state;
                                pending.last_error = None;
                            }
                        }
                        Err(err) => {
                            pending.state = "unknown".into();
                            pending.remaining = None;
                            pending.last_error = Some(err);
                        }
                    }
                }
            }
        }
    }

    fn update_window_title(&mut self, ctx: &egui::Context) {
        let mut title = if self.demo {
            "Keyboard Studio (Demo)".to_string()
        } else {
            "Keyboard Studio".to_string()
        };
        if self.dirty() {
            title.push_str(" *");
        }
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    fn handle_global_shortcuts(&mut self, ctx: &egui::Context) {
        if self.tester_active
            || self.is_locked()
            || self.review_modal.is_some()
            || self.confirm_close_open
            || self.confirm_disable_open
        {
            return;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let save_hit = ctx.input_mut(|i| i.consume_shortcut(&SAVE_SHORTCUT));
        if save_hit {
            if self.dirty() {
                self.trigger_save(ctx, false);
            } else {
                self.set_status("Draft already saved.", false);
            }
            return;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&REDO_SHIFT_SHORTCUT))
            || ctx.input_mut(|i| i.consume_shortcut(&REDO_SHORTCUT))
        {
            self.redo();
            return;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&UNDO_SHORTCUT)) {
            self.undo();
        }
    }

    fn observe_key_tester(&mut self, ctx: &egui::Context) {
        if !self.tester_active {
            return;
        }
        if self.tab != Tab::Keyboard
            || self.review_modal.is_some()
            || self.pending_preview.is_some()
            || self.confirm_close_open
            || self.confirm_disable_open
            || self.assignment_popup_open
        {
            self.tester_active = false;
            self.live_keys.clear();
            return;
        }
        let (focused, events) = ctx.input(|i| (i.focused, i.events.clone()));
        // Tester input must not type into fields or activate a focused button.
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                !matches!(
                    event,
                    egui::Event::Key { .. }
                        | egui::Event::Text(_)
                        | egui::Event::Paste(_)
                        | egui::Event::Copy
                        | egui::Event::Cut
                        | egui::Event::Ime(_)
                )
            });
        });
        self.tester_focused = focused;
        if !focused {
            self.live_keys.clear();
            return;
        }
        let mut exit_tester = false;
        for ev in &events {
            if let egui::Event::Key {
                key,
                pressed,
                repeat,
                ..
            } = ev
            {
                if *pressed && *key == Key::Escape {
                    exit_tester = true;
                    break;
                }
                if let Some(code) = egui_key_to_keyd(*key) {
                    if *pressed {
                        self.live_keys.insert(code.to_string());
                        if !repeat {
                            self.last_tested_key = Some(code.to_string());
                        }
                    } else {
                        self.live_keys.remove(code);
                    }
                }
            }
        }
        if exit_tester {
            self.tester_active = false;
            self.live_keys.clear();
            self.set_status("Stopped key tester.", false);
        }
    }

    fn handle_close_request(&mut self, ctx: &egui::Context) {
        if self.allow_close {
            return;
        }
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested
            && (self.dirty()
                || self.pending_preview.is_some()
                || self.active_task.is_some()
                || self.status_poll_in_flight
                || self.prefs_save_in_flight)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_close_open = true;
        }
    }

    // ---- UI rendering ----

    fn draw_top_bar(&mut self, ui: &mut Ui) {
        let locked = self.is_locked();
        let demo = self.demo;
        let can_save = !locked && self.dirty();
        let can_undo = !locked && !self.undo_stack.is_empty();
        let wide_bar = ui.available_width() >= 1020.0;
        let tiny_bar = ui.available_width() < 720.0;
        let current_theme = if ui.visuals().dark_mode {
            AppTheme::Dark
        } else {
            AppTheme::Light
        };
        let layer_count = self
            .current_assignment()
            .map(|a| a.profile.layers.len())
            .unwrap_or(0);
        let layers_label = if layer_count > 0 {
            format!("Layers ({layer_count})")
        } else {
            "Layers".into()
        };

        let mut next_tab = self.tab;
        let mut clicked_review = false;
        let mut clicked_save = false;
        let mut clicked_undo = false;
        let mut clicked_theme = None;

        let draw_brand = |ui: &mut Ui| {
            ui.label(RichText::new("Keyboard Studio").heading().strong());
            if demo {
                ui.label(
                    RichText::new("[DEMO]")
                        .strong()
                        .color(ui.visuals().warn_fg_color),
                )
                .on_hover_text("Demo mode: isolated directory; system changes are disabled.");
            }
        };

        let mut draw_tabs = |ui: &mut Ui| {
            ui.selectable_value(&mut next_tab, Tab::Keyboard, "Keyboard");
            ui.selectable_value(&mut next_tab, Tab::Layers, layers_label.clone());
            ui.selectable_value(&mut next_tab, Tab::Devices, "Devices");
            ui.selectable_value(&mut next_tab, Tab::Help, "Help");
        };

        let mut draw_actions = |ui: &mut Ui| {
            let review_btn = ui.add_enabled(!locked, primary_button(ui, "Review & apply"));
            if locked {
                review_btn.on_disabled_hover_text(
                    "Wait for the active operation or confirmation to finish.",
                );
            } else if review_btn.clicked() {
                clicked_review = true;
            }

            let save_btn = ui.add_enabled(
                can_save,
                egui::Button::new("Save draft")
                    .shortcut_text(ui.ctx().format_shortcut(&SAVE_SHORTCUT)),
            );
            if can_save && save_btn.clicked() {
                clicked_save = true;
            } else if !can_save {
                let reason = if locked {
                    "Editor locked while an operation or test is pending."
                } else {
                    "No unsaved draft changes."
                };
                save_btn.on_disabled_hover_text(reason);
            }

            let undo_btn = ui.add_enabled(
                can_undo,
                egui::Button::new("Undo").shortcut_text(ui.ctx().format_shortcut(&UNDO_SHORTCUT)),
            );
            if can_undo && undo_btn.clicked() {
                clicked_undo = true;
            } else if !can_undo {
                undo_btn.on_disabled_hover_text("Nothing to undo.");
            }

            let next_theme = current_theme.toggle();
            if ui
                .button(format!("Theme: {}", current_theme.label()))
                .on_hover_text(format!("Switch to {} theme", next_theme.label()))
                .clicked()
            {
                clicked_theme = Some(next_theme);
            }
        };

        if tiny_bar {
            ui.horizontal_wrapped(draw_brand);
            ui.horizontal_wrapped(|ui| draw_tabs(ui));
            ui.horizontal_wrapped(|ui| draw_actions(ui));
        } else if wide_bar {
            egui::Sides::new().show(
                ui,
                |ui| {
                    draw_brand(ui);
                    ui.separator();
                    draw_tabs(ui);
                },
                |ui| {
                    draw_actions(ui);
                },
            );
        } else {
            egui::Sides::new().show(
                ui,
                |ui| {
                    draw_brand(ui);
                },
                |ui| {
                    draw_actions(ui);
                },
            );
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                draw_tabs(ui);
            });
        }

        self.tab = next_tab;
        if clicked_review {
            self.trigger_review(ui.ctx());
        }
        if clicked_save {
            self.trigger_save(ui.ctx(), false);
        }
        if clicked_undo {
            self.undo();
        }
        if let Some(theme) = clicked_theme {
            self.theme = theme;
            ui.ctx().set_theme(self.theme.to_egui());
        }
    }

    fn draw_bottom_bar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            if let Some(task) = &self.active_task {
                ui.spinner();
                ui.label(RichText::new(task.kind.label()).strong());
            } else if self.dirty() {
                ui.label(
                    RichText::new("Unsaved draft")
                        .strong()
                        .color(ui.visuals().warn_fg_color),
                );
            } else {
                ui.label(RichText::new("Draft saved").weak());
            }

            ui.separator();

            let msg_color = if self.status_is_error {
                ui.visuals().error_fg_color
            } else {
                ui.visuals().text_color()
            };
            ui.label(RichText::new(&self.status_message).color(msg_color));
        });
    }

    fn draw_keyboard_tab(&mut self, ui: &mut Ui) {
        let device = self.selected_device();
        let devices_list = self.devices_view();
        let (layout, layout_source) =
            effective_layout(device.as_ref(), &self.preferences, self.demo);

        // Context bar: Device picker, Layout selector, Layer target, Key tester
        ui.horizontal_wrapped(|ui| {
            let dev_lbl = ui.label("Device:");
            let selected_device_label = device
                .as_ref()
                .map(|d| format!("{} ({})", d.name, d.id))
                .unwrap_or_else(|| "No keyboard detected".into());
            egui::ComboBox::from_id_salt("kbd_device_picker")
                .selected_text(selected_device_label)
                .width(240.0)
                .show_ui(ui, |ui| {
                    for d in &devices_list {
                        let text = if d.connected {
                            format!("{} ({})", d.name, d.id)
                        } else {
                            format!("{} ({}) [disconnected]", d.name, d.id)
                        };
                        let is_sel = self.selected_device_fingerprint.as_ref() == Some(&d.fingerprint);
                        if ui.selectable_label(is_sel, text).clicked() {
                            self.select_device(d);
                        }
                    }
                })
                .response
                .labelled_by(dev_lbl.id);

            ui.separator();

            let dia_lbl = ui.label("Diagram:");
            let mut chosen_layout = None;
            egui::ComboBox::from_id_salt("kbd_layout_picker")
                .selected_text(layout.label())
                .show_ui(ui, |ui| {
                    for &kind in LayoutKind::all() {
                        if ui.selectable_label(kind == layout, kind.label()).clicked() {
                            chosen_layout = Some(kind);
                        }
                    }
                })
                .response
                .labelled_by(dia_lbl.id);
            if let (Some(kind), Some(d)) = (chosen_layout, device.as_ref()) {
                self.set_layout_preference(ui.ctx(), &d.fingerprint, kind);
            }
            ui.label(RichText::new(format!("({})", layout_source.label())).small().weak())
                .on_hover_text("Hardware capabilities cannot prove exact physical geometry; choose the matching diagram manually if needed.");

            ui.separator();

            let tester_label = if self.tester_active {
                "Stop key tester"
            } else {
                "Test logical input"
            };
            if ui.selectable_label(self.tester_active, tester_label).clicked() {
                self.tester_active = !self.tester_active;
                self.live_keys.clear();
                self.last_tested_key = None;
            }
        });

        // Target layer selector strip (editor view only — never activates live mappings)
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Editing:").strong());
            if ui
                .selectable_label(self.active_layer == 0, "Normal keys")
                .clicked()
            {
                self.active_layer = 0;
            }
            let layers_meta: Vec<(usize, String, String)> = self
                .current_assignment()
                .map(|a| {
                    a.profile
                        .layers
                        .iter()
                        .enumerate()
                        .map(|(i, l)| (i + 1, l.name.clone(), l.hold.clone()))
                        .collect()
                })
                .unwrap_or_default();
            for (idx, name, hold) in layers_meta {
                let chip = if hold.is_empty() {
                    format!("{name} (no hold key)")
                } else {
                    format!("{name} (Hold: {})", key_name(&hold))
                };
                if ui
                    .selectable_label(self.active_layer == idx, chip)
                    .clicked()
                {
                    self.active_layer = idx;
                }
            }
            if self.active_layer > 0 {
                ui.label(
                    RichText::new("Draft layer view only — unmapped keys inherit Normal keys")
                        .small()
                        .weak(),
                );
            }
        });

        // Optional Key Tester banner
        if self.tester_active {
            ui.add_space(4.0);
            ui.group(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Key tester active").strong());
                    ui.label(
                        RichText::new(
                            "Shows logical keys delivered to this focused window (post-remap). Does not detect physical keyboard identity or simulate unsaved drafts. Press Esc to stop.",
                        )
                        .small(),
                    );
                });
                if !self.tester_focused {
                    ui.label(
                        RichText::new("Window unfocused — click inside this window to observe keys.")
                            .color(ui.visuals().warn_fg_color),
                    );
                } else {
                    let held = if self.live_keys.is_empty() {
                        "none".to_string()
                    } else {
                        self.live_keys
                            .iter()
                            .map(|k| key_name(k))
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    let last = self
                        .last_tested_key
                        .as_deref()
                        .map(key_name)
                        .unwrap_or_else(|| "waiting for key press...".into());
                    ui.label(format!("Held: {held}   |   Last logical key: {last}"));
                }
            });
        }

        // Identical keyboard ID notice
        if let Some(d) = device.as_ref() {
            let same_id = self
                .connected_devices
                .iter()
                .filter(|other| other.id == d.id)
                .count();
            if same_id > 1 {
                ui.label(
                    RichText::new(format!(
                        "Note: {same_id} connected keyboards share ID {}. Remaps to this ID affect all matching keyboards.",
                        d.id
                    ))
                    .small()
                    .color(ui.visuals().warn_fg_color),
                );
            } else if !d.connected {
                ui.label(
                    RichText::new(
                        "Disconnected draft keyboard: edits remain editable, but reconnect or remove this assignment before applying.",
                    )
                    .small()
                    .color(ui.visuals().warn_fg_color),
                );
            }
        }

        ui.add_space(6.0);

        let avail_w = ui.available_width();
        let wide = avail_w >= 1020.0;

        if wide {
            let inspector_w = 328.0;
            let canvas_w = (avail_w - inspector_w - 16.0).max(400.0);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(canvas_w, ui.available_height()),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ScrollArea::vertical()
                            .id_salt("kbd_canvas_vscroll_wide")
                            .show(ui, |ui| {
                                self.draw_keyboard_canvas_section(ui, layout);
                            });
                    },
                );

                ui.separator();

                ui.allocate_ui_with_layout(
                    egui::vec2(inspector_w, ui.available_height()),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        self.draw_assignment_inspector(ui, true);
                    },
                );
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.label("Click a key to change what it sends.");
                if ui
                    .button(format!("Change {}", key_name(&self.selected_key)))
                    .clicked()
                {
                    self.assignment_popup_open = true;
                }
            });
            ScrollArea::vertical()
                .id_salt("kbd_narrow_stack_scroll")
                .show(ui, |ui| {
                    if self.draw_keyboard_canvas_section(ui, layout) && !self.tester_active {
                        self.assignment_popup_open = true;
                    }
                });
        }
    }

    fn draw_keyboard_canvas_section(&mut self, ui: &mut Ui, layout: LayoutKind) -> bool {
        let profile = self.selected_device_id.as_ref().and_then(|id| {
            self.config
                .assignments
                .iter()
                .find(|a| &a.device == id)
                .map(|a| &a.profile)
        });
        show_keyboard_canvas(
            ui,
            CanvasState {
                layout,
                profile,
                active_layer: self.active_layer,
                selected_key: &mut self.selected_key,
                live_keys: &self.live_keys,
                tester_active: self.tester_active,
            },
        )
    }

    fn draw_assignment_inspector(&mut self, ui: &mut Ui, independent_scroll: bool) {
        let locked = self.is_locked();
        let source = self.selected_key.clone();
        let protected = !valid_source(&source);

        let holding_layer = self.current_assignment().and_then(|a| {
            a.profile
                .layers
                .iter()
                .find(|l| l.hold == source)
                .map(|l| l.name.clone())
        });

        let active_layer_idx = self.active_layer;
        let current_mapping = if active_layer_idx == 0 {
            self.current_assignment()
                .and_then(|a| a.profile.mappings.get(&source).cloned())
        } else {
            self.current_assignment()
                .and_then(|a| a.profile.layers.get(active_layer_idx - 1))
                .and_then(|l| l.mappings.get(&source).cloned())
        };
        let inherited_normal = if active_layer_idx > 0 && current_mapping.is_none() {
            self.current_assignment()
                .and_then(|a| a.profile.mappings.get(&source).cloned())
        } else {
            None
        };

        ui.group(|ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(key_name(&source)).heading().strong());
                ui.label(RichText::new(format!("({source})")).monospace().weak());
            });

            if protected {
                ui.label(
                    RichText::new("Protected recovery key (Escape / Enter / Backspace)")
                        .color(ui.visuals().warn_fg_color)
                        .strong(),
                );
                ui.label(
                    "Reserved so keyd's emergency recovery sequence (Backspace + Escape + Enter) always works. Select another key to remap.",
                );
            } else if let Some(layer_name) = &holding_layer {
                ui.label(
                    RichText::new(format!("Holds layer \"{layer_name}\""))
                        .color(ui.visuals().hyperlink_color)
                        .strong(),
                );
                ui.label("While held, this key activates that layer instead of its ordinary key. Change its hold key in the Layers tab to remap it normally.");
            } else if let Some(out) = &current_mapping {
                ui.label(
                    RichText::new(format!("{} -> {}", key_name(&source), key_name(out)))
                        .strong(),
                );
                let scope_note = if active_layer_idx == 0 {
                    "Remapped in Normal keys (active whenever no overriding layer is held)."
                } else {
                    "Remapped inside this layer while its hold key is pressed."
                };
                ui.label(RichText::new(scope_note).small().weak());
            } else if let Some(norm) = &inherited_normal {
                ui.label(
                    RichText::new(format!(
                        "{} -> Inherits {} (from Normal keys)",
                        key_name(&source),
                        key_name(norm)
                    ))
                    .strong(),
                );
            } else {
                ui.label(format!(
                    "{} -> Original ({})",
                    key_name(&source),
                    key_name(&source)
                ));
            }

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let restore_label = if active_layer_idx == 0 {
                    "Restore original"
                } else {
                    "Inherit normal key"
                };
                let can_restore = !locked && !protected && current_mapping.is_some();
                let restore_btn = ui.add_enabled(can_restore, egui::Button::new(restore_label));
                if can_restore && restore_btn.clicked() {
                    self.restore_selected_key();
                } else if !can_restore {
                    restore_btn.on_disabled_hover_text("No override on this key in the current view.");
                }

                if active_layer_idx == 0
                    && !protected
                    && holding_layer.is_none()
                    && current_mapping.is_none()
                    && valid_hold(&source)
                    && ui
                        .add_enabled(!locked, egui::Button::new("Use as layer hold..."))
                        .clicked()
                {
                    self.new_layer_hold = source.clone();
                    self.tab = Tab::Layers;
                }
            });
        });

        ui.add_space(6.0);

        let can_edit_output =
            !locked && !protected && holding_layer.is_none() && self.selected_device_id.is_some();

        ui.label(RichText::new("Assign output key or modifier").strong());
        ui.horizontal(|ui| {
            ui.add_enabled(
                can_edit_output,
                egui::TextEdit::singleline(&mut self.output_search)
                    .hint_text("Search keys or modifiers...")
                    .desired_width(ui.available_width() - 62.0),
            );
            if ui
                .add_enabled(!self.output_search.is_empty(), egui::Button::new("Clear"))
                .clicked()
            {
                self.output_search.clear();
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            for cat in KeyCategory::ALL {
                if ui
                    .selectable_label(self.output_category == cat, cat.label())
                    .clicked()
                {
                    self.output_category = cat;
                }
            }
        });

        ui.add_space(4.0);

        let query = self.output_search.trim().to_ascii_lowercase();
        let filtered: Vec<KeyChoice> = self
            .all_outputs
            .iter()
            .filter(|c| {
                self.output_category == KeyCategory::All || c.category == self.output_category
            })
            .filter(|c| {
                query.is_empty()
                    || c.name.to_ascii_lowercase().contains(&query)
                    || c.code.contains(&query)
                    || (c.is_modifier && "modifier".contains(&query))
            })
            .cloned()
            .collect();

        let mut chosen_output: Option<String> = None;
        let mut list_ui = |ui: &mut Ui| {
            if filtered.is_empty() {
                ui.label(RichText::new("No matching keys.").weak());
                return;
            }
            for choice in &filtered {
                let is_current = current_mapping.as_deref() == Some(choice.code.as_str());
                let tag = if choice.is_modifier {
                    " [Modifier]"
                } else {
                    ""
                };
                let label = format!("{}{} ({})", choice.name, tag, choice.code);
                let btn =
                    ui.add_enabled(can_edit_output, egui::Button::selectable(is_current, label));
                if can_edit_output && btn.clicked() {
                    chosen_output = Some(choice.code.clone());
                }
            }
        };

        if independent_scroll {
            ScrollArea::vertical()
                .id_salt("inspector_output_scroll")
                .max_height(ui.available_height().max(180.0))
                .show(ui, |ui| list_ui(ui));
        } else {
            list_ui(ui);
        }

        if let Some(out) = chosen_output {
            self.assign_selected_key_output(&out);
        }
    }

    fn draw_layers_tab(&mut self, ui: &mut Ui) {
        let locked = self.is_locked();
        let Some(device) = self.selected_device() else {
            ui.label("No keyboard selected. Open the Devices tab to select or add one.");
            return;
        };

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("Optional layers for {}", device.name)).heading());
            ui.label(RichText::new(format!("({})", device.id)).monospace().weak());
        });
        ui.label(
            RichText::new(
                "Layers are optional. Holding a layer's trigger key activates its overrides and consumes that key's normal behavior while held.",
            )
            .weak(),
        );
        ui.add_space(6.0);

        // Add layer + optional presets card
        ui.group(|ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("New layer:").strong());
                ui.add_enabled(
                    !locked,
                    egui::TextEdit::singleline(&mut self.new_layer_name)
                        .hint_text("Layer name (e.g. Navigation)")
                        .desired_width(200.0),
                );

                let hold_lbl = ui.label("Hold key:");
                let hold_label = if self.new_layer_hold.is_empty() {
                    "(Pick later)".to_string()
                } else {
                    key_name(&self.new_layer_hold)
                };
                egui::ComboBox::from_id_salt("new_layer_hold_combo")
                    .selected_text(hold_label)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(self.new_layer_hold.is_empty(), "(Pick later)")
                            .clicked()
                        {
                            self.new_layer_hold.clear();
                        }
                        for c in &self.hold_choices {
                            if self.new_layer_hold_conflict(&c.code).is_none()
                                && ui
                                    .selectable_label(
                                        self.new_layer_hold == c.code,
                                        format!("{} ({})", c.name, c.code),
                                    )
                                    .clicked()
                            {
                                self.new_layer_hold = c.code.clone();
                            }
                        }
                    })
                    .response
                    .labelled_by(hold_lbl.id);

                if ui
                    .add_enabled(!locked, egui::Button::new("Add layer"))
                    .clicked()
                {
                    let name = self.new_layer_name.clone();
                    let hold = self.new_layer_hold.clone();
                    self.add_empty_layer(name, hold);
                }
            });

            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Add preset as optional layer:").strong());
                for (idx, preset) in presets().into_iter().enumerate() {
                    if ui
                        .add_enabled(
                            !locked,
                            egui::Button::new(format!("+ {} preset", preset.name)),
                        )
                        .clicked()
                    {
                        self.add_preset_as_layer(idx);
                    }
                }
            });
        });

        ui.add_space(8.0);

        let layers: Vec<Layer> = self
            .current_assignment()
            .map(|a| a.profile.layers.clone())
            .unwrap_or_default();

        if layers.is_empty() {
            ui.group(|ui| {
                ui.label(RichText::new("No optional layers on this keyboard yet.").strong());
                ui.label("Normal remaps work directly in the Keyboard tab without any layers. Add an empty layer or preset above if you want momentary hold-layer bindings.");
            });
            return;
        }

        let selected_layer_idx = self
            .active_layer
            .saturating_sub(1)
            .min(layers.len().saturating_sub(1));

        let avail_w = ui.available_width();
        let wide = avail_w >= 980.0;

        let mut select_layer_idx: Option<usize> = None;
        let mut delete_layer_idx: Option<usize> = None;

        if wide {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(300.0, ui.available_height()),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ScrollArea::vertical()
                            .id_salt("layers_list_scroll")
                            .show(ui, |ui| {
                                for (idx, layer) in layers.iter().enumerate() {
                                    ui.push_id(&layer.id, |ui| {
                                        let is_sel =
                                            idx == selected_layer_idx && self.active_layer > 0;
                                        ui.group(|ui| {
                                            ui.set_min_width(ui.available_width());
                                            if ui
                                                .selectable_label(
                                                    is_sel,
                                                    RichText::new(&layer.name).strong(),
                                                )
                                                .clicked()
                                            {
                                                select_layer_idx = Some(idx);
                                            }
                                            let hold_text = if layer.hold.is_empty() {
                                                RichText::new("Hold key: unassigned")
                                                    .color(ui.visuals().warn_fg_color)
                                            } else {
                                                RichText::new(format!(
                                                    "Hold: {}",
                                                    key_name(&layer.hold)
                                                ))
                                            };
                                            ui.label(hold_text);
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} mapping(s) · id: {}",
                                                    layer.mappings.len(),
                                                    layer.id
                                                ))
                                                .small()
                                                .weak(),
                                            );
                                            ui.horizontal(|ui| {
                                                if ui.button("Edit keys").clicked() {
                                                    self.active_layer = idx + 1;
                                                    self.tab = Tab::Keyboard;
                                                }
                                                if ui
                                                    .add_enabled(
                                                        !locked,
                                                        egui::Button::new("Delete layer"),
                                                    )
                                                    .clicked()
                                                {
                                                    delete_layer_idx = Some(idx);
                                                }
                                            });
                                        });
                                    });
                                }
                            });
                    },
                );

                ui.separator();

                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), ui.available_height()),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        self.draw_layer_detail(ui, selected_layer_idx, &layers[selected_layer_idx]);
                    },
                );
            });
        } else {
            ScrollArea::vertical()
                .id_salt("layers_narrow_scroll")
                .show(ui, |ui| {
                    for (idx, layer) in layers.iter().enumerate() {
                        ui.push_id(&layer.id, |ui| {
                            let is_sel = idx == selected_layer_idx && self.active_layer > 0;
                            ui.group(|ui| {
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .selectable_label(
                                            is_sel,
                                            RichText::new(&layer.name).strong(),
                                        )
                                        .clicked()
                                    {
                                        select_layer_idx = Some(idx);
                                    }
                                    if ui.button("Edit keys").clicked() {
                                        self.active_layer = idx + 1;
                                        self.tab = Tab::Keyboard;
                                    }
                                    if ui
                                        .add_enabled(!locked, egui::Button::new("Delete layer"))
                                        .clicked()
                                    {
                                        delete_layer_idx = Some(idx);
                                    }
                                });
                            });
                        });
                    }
                    ui.add_space(6.0);
                    self.draw_layer_detail(ui, selected_layer_idx, &layers[selected_layer_idx]);
                });
        }

        if let Some(idx) = select_layer_idx {
            self.active_layer = idx + 1;
        }
        if let Some(idx) = delete_layer_idx {
            self.delete_layer(idx);
        }
    }

    fn draw_layer_detail(&mut self, ui: &mut Ui, layer_idx: usize, layer: &Layer) {
        let locked = self.is_locked();
        if self.rename_layer_for_id.as_deref() != Some(layer.id.as_str()) {
            self.rename_layer_for_id = Some(layer.id.clone());
            self.rename_layer_input = layer.name.clone();
        }

        ScrollArea::vertical()
            .id_salt("layer_detail_scroll")
            .show(ui, |ui| {
                ui.group(|ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(RichText::new("Layer identity").strong());
                    ui.horizontal_wrapped(|ui| {
                        let name_lbl = ui.label("Name:");
                        ui.add_enabled(
                            !locked,
                            egui::TextEdit::singleline(&mut self.rename_layer_input)
                                .hint_text("Layer name")
                                .desired_width(220.0),
                        )
                        .labelled_by(name_lbl.id);
                        let changed = self.rename_layer_input.trim() != layer.name;
                        if ui
                            .add_enabled(!locked && changed, egui::Button::new("Rename"))
                            .clicked()
                        {
                            let name = self.rename_layer_input.clone();
                            self.rename_layer(layer_idx, &name);
                        }
                    });
                    ui.label(RichText::new(format!("Stable keyd section ID: [{}]", layer.id)).small().monospace().weak());
                });

                ui.add_space(6.0);

                ui.group(|ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Hold trigger key:").strong());
                        if layer.hold.is_empty() {
                            ui.label(
                                RichText::new("Not assigned (required before applying)")
                                    .color(ui.visuals().warn_fg_color),
                            );
                        } else {
                            ui.label(RichText::new(format!("{} ({})", key_name(&layer.hold), layer.hold)).strong());
                            if ui
                                .add_enabled(!locked, egui::Button::new("Clear hold key"))
                                .clicked()
                            {
                                self.set_layer_hold(layer_idx, "");
                            }
                        }
                    });
                    ui.label(
                        RichText::new(
                            "Any valid non-recovery key can hold this layer (not limited to Right Alt). Cannot overlap Normal remaps or other layer triggers.",
                        )
                        .small()
                        .weak(),
                    );

                    ui.horizontal(|ui| {
                        let hold_filter_lbl = ui.label("Filter hold keys:");
                        ui.add_enabled(
                            !locked,
                            egui::TextEdit::singleline(&mut self.hold_search)
                                .hint_text("Search hold trigger key...")
                                .desired_width(200.0),
                        )
                        .labelled_by(hold_filter_lbl.id);
                        if ui
                            .add_enabled(!self.hold_search.is_empty(), egui::Button::new("Clear"))
                            .clicked()
                        {
                            self.hold_search.clear();
                        }
                    });

                    let q = self.hold_search.trim().to_ascii_lowercase();
                    let mut chosen_hold: Option<String> = None;
                    ScrollArea::vertical()
                        .id_salt("layer_hold_picker_scroll")
                        .max_height(170.0)
                        .show(ui, |ui| {
                            for c in &self.hold_choices {
                                if !q.is_empty()
                                    && !c.name.to_ascii_lowercase().contains(&q)
                                    && !c.code.contains(&q)
                                {
                                    continue;
                                }
                                let conflict = self.hold_conflict_reason(layer_idx, &c.code);
                                let is_cur = layer.hold == c.code;
                                let text = if let Some(reason) = &conflict {
                                    format!("{} ({}) — {reason}", c.name, c.code)
                                } else {
                                    format!("{} ({})", c.name, c.code)
                                };
                                let enabled = !locked && conflict.is_none();
                                let btn = ui.add_enabled(enabled, egui::Button::selectable(is_cur, text));
                                if enabled && btn.clicked() {
                                    chosen_hold = Some(c.code.clone());
                                }
                            }
                        });
                    if let Some(h) = chosen_hold {
                        self.set_layer_hold(layer_idx, &h);
                    }
                });

                ui.add_space(6.0);

                ui.group(|ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Layer mappings ({})", layer.mappings.len())).strong());
                        if ui.button("Edit in Keyboard tab").clicked() {
                            self.active_layer = layer_idx + 1;
                            self.tab = Tab::Keyboard;
                        }
                    });
                    if layer.mappings.is_empty() {
                        ui.label(RichText::new("No overrides in this layer yet. Click \"Edit in Keyboard tab\" to assign keys.").weak());
                    } else {
                        let mut remove_src: Option<String> = None;
                        for (src, out) in &layer.mappings {
                            ui.horizontal(|ui| {
                                ui.label(format!("{} -> {}", key_name(src), key_name(out)));
                                ui.label(RichText::new(format!("({src} -> {out})")).small().monospace().weak());
                                if ui.add_enabled(!locked, egui::Button::new("Remove")).clicked() {
                                    remove_src = Some(src.clone());
                                }
                            });
                        }
                        if let Some(src) = remove_src {
                            self.remove_layer_mapping(layer_idx, &src);
                        }
                    }
                });
            });
    }

    fn draw_devices_tab(&mut self, ui: &mut Ui) {
        let locked = self.is_locked();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Keyboards & diagram preferences").heading());
            if ui
                .add_enabled(
                    !self.device_scan_in_flight && !self.demo,
                    egui::Button::new("Refresh devices"),
                )
                .clicked()
            {
                self.trigger_device_scan(ui.ctx());
            }
            if self.device_scan_in_flight {
                ui.spinner();
                ui.label("Scanning...");
            }
        });
        ui.label(
            RichText::new(
                "Layout suggestions are generic approximations based on advertised key capabilities, never certified physical geometry. Diagram preferences are saved per device fingerprint.",
            )
            .weak(),
        );
        ui.add_space(6.0);

        let list = self.devices_view();
        let mut action_select: Option<Device> = None;
        let mut action_clear_draft: Option<String> = None;
        let mut action_set_layout: Option<(String, LayoutKind)> = None;
        let mut action_reset_layout: Option<String> = None;

        ScrollArea::vertical()
            .id_salt("devices_tab_scroll")
            .show(ui, |ui| {
                if list.is_empty() {
                    ui.group(|ui| {
                        ui.label(RichText::new("No keyboards found yet.").strong());
                        ui.label("Connect a keyboard and click Refresh devices, or add a draft device ID below.");
                    });
                }

                for d in &list {
                    let is_active = self.selected_device_fingerprint.as_ref() == Some(&d.fingerprint);
                    let same_id_count = self
                        .connected_devices
                        .iter()
                        .filter(|other| other.id == d.id)
                        .count();
                    let assignment = self.config.assignments.iter().find(|a| a.device == d.id);
                    let (layout, layout_source) =
                        effective_layout(Some(d), &self.preferences, self.demo);

                    ui.push_id(&d.fingerprint, |ui| {
                        ui.group(|ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(&d.name).strong());
                                ui.label(RichText::new(&d.id).monospace());
                                if d.connected {
                                    ui.label(RichText::new("[Connected]").small());
                                } else {
                                    ui.label(
                                        RichText::new("[Disconnected — draft editable]")
                                            .small()
                                            .color(ui.visuals().warn_fg_color),
                                    );
                                }
                                if is_active {
                                    ui.label(
                                        RichText::new("[Active in editor]")
                                            .small()
                                            .color(ui.visuals().hyperlink_color),
                                    );
                                }
                            });

                            ui.label(
                                RichText::new(format!("Fingerprint: {}", d.fingerprint))
                                    .small()
                                    .monospace()
                                    .weak(),
                            );
                            if !d.phys.is_empty() || !d.uniq.is_empty() {
                                ui.label(
                                    RichText::new(format!(
                                        "Attachment: {}   Serial/Uniq: {}",
                                        if d.phys.is_empty() { "-" } else { &d.phys },
                                        if d.uniq.is_empty() { "-" } else { &d.uniq }
                                    ))
                                    .small()
                                    .weak(),
                                );
                            }

                            if same_id_count > 1 {
                                ui.label(
                                    RichText::new(format!(
                                        "Identical ID notice: {same_id_count} connected units share {}. Keyd selector {} affects all of them together.",
                                        d.id, d.id
                                    ))
                                    .small()
                                    .color(ui.visuals().warn_fg_color),
                                );
                            } else {
                                ui.label(
                                    RichText::new(format!(
                                        "Keyd selector {} applies to any identical keyboard sharing this ID.",
                                        d.id
                                    ))
                                    .small()
                                    .weak(),
                                );
                            }

                            ui.horizontal_wrapped(|ui| {
                                let dia_lbl = ui.label("Diagram:");
                                egui::ComboBox::from_id_salt(("dev_layout", &d.fingerprint))
                                    .selected_text(layout.label())
                                    .show_ui(ui, |ui| {
                                        for &kind in LayoutKind::all() {
                                            if ui.selectable_label(kind == layout, kind.label()).clicked() {
                                                action_set_layout = Some((d.fingerprint.clone(), kind));
                                            }
                                        }
                                    })
                                    .response
                                    .labelled_by(dia_lbl.id);
                                ui.label(RichText::new(layout_source.label()).small().weak());
                                if self.preferences.contains_key(&d.fingerprint)
                                    && ui.button("Use suggestion").clicked()
                                {
                                    action_reset_layout = Some(d.fingerprint.clone());
                                }
                            });

                            ui.horizontal_wrapped(|ui| {
                                if let Some(a) = assignment {
                                    ui.label(format!(
                                        "Draft: {} normal remap(s), {} optional layer(s)",
                                        a.profile.mappings.len(),
                                        a.profile.layers.len()
                                    ));
                                } else {
                                    ui.label(RichText::new("Draft: unchanged (no remaps)").weak());
                                }

                                if ui.button("Edit keyboard").clicked() {
                                    action_select = Some(d.clone());
                                }
                                if assignment.is_some()
                                    && ui
                                        .add_enabled(!locked, egui::Button::new("Clear device draft"))
                                        .clicked()
                                {
                                    action_clear_draft = Some(d.id.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(4.0);
                }

                ui.add_space(6.0);
                ui.collapsing("Add draft by explicit device ID (advanced)", |ui| {
                    ui.label("Enter a vendor:product (e.g. 046d:c52b) or vendor:product:hash ID to edit an offline draft.");
                    ui.horizontal(|ui| {
                        ui.add_enabled(
                            !locked,
                            egui::TextEdit::singleline(&mut self.manual_device_id)
                                .hint_text("046d:c52b or 046d:c52b:deadbeef")
                                .desired_width(240.0),
                        );
                        if ui.add_enabled(!locked, egui::Button::new("Add draft device")).clicked() {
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
                    });
                    if let Some(err) = &self.manual_device_error {
                        ui.label(RichText::new(err).color(ui.visuals().error_fg_color));
                    }
                });
            });

        if let Some(d) = action_select {
            self.select_device(&d);
            self.tab = Tab::Keyboard;
        }
        if let Some(id) = action_clear_draft {
            self.remove_device_assignment(&id);
        }
        if let Some((fp, kind)) = action_set_layout {
            self.set_layout_preference(ui.ctx(), &fp, kind);
        }
        if let Some(fp) = action_reset_layout {
            self.clear_layout_preference(ui.ctx(), &fp);
        }
    }

    fn draw_help_tab(&mut self, ui: &mut Ui) {
        let locked = self.is_locked();
        ScrollArea::vertical()
            .id_salt("help_tab_scroll")
            .show(ui, |ui| {
                ui.set_max_width(680.0);
                ui.heading("Help & Recovery");
                ui.add_space(6.0);

                ui.label(RichText::new("Workflow").strong());
                ui.label("1. Choose a keyboard and physical diagram in Keyboard or Devices.");
                ui.label("2. Stay on Normal keys for everyday remaps (such as Caps Lock -> Left Ctrl).");
                ui.label("3. Optionally add momentary hold layers in the Layers tab using any safe hold key.");
                ui.label("4. Save draft stores your local draft without changing your active keyboard.");
                ui.label("5. Review & apply runs diagnostics, shows exact keyd file changes, and starts a 45-second test.");

                ui.add_space(10.0);
                ui.label(RichText::new("Emergency Recovery").strong());
                ui.label("• Keyd panic sequence: press Backspace + Escape + Enter together to terminate keyd immediately.");
                ui.label("• Escape, Enter, and Backspace are reserved source keys and cannot be remapped or used as layer triggers.");
                ui.label("• During a 45-second test, an independent systemd rollback helper owns the deadline and restores previous mappings automatically if unconfirmed.");
                ui.label("• Terminal fallback command: omarchy-keylayers disable");

                ui.add_space(8.0);
                let disable_btn = ui.add_enabled(
                    !self.demo && !locked,
                    egui::Button::new("Disable active mappings..."),
                );
                if self.demo {
                    disable_btn.on_disabled_hover_text("Disabled in demo mode.");
                } else if disable_btn.clicked() {
                    self.confirm_disable_open = true;
                }

                ui.add_space(10.0);
                ui.label(RichText::new("Capabilities & Honest Scope").strong());
                ui.label("• Automatic diagram choices are generic approximations from Linux capability bits, never certified exact physical layouts.");
                ui.label("• Identical keyboards sharing a vendor:product ID receive the same keyd assignment.");
                ui.label("• Key tester observes logical key events delivered to this focused window after remapping; it does not read raw physical devices or simulate unsaved drafts.");

                ui.add_space(10.0);
                ui.label(RichText::new("Shortcuts").strong());
                ui.label("• Ctrl+S: Save draft");
                ui.label("• Ctrl+Z / Ctrl+Y: Undo / Redo draft edit");
                ui.label("• Esc: Close active dialog or stop Key tester");
            });
    }
}

impl eframe::App for KeylayersApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain_worker_events(&ctx);
        self.update_window_title(&ctx);
        self.handle_close_request(&ctx);
        self.observe_key_tester(&ctx);
        self.handle_global_shortcuts(&ctx);

        // Periodic background device refresh (non-blocking, live mode only)
        if !self.demo
            && !self.device_scan_in_flight
            && self.pending_preview.is_none()
            && self.last_device_scan_started.elapsed() >= Duration::from_secs(4)
        {
            self.trigger_device_scan(&ctx);
        }
        if !self.demo && self.startup_error.is_none() {
            ctx.request_repaint_after(Duration::from_secs(4));
        }

        // Privileged status checks are explicit: they can open authentication.
        if self.pending_preview.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        egui::Panel::top("top_nav_bar").show(ui, |ui| {
            self.draw_top_bar(ui);
        });

        egui::Panel::bottom("status_bar").show(ui, |ui| {
            self.draw_bottom_bar(ui);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(err) = &self.startup_error {
                ui.label(
                    RichText::new("Startup configuration error — editing disabled to protect saved drafts:")
                        .heading()
                        .color(ui.visuals().error_fg_color),
                );
                ui.add_space(6.0);
                ui.label(RichText::new(err).monospace());
                ui.label("Your saved files have been preserved. Repair config.toml or ui.toml, then reopen Keyboard Studio.");
                return;
            }

            match self.tab {
                Tab::Keyboard => self.draw_keyboard_tab(ui),
                Tab::Layers => self.draw_layers_tab(ui),
                Tab::Devices => self.draw_devices_tab(ui),
                Tab::Help => self.draw_help_tab(ui),
            }
        });

        // Modals (single active modal at a time)
        let busy =
            self.active_task.is_some() || self.status_poll_in_flight || self.prefs_save_in_flight;
        if self.confirm_close_open {
            match show_unsaved_close_modal(ui, self.dirty(), self.pending_preview.is_some(), busy) {
                ModalAction::SaveAndClose => self.trigger_save(&ctx, true),
                ModalAction::DiscardAndClose | ModalAction::ForceClosePending => {
                    self.allow_close = true;
                    self.confirm_close_open = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                ModalAction::CancelClosePrompt => {
                    self.confirm_close_open = false;
                }
                _ => {}
            }
        } else if let Some(pending) = self.pending_preview.clone() {
            match show_pending_modal(ui, &pending, busy) {
                ModalAction::KeepChanges => self.trigger_confirm(&ctx),
                ModalAction::RevertNow => self.trigger_revert(&ctx),
                ModalAction::RefreshStatus => self.trigger_status_poll(&ctx),
                ModalAction::DismissNonPending => {
                    self.pending_preview = None;
                    self.set_status(
                        "Returned to editor; independent rollback helper still owns any unfinished transaction.",
                        false,
                    );
                }
                _ => {}
            }
        } else if let Some(review) = self.review_modal.clone() {
            match show_review_modal(ui, &review, self.demo, busy) {
                ModalAction::CloseReview => self.review_modal = None,
                ModalAction::StartTest => self.trigger_apply(&ctx),
                _ => {}
            }
        } else if self.confirm_disable_open {
            match show_disable_confirm_modal(ui, busy) {
                ModalAction::ConfirmDisable => self.trigger_disable(&ctx),
                ModalAction::CancelDisable => self.confirm_disable_open = false,
                _ => {}
            }
        } else if self.assignment_popup_open {
            let response =
                egui::Modal::new(egui::Id::unique("assign_key_popup")).show(&ctx, |ui| {
                    ui.set_width((ctx.content_rect().width() - 48.0).clamp(260.0, 540.0));
                    if ui.button("Done").clicked() {
                        self.assignment_popup_open = false;
                    }
                    ScrollArea::vertical()
                        .id_salt("assignment_popup_scroll")
                        .max_height((ctx.content_rect().height() - 140.0).max(120.0))
                        .show(ui, |ui| self.draw_assignment_inspector(ui, false));
                });
            if response.should_close() {
                self.assignment_popup_open = false;
            }
        }
    }
}

fn next_layer_id(layers: &[Layer]) -> String {
    (1..)
        .map(|n| format!("layer{n}"))
        .find(|id| !layers.iter().any(|l| &l.id == id))
        .unwrap_or_else(|| "layer1".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};
    use std::sync::Mutex;

    struct MockBackend {
        saves: Mutex<Vec<(Config, bool)>>,
        prefs_saves: Mutex<Vec<(BTreeMap<String, String>, bool)>>,
        review_result: Mutex<Result<String, String>>,
        apply_result: Mutex<Result<Preview, String>>,
        confirm_result: Mutex<Result<(), String>>,
        revert_result: Mutex<Result<(), String>>,
        status_result: Mutex<Result<Preview, String>>,
    }

    impl MockBackend {
        fn new() -> Self {
            Self {
                saves: Mutex::new(Vec::new()),
                prefs_saves: Mutex::new(Vec::new()),
                review_result: Mutex::new(
                    Ok("Review summary:\n+ capslock = layer(control)".into()),
                ),
                apply_result: Mutex::new(Ok(Preview {
                    token: "tok-123".into(),
                    remaining: Some(45),
                    state: "pending".into(),
                })),
                confirm_result: Mutex::new(Ok(())),
                revert_result: Mutex::new(Ok(())),
                status_result: Mutex::new(Ok(Preview {
                    token: "tok-123".into(),
                    remaining: Some(42),
                    state: "pending".into(),
                })),
            }
        }
    }

    impl Backend for MockBackend {
        fn save(&self, cfg: &Config, demo: bool) -> Result<(), String> {
            self.saves.lock().unwrap().push((cfg.clone(), demo));
            Ok(())
        }
        fn save_preferences(
            &self,
            prefs: &BTreeMap<String, String>,
            demo: bool,
        ) -> Result<(), String> {
            self.prefs_saves.lock().unwrap().push((prefs.clone(), demo));
            Ok(())
        }
        fn devices(&self, _demo: bool) -> Result<Vec<Device>, String> {
            Ok(devices::demo_devices())
        }
        fn review(&self, _cfg: &Config, _demo: bool) -> Result<String, String> {
            self.review_result.lock().unwrap().clone()
        }
        fn apply(&self, _cfg: &Config) -> Result<Preview, String> {
            self.apply_result.lock().unwrap().clone()
        }
        fn confirm(&self, _token: &str) -> Result<(), String> {
            self.confirm_result.lock().unwrap().clone()
        }
        fn revert(&self, _token: &str) -> Result<(), String> {
            self.revert_result.lock().unwrap().clone()
        }
        fn disable(&self) -> Result<(), String> {
            Ok(())
        }
        fn status(&self, _token: &str) -> Result<Preview, String> {
            self.status_result.lock().unwrap().clone()
        }
    }

    fn wait_for(harness: &mut Harness<'_, KeylayersApp>, pred: impl Fn(&KeylayersApp) -> bool) {
        for _ in 0..80 {
            harness.step();
            if pred(harness.state()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("Timed out waiting for async worker condition");
    }

    fn test_harness(
        size: egui::Vec2,
        demo: bool,
        backend: Arc<MockBackend>,
    ) -> Harness<'static, KeylayersApp> {
        let cfg = Config::default();
        let devs = devices::demo_devices();
        Harness::builder().with_size(size).build_eframe(move |cc| {
            KeylayersApp::for_tests(cc, cfg, devs, BTreeMap::new(), demo, backend)
        })
    }

    #[test]
    fn select_key_remap_and_undo_at_target_and_minimum_sizes() {
        for (size, theme) in [
            (egui::vec2(1280.0, 820.0), egui::Theme::Dark),
            (egui::vec2(800.0, 600.0), egui::Theme::Light),
        ] {
            let backend = Arc::new(MockBackend::new());
            let cfg = Config::default();
            let devs = devices::demo_devices();
            let mut harness = Harness::builder()
                .with_size(size)
                .with_theme(theme)
                .build_eframe(move |cc| {
                    KeylayersApp::for_tests(cc, cfg, devs, BTreeMap::new(), true, backend)
                });

            // Select Caps Lock keycap and remap to Left Ctrl
            let capslock = harness.get_by_label_contains("Keycap Caps Lock:");
            capslock.scroll_to_me();
            harness.run();
            harness.get_by_label_contains("Keycap Caps Lock:").click();
            harness.run();
            assert_eq!(harness.state().selected_key, "capslock");

            let lctrl = harness.get_by_label("Left Ctrl [Modifier] (leftcontrol)");
            lctrl.scroll_to_me();
            harness.run();
            harness
                .get_by_label("Left Ctrl [Modifier] (leftcontrol)")
                .click();
            harness.run();
            assert_eq!(
                harness.state().config.assignments[0]
                    .profile
                    .mappings
                    .get("capslock"),
                Some(&"leftcontrol".to_string())
            );
            assert!(harness.state().dirty());

            // Ctrl+Z undoes the remap
            harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
            harness.run();
            assert!(harness.state().config.assignments.is_empty());
            assert!(!harness.state().dirty());
        }
    }

    #[test]
    fn protected_recovery_keys_and_trigger_conflicts_are_enforced() {
        let backend = Arc::new(MockBackend::new());
        let mut harness = test_harness(egui::vec2(1280.0, 820.0), true, backend);

        for code in ["Escape", "Enter", "Backspace"] {
            harness
                .get_by_label_contains(&format!("Keycap {code}:"))
                .click();
            harness.run();
            harness
                .get_by_label("Left Ctrl [Modifier] (leftcontrol)")
                .click();
            harness.run();
            assert!(
                harness.state().config.assignments.is_empty(),
                "Protected key {code} must not be remappable"
            );
        }

        // Remap Caps Lock normally, then verify it cannot be chosen as a layer hold key
        harness.get_by_label_contains("Keycap Caps Lock:").click();
        harness.run();
        harness
            .get_by_label("Left Ctrl [Modifier] (leftcontrol)")
            .click();
        harness.run();

        harness.get_by_label("Layers").click();
        harness.run();
        harness.get_by_label("+ ESDF preset").click();
        harness.run();

        // Caps Lock should show conflict and remain disabled in hold picker
        harness
            .get_by_label("Caps Lock (capslock) — Remapped in Normal keys")
            .click();
        harness.run();
        assert_ne!(
            harness.state().config.assignments[0].profile.layers[0].hold,
            "capslock"
        );
    }

    #[test]
    fn layer_add_preset_hold_rename_delete_and_undo() {
        let backend = Arc::new(MockBackend::new());
        let mut harness = test_harness(egui::vec2(1280.0, 820.0), true, backend);

        harness.get_by_label("Layers").click();
        harness.run();

        // Add ESDF preset as optional layer
        harness.get_by_label("+ ESDF preset").click();
        harness.run();
        assert_eq!(
            harness.state().config.assignments[0].profile.layers.len(),
            1
        );
        assert_eq!(
            harness.state().config.assignments[0].profile.layers[0].hold,
            "rightalt"
        );

        // Search and pick Space as hold key (not hardcoded to rightalt)
        let hold_search = harness.get_by_label("Filter hold keys:");
        hold_search.focus();
        hold_search.type_text("space");
        harness.run();
        harness.get_by_label("Space (space)").click();
        harness.run();
        assert_eq!(
            harness.state().config.assignments[0].profile.layers[0].hold,
            "space"
        );

        // Rename layer
        let name_field = harness.get_by_label("Name:");
        name_field.focus();
        name_field.type_text(" Nav");
        harness.run();
        harness.get_by_label("Rename").click();
        harness.run();
        assert_eq!(
            harness.state().config.assignments[0].profile.layers[0].name,
            "ESDF navigation Nav"
        );

        // Delete layer and undo
        harness.get_by_label("Delete layer").click();
        harness.run();
        assert!(harness.state().config.assignments.is_empty());

        harness.get_by_label_contains("Undo").click();
        harness.run();
        assert_eq!(
            harness.state().config.assignments[0].profile.layers.len(),
            1
        );
        assert_eq!(
            harness.state().config.assignments[0].profile.layers[0].hold,
            "space"
        );
    }

    #[test]
    fn devices_disconnected_draft_and_preferences_work() {
        let backend = Arc::new(MockBackend::new());
        let mut cfg = Config::default();
        cfg.assignments.push(Assignment {
            device: "046d:c52b".into(),
            profile: Profile {
                version: FORMAT_VERSION,
                name: "Travel board".into(),
                mappings: BTreeMap::from([("capslock".into(), "leftcontrol".into())]),
                layers: Vec::new(),
            },
        });
        let devs = devices::demo_devices();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 820.0))
            .build_eframe(move |cc| {
                KeylayersApp::for_tests(cc, cfg, devs, BTreeMap::new(), false, backend.clone())
            });

        harness.get_by_label("Devices").click();
        harness.run();

        // Disconnected draft device is visible and editable
        assert!(
            harness
                .query_by_label_contains("Travel board (disconnected)")
                .is_some()
        );
        let edit_btns: Vec<_> = harness.get_all_by_label("Edit keyboard").collect();
        assert_eq!(edit_btns.len(), 2);
        edit_btns[1].click();
        harness.run();

        // Now editing disconnected draft in Keyboard tab
        assert_eq!(
            harness.state().selected_device_id.as_deref(),
            Some("046d:c52b")
        );
        harness.get_by_label_contains("Keycap F:").click();
        harness.run();
        harness.get_by_label("Up Arrow (up)").scroll_to_me();
        harness.run();
        harness.get_by_label("Up Arrow (up)").click();
        harness.run();
        assert_eq!(
            harness.state().config.assignments[0]
                .profile
                .mappings
                .get("f"),
            Some(&"up".to_string())
        );
    }

    #[test]
    fn review_modal_demo_disables_apply_and_cancel_closes() {
        let backend = Arc::new(MockBackend::new());
        let mut harness = test_harness(egui::vec2(1280.0, 820.0), true, backend);

        harness.get_by_label("Review & apply").click();
        wait_for(&mut harness, |s| s.review_modal.is_some());
        harness.run();

        // In demo mode, Start 45s test stays disabled
        harness.get_by_label("Start 45s test").click();
        harness.run();
        assert!(harness.state().pending_preview.is_none());

        // Close cancels review modal cleanly
        harness.get_by_label("Close").click();
        harness.run();
        assert!(harness.state().review_modal.is_none());
    }

    #[test]
    fn live_apply_pending_modal_preserves_token_on_error_and_reverts() {
        let backend = Arc::new(MockBackend::new());
        *backend.confirm_result.lock().unwrap() = Err("helper timeout".into());
        let mut harness = test_harness(egui::vec2(1024.0, 720.0), false, backend.clone());

        harness.get_by_label("Review & apply").click();
        wait_for(&mut harness, |s| s.review_modal.is_some());
        harness.run();

        harness.get_by_label("Start 45s test").click();
        wait_for(&mut harness, |s| s.pending_preview.is_some());
        harness.run();
        assert!(harness.state().is_locked());

        // Confirm failure preserves token and keeps modal open
        harness.get_by_label("Keep changes").click();
        wait_for(&mut harness, |s| {
            s.active_task.is_none()
                && s.pending_preview
                    .as_ref()
                    .and_then(|p| p.last_error.as_ref())
                    .is_some()
        });
        harness.run();
        assert_eq!(
            harness.state().pending_preview.as_ref().unwrap().token,
            "tok-123"
        );

        // Unknown status is displayed honestly
        *backend.status_result.lock().unwrap() = Ok(Preview {
            token: "tok-123".into(),
            remaining: None,
            state: "unknown".into(),
        });
        harness.get_by_label("Refresh status").click();
        wait_for(&mut harness, |s| {
            s.pending_preview
                .as_ref()
                .is_some_and(|p| p.state == "unknown")
        });
        harness.run();
        assert!(
            harness
                .query_by_label_contains("Helper transaction status is unknown")
                .is_some()
        );

        // Revert succeeds and unlocks editor
        harness.get_by_label("Revert now").click();
        wait_for(&mut harness, |s| s.pending_preview.is_none());
        harness.run();
        assert!(!harness.state().is_locked());
    }

    #[test]
    fn unsaved_close_modal_can_cancel_or_save() {
        let backend = Arc::new(MockBackend::new());
        let mut harness = test_harness(egui::vec2(1280.0, 820.0), true, backend.clone());

        harness.get_by_label_contains("Keycap Caps Lock:").click();
        harness.run();
        harness
            .get_by_label("Left Ctrl [Modifier] (leftcontrol)")
            .click();
        harness.run();
        assert!(harness.state().dirty());

        // Simulate window close event
        harness
            .input_mut()
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .events
            .push(egui::ViewportEvent::Close);
        harness.run();
        assert!(harness.state().confirm_close_open);

        harness.get_by_label("Cancel").click();
        harness.run();
        assert!(!harness.state().confirm_close_open);

        // Trigger close again and Save & close
        harness
            .input_mut()
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .events
            .push(egui::ViewportEvent::Close);
        harness.run();
        harness.get_by_label("Save & close").click();
        wait_for(&mut harness, |s| !s.dirty() && s.allow_close);
        assert_eq!(backend.saves.lock().unwrap().len(), 1);
    }

    #[test]
    fn tester_does_not_activate_focused_controls_or_type_into_search() {
        let mut harness = test_harness(
            egui::vec2(1280.0, 820.0),
            true,
            Arc::new(MockBackend::new()),
        );
        harness
            .get_by_label("Left Ctrl [Modifier] (leftcontrol)")
            .focus();
        harness.run();
        harness.state_mut().tester_active = true;
        harness.key_press(Key::Space);
        harness
            .input_mut()
            .events
            .push(egui::Event::Text("abc".into()));
        harness.run();
        assert!(harness.state().config.assignments.is_empty());
        assert!(harness.state().output_search.is_empty());
        assert_eq!(harness.state().last_tested_key.as_deref(), Some("space"));
    }

    #[test]
    fn preset_cannot_remap_an_existing_layer_trigger() {
        let mut harness = test_harness(
            egui::vec2(1280.0, 820.0),
            true,
            Arc::new(MockBackend::new()),
        );
        let mut cfg = storage::demo_config();
        cfg.assignments[0].profile.layers.push(Layer {
            id: "existing".into(),
            name: "Existing".into(),
            hold: "f".into(),
            mappings: BTreeMap::from([("x".into(), "y".into())]),
        });
        harness.state_mut().config = cfg.clone();
        harness.state_mut().add_preset_as_layer(0);
        assert_eq!(harness.state().config, cfg);
        assert!(harness.state().status_is_error);
    }

    #[test]
    fn close_during_a_clean_apply_keeps_the_worker_window_open() {
        let mut harness = test_harness(
            egui::vec2(1280.0, 820.0),
            true,
            Arc::new(MockBackend::new()),
        );
        harness.state_mut().active_task = Some(ActiveTask {
            id: 999,
            kind: ActiveTaskKind::Apply,
        });
        harness
            .input_mut()
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .events
            .push(egui::ViewportEvent::Close);
        harness.run_steps(3);
        assert!(harness.state().confirm_close_open);
        assert!(!harness.state().allow_close);
        harness.get_by_label("Operation in progress");
    }

    #[test]
    fn device_scan_failure_discards_stale_connected_evidence() {
        let mut harness = test_harness(
            egui::vec2(1280.0, 820.0),
            true,
            Arc::new(MockBackend::new()),
        );
        assert!(!harness.state().connected_devices.is_empty());
        harness
            .state()
            .worker_tx
            .send(WorkerResult::DeviceScan {
                request_id: 0,
                result: Err("permission denied".into()),
            })
            .unwrap();
        harness.run();
        assert!(harness.state().connected_devices.is_empty());
        assert!(harness.state().status_message.contains("permission denied"));
    }

    #[test]
    fn preference_saves_are_serialized_and_keep_the_latest_choice() {
        let backend = Arc::new(MockBackend::new());
        let mut harness = test_harness(egui::vec2(1280.0, 820.0), true, backend.clone());
        let ctx = harness.ctx.clone();
        for layout in [LayoutKind::AnsiTkl, LayoutKind::IsoTkl, LayoutKind::Ansi60] {
            harness
                .state_mut()
                .set_layout_preference(&ctx, "demo/ansi-tkl", layout);
        }
        assert!(harness.state().prefs_save_pending);
        wait_for(&mut harness, |state| {
            !state.prefs_save_in_flight && !state.prefs_save_pending
        });
        let saved = backend.prefs_saves.lock().unwrap();
        assert_eq!(saved.len(), 2);
        assert_eq!(saved.last().unwrap().0["demo/ansi-tkl"], "ansi-60");
    }

    #[test]
    fn startup_errors_lock_saves_and_privileged_status_serializes_actions() {
        let backend = Arc::new(MockBackend::new());
        let mut harness = test_harness(egui::vec2(1280.0, 820.0), true, backend.clone());
        let ctx = harness.ctx.clone();
        harness.state_mut().startup_error = Some("Invalid saved draft".into());
        harness.state_mut().trigger_save(&ctx, false);
        harness.run();
        assert!(harness.state().active_task.is_none());
        assert!(backend.saves.lock().unwrap().is_empty());
        harness.get_by_label("Invalid saved draft");
        harness.state_mut().startup_error = None;
        harness.state_mut().pending_preview = Some(PendingPreview {
            token: "test-token".into(),
            remaining: Some(30),
            state: "pending".into(),
            last_error: None,
            last_polled: Instant::now(),
        });
        harness.state_mut().status_poll_in_flight = true;
        harness.state_mut().trigger_confirm(&ctx);
        harness.state_mut().trigger_revert(&ctx);
        assert!(harness.state().active_task.is_none());
    }
}
