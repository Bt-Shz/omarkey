mod backend;
mod device_views;
mod icons;
mod keyboard_canvas;
mod keys;
mod layer_views;
mod modals;
mod theme;
#[cfg(test)]
mod visual_tests;
mod workspace_views;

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
    Assignment, Config, FORMAT_VERSION, Layer, Profile, presets, valid_hold, valid_key,
    valid_source,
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
    Test,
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
    reduce_motion: bool,
    transition_tab: Tab,
    transition_started: Option<f64>,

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
    layer_view: layer_views::LayerViewState,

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
            reduce_motion: false,
            transition_tab: Tab::Keyboard,
            transition_started: None,
            output_search: String::new(),
            output_category: KeyCategory::All,
            all_outputs: all_key_choices(),
            hold_choices: hold_key_choices(),
            new_layer_name: String::new(),
            new_layer_hold: String::new(),
            rename_layer_input: String::new(),
            rename_layer_for_id: None,
            hold_search: String::new(),
            layer_view: layer_views::LayerViewState::default(),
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
        if demo {
            app.reconcile_selection();
        } else {
            app.tab = Tab::Devices;
            app.status_message = "Choose a keyboard in Devices to start editing.".into();
        }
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
        if let Some(device) = app.devices_view().first() {
            app.select_device(device);
        }
        app.tab = Tab::Keyboard;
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
            .or_else(|| self.demo.then(|| &list[0]));
        let Some(found) = found else {
            self.selected_device_id = None;
            self.selected_device_fingerprint = None;
            self.active_layer = 0;
            return;
        };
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
        self.assignment_popup_open = false;
        self.tester_active = false;
        self.live_keys.clear();
        self.last_tested_key = None;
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
        if self.tab != Tab::Test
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

    fn workspace_opacity(&mut self, ctx: &egui::Context) -> f32 {
        let now = ctx.input(|input| input.time);
        if self.transition_tab != self.tab {
            self.transition_tab = self.tab;
            self.transition_started = Some(now);
        }
        if self.reduce_motion {
            self.transition_started = None;
            return 1.0;
        }
        let Some(started) = self.transition_started else {
            return 1.0;
        };
        let progress = ((now - started) / 0.16).clamp(0.0, 1.0) as f32;
        if progress >= 1.0 {
            self.transition_started = None;
            return 1.0;
        }
        ctx.request_repaint_after(Duration::from_millis(16));
        0.05 + 0.95 * progress * progress * (3.0 - 2.0 * progress)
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

    fn draw_help_tab(&mut self, ui: &mut Ui) {
        let locked = self.is_locked();
        ScrollArea::vertical().id_salt("help_tab_scroll").show(ui, |ui| {
            ui.set_max_width(720.0);
            ui.heading("Help & recovery");
            ui.add_space(20.0);
            ui.label(RichText::new("Find the right workspace").strong());
            ui.label("Keyboard remaps ordinary keys. Layers adds optional hold shortcuts. Devices manages keyboard layouts. Test shows live window input.");
            ui.add_space(18.0);
            ui.label(RichText::new("Save, then test").strong());
            ui.label("Ctrl+S saves a draft. Review changes starts a 45-second test. Choose Keep changes or Revert now; unconfirmed tests retain independent rollback.");
            ui.add_space(18.0);
            ui.label(RichText::new("Emergency recovery").strong());
            ui.horizontal_wrapped(|ui| {
                workspace_views::key_chip(ui, "Backspace");
                ui.label("+");
                workspace_views::key_chip(ui, "Escape");
                ui.label("+");
                workspace_views::key_chip(ui, "Enter");
            });
            ui.label("Press together to stop keyd. These source keys stay protected.");
            ui.add_space(8.0);
            let disable = ui.add_enabled(!self.demo && !locked, egui::Button::new("Disable active mappings..."));
            if self.demo { disable.on_disabled_hover_text("System changes are disabled in demo mode."); }
            else if disable.clicked() { self.confirm_disable_open = true; }
            ui.add_space(18.0);
            ui.label(RichText::new("Shortcuts").strong());
            ui.label("Ctrl+S  Save draft        Ctrl+Z  Undo        Ctrl+Y  Redo");
            ui.label("Escape closes a dialog or stops key testing.");
            ui.add_space(18.0);
            egui::CollapsingHeader::new("Input and device details").show(ui, |ui| {
                ui.label("Test receives logical input after system remapping. It cannot identify the physical keyboard or simulate drafts.");
                ui.label("Diagram suggestions are approximate. Identical keyboards sharing an ID receive the same remaps.");
                ui.label("Terminal recovery: omarchy-keylayers disable");
            });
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
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(24, 16))
                .show(ui, |ui| self.draw_shell_header(ui));
        });

        egui::Panel::bottom("status_bar").show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(24, 8))
                .show(ui, |ui| self.draw_shell_status(ui));
        });

        let opacity = self.workspace_opacity(&ctx);
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(ui.visuals().panel_fill).inner_margin(egui::Margin::symmetric(32, 24))).show(ui, |ui| {
            ui.set_opacity(opacity);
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

            if matches!(self.tab, Tab::Keyboard | Tab::Layers | Tab::Test) {
                let device = self.selected_device();
                ui.horizontal_wrapped(|ui| {
                    ui.weak(device.as_ref().map_or("No keyboard selected", |d| d.name.as_str()));
                    if ui.small_button("Change keyboard").clicked() {
                        self.tab = Tab::Devices;
                        self.tester_active = false;
                        self.live_keys.clear();
                    }
                });
                ui.add_space(12.0);
                if device.is_none() {
                    ui.heading("Choose your keyboard");
                    ui.weak("Select a keyboard in Devices before editing its keys or layers.");
                    if ui.button("Choose keyboard").clicked() { self.tab = Tab::Devices; }
                    return;
                }
            }
            match self.tab {
                Tab::Keyboard => self.draw_keyboard_page(ui),
                Tab::Layers => self.draw_layers_page(ui),
                Tab::Devices => self.draw_devices_page(ui),
                Tab::Test => self.draw_test_page(ui),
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
            self.draw_assignment_dialog(ui);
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

            let lctrl = harness.get_by_label("Left Ctrl");
            lctrl.scroll_to_me();
            harness.run();
            harness.get_by_label("Left Ctrl").click();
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
        let mut harness = test_harness(
            egui::vec2(1280.0, 820.0),
            true,
            Arc::new(MockBackend::new()),
        );
        for code in ["Escape", "Enter", "Backspace"] {
            harness
                .get_by_label_contains(&format!("Keycap {code}:"))
                .click();
            harness.run();
            harness.get_by_label("This recovery key stays unchanged.");
            assert!(harness.query_by_label("Left Ctrl").is_none());
            harness.get_by_label("Close key picker").click();
            harness.run();
            assert!(harness.state().config.assignments.is_empty());
        }
        harness.state_mut().selected_key = "capslock".into();
        harness
            .state_mut()
            .assign_selected_key_output("leftcontrol");
        harness.state_mut().add_preset_as_layer(0);
        let before = harness.state().config.clone();
        harness.state_mut().set_layer_hold(0, "capslock");
        assert_eq!(harness.state().config, before);
        assert!(harness.state().status_is_error);
    }

    #[test]
    fn layer_add_preset_hold_rename_delete_and_undo() {
        let mut harness = test_harness(
            egui::vec2(1280.0, 820.0),
            true,
            Arc::new(MockBackend::new()),
        );
        harness.get_by_label("Layers").click();
        harness.run();
        assert!(
            harness.query_by_label("Layer name").is_none(),
            "Creation form must be on demand"
        );
        harness.get_by_label("Add layer").click();
        harness.run();
        harness.get_by_label("Use ESDF").scroll_to_me();
        harness.run();
        harness.get_by_label("Use ESDF").click();
        harness.run();
        assert_eq!(
            harness.state().config.assignments[0].profile.layers.len(),
            1
        );
        assert_eq!(harness.state().tab, Tab::Layers);
        harness
            .get_by_label("Layer settings for ESDF navigation")
            .click();
        harness.run();
        harness.get_by_label("Filter hold keys").focus();
        harness.get_by_label("Filter hold keys").type_text("space");
        harness.run();
        harness.get_by_label("Space").scroll_to_me();
        harness.run();
        harness.get_by_label("Space").click();
        harness.run();
        assert_eq!(
            harness.state().config.assignments[0].profile.layers[0].hold,
            "space"
        );
        harness.get_by_label("Layer name").focus();
        harness.get_by_label("Layer name").type_text(" Nav");
        harness.run();
        harness.get_by_label("Rename").click();
        harness.run();
        assert_eq!(
            harness.state().config.assignments[0].profile.layers[0].name,
            "ESDF navigation Nav"
        );
        harness.get_by_label("Delete layer").scroll_to_me();
        harness.run();
        harness.get_by_label("Delete layer").click();
        harness.run();
        assert!(harness.state().config.assignments.is_empty());
        harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        harness.run();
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
        let edit_btns: Vec<_> = harness.get_all_by_label("Select keyboard").collect();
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
        harness.get_by_label("Up Arrow").scroll_to_me();
        harness.run();
        harness.get_by_label("Up Arrow").click();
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

        harness.get_by_label("Review changes").click();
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

        harness.get_by_label("Review changes").click();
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
        harness.get_by_label("Left Ctrl").click();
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
        harness.get_by_label("Test").click();
        harness.run();
        harness.get_by_label("Start testing").click();
        harness.run();
        harness.get_by_label("Stop testing").focus();
        harness.run();
        harness.key_press(Key::Space);
        harness
            .input_mut()
            .events
            .push(egui::Event::Text("abc".into()));
        harness.run();
        assert!(harness.state().tester_active);
        assert!(harness.state().config.assignments.is_empty());
        assert!(harness.state().output_search.is_empty());
        assert_eq!(harness.state().last_tested_key.as_deref(), Some("space"));
        harness.key_press(Key::Escape);
        harness.run();
        assert!(!harness.state().tester_active);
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
