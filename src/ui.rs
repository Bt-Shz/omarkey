use crate::{
    devices::Device,
    input::{Feedback, canonical_key},
    layouts::{self, LayoutKind},
};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use omarchy_keylayers::{
    Assignment, Config, FORMAT_VERSION, Layer, NAMED_KEYS, Profile, presets, valid_hold, valid_key,
    valid_source,
};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::Line,
    widgets::{Block, Clear, Paragraph, Wrap},
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    Quit,
    Save,
    SaveLayout,
    Review,
    Apply,
    Confirm,
    Revert,
    Disable,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    Device,
    Output,
    Hold,
    Layout,
    Preset,
    Trigger,
    Source,
    Modifier,
    LayerSelect,
    LayerAction,
}
#[derive(Clone, Copy)]
enum NameAction {
    New,
    Rename,
    Duplicate,
}
#[derive(Clone, Copy)]
enum Confirmation {
    Quit,
    DeleteLayer,
    RemoveDevice,
    Preset(usize),
    Disable,
}
enum Mode {
    Normal,
    Actions {
        row: usize,
    },
    Picker {
        title: String,
        purpose: Purpose,
        choices: Vec<(String, String)>,
        query: String,
        row: usize,
    },
    Name {
        action: NameAction,
        value: String,
    },
    Confirm(Confirmation),
    Capture(Purpose),
    Candidate(Purpose, String),
    Review {
        text: String,
        offset: u16,
    },
    Help,
    Error {
        text: String,
        offset: u16,
    },
}
#[derive(Clone, Copy)]
enum Hit {
    Key(usize),
    Layer(usize),
    Device,
    Layout,
    Add,
    Save,
    Review,
    Edit,
    Inherit,
    Keep,
    Revert,
    BackToEditor,
    Layers,
    LayerSettings,
    LayerSelect,
    PickSource,
    Undo,
    Help,
    Choice(usize),
    Action(usize),
    Cancel,
    Accept,
    ConfirmYes,
    SaveQuit,
    Apply,
    TestKeys,
}

pub struct App {
    pub cfg: Config,
    pub devices: Vec<Device>,
    pub message: String,
    pub preview: Option<(String, Instant)>,
    pub feedback: Feedback,
    pub layout_choices: BTreeMap<String, String>,
    saved_cfg: Config,
    row: usize,
    layer: usize,
    key: usize,
    focus: usize,
    mode: Mode,
    history: Vec<Config>,
    redo: Vec<Config>,
    hits: Vec<(Rect, Hit)>,
    demo: bool,
    ascii: bool,
    list_view: bool,
    quit_after_save: bool,
    show_layers: bool,
    pending_hold: Option<String>,
    help_offset: u16,
    testing: bool,
}

impl App {
    pub fn new(
        cfg: Config,
        devices: Vec<Device>,
        layout_choices: BTreeMap<String, String>,
        demo: bool,
        enhanced: bool,
    ) -> Self {
        let layer = 0;
        let mut app = Self {
            saved_cfg: cfg.clone(),
            cfg,
            devices,
            layout_choices,
            row: 0,
            layer,
            key: 0,
            focus: 1,
            mode: Mode::Normal,
            history: vec![],
            redo: vec![],
            hits: vec![],
            preview: None,
            feedback: Feedback::new(enhanced),
            demo,
            ascii: std::env::args().any(|a| a == "--ascii"),
            list_view: false,
            quit_after_save: false,
            show_layers: false,
            pending_hold: None,
            help_offset: 0,
            testing: false,
            message: "Click a key, then choose Change key. Your keyboard stays unchanged until you apply."
                .into(),
        };
        app.retain_disconnected();
        app.key = app
            .current_layout()
            .0
            .keys()
            .iter()
            .position(|k| k.code == "capslock")
            .unwrap_or(0);
        app
    }
    fn assignment(&self) -> Option<&Assignment> {
        let d = self.devices.get(self.row)?;
        self.cfg.assignments.iter().find(|a| a.device == d.id)
    }
    fn assignment_mut(&mut self) -> Option<&mut Assignment> {
        let d = self.devices.get(self.row)?;
        self.cfg.assignments.iter_mut().find(|a| a.device == d.id)
    }
    fn layer(&self) -> Option<&Layer> {
        self.assignment()?
            .profile
            .layers
            .get(self.layer.checked_sub(1)?)
    }
    fn mappings(&self) -> Option<&BTreeMap<String, String>> {
        let a = self.assignment()?;
        if self.layer == 0 {
            Some(&a.profile.mappings)
        } else {
            self.layer().map(|l| &l.mappings)
        }
    }
    fn mappings_mut(&mut self) -> Option<&mut BTreeMap<String, String>> {
        let index = self.layer;
        let a = self.assignment_mut()?;
        if index == 0 {
            Some(&mut a.profile.mappings)
        } else {
            a.profile.layers.get_mut(index - 1).map(|l| &mut l.mappings)
        }
    }
    fn ensure_assignment(&mut self) -> bool {
        if self.assignment().is_some() {
            return true;
        }
        let Some(device) = self.devices.get(self.row).map(|d| d.id.clone()) else {
            return false;
        };
        self.cfg.assignments.push(Assignment {
            device,
            profile: Profile {
                version: FORMAT_VERSION,
                name: "My keyboard".into(),
                mappings: BTreeMap::new(),
                layers: vec![],
            },
        });
        true
    }
    fn current_layout(&self) -> (LayoutKind, &'static str) {
        let Some(d) = self.devices.get(self.row) else {
            return (LayoutKind::AnsiTkl, "generic approximation");
        };
        if let Some(kind) = self
            .layout_choices
            .get(&d.fingerprint)
            .and_then(|id| LayoutKind::from_id(id))
        {
            return (kind, "user selected");
        }
        if self.demo {
            return (LayoutKind::AnsiTkl, "demo template");
        }
        layouts::suggest(d)
    }
    fn source(&self) -> String {
        self.current_layout()
            .0
            .keys()
            .get(self.key)
            .map(|k| k.code.to_owned())
            .unwrap_or_default()
    }
    fn checkpoint(&mut self) {
        self.history.push(self.cfg.clone());
        if self.history.len() > 100 {
            self.history.remove(0);
        }
        self.redo.clear();
    }
    pub fn saved(&mut self) {
        self.saved_cfg = self.cfg.clone();
        self.message = "Draft saved; active system mappings unchanged.".into();
    }
    pub fn take_saved_quit(&mut self) -> bool {
        std::mem::take(&mut self.quit_after_save)
    }
    pub fn dirty(&self) -> bool {
        self.cfg != self.saved_cfg
    }
    pub fn show_review(&mut self, text: String) {
        self.mode = Mode::Review { text, offset: 0 };
    }
    pub fn show_error(&mut self, text: String) {
        self.message = text.lines().next().unwrap_or("Operation failed").to_owned();
        self.mode = Mode::Error { text, offset: 0 };
    }
    fn leave_preview(&mut self) {
        self.preview = None;
        self.mode = Mode::Normal;
        self.message = "Back in the editor. Independent recovery still owns unconfirmed changes; this does not confirm or cancel the test.".into();
    }
    pub fn refresh_devices(&mut self, devices: Vec<Device>) {
        let selected = self.devices.get(self.row).map(|d| d.fingerprint.clone());
        let was_connected = self.devices.get(self.row).is_some_and(|d| d.connected);
        self.devices = devices;
        self.retain_disconnected();
        let retained = selected
            .as_ref()
            .and_then(|f| self.devices.iter().position(|d| &d.fingerprint == f));
        if let Some(index) = retained {
            self.row = index;
        } else {
            self.row = self.row.min(self.devices.len().saturating_sub(1));
        }
        if retained.is_none() && selected.is_some() {
            self.mode = Mode::Normal;
            self.feedback.clear();
            self.layer = self.layer.min(self.layer_count().saturating_sub(1));
            self.message =
                "Selected keyboard changed or disconnected; unfinished edit cancelled.".into();
        }
        if self.devices.get(self.row).is_some_and(|d| !d.connected) {
            self.feedback.clear();
            if was_connected {
                self.mode = Mode::Normal;
            }
        }
    }
    fn retain_disconnected(&mut self) {
        for a in &self.cfg.assignments {
            if !self.devices.iter().any(|d| d.id == a.device) {
                self.devices.push(Device {
                    id: a.device.clone(),
                    name: a.profile.name.clone(),
                    fingerprint: format!("disconnected:{}", a.device),
                    connected: false,
                    keys: Default::default(),
                    phys: String::new(),
                    uniq: String::new(),
                });
            }
        }
    }
    fn layer_count(&self) -> usize {
        self.assignment()
            .map(|a| a.profile.layers.len())
            .unwrap_or(0)
            + 1
    }
    fn switch_device(&mut self, row: usize) {
        self.row = row.min(self.devices.len().saturating_sub(1));
        self.layer = 0;
        self.show_layers = false;
        self.key = 0;
        self.feedback.clear();
    }
    fn picker(&mut self, title: &str, purpose: Purpose, choices: Vec<(String, String)>) {
        self.mode = Mode::Picker {
            title: title.into(),
            purpose,
            choices,
            query: String::new(),
            row: 0,
        };
    }
    fn keys() -> Vec<(String, String)> {
        ('a'..='z')
            .chain('0'..='9')
            .map(|c| c.to_string())
            .chain(NAMED_KEYS.iter().map(|s| (*s).into()))
            .map(|s| (key_name(&s), s))
            .collect()
    }
    fn pick_hold(&mut self) {
        if self.layer == 0 {
            self.message = "Open Layers and select a layer to choose its hold key.".into();
            return;
        }
        self.picker(
            "Choose the key that holds this layer",
            Purpose::Hold,
            Self::keys()
                .into_iter()
                .filter(|(_, key)| valid_hold(key))
                .collect(),
        );
    }
    fn pick_preset(&mut self) {
        if self.layer == 0 {
            self.message = "Presets belong to optional layers. Open Layers to add one.".into();
            return;
        }
        self.picker(
            "Load mappings into this layer",
            Purpose::Preset,
            presets()
                .iter()
                .enumerate()
                .map(|(i, p)| (p.name.clone(), i.to_string()))
                .collect(),
        );
    }
    fn layer_settings(&mut self) {
        let choices = if self.layer == 0 {
            vec![("Create a layer".into(), "new".into())]
        } else {
            vec![
                ("Choose hold key".into(), "hold".into()),
                ("Rename layer".into(), "rename".into()),
                ("Duplicate layer".into(), "duplicate".into()),
                ("Load a navigation preset".into(), "preset".into()),
                ("Delete layer".into(), "delete".into()),
            ]
        };
        self.picker("Layer settings", Purpose::LayerAction, choices);
    }
    fn choose_layer(&mut self) {
        self.show_layers = !self.show_layers;
        if !self.show_layers {
            self.layer = 0;
        }
    }
    fn pick_output(&mut self) {
        let source = self.source();
        if !valid_source(&source) {
            self.message = "This key is kept available for recovery. Select another key.".into();
            return;
        }
        self.mode = Mode::Actions { row: 0 };
    }
    fn action(&mut self, row: usize) -> Effect {
        match row {
            0 => self.picker(
                "Choose a key to send",
                Purpose::Output,
                Self::keys()
                    .into_iter()
                    .filter(|(_, k)| !is_modifier(k))
                    .collect(),
            ),
            1 => self.picker(
                "Choose a modifier to send",
                Purpose::Modifier,
                Self::keys()
                    .into_iter()
                    .filter(|(_, k)| is_modifier(k))
                    .collect(),
            ),
            2 => {
                self.feedback.clear();
                self.mode = Mode::Capture(Purpose::Output);
            }
            3 => self.set_output("inherit".into()),
            4 if self.layer == 0 => self.pick_trigger(),
            _ => {}
        }
        Effect::None
    }
    fn pick_trigger(&mut self) {
        let source = self.source();
        if !valid_hold(&source) {
            self.message = "This key cannot be a layer trigger; select another key.".into();
            return;
        }
        if self
            .assignment()
            .is_some_and(|a| a.profile.mappings.contains_key(&source))
        {
            self.message =
                "Restore this key's normal remap before assigning it to hold a layer.".into();
            return;
        }
        let choices: Vec<(String, String)> = self
            .assignment()
            .map(|a| {
                a.profile
                    .layers
                    .iter()
                    .enumerate()
                    .map(|(i, l)| (l.name.clone(), i.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        if choices.is_empty() {
            self.show_layers = true;
            self.pending_hold = Some(source);
            self.mode = Mode::Name {
                action: NameAction::New,
                value: String::new(),
            };
            self.message =
                "Create a layer first, then choose its hold key in Layer settings.".into();
            return;
        }
        self.picker(
            &format!("Hold {} to activate a layer", key_name(&source)),
            Purpose::Trigger,
            choices,
        );
    }
    fn set_output(&mut self, value: String) {
        if value != "inherit" && !valid_key(&value) {
            self.message = format!("Unsupported output {value}; use the named-key picker.");
            return;
        }
        let source = self.source();
        if !valid_source(&source) {
            self.message = "Select an editable key. Escape, Enter and Backspace remain available for recovery.".into();
            return;
        }
        if value == "inherit" && !self.mappings().is_some_and(|m| m.contains_key(&source)) {
            self.message = format!("{} already sends its original key.", key_name(&source));
            return;
        }
        if self
            .assignment()
            .is_some_and(|a| a.profile.layers.iter().any(|l| l.hold == source))
        {
            self.message =
                "This key already holds a layer. Change its layer trigger in Layer settings first."
                    .into();
            return;
        }
        self.checkpoint();
        if !self.ensure_assignment() {
            return;
        }
        if let Some(mappings) = self.mappings_mut() {
            if value == "inherit" {
                mappings.remove(&source);
            } else {
                mappings.insert(source.clone(), value.clone());
            }
            self.message = if value == "inherit" {
                if self.layer == 0 {
                    format!("{} restored to its original behavior.", key_name(&source))
                } else {
                    format!(
                        "Layer override removed. {} uses its normal mapping.",
                        key_name(&source)
                    )
                }
            } else {
                format!(
                    "{} will send {}. Saved as a draft until you apply.",
                    key_name(&source),
                    key_name(&value)
                )
            };
        }
        if self
            .assignment()
            .is_some_and(|a| a.profile.mappings.is_empty() && a.profile.layers.is_empty())
        {
            let id = self.devices[self.row].id.clone();
            self.cfg.assignments.retain(|a| a.device != id);
        }
    }
    fn set_hold(&mut self, value: String, layer: usize) {
        if !valid_hold(&value) {
            self.message = "Choose a supported key for this layer.".into();
            return;
        }
        if self
            .assignment()
            .is_some_and(|a| a.profile.mappings.contains_key(&value))
        {
            self.message =
                "That key has a normal remap. Restore it before using it to hold a layer.".into();
            return;
        }
        if self.assignment().is_some_and(|a| {
            a.profile
                .layers
                .iter()
                .enumerate()
                .any(|(i, l)| i != layer && l.hold == value)
        }) {
            self.message = "That hold key already activates another layer.".into();
            return;
        }
        self.checkpoint();
        if let Some(l) = self
            .assignment_mut()
            .and_then(|a| a.profile.layers.get_mut(layer))
        {
            l.hold = value;
            self.message =
                "Layer hold changed; ordinary key behavior will be consumed after applying.".into();
        }
    }
    fn picked(&mut self, purpose: Purpose, value: String) -> Effect {
        match purpose {
            Purpose::Device => {
                if let Some(row) = self.devices.iter().position(|d| d.fingerprint == value) {
                    self.switch_device(row);
                } else {
                    self.message = "That keyboard disconnected; choose an attached device.".into();
                }
            }
            Purpose::Output | Purpose::Modifier => self.set_output(value),
            Purpose::Hold => {
                if self.layer > 0 {
                    self.set_hold(value, self.layer - 1);
                }
            }
            Purpose::Layout => {
                if let Some(d) = self.devices.get(self.row) {
                    self.layout_choices.insert(d.fingerprint.clone(), value);
                    self.key = 0;
                    return Effect::SaveLayout;
                }
            }
            Purpose::Preset => {
                if let Ok(i) = value.parse() {
                    self.mode = Mode::Confirm(Confirmation::Preset(i));
                }
            }
            Purpose::Trigger => {
                if let Ok(i) = value.parse() {
                    self.set_hold(self.source(), i);
                }
            }
            Purpose::Source => {
                if let Some(i) = self
                    .current_layout()
                    .0
                    .keys()
                    .iter()
                    .position(|k| k.code == value)
                {
                    self.key = i;
                    self.message = format!(
                        "Selected {}. Choose Change key to reassign it.",
                        key_name(&value)
                    );
                } else {
                    self.message = format!(
                        "{value} is not present in this geometry; choose a matching layout."
                    );
                }
            }
            Purpose::LayerSelect => {
                if let Ok(layer) = value.parse::<usize>() {
                    self.layer = layer.min(self.layer_count() - 1);
                    self.show_layers = self.layer > 0;
                }
            }
            Purpose::LayerAction => match value.as_str() {
                "hold" => self.pick_hold(),
                "rename" => {
                    self.mode = Mode::Name {
                        action: NameAction::Rename,
                        value: self.layer().map(|l| l.name.clone()).unwrap_or_default(),
                    }
                }
                "duplicate" => {
                    self.mode = Mode::Name {
                        action: NameAction::Duplicate,
                        value: self
                            .layer()
                            .map(|l| format!("{} copy", l.name))
                            .unwrap_or_default(),
                    }
                }
                "delete" => self.mode = Mode::Confirm(Confirmation::DeleteLayer),
                "preset" => self.pick_preset(),
                "new" => {
                    self.mode = Mode::Name {
                        action: NameAction::New,
                        value: String::new(),
                    }
                }
                _ => {}
            },
        }
        Effect::None
    }
    fn name_layer(&mut self, action: NameAction, name: String) {
        if name.is_empty() || name.len() > 64 || name.chars().any(char::is_control) {
            self.message = "Use a layer name of 1-64 bytes without control characters.".into();
            return;
        }
        if matches!(action, NameAction::Rename) {
            let i = self.layer.saturating_sub(1);
            self.checkpoint();
            if let Some(l) = self
                .assignment_mut()
                .and_then(|a| a.profile.layers.get_mut(i))
            {
                l.name = name;
            }
            return;
        }
        if self.devices.get(self.row).is_none() {
            self.message = "No keyboard selected.".into();
            return;
        }
        if self
            .assignment()
            .is_some_and(|a| a.profile.layers.len() >= 8)
        {
            self.message = "At most 8 layers per keyboard.".into();
            return;
        }
        let mut layer = if matches!(action, NameAction::Duplicate) {
            self.layer().cloned().unwrap_or(Layer {
                id: String::new(),
                name: String::new(),
                hold: String::new(),
                mappings: BTreeMap::new(),
            })
        } else {
            Layer {
                id: String::new(),
                name: String::new(),
                hold: String::new(),
                mappings: BTreeMap::new(),
            }
        };
        layer.name = name;
        layer.hold = self.pending_hold.take().unwrap_or_default();
        self.checkpoint();
        if self.assignment().is_none() {
            let device = self.devices[self.row].id.clone();
            self.cfg.assignments.push(Assignment {
                device,
                profile: Profile {
                    version: FORMAT_VERSION,
                    name: "Custom".into(),
                    mappings: BTreeMap::new(),
                    layers: vec![],
                },
            });
        }
        if let Some(a) = self.assignment_mut() {
            let id = (1..)
                .map(|n| format!("layer{n}"))
                .find(|id| !a.profile.layers.iter().any(|l| l.id == *id))
                .unwrap();
            layer.id = id;
            a.profile.layers.push(layer);
            self.layer = a.profile.layers.len();
        }
        self.show_layers = true;
        self.message = if let Some(layer) = self.layer().filter(|l| !l.hold.is_empty()) {
            format!(
                "{} created. Hold {} to activate it; now choose keys to override.",
                layer.name,
                key_name(&layer.hold)
            )
        } else {
            "Layer created. Open Settings to choose a hold key, then assign its keys.".into()
        };
    }
    fn confirm(&mut self, action: Confirmation) -> Effect {
        match action {
            Confirmation::Quit => return Effect::Quit,
            Confirmation::Disable => return Effect::Disable,
            Confirmation::DeleteLayer => {
                let i = self.layer.saturating_sub(1);
                self.checkpoint();
                if let Some(a) = self.assignment_mut()
                    && i < a.profile.layers.len()
                {
                    a.profile.layers.remove(i);
                }
                self.layer = self.layer.min(self.layer_count().saturating_sub(1));
                if self
                    .assignment()
                    .is_some_and(|a| a.profile.mappings.is_empty() && a.profile.layers.is_empty())
                {
                    let id = self.devices[self.row].id.clone();
                    self.cfg.assignments.retain(|a| a.device != id);
                }
            }
            Confirmation::RemoveDevice => {
                if let Some(id) = self.devices.get(self.row).map(|d| d.id.clone()) {
                    self.checkpoint();
                    self.cfg.assignments.retain(|a| a.device != id);
                    self.layer = 0;
                }
            }
            Confirmation::Preset(i) => {
                if let Some(profile) = presets().get(i).cloned() {
                    self.checkpoint();
                    let selected = self.layer.saturating_sub(1);
                    if let Some(a) = self.assignment_mut() {
                        if let Some(l) = a.profile.layers.get_mut(selected) {
                            let id = l.id.clone();
                            let hold = l.hold.clone();
                            *l = profile.layers[0].clone();
                            l.id = id;
                            if !hold.is_empty() {
                                l.hold = hold;
                            }
                        } else {
                            a.profile = profile;
                            self.layer = 1;
                        }
                    } else if let Some(d) = self.devices.get(self.row) {
                        self.cfg.assignments.push(Assignment {
                            device: d.id.clone(),
                            profile,
                        });
                        self.layer = 1;
                    }
                    self.message = "Preset loaded into draft. z undo".into();
                }
            }
        }
        Effect::None
    }
    fn quit(&mut self) -> Effect {
        if self.dirty() {
            self.mode = Mode::Confirm(Confirmation::Quit);
            Effect::None
        } else {
            Effect::Quit
        }
    }
    fn move_key(&mut self, code: KeyCode) {
        let keys = self.current_layout().0.keys();
        if self.list_view && matches!(code, KeyCode::Up | KeyCode::Down) {
            self.key = if code == KeyCode::Up {
                self.key.saturating_sub(1)
            } else {
                (self.key + 1).min(keys.len().saturating_sub(1))
            };
            return;
        }
        let Some(current) = keys.get(self.key) else {
            self.key = 0;
            return;
        };
        let (cx, cy) = (
            i32::from(current.x * 2 + current.w),
            i32::from(current.y * 2 + current.h),
        );
        let next = keys
            .iter()
            .enumerate()
            .filter_map(|(i, k)| {
                let (dx, dy) = (i32::from(k.x * 2 + k.w) - cx, i32::from(k.y * 2 + k.h) - cy);
                let score = match code {
                    KeyCode::Left if dx < 0 => -dx + dy.abs() * 10,
                    KeyCode::Right if dx > 0 => dx + dy.abs() * 10,
                    KeyCode::Up if dy < 0 => -dy * 10 + dx.abs(),
                    KeyCode::Down if dy > 0 => dy * 10 + dx.abs(),
                    _ => return None,
                };
                Some((score, i))
            })
            .min();
        if let Some((_, i)) = next {
            self.key = i;
        }
    }
    fn normal_key(&mut self, k: KeyEvent) -> Effect {
        if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
            return self.quit();
        }
        match k.code {
            KeyCode::Char('q') => return self.quit(),
            KeyCode::Esc => {}
            KeyCode::Tab => {
                self.focus = if self.show_layers {
                    (self.focus + 1) % 3
                } else if self.focus == 1 {
                    2
                } else {
                    1
                }
            }
            KeyCode::BackTab => {
                self.focus = if self.show_layers {
                    (self.focus + 2) % 3
                } else if self.focus == 1 {
                    2
                } else {
                    1
                }
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down => {
                if self.focus == 0 {
                    self.show_layers = true;
                    let next = if matches!(k.code, KeyCode::Left | KeyCode::Up) {
                        self.layer.saturating_sub(1)
                    } else {
                        (self.layer + 1).min(self.layer_count() - 1)
                    };
                    self.layer = next;
                } else if self.focus == 2 {
                    let next = if matches!(k.code, KeyCode::Left | KeyCode::Up) {
                        self.row.saturating_sub(1)
                    } else {
                        (self.row + 1).min(self.devices.len().saturating_sub(1))
                    };
                    self.switch_device(next);
                } else {
                    self.move_key(k.code);
                }
            }
            KeyCode::Char('[') => {
                self.layer = self.layer.saturating_sub(1);
                self.show_layers |= self.layer > 0;
            }
            KeyCode::Char(']') => {
                self.layer = (self.layer + 1).min(self.layer_count() - 1);
                self.show_layers |= self.layer > 0;
            }
            KeyCode::Enter if self.focus == 2 => {
                return self.normal_key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE));
            }
            KeyCode::Enter | KeyCode::Char('m') => self.pick_output(),
            KeyCode::Char('i') => self.set_output("inherit".into()),
            KeyCode::Char('b') => self.picker(
                "Keyboard · IDs affect all matching devices",
                Purpose::Device,
                self.devices
                    .iter()
                    .map(|d| {
                        (
                            format!(
                                "{} · {}{}",
                                d.name,
                                d.id,
                                if d.connected { "" } else { " · disconnected" }
                            ),
                            d.fingerprint.clone(),
                        )
                    })
                    .collect(),
            ),
            KeyCode::Char('v') => self.picker(
                "Physical layout · presentation only",
                Purpose::Layout,
                LayoutKind::all()
                    .iter()
                    .map(|l| (l.label().into(), l.id().into()))
                    .collect(),
            ),
            KeyCode::Char('h') => self.pick_hold(),
            KeyCode::Char('P') => self.pick_preset(),
            KeyCode::Char('l') => self.choose_layer(),
            KeyCode::Char('o') => self.layer_settings(),
            KeyCode::Char('n') | KeyCode::Char('+') => {
                self.pending_hold = None;
                self.mode = Mode::Name {
                    action: NameAction::New,
                    value: String::new(),
                }
            }
            KeyCode::Char('N') if self.layer > 0 => {
                self.mode = Mode::Name {
                    action: NameAction::Duplicate,
                    value: self
                        .layer()
                        .map(|l| format!("{} copy", l.name))
                        .unwrap_or_default(),
                }
            }
            KeyCode::Char('r') if self.layer > 0 => {
                self.mode = Mode::Name {
                    action: NameAction::Rename,
                    value: self.layer().map(|l| l.name.clone()).unwrap_or_default(),
                }
            }
            KeyCode::Char('X') if self.layer > 0 => {
                self.mode = Mode::Confirm(Confirmation::DeleteLayer)
            }
            KeyCode::Char('x') => self.mode = Mode::Confirm(Confirmation::RemoveDevice),
            KeyCode::Char('z') => {
                if let Some(cfg) = self.history.pop() {
                    self.redo.push(self.cfg.clone());
                    self.cfg = cfg;
                    self.layer = self.layer.min(self.layer_count() - 1);
                }
            }
            KeyCode::Char('y') => {
                if let Some(cfg) = self.redo.pop() {
                    self.history.push(self.cfg.clone());
                    self.cfg = cfg;
                    self.layer = self.layer.min(self.layer_count() - 1);
                }
            }
            KeyCode::Char('p') => {
                self.feedback.clear();
                self.mode = Mode::Capture(Purpose::Source);
            }
            KeyCode::Char('c') => {
                self.feedback.clear();
                self.mode = Mode::Capture(Purpose::Output);
            }
            KeyCode::Char('t') => {
                self.testing = true;
                self.feedback.clear();
                self.message="Test input received by this terminal. Draft changes are not active. Escape finishes testing.".into();
            }
            KeyCode::Char('s') => return Effect::Save,
            KeyCode::Char('a') => return Effect::Review,
            KeyCode::Char('d') => self.mode = Mode::Confirm(Confirmation::Disable),
            KeyCode::Char('?') | KeyCode::F(1) => {
                self.help_offset = 0;
                self.mode = Mode::Help;
            }
            _ => {}
        }
        Effect::None
    }
    pub fn event(&mut self, event: Event) -> Effect {
        self.quit_after_save = false;
        if matches!(event, Event::FocusLost | Event::Resize(_, _)) {
            self.feedback.clear();
        }
        if let Some((_, start)) = &self.preview
            && !matches!(self.mode, Mode::Error { .. })
        {
            if let Event::Key(k) = event
                && k.kind == KeyEventKind::Press
            {
                return match k.code {
                    KeyCode::Char('k') => Effect::Confirm,
                    KeyCode::Char('r') => Effect::Revert,
                    KeyCode::Char('q') => Effect::Quit,
                    KeyCode::Esc => {
                        self.leave_preview();
                        Effect::None
                    }
                    KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                        Effect::Quit
                    }
                    _ => Effect::None,
                };
            }
            if let Event::Mouse(m) = event
                && m.kind == MouseEventKind::Down(MouseButton::Left)
                && let Some((_, hit)) = self
                    .hits
                    .iter()
                    .find(|(r, _)| r.contains((m.column, m.row).into()))
                    .copied()
            {
                return match hit {
                    Hit::Keep => Effect::Confirm,
                    Hit::Revert => Effect::Revert,
                    Hit::BackToEditor => {
                        self.leave_preview();
                        Effect::None
                    }
                    _ => Effect::None,
                };
            }
            if start.elapsed() > Duration::from_secs(45) {
                self.message = "Estimated test time elapsed. Revert/Keep asks helper for actual transaction state.".into();
            }
            return Effect::None;
        }
        if self.testing
            && let Event::Key(key) = event
        {
            if key.kind == KeyEventKind::Press
                && (key.code == KeyCode::Esc
                    || (key.code == KeyCode::Char('c')
                        && key.modifiers.contains(KeyModifiers::CONTROL)))
            {
                self.testing = false;
                self.feedback.clear();
                self.message = "Input test finished. Select a key to edit.".into();
            }
            return Effect::None;
        }
        if let Event::Mouse(mouse) = event {
            if mouse.kind == MouseEventKind::Down(MouseButton::Left)
                && let Some((_, hit)) = self
                    .hits
                    .iter()
                    .find(|(r, _)| r.contains((mouse.column, mouse.row).into()))
                    .copied()
            {
                if !matches!(hit, Hit::TestKeys) {
                    self.testing = false;
                    self.feedback.clear();
                }
                return match hit {
                    Hit::TestKeys => {
                        self.testing = !self.testing;
                        self.feedback.clear();
                        self.message=if self.testing{"Test input received by this terminal. Draft changes are not active. Escape finishes testing."}else{"Input test finished."}.into();
                        Effect::None
                    }
                    Hit::Cancel => {
                        self.mode = Mode::Normal;
                        self.pending_hold = None;
                        self.feedback.clear();
                        Effect::None
                    }
                    Hit::Accept => self.event(Event::Key(KeyEvent::new(
                        KeyCode::Enter,
                        KeyModifiers::NONE,
                    ))),
                    Hit::ConfirmYes => {
                        if let Mode::Confirm(action) = self.mode {
                            self.mode = Mode::Normal;
                            self.confirm(action)
                        } else {
                            Effect::None
                        }
                    }
                    Hit::SaveQuit => {
                        self.mode = Mode::Normal;
                        self.quit_after_save = true;
                        Effect::Save
                    }
                    Hit::Choice(index) => {
                        let picked = if let Mode::Picker {
                            purpose,
                            choices,
                            query,
                            ..
                        } = &self.mode
                        {
                            choices
                                .iter()
                                .filter(|(label, _)| {
                                    label.to_lowercase().contains(&query.to_lowercase())
                                })
                                .nth(index)
                                .map(|(_, value)| (*purpose, value.clone()))
                        } else {
                            None
                        };
                        if let Some((purpose, value)) = picked {
                            self.mode = Mode::Normal;
                            self.picked(purpose, value)
                        } else {
                            Effect::None
                        }
                    }
                    Hit::Action(row) => {
                        self.mode = Mode::Normal;
                        self.action(row)
                    }
                    Hit::Key(i) => {
                        self.key = i;
                        self.focus = 1;
                        self.message = format!(
                            "{} selected. Choose Change key to set what it sends.",
                            key_name(&self.source())
                        );
                        Effect::None
                    }
                    Hit::Layer(i) => {
                        self.layer = i;
                        self.show_layers = i > 0;
                        self.focus = 0;
                        Effect::None
                    }
                    Hit::Device => {
                        self.normal_key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE))
                    }
                    Hit::Layout => {
                        self.normal_key(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE))
                    }
                    Hit::Add => {
                        self.normal_key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE))
                    }
                    Hit::Save => Effect::Save,
                    Hit::Review => Effect::Review,
                    Hit::Edit => {
                        self.pick_output();
                        Effect::None
                    }
                    Hit::Inherit => {
                        self.set_output("inherit".into());
                        Effect::None
                    }
                    Hit::Layers => {
                        self.choose_layer();
                        Effect::None
                    }
                    Hit::LayerSelect => {
                        self.layer_picker();
                        Effect::None
                    }
                    Hit::Apply => Effect::Apply,
                    Hit::LayerSettings => {
                        self.layer_settings();
                        Effect::None
                    }
                    Hit::PickSource => {
                        self.feedback.clear();
                        self.mode = Mode::Capture(Purpose::Source);
                        Effect::None
                    }
                    Hit::Undo => {
                        self.normal_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::NONE))
                    }
                    Hit::Help => {
                        self.help_offset = 0;
                        self.mode = Mode::Help;
                        Effect::None
                    }
                    _ => Effect::None,
                };
            }
            return Effect::None;
        }
        let Event::Key(key) = event else {
            return Effect::None;
        };
        if key.kind != KeyEventKind::Press {
            return Effect::None;
        }
        let mode = std::mem::replace(&mut self.mode, Mode::Normal);
        if !matches!(mode, Mode::Normal)
            && key.modifiers.contains(KeyModifiers::CONTROL)
            && key.code == KeyCode::Char('c')
        {
            self.feedback.clear();
            self.pending_hold = None;
            return Effect::None;
        }
        match mode {
            Mode::Normal => self.normal_key(key),
            Mode::Actions { mut row } => {
                let count = if self.layer == 0 { 5 } else { 4 };
                match key.code {
                    KeyCode::Esc => return Effect::None,
                    KeyCode::Up => row = row.saturating_sub(1),
                    KeyCode::Down | KeyCode::Tab => row = (row + 1) % count,
                    KeyCode::Enter => return self.action(row),
                    KeyCode::Char(c @ '1'..='5') if (c as u8 - b'1') < count as u8 => {
                        return self.action((c as u8 - b'1') as usize);
                    }
                    _ => {}
                }
                self.mode = Mode::Actions { row };
                Effect::None
            }
            Mode::Picker {
                title,
                purpose,
                choices,
                mut query,
                mut row,
            } => {
                let filtered: Vec<_> = choices
                    .iter()
                    .filter(|(label, _)| label.to_lowercase().contains(&query.to_lowercase()))
                    .collect();
                if key.code == KeyCode::Esc
                    || (key.code == KeyCode::Char('c')
                        && key.modifiers.contains(KeyModifiers::CONTROL))
                {
                    return Effect::None;
                }
                if key.code == KeyCode::Enter
                    && let Some((_, value)) = filtered.get(row)
                {
                    return self.picked(purpose, value.clone());
                }
                match key.code {
                    KeyCode::Down => row = (row + 1).min(filtered.len().saturating_sub(1)),
                    KeyCode::Up => row = row.saturating_sub(1),
                    KeyCode::Backspace => {
                        query.pop();
                        row = 0;
                    }
                    KeyCode::Char(c) if query.len() < 64 && !c.is_control() => {
                        query.push(c);
                        row = 0;
                    }
                    _ => {}
                }
                self.mode = Mode::Picker {
                    title,
                    purpose,
                    choices,
                    query,
                    row,
                };
                Effect::None
            }
            Mode::Name { action, mut value } => {
                match key.code {
                    KeyCode::Esc => {
                        self.pending_hold = None;
                        return Effect::None;
                    }
                    KeyCode::Enter => {
                        self.name_layer(action, value);
                        return Effect::None;
                    }
                    KeyCode::Backspace => {
                        value.pop();
                    }
                    KeyCode::Char(c) if value.len() + c.len_utf8() <= 64 && !c.is_control() => {
                        value.push(c)
                    }
                    _ => {}
                }
                self.mode = Mode::Name { action, value };
                Effect::None
            }
            Mode::Confirm(action) => match key.code {
                KeyCode::Char('y') => self.confirm(action),
                KeyCode::Char('s') if matches!(action, Confirmation::Quit) => {
                    self.quit_after_save = true;
                    Effect::Save
                }
                KeyCode::Esc | KeyCode::Char('n') => Effect::None,
                _ => {
                    self.mode = Mode::Confirm(action);
                    Effect::None
                }
            },
            Mode::Capture(purpose) => {
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                    self.feedback.clear();
                    return Effect::None;
                }
                if let Some(candidate) = canonical_key(key) {
                    self.mode = Mode::Candidate(purpose, candidate);
                } else {
                    self.message =
                        "Ambiguous/unsupported terminal key; use diagram or named-key picker."
                            .into();
                    self.mode = Mode::Capture(purpose);
                }
                Effect::None
            }
            Mode::Candidate(purpose, value) => match key.code {
                KeyCode::Enter => self.picked(purpose, value),
                KeyCode::Esc => {
                    self.feedback.clear();
                    Effect::None
                }
                _ => {
                    self.mode = Mode::Candidate(purpose, value);
                    Effect::None
                }
            },
            Mode::Review { text, mut offset } => {
                match key.code {
                    KeyCode::Esc => return Effect::None,
                    KeyCode::Char('A') => return Effect::Apply,
                    KeyCode::Down => offset = offset.saturating_add(1),
                    KeyCode::Up => offset = offset.saturating_sub(1),
                    KeyCode::PageDown => offset = offset.saturating_add(10),
                    KeyCode::PageUp => offset = offset.saturating_sub(10),
                    _ => {}
                }
                self.mode = Mode::Review { text, offset };
                Effect::None
            }
            Mode::Help => {
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('?') => return Effect::None,
                    KeyCode::Down => self.help_offset = self.help_offset.saturating_add(1),
                    KeyCode::Up => self.help_offset = self.help_offset.saturating_sub(1),
                    KeyCode::PageDown => self.help_offset = self.help_offset.saturating_add(8),
                    KeyCode::PageUp => self.help_offset = self.help_offset.saturating_sub(8),
                    _ => {}
                }
                self.mode = Mode::Help;
                Effect::None
            }
            Mode::Error { text, mut offset } => {
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => return Effect::None,
                    KeyCode::Down => offset = offset.saturating_add(1),
                    KeyCode::Up => offset = offset.saturating_sub(1),
                    KeyCode::PageDown => offset = offset.saturating_add(10),
                    KeyCode::PageUp => offset = offset.saturating_sub(10),
                    _ => {}
                }
                self.mode = Mode::Error { text, offset };
                Effect::None
            }
        }
    }
    fn border(&self) -> ratatui::symbols::border::Set<'_> {
        if self.ascii {
            ratatui::symbols::border::Set {
                top_left: "+",
                top_right: "+",
                bottom_left: "+",
                bottom_right: "+",
                vertical_left: "|",
                vertical_right: "|",
                horizontal_top: "-",
                horizontal_bottom: "-",
            }
        } else {
            ratatui::symbols::border::ROUNDED
        }
    }
    fn icon<'a>(&self, unicode: &'a str, ascii: &'a str) -> &'a str {
        if self.ascii { ascii } else { unicode }
    }
    fn button(&mut self, f: &mut Frame, rect: Rect, label: &str, hit: Hit, primary: bool) {
        let rect = rect.intersection(f.area());
        if rect.is_empty() {
            return;
        }
        let style = if primary {
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else {
            Style::default().fg(Color::Cyan)
        };
        f.render_widget(Paragraph::new(label).style(style), rect);
        self.hits.push((rect, hit));
    }
    fn text(&self, f: &mut Frame, rect: Rect, text: impl Into<String>, style: Style) {
        let rect = rect.intersection(f.area());
        if !rect.is_empty() {
            f.render_widget(Paragraph::new(text.into()).style(style), rect);
        }
    }
    fn behavior(&self, source: &str) -> String {
        if let Some(layer) = self
            .assignment()
            .and_then(|a| a.profile.layers.iter().find(|l| l.hold == source))
        {
            return format!("Hold {}", layer.name);
        }
        self.mappings()
            .and_then(|m| m.get(source))
            .or_else(|| {
                self.assignment()
                    .and_then(|a| a.profile.mappings.get(source))
            })
            .map(|key| key_name(key))
            .unwrap_or_else(|| key_name(source))
    }
    fn layer_picker(&mut self) {
        let mut choices = vec![("Normal keys — everyday remapping".into(), "0".into())];
        if let Some(a) = self.assignment() {
            choices.extend(a.profile.layers.iter().enumerate().map(|(i, l)| {
                (
                    format!(
                        "{} — hold {}",
                        l.name,
                        if l.hold.is_empty() {
                            "not assigned".into()
                        } else {
                            key_name(&l.hold)
                        }
                    ),
                    (i + 1).to_string(),
                )
            }));
        }
        self.picker("Choose a key set", Purpose::LayerSelect, choices);
    }
    pub fn draw(&mut self, f: &mut Frame) {
        self.hits.clear();
        let area = f.area();
        if area.width < 36 || area.height < 16 {
            self.text(
                f,
                area,
                "Enlarge to 36 × 16 to edit.\nYour draft is retained.\ns Save · q Quit",
                Style::default(),
            );
            return;
        }
        let sections = Layout::vertical([
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Min(1),
            Constraint::Length(5),
            Constraint::Length(3),
        ])
        .split(area);
        let header = sections[0];
        let nav = sections[1];
        let body = sections[2];
        let status = if self.dirty() {
            format!("{} Unsaved draft", self.icon("●", "*"))
        } else {
            format!("{} Draft saved", self.icon("✓", "+"))
        };
        let badge_width = Line::from(status.as_str()).width() as u16;
        let brand = format!(
            "{} KEYBOARD STUDIO{}",
            self.icon("⌨", "[::]"),
            if self.demo { "  /  DEMO" } else { "" }
        );
        self.text(
            f,
            Rect::new(
                header.x,
                header.y,
                header.width.saturating_sub(badge_width + 1),
                1,
            ),
            brand,
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        );
        self.text(
            f,
            Rect::new(
                header.right().saturating_sub(badge_width),
                header.y,
                badge_width,
                1,
            ),
            status,
            Style::default().fg(if self.dirty() {
                Color::Yellow
            } else {
                Color::Green
            }),
        );
        let device = self
            .devices
            .get(self.row)
            .map(|d| {
                format!(
                    "{}{}",
                    d.name,
                    if d.connected { "" } else { " (disconnected)" }
                )
            })
            .unwrap_or_else(|| "Choose a keyboard".into());
        let (layout, provenance) = self.current_layout();
        let device_width = if header.width >= 50 {
            header.width.saturating_sub(24).min(68)
        } else {
            header.width
        };
        self.button(
            f,
            Rect::new(header.x, header.y + 1, device_width, 1),
            &format!("[ {} {} ]", device, self.icon("▾", "v")),
            Hit::Device,
            self.focus == 2,
        );
        if header.width >= 50 {
            let selector_width = header.width.saturating_sub(device_width + 1);
            let suggested = format!("[ {} · suggested {} ]", layout.label(), self.icon("▾", "v"));
            let selector = if provenance == "generic approximation"
                && Line::from(suggested.as_str()).width() <= selector_width as usize
            {
                suggested
            } else {
                format!("[ {} {} ]", layout.label(), self.icon("▾", "v"))
            };
            self.button(
                f,
                Rect::new(header.x + device_width + 1, header.y + 1, selector_width, 1),
                &selector,
                Hit::Layout,
                false,
            );
        }
        let normal_label = format!(" {} Normal keys ", self.icon("▦", "="));
        let layer_count = self.layer_count() - 1;
        let layer_label = if nav.width < 50 {
            format!("[ {} Layers ]", self.icon("▱", "+"))
        } else {
            format!(
                "[ {} Layers ({layer_count}) {} ]",
                self.icon("▱", "+"),
                self.icon("▾", "v")
            )
        };
        self.button(
            f,
            Rect::new(nav.x, nav.y, 17.min(nav.width), 1),
            &normal_label,
            Hit::Layer(0),
            self.layer == 0,
        );
        self.button(
            f,
            Rect::new(nav.x + 19, nav.y, nav.width.saturating_sub(19).min(28), 1),
            &layer_label,
            Hit::Layers,
            self.show_layers,
        );
        if self.show_layers {
            let available = nav.width.saturating_sub(29);
            let layers: Vec<_> = self
                .assignment()
                .map(|a| a.profile.layers.iter().map(|l| l.name.clone()).collect())
                .unwrap_or_default();
            let total: usize = layers
                .iter()
                .map(|name| Line::from(name.as_str()).width() + 4)
                .sum();
            if total <= available as usize {
                let mut x = nav.x;
                for (i, name) in layers.iter().enumerate() {
                    let label = format!(" {name} ");
                    let width = (Line::from(label.as_str()).width() as u16 + 1)
                        .min(nav.right().saturating_sub(x));
                    self.button(
                        f,
                        Rect::new(x, nav.y + 1, width, 1),
                        &label,
                        Hit::Layer(i + 1),
                        self.layer == i + 1,
                    );
                    x += width;
                }
            } else {
                let current = self
                    .layer()
                    .map(|l| l.name.as_str())
                    .unwrap_or("Choose a layer");
                self.button(
                    f,
                    Rect::new(nav.x, nav.y + 1, available, 1),
                    &format!("[ {current} {} ]", self.icon("▾", "v")),
                    Hit::LayerSelect,
                    false,
                );
            }
            self.button(
                f,
                Rect::new(nav.right().saturating_sub(27), nav.y + 1, 13, 1),
                "[ + New ]",
                Hit::Add,
                false,
            );
            self.button(
                f,
                Rect::new(nav.right().saturating_sub(14), nav.y + 1, 14, 1),
                "[ Settings ]",
                Hit::LayerSettings,
                false,
            );
        } else {
            self.text(
                f,
                Rect::new(nav.x, nav.y + 1, nav.width, 1),
                if provenance == "generic approximation" {
                    "Suggested keyboard shape. Choose Layout if it differs from yours."
                } else {
                    "Remap any key or modifier. Layers are optional."
                },
                Style::default(),
            );
        }

        let keys = layout.keys();
        self.key = self.key.min(keys.len().saturating_sub(1));
        let max_x = keys.iter().map(|k| k.x + k.w).max().unwrap_or(1);
        let max_y = keys
            .iter()
            .map(|k| compressed_y(k.y, layout) + k.h)
            .max()
            .unwrap_or(1);
        let bordered_unit = [6, 5]
            .into_iter()
            .find(|unit| body.width >= max_x * unit / 4 && body.height > max_y * 3 / 4);
        let cap_rows = if bordered_unit.is_some() { 3 } else { 1 };
        let unit = bordered_unit.unwrap_or(4);
        let keyboard_width = max_x * unit / 4;
        let keyboard_height = max_y * cap_rows / 4;
        let drawn =
            body.width >= keyboard_width && body.height > keyboard_height && body.width >= 76;
        self.list_view = !drawn;
        let title = if self.layer == 0 {
            format!("{} 1  SELECT A KEY", self.icon("◎", "o"))
        } else {
            self.layer()
                .map(|l| {
                    format!(
                        "{}  {} · active while holding {}",
                        self.icon("▱", "+"),
                        l.name,
                        if l.hold.is_empty() {
                            "choose a hold key in Settings".into()
                        } else {
                            key_name(&l.hold)
                        }
                    )
                })
                .unwrap_or_default()
        };
        self.text(
            f,
            Rect::new(body.x, body.y, body.width.saturating_sub(20), 1),
            title,
            Style::default().add_modifier(Modifier::BOLD),
        );
        self.button(
            f,
            Rect::new(body.right().saturating_sub(19), body.y, 19, 1),
            &if self.testing {
                "[ Stop key test ]".into()
            } else {
                format!("[ {} Test keys ]", self.icon("▷", ">"))
            },
            Hit::TestKeys,
            self.testing,
        );
        if drawn {
            let ox = body.x + (body.width - keyboard_width) / 2;
            let oy = body.y + 1 + body.height.saturating_sub(keyboard_height + 1) / 2;
            for (i, k) in keys.iter().enumerate() {
                // The five-column tier needs the full span for a three-cell legend
                // between its borders; wider caps can afford an extra gap.
                let width = (k.x + k.w) * unit / 4 - k.x * unit / 4;
                let rect = Rect::new(
                    ox + k.x * unit / 4,
                    oy + compressed_y(k.y, layout) * cap_rows / 4,
                    width.saturating_sub(u16::from(unit != 5)).max(3),
                    (k.h * cap_rows / 4).max(1),
                )
                .intersection(body);
                let selected = i == self.key;
                let pressed = self.testing
                    && matches!(self.mode, Mode::Normal)
                    && self.feedback.active(k.code);
                let changed = self.mappings().is_some_and(|m| m.contains_key(k.code));
                let trigger = self
                    .assignment()
                    .and_then(|a| a.profile.layers.iter().find(|l| l.hold == k.code));
                let style = if selected {
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD | Modifier::REVERSED)
                } else if pressed {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::REVERSED)
                } else if changed {
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD)
                } else if trigger.is_some() {
                    Style::default().fg(Color::Magenta)
                } else {
                    Style::default()
                };
                let legend = cap_name(k.code, self.ascii);
                if cap_rows == 3 {
                    let output = self.mappings().and_then(|m| m.get(k.code));
                    let title = if changed || trigger.is_some() {
                        legend.clone()
                    } else if selected {
                        ">".into()
                    } else {
                        String::new()
                    };
                    let content = if let Some(output) = output {
                        cap_name(output, self.ascii)
                    } else if trigger.is_some() {
                        "Hold".into()
                    } else {
                        legend
                    };
                    f.render_widget(
                        Paragraph::new(content)
                            .alignment(ratatui::layout::Alignment::Center)
                            .style(style)
                            .block(Block::bordered().border_set(self.border()).title(title)),
                        rect,
                    );
                } else {
                    let legend = cap_compact(k.code, self.ascii);
                    let text = if Line::from(legend.as_str()).width() == 1 {
                        if selected {
                            format!(">{legend}<")
                        } else {
                            format!("[{legend}]")
                        }
                    } else {
                        legend
                    };
                    f.render_widget(
                        Paragraph::new(text)
                            .alignment(ratatui::layout::Alignment::Center)
                            .style(style),
                        rect,
                    );
                }
                self.hits.push((rect, Hit::Key(i)));
            }
        } else {
            let rows = body.height.saturating_sub(2) as usize;
            let start = self
                .key
                .saturating_sub(rows / 2)
                .min(keys.len().saturating_sub(rows));
            self.text(
                f,
                Rect::new(body.x, body.y + 1, body.width, 1),
                "  Physical key              Sends",
                Style::default().fg(Color::Gray),
            );
            for (row, (i, k)) in keys.iter().enumerate().skip(start).take(rows).enumerate() {
                let rect = Rect::new(body.x, body.y + 2 + row as u16, body.width, 1);
                let label = format!(
                    "{} {:24} {}",
                    if i == self.key { ">" } else { " " },
                    key_name(k.code),
                    self.behavior(k.code)
                );
                let style = if i == self.key {
                    Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
                } else if self.mappings().is_some_and(|m| m.contains_key(k.code)) {
                    Style::default().fg(Color::Cyan)
                } else {
                    Style::default()
                };
                f.render_widget(Paragraph::new(label).style(style), rect);
                self.hits.push((rect, Hit::Key(i)));
            }
        }
        self.draw_inspector(f, sections[3]);
        let footer = sections[4];
        self.text(
            f,
            Rect::new(footer.x, footer.y, footer.width, 1),
            self.message.clone(),
            Style::default().fg(Color::Gray),
        );
        let mut x = footer.x;
        let controls = if footer.width < 72 {
            vec![
                (
                    format!("[ {} Review ]", self.icon("✓", "+")),
                    Hit::Review,
                    true,
                ),
                (
                    format!("[ {} Save ]", self.icon("↓", "v")),
                    Hit::Save,
                    false,
                ),
                ("[ ? Help ]".into(), Hit::Help, false),
            ]
        } else {
            vec![
                (
                    format!("[ {} Undo ]", self.icon("↶", "<")),
                    Hit::Undo,
                    false,
                ),
                (
                    format!("[ {} Save draft ]", self.icon("↓", "v")),
                    Hit::Save,
                    false,
                ),
                (
                    format!("[ {} Review & apply ]", self.icon("✓", "+")),
                    Hit::Review,
                    true,
                ),
                ("[ ? Help ]".into(), Hit::Help, false),
            ]
        };
        for (label, hit, primary) in controls {
            let w = Line::from(label.as_str()).width() as u16;
            if x + w <= footer.right() {
                self.button(f, Rect::new(x, footer.y + 1, w, 1), &label, hit, primary);
                x += w + 1;
            }
        }
        self.text(
            f,
            Rect::new(footer.x, footer.y + 2, footer.width, 1),
            "Click to select · Enter to change · arrows move · F1 help · q quit",
            Style::default().fg(Color::Gray),
        );
        if self.preview.is_some() {
            self.draw_preview(f, area);
        }
        if self.preview.is_none() || matches!(self.mode, Mode::Error { .. }) {
            self.draw_mode(f, area);
        }
        if self.ascii {
            for cell in &mut f.buffer_mut().content {
                let replacement = match cell.symbol() {
                    "─" | "━" => Some("-"),
                    "│" | "┃" => Some("|"),
                    "┌" | "┐" | "└" | "┘" | "╭" | "╮" | "╰" | "╯" => Some("+"),
                    "·" => Some("."),
                    "→" => Some(">"),
                    "←" | "↶" => Some("<"),
                    "↑" | "⇧" => Some("^"),
                    "↓" => Some("v"),
                    "✓" | "▱" => Some("+"),
                    "●" => Some("*"),
                    "⌨" | "▦" => Some("="),
                    "◎" => Some("o"),
                    "▾" => Some("v"),
                    "▷" => Some(">"),
                    "↔" => Some("="),
                    "×" => Some("x"),
                    _ => None,
                };
                if let Some(value) = replacement {
                    cell.set_symbol(value);
                }
            }
        }
        let _ = provenance;
    }
    fn draw_inspector(&mut self, f: &mut Frame, area: Rect) {
        let source = self.source();
        let output = self.behavior(&source);
        let title = format!(" {} 2  CHOOSE WHAT IT SENDS ", self.icon("↔", "<>"));
        f.render_widget(
            Block::bordered()
                .border_set(self.border())
                .title(title)
                .border_style(Style::default().fg(Color::Cyan)),
            area,
        );
        let inner = Rect::new(
            area.x + 2,
            area.y + 1,
            area.width.saturating_sub(4),
            area.height.saturating_sub(2),
        );
        let summary = format!(
            "[ {} ]  {}  [ {} ]",
            key_name(&source),
            self.icon("→", "->"),
            output
        );
        let split_summary = Line::from(summary.as_str()).width() > inner.width as usize;
        self.text(
            f,
            Rect::new(inner.x, inner.y, inner.width, 1),
            if split_summary {
                format!("This key: {}", key_name(&source))
            } else {
                summary
            },
            Style::default().add_modifier(Modifier::BOLD),
        );
        let explanation = if !valid_source(&source) {
            "This key stays available for emergency recovery.".into()
        } else if let Some(layer) = self
            .assignment()
            .and_then(|a| a.profile.layers.iter().find(|l| l.hold == source))
        {
            format!(
                "Holding this key activates {}. Its ordinary behavior is consumed.",
                layer.name
            )
        } else if self.mappings().is_some_and(|m| m.contains_key(&source)) {
            if self
                .mappings()
                .and_then(|m| m.get(&source))
                .is_some_and(|k| is_modifier(k))
            {
                format!("Hold {} to use {}.", key_name(&source), output)
            } else {
                format!("Pressing {} sends {}.", key_name(&source), output)
            }
        } else if self.layer == 0 {
            "Original behavior. Change it to any key or modifier.".into()
        } else {
            "Inherited behavior. Add an override for this layer only.".into()
        };
        self.text(
            f,
            Rect::new(inner.x, inner.y + 1, inner.width, 1),
            if split_summary {
                format!("Sends: {output}")
            } else {
                explanation
            },
            Style::default().fg(Color::Gray),
        );
        let controls = if valid_source(&source) {
            vec![
                (
                    format!("[ {} Change key ]", self.icon("↔", "<>")),
                    Hit::Edit,
                    true,
                ),
                (
                    format!(
                        "[ {} {} ]",
                        self.icon("↶", "<"),
                        if self.layer == 0 {
                            "Restore"
                        } else {
                            "Use normal"
                        }
                    ),
                    Hit::Inherit,
                    false,
                ),
                (
                    format!("[ {} Pick by pressing ]", self.icon("◎", "o")),
                    Hit::PickSource,
                    false,
                ),
            ]
        } else {
            vec![]
        };
        let mut x = inner.x;
        for (label, hit, primary) in controls {
            let width = Line::from(label.as_str()).width() as u16;
            if x + width <= inner.right() {
                self.button(f, Rect::new(x, inner.y + 2, width, 1), &label, hit, primary);
                x += width + 1;
            }
        }
        if !valid_source(&source) {
            self.text(
                f,
                Rect::new(inner.x, inner.y + 2, inner.width, 1),
                "Kept available for emergency recovery",
                Style::default().fg(Color::Gray),
            );
        }
    }
    fn draw_preview(&mut self, f: &mut Frame, area: Rect) {
        self.hits.clear();
        let rect = centered(area, 66, 12);
        f.render_widget(Clear, rect);
        let remaining = self
            .preview
            .as_ref()
            .map(|(_, at)| 45u64.saturating_sub(at.elapsed().as_secs()))
            .unwrap_or(0);
        let timing = if remaining == 0 {
            "Estimated test time elapsed.\nActual transaction state is unobserved.".to_owned()
        } else {
            format!("Independent rollback is due in approximately {remaining} seconds.")
        };
        let text = format!(
            "Try the changed keys in another application.\n\nKeep only if everything works as expected.\n{timing}\n\nEscape returns to the editor; rollback remains independently managed."
        );
        f.render_widget(
            Paragraph::new(text).wrap(Wrap { trim: false }).block(
                Block::bordered()
                    .border_set(self.border())
                    .title(" Test your keyboard "),
            ),
            rect,
        );
        let half = rect.width.saturating_sub(5) / 2;
        self.button(
            f,
            Rect::new(rect.x + 2, rect.bottom() - 3, half, 1),
            if half >= 20 {
                "[ ✓ Keep changes ]"
            } else {
                "[k Keep]"
            },
            Hit::Keep,
            true,
        );
        self.button(
            f,
            Rect::new(rect.x + 3 + half, rect.bottom() - 3, half, 1),
            if half >= 20 {
                "[ ↶ Revert now ]"
            } else {
                "[r Revert]"
            },
            Hit::Revert,
            false,
        );
        self.button(
            f,
            Rect::new(
                rect.x + 2,
                rect.bottom() - 2,
                22.min(rect.width.saturating_sub(4)),
                1,
            ),
            "[Esc Back to editor]",
            Hit::BackToEditor,
            false,
        );
    }
    fn draw_mode(&mut self, f: &mut Frame, area: Rect) {
        if matches!(self.mode, Mode::Normal) {
            return;
        }
        self.hits.clear();
        let rect = centered(
            area,
            72,
            if matches!(self.mode, Mode::Actions { .. }) {
                22
            } else {
                20
            },
        );
        let clear_area = if matches!(
            self.mode,
            Mode::Review { .. } | Mode::Error { .. } | Mode::Help
        ) {
            area
        } else {
            rect
        };
        f.render_widget(Clear, clear_area);
        let border = self.border();
        let mut deferred_buttons = Vec::new();
        match &self.mode {
            Mode::Actions { row } => {
                let source = key_name(&self.source());
                f.render_widget(
                    Block::bordered()
                        .border_set(border)
                        .title(format!(" Change {source} "))
                        .border_style(Style::default().fg(Color::Cyan)),
                    rect,
                );
                self.text(
                    f,
                    Rect::new(rect.x + 2, rect.y + 1, rect.width.saturating_sub(4), 1),
                    "What should this physical key do?",
                    Style::default().add_modifier(Modifier::BOLD),
                );
                let cards = [
                    (
                        format!("{} Send another key", self.icon("⌨", "=")),
                        "Letters, numbers, navigation and function keys",
                    ),
                    (
                        format!("{} Act as a modifier", self.icon("⇧", "^")),
                        "Control, Alt, Shift or Super / Windows",
                    ),
                    (
                        format!("{} Press the output key", self.icon("◎", "o")),
                        "Capture a key from this terminal",
                    ),
                    (
                        format!(
                            "{} {}",
                            self.icon("↶", "<"),
                            if self.layer == 0 {
                                "Restore original"
                            } else {
                                "Use normal mapping"
                            }
                        ),
                        if self.layer == 0 {
                            "Remove this key's override"
                        } else {
                            "Remove only this layer's override"
                        },
                    ),
                    (
                        format!("{} Hold a layer", self.icon("▱", "+")),
                        "Optional: a second set of key assignments",
                    ),
                ];
                let count = if self.layer == 0 { 5 } else { 4 };
                let step = if rect.height >= 20 { 3 } else { 2 };
                for (i, (label, description)) in cards.iter().take(count).enumerate() {
                    let y = rect.y + 3 + i as u16 * step;
                    if y + 2 >= rect.bottom() - 1 {
                        break;
                    }
                    let r = Rect::new(rect.x + 2, y, rect.width.saturating_sub(4), 2);
                    let style = if *row == i {
                        Style::default()
                            .fg(Color::Cyan)
                            .add_modifier(Modifier::REVERSED | Modifier::BOLD)
                    } else {
                        Style::default()
                    };
                    let text = vec![
                        Line::from(format!("{}  {label}", i + 1)),
                        Line::from(format!("   {description}"))
                            .style(Style::default().fg(Color::Gray)),
                    ];
                    f.render_widget(Paragraph::new(text).style(style), r);
                    self.hits.push((r, Hit::Action(i)));
                }
            }
            Mode::Picker {
                title,
                choices,
                query,
                row,
                ..
            } => {
                f.render_widget(
                    Block::bordered()
                        .border_set(border)
                        .title(format!(" {title} "))
                        .border_style(Style::default().fg(Color::Cyan)),
                    rect,
                );
                self.text(
                    f,
                    Rect::new(rect.x + 2, rect.y + 1, rect.width.saturating_sub(4), 1),
                    format!("{} Search: {query}_", self.icon("⌕", "/")),
                    Style::default().fg(Color::Cyan),
                );
                self.text(
                    f,
                    Rect::new(rect.x + 2, rect.y + 2, rect.width.saturating_sub(4), 1),
                    "Click a choice, or use arrows and Enter.",
                    Style::default().fg(Color::Gray),
                );
                let filtered: Vec<_> = choices
                    .iter()
                    .filter(|(s, _)| s.to_lowercase().contains(&query.to_lowercase()))
                    .collect();
                let count = rect.height.saturating_sub(7) as usize;
                let start = row
                    .saturating_sub(count / 2)
                    .min(filtered.len().saturating_sub(count));
                for (i, (label, _)) in filtered.iter().enumerate().skip(start).take(count) {
                    let r = Rect::new(
                        rect.x + 2,
                        rect.y + 4 + (i - start) as u16,
                        rect.width.saturating_sub(4),
                        1,
                    );
                    let style = if i == *row {
                        Style::default()
                            .fg(Color::Cyan)
                            .add_modifier(Modifier::REVERSED | Modifier::BOLD)
                    } else {
                        Style::default()
                    };
                    f.render_widget(
                        Paragraph::new(format!("{} {label}", if i == *row { ">" } else { " " }))
                            .style(style),
                        r,
                    );
                    self.hits.push((r, Hit::Choice(i)));
                }
                if filtered.is_empty() {
                    self.text(
                        f,
                        Rect::new(rect.x + 2, rect.y + 5, rect.width.saturating_sub(4), 1),
                        "No matches. Backspace to change your search.",
                        Style::default(),
                    );
                }
            }
            Mode::Name { value, .. } => {
                f.render_widget(Paragraph::new(format!("Give this optional key layer a name.\n\n{value}_\n\nChoose a hold key in Layer settings next.")).wrap(Wrap{trim:false}).block(Block::bordered().border_set(border).title(" Name this layer ")),rect);
                deferred_buttons.push((
                    rect.x + 2,
                    rect.bottom() - 3,
                    20,
                    "[ Create / save ]".to_owned(),
                    Hit::Accept,
                    true,
                ));
            }
            Mode::Confirm(action) => {
                let (title, message) = match action {
                    Confirmation::Quit => (
                        "Unsaved changes",
                        "Save your draft before leaving?\nYour active keyboard is unchanged.",
                    ),
                    Confirmation::DeleteLayer => (
                        "Delete layer",
                        "Remove this layer, its trigger and its overrides?\nYou can undo this draft change.",
                    ),
                    Confirmation::RemoveDevice => (
                        "Restore keyboard",
                        "Remove every draft remap for this keyboard?\nReview and apply to restore active mappings.",
                    ),
                    Confirmation::Preset(_) => (
                        "Replace layer mappings",
                        "Replace this layer's overrides with the preset?\nNormal key mappings stay unchanged.",
                    ),
                    Confirmation::Disable => (
                        "Disable active remaps",
                        "Remove this tool's active keyboard remapping?\nOther keyboard configuration stays unchanged.",
                    ),
                };
                f.render_widget(
                    Paragraph::new(message).wrap(Wrap { trim: false }).block(
                        Block::bordered()
                            .border_set(border)
                            .title(format!(" {title} ")),
                    ),
                    rect,
                );
                if matches!(action, Confirmation::Quit) {
                    deferred_buttons.push((
                        rect.x + 2,
                        rect.y + 5,
                        22,
                        "[ Save draft & exit ]".into(),
                        Hit::SaveQuit,
                        true,
                    ));
                    deferred_buttons.push((
                        rect.x + 2,
                        rect.y + 7,
                        22,
                        "[ Discard & exit ]".into(),
                        Hit::ConfirmYes,
                        false,
                    ));
                } else {
                    deferred_buttons.push((
                        rect.x + 2,
                        rect.y + 5,
                        24,
                        "[ Yes, continue ]".into(),
                        Hit::ConfirmYes,
                        true,
                    ));
                }
            }
            Mode::Capture(purpose) => {
                f.render_widget(Paragraph::new(format!("Press {}.\n\nThe next received key becomes a candidate.\nThen confirm its name before assigning it.\n\nCtrl+C cancels. Enter and Escape are keys here.\n\nTerminal capture receives logical input after\nremapping; use the diagram if it is ambiguous.",if *purpose==Purpose::Source{"the key you want to select"}else{"the key you want this key to send"})).block(Block::bordered().border_set(border).title(" Pick by pressing ")),rect);
            }
            Mode::Candidate(_, value) => {
                f.render_widget(Paragraph::new(format!("{}\n\nUse this key?\n\nThis was received from the terminal; check that\nit matches the key you intended.",key_name(value))).block(Block::bordered().border_set(border).title(" Confirm captured key ")),rect);
                deferred_buttons.push((
                    rect.x + 2,
                    rect.y + 8,
                    20,
                    "[ Use this key ]".into(),
                    Hit::Accept,
                    true,
                ));
            }
            Mode::Review { text, offset } => {
                f.render_widget(
                    Paragraph::new(text.as_str())
                        .wrap(Wrap { trim: false })
                        .scroll((*offset, 0))
                        .block(
                            Block::bordered()
                                .border_set(border)
                                .title(" Review changes · arrows scroll · A test · Esc back "),
                        ),
                    area,
                );
                self.button(
                    f,
                    Rect::new(area.right().saturating_sub(22), area.bottom() - 2, 20, 1),
                    "[ Start 45s test ]",
                    Hit::Apply,
                    true,
                );
                return;
            }
            Mode::Error { text, offset } => {
                f.render_widget(
                    Paragraph::new(text.as_str())
                        .wrap(Wrap { trim: false })
                        .scroll((*offset, 0))
                        .block(
                            Block::bordered()
                                .border_set(border)
                                .title(" Details · arrows scroll · Esc back "),
                        ),
                    area,
                );
                self.button(
                    f,
                    Rect::new(area.right().saturating_sub(14), area.bottom() - 2, 12, 1),
                    "[ Close ]",
                    Hit::Cancel,
                    false,
                );
                return;
            }
            Mode::Help => {
                let d = self.devices.get(self.row);
                let details = format!(
                    "NORMAL REMAPPING\nSelect a physical key. Enter opens Change key.\nChoose Key, Modifier, Capture or Restore.\n\nOPTIONAL LAYERS\nOpen Layers, create a named layer, then Settings\nto choose any supported hold key. Holding it\nconsumes that key's ordinary behavior.\n\nSHORTCUTS\nb Keyboard  v Layout  l Layers  o Layer settings\nn New layer  h Hold key  P Preset  z Undo  y Redo\np Select by pressing  c Capture output\ns Save draft  a Review  q Quit  Ctrl+Z Suspend\n\nDevice scope: {}\n{}\nKeyboard geometry: {}.",
                    d.map(|d| d.id.as_str()).unwrap_or("none"),
                    self.feedback.label(),
                    self.current_layout().1
                );
                f.render_widget(
                    Paragraph::new(details)
                        .wrap(Wrap { trim: false })
                        .scroll((self.help_offset, 0))
                        .block(
                            Block::bordered()
                                .border_set(border)
                                .title(" Help · arrows scroll · Escape to close "),
                        ),
                    area,
                );
                self.button(
                    f,
                    Rect::new(area.right().saturating_sub(14), area.bottom() - 2, 12, 1),
                    "[ Close ]",
                    Hit::Cancel,
                    false,
                );
                return;
            }
            Mode::Normal => return,
        }
        for (x, y, w, label, hit, primary) in deferred_buttons {
            self.button(f, Rect::new(x, y, w, 1), &label, hit, primary);
        }
        self.button(
            f,
            Rect::new(rect.right().saturating_sub(15), rect.bottom() - 2, 13, 1),
            "[Esc Cancel]",
            Hit::Cancel,
            false,
        );
    }
}
fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let w = area.width.min(width);
    let h = area.height.min(height);
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}
fn compressed_y(y: u16, layout: LayoutKind) -> u16 {
    if layout != LayoutKind::Ansi60 && y >= 8 {
        y - 4
    } else {
        y
    }
}
fn is_modifier(key: &str) -> bool {
    matches!(
        key,
        "leftcontrol"
            | "rightcontrol"
            | "leftalt"
            | "rightalt"
            | "leftshift"
            | "rightshift"
            | "leftmeta"
            | "rightmeta"
    )
}
pub fn key_name(key: &str) -> String {
    match key {
        "leftcontrol" => "Left Ctrl",
        "rightcontrol" => "Right Ctrl",
        "leftalt" => "Left Alt",
        "rightalt" => "Right Alt",
        "leftshift" => "Left Shift",
        "rightshift" => "Right Shift",
        "leftmeta" => "Left Super / Windows",
        "rightmeta" => "Right Super / Windows",
        "capslock" => "Caps Lock",
        "numlock" => "Num Lock",
        "scrolllock" => "Scroll Lock",
        "sysrq" | "printscreen" => "Print Screen",
        "pause" => "Pause",
        "space" => "Space",
        "enter" => "Enter",
        "esc" => "Escape",
        "backspace" => "Backspace",
        "tab" => "Tab",
        "pageup" => "Page Up",
        "pagedown" => "Page Down",
        "home" => "Home",
        "end" => "End",
        "insert" => "Insert",
        "delete" => "Delete",
        "up" => "Up arrow",
        "down" => "Down arrow",
        "left" => "Left arrow",
        "right" => "Right arrow",
        "minus" => "-",
        "equal" => "=",
        "leftbrace" => "[",
        "rightbrace" => "]",
        "semicolon" => ";",
        "apostrophe" => "'",
        "grave" => "`",
        "backslash" => "\\",
        "comma" => ",",
        "dot" => ".",
        "slash" => "/",
        "102nd" => "ISO extra key",
        "compose" => "Menu / Compose",
        "kpenter" => "Numpad Enter",
        "kpplus" => "Numpad +",
        "kpminus" => "Numpad -",
        "kpslash" => "Numpad /",
        "kpasterisk" => "Numpad *",
        "kpdot" => "Numpad .",
        "kpequal" => "Numpad =",
        "kp0" => "Numpad 0",
        "kp1" => "Numpad 1",
        "kp2" => "Numpad 2",
        "kp3" => "Numpad 3",
        "kp4" => "Numpad 4",
        "kp5" => "Numpad 5",
        "kp6" => "Numpad 6",
        "kp7" => "Numpad 7",
        "kp8" => "Numpad 8",
        "kp9" => "Numpad 9",
        _ => return key.to_uppercase(),
    }
    .into()
}
fn cap_name(key: &str, ascii: bool) -> String {
    match key {
        "leftcontrol" | "rightcontrol" => "Ctrl",
        "leftalt" | "rightalt" => "Alt",
        "leftshift" | "rightshift" => "Shift",
        "leftmeta" | "rightmeta" => "Win",
        "capslock" => "Caps",
        "numlock" => "Num",
        "scrolllock" => "Scr",
        "sysrq" | "printscreen" => "Prt",
        "pause" => "Pse",
        "backspace" => "Backspace",
        "enter" | "kpenter" => "Enter",
        "space" => "Space",
        "esc" => "Esc",
        "tab" => "Tab",
        "up" => {
            if ascii {
                "Up"
            } else {
                "↑"
            }
        }
        "down" => {
            if ascii {
                "Dn"
            } else {
                "↓"
            }
        }
        "left" => {
            if ascii {
                "Lt"
            } else {
                "←"
            }
        }
        "right" => {
            if ascii {
                "Rt"
            } else {
                "→"
            }
        }
        "pageup" => {
            if ascii {
                "PgU"
            } else {
                "Pg↑"
            }
        }
        "pagedown" => {
            if ascii {
                "PgD"
            } else {
                "Pg↓"
            }
        }
        "insert" => "Ins",
        "delete" => "Del",
        "compose" => "Menu",
        "102nd" => "ISO",
        "kp0" => "0",
        "kp1" => "1",
        "kp2" => "2",
        "kp3" => "3",
        "kp4" => "4",
        "kp5" => "5",
        "kp6" => "6",
        "kp7" => "7",
        "kp8" => "8",
        "kp9" => "9",
        "kpplus" => "+",
        "kpminus" => "-",
        "kpslash" => "/",
        "kpasterisk" => "*",
        "kpdot" => ".",
        "kpequal" => "=",
        _ => return key_name(key),
    }
    .into()
}
fn cap_compact(key: &str, ascii: bool) -> String {
    let label = cap_name(key, ascii);
    if Line::from(label.as_str()).width() > 3 {
        label.chars().take(3).collect()
    } else {
        label
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};
    fn app() -> App {
        App::new(
            crate::demo_config(),
            crate::devices::demo_devices(),
            BTreeMap::new(),
            true,
            false,
        )
    }
    fn real_full_size_app() -> App {
        let mut devices = crate::devices::demo_devices();
        devices[0].name = "AT Translated Set 2 keyboard".into();
        devices[0].fingerprint = "internal/full-size".into();
        devices[0]
            .keys
            .extend([86, 71, 72, 73, 75, 76, 77, 79, 80, 81, 82]);
        App::new(Config::default(), devices, BTreeMap::new(), false, false)
    }
    fn key(app: &mut App, c: char) -> Effect {
        app.event(Event::Key(KeyEvent::new(
            KeyCode::Char(c),
            KeyModifiers::NONE,
        )))
    }
    #[test]
    fn layer_selection_never_changes_configuration() {
        let mut app = app();
        let before = app.cfg.clone();
        key(&mut app, '[');
        key(&mut app, ']');
        assert_eq!(before, app.cfg);
        assert!(!app.dirty());
    }
    #[test]
    fn picker_owns_printable_shortcuts_and_cancel_preserves_draft() {
        let mut app = app();
        app.key = app
            .current_layout()
            .0
            .keys()
            .iter()
            .position(|k| k.code == "f")
            .unwrap();
        app.pick_output();
        app.action(0);
        let before = app.cfg.clone();
        assert_eq!(key(&mut app, 'q'), Effect::None);
        assert_eq!(key(&mut app, 's'), Effect::None);
        app.event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        assert_eq!(before, app.cfg);
    }
    #[test]
    fn reassign_undo_redo_and_dirty() {
        let mut app = app();
        app.key = app
            .current_layout()
            .0
            .keys()
            .iter()
            .position(|k| k.code == "f")
            .unwrap();
        app.set_output("up".into());
        assert_eq!(app.assignment().unwrap().profile.mappings["f"], "up");
        assert!(app.dirty());
        key(&mut app, 'z');
        assert!(!app.assignment().unwrap().profile.mappings.contains_key("f"));
        assert!(!app.dirty());
        key(&mut app, 'y');
        assert_eq!(app.assignment().unwrap().profile.mappings["f"], "up");
    }
    #[test]
    fn draw_sizes_and_key_hitboxes() {
        let mut app = app();
        for (w, h) in [
            (160, 36),
            (120, 36),
            (100, 30),
            (80, 24),
            (60, 24),
            (40, 16),
            (36, 16),
            (32, 12),
            (20, 6),
            (0, 0),
        ] {
            let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
            terminal.draw(|f| app.draw(f)).unwrap();
            for (r, _) in &app.hits {
                assert!(r.right() <= w && r.bottom() <= h);
            }
        }
    }
    #[test]
    fn real_full_size_keyboard_uses_bordered_caps_at_intermediate_width() {
        let mut app = real_full_size_app();
        assert_eq!(app.current_layout().0, LayoutKind::IsoFull);
        for height in [40, 42] {
            let mut terminal = Terminal::new(TestBackend::new(128, height)).unwrap();
            terminal.draw(|f| app.draw(f)).unwrap();
            assert!(!app.list_view);
            let key_rects: Vec<_> = app
                .hits
                .iter()
                .filter_map(|(r, h)| matches!(h, Hit::Key(_)).then_some(*r))
                .collect();
            assert!(key_rects.iter().all(|r| r.height >= 3));
            assert!(key_rects.iter().all(|r| r.width >= 4));
            assert!(key_rects.iter().map(|r| r.y).min().unwrap() > 5);
            let text = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|c| c.symbol())
                .collect::<String>();
            assert!(
                text.contains("suggested")
                    && text.contains("F10")
                    && text.contains("F11")
                    && text.contains("F12")
            );
            assert!(text.contains('╭'));
        }
    }
    #[test]
    fn every_template_preserves_nonoverlapping_visible_key_targets_when_resized() {
        let mut app = real_full_size_app();
        for kind in LayoutKind::ALL {
            app.layout_choices
                .insert(app.devices[0].fingerprint.clone(), kind.id().into());
            for (width, height) in [
                (160, 40),
                (128, 40),
                (120, 36),
                (100, 30),
                (80, 24),
                (60, 24),
                (36, 16),
            ] {
                let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                terminal.draw(|f| app.draw(f)).unwrap();
                let targets: Vec<_> = app
                    .hits
                    .iter()
                    .filter_map(|(r, hit)| matches!(hit, Hit::Key(_)).then_some(*r))
                    .collect();
                for (i, a) in targets.iter().enumerate() {
                    assert!(
                        a.right() <= width && a.bottom() <= height,
                        "{kind:?} at {width}x{height}"
                    );
                    for b in &targets[i + 1..] {
                        assert!(
                            !a.intersects(*b),
                            "overlapping targets in {kind:?} at {width}x{height}"
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn numpad_legends_distinguish_digits_and_operators() {
        for (code, label) in [
            ("kp0", "0"),
            ("kp7", "7"),
            ("kpplus", "+"),
            ("kpslash", "/"),
            ("kpasterisk", "*"),
            ("kpdot", "."),
        ] {
            assert_eq!(cap_compact(code, false), label);
            assert_ne!(cap_compact(code, false), cap_compact("numlock", false));
        }
        assert_eq!(key_name("kp7"), "Numpad 7");
    }
    #[test]
    fn mouse_uses_drawn_key_rectangle() {
        let mut app = app();
        let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        let (r, i) = app
            .hits
            .iter()
            .find_map(|(r, h)| {
                if let Hit::Key(i) = h {
                    Some((*r, *i))
                } else {
                    None
                }
            })
            .unwrap();
        app.event(Event::Mouse(crossterm::event::MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: r.x,
            row: r.y,
            modifiers: KeyModifiers::NONE,
        }));
        assert_eq!(app.key, i);
        assert!(matches!(app.mode, Mode::Normal));
    }
    #[test]
    fn capture_does_not_run_shortcuts() {
        let mut app = app();
        key(&mut app, 'p');
        assert_eq!(key(&mut app, 'q'), Effect::None);
        assert!(matches!(app.mode, Mode::Candidate(Purpose::Source, _)));
    }
    #[test]
    fn captured_modifier_is_an_ordinary_remap_without_a_layer() {
        let mut app = app();
        let before = app.cfg.clone();
        key(&mut app, 'c');
        app.event(Event::Key(KeyEvent::new(
            KeyCode::Modifier(crossterm::event::ModifierKeyCode::RightAlt),
            KeyModifiers::NONE,
        )));
        app.event(Event::Key(KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::NONE,
        )));
        assert_ne!(before, app.cfg);
        assert_eq!(
            app.assignment().unwrap().profile.mappings["capslock"],
            "rightalt"
        );
        assert!(app.assignment().unwrap().profile.layers.is_empty());
    }
    #[test]
    fn device_picker_keeps_stable_target_after_refresh_reordering() {
        let mut app = app();
        let first = app.devices[0].clone();
        let mut second = first.clone();
        second.id = "0002:0002".into();
        second.fingerprint = "second".into();
        app.devices.push(second.clone());
        key(&mut app, 'b');
        app.refresh_devices(vec![second, first.clone()]);
        app.event(Event::Key(KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::NONE,
        )));
        assert_eq!(app.devices[app.row].fingerprint, first.fingerprint);
    }
    #[test]
    fn disconnect_cancels_target_specific_editor() {
        let mut app = app();
        let before = app.cfg.clone();
        app.pick_output();
        app.refresh_devices(vec![]);
        assert!(matches!(app.mode, Mode::Normal));
        assert_eq!(before, app.cfg);
    }
    #[test]
    fn disconnected_refresh_does_not_dismiss_error_details() {
        let mut app = app();
        app.refresh_devices(vec![]);
        app.show_error("Reconnect this keyboard before applying".into());
        app.refresh_devices(vec![]);
        assert!(matches!(app.mode, Mode::Error { .. }));
    }
    #[test]
    fn base_preset_cannot_replace_first_layer() {
        let mut app = app();
        app.layer = 0;
        let before = app.cfg.clone();
        key(&mut app, 'P');
        assert!(matches!(app.mode, Mode::Normal));
        assert_eq!(before, app.cfg);
    }
    #[test]
    fn preview_mouse_targets_overlay_controls_only() {
        let mut app = app();
        app.preview = Some(("a".repeat(32), Instant::now()));
        let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        assert_eq!(app.hits.len(), 3);
        let (rect, _) = app
            .hits
            .iter()
            .find(|(_, h)| matches!(h, Hit::Keep))
            .unwrap();
        let effect = app.event(Event::Mouse(crossterm::event::MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: rect.x,
            row: rect.y,
            modifiers: KeyModifiers::NONE,
        }));
        assert_eq!(effect, Effect::Confirm);
    }
    #[test]
    fn ascii_and_selected_overflow_tab_render_within_bounds() {
        let mut app = app();
        app.ascii = true;
        for i in 0..4 {
            app.name_layer(NameAction::New, format!("字母層 {i}"));
        }
        let mut terminal = Terminal::new(TestBackend::new(60, 24)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        assert!(text.contains('層') && text.contains('3'));
        assert!(
            app.hits
                .iter()
                .any(|(_, hit)| matches!(hit,Hit::Layer(i) if *i==app.layer)
                    || matches!(hit, Hit::LayerSelect))
        );
        for (r, _) in &app.hits {
            assert!(r.right() <= 60 && r.bottom() <= 24);
        }
        app.mode = Mode::Help;
        terminal.draw(|f| app.draw(f)).unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        assert!(!text.contains('─') && !text.contains('│') && !text.contains('·'));
    }
    #[test]
    fn error_details_scroll_and_cannot_apply() {
        let mut app = app();
        app.show_error("First blocker\nSecond blocker".into());
        assert_eq!(key(&mut app, 'A'), Effect::None);
        assert!(matches!(app.mode, Mode::Error { .. }));
        app.event(Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)));
        assert!(matches!(app.mode, Mode::Error { offset: 1, .. }));
    }
    #[test]
    fn expired_preview_can_return_to_editor_without_claiming_rollback() {
        let mut app = app();
        app.preview = Some(("a".repeat(32), Instant::now() - Duration::from_secs(46)));
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        assert!(text.contains("Actual transaction state is unobserved"));
        assert_eq!(
            app.event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))),
            Effect::None
        );
        assert!(app.preview.is_none());
        assert!(app.message.contains("does not confirm or cancel"));
        assert_eq!(key(&mut app, 's'), Effect::Save);
    }
    #[test]
    fn preview_error_is_visible_and_closes_before_the_preview() {
        let mut app = app();
        app.preview = Some(("a".repeat(32), Instant::now()));
        app.show_error("Unable to confirm the transaction".into());
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        assert!(text.contains("Unable to confirm"));
        assert!(!text.contains("KEYBOARD STUDIO"));
        assert!(app.hits.iter().all(|(_, hit)| matches!(hit, Hit::Cancel)));
        app.event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        assert!(app.preview.is_some() && matches!(app.mode, Mode::Normal));
        app.event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        assert!(app.preview.is_none());
    }
    #[test]
    fn mouse_action_cards_and_picker_assign_a_modifier() {
        let mut app = app();
        let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
        app.pick_output();
        terminal.draw(|f| app.draw(f)).unwrap();
        let rect = app
            .hits
            .iter()
            .find(|(_, h)| matches!(h, Hit::Action(1)))
            .unwrap()
            .0;
        app.event(Event::Mouse(crossterm::event::MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: rect.x,
            row: rect.y,
            modifiers: KeyModifiers::NONE,
        }));
        let target = if let Mode::Picker {
            choices, purpose, ..
        } = &app.mode
        {
            assert_eq!(*purpose, Purpose::Modifier);
            choices
                .iter()
                .position(|(_, value)| value == "rightcontrol")
                .unwrap()
        } else {
            panic!("modifier picker not open")
        };
        terminal.draw(|f| app.draw(f)).unwrap();
        let rect = app
            .hits
            .iter()
            .find(|(_, h)| matches!(h,Hit::Choice(i)if *i==target))
            .unwrap()
            .0;
        app.event(Event::Mouse(crossterm::event::MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: rect.x,
            row: rect.y,
            modifiers: KeyModifiers::NONE,
        }));
        assert_eq!(
            app.assignment().unwrap().profile.mappings["capslock"],
            "rightcontrol"
        );
        assert!(app.assignment().unwrap().profile.layers.is_empty());
    }
    #[test]
    fn hold_a_layer_action_keeps_the_selected_activation_key() {
        let mut app = app();
        app.key = app
            .current_layout()
            .0
            .keys()
            .iter()
            .position(|k| k.code == "space")
            .unwrap();
        app.pick_trigger();
        app.name_layer(NameAction::New, "Symbols".into());
        assert_eq!(app.layer().unwrap().hold, "space");
        assert_eq!(app.layer().unwrap().name, "Symbols");
    }
    #[test]
    fn removing_final_remap_or_layer_can_restore_an_entire_keyboard() {
        let mut app = app();
        app.cfg.assignments[0].profile.mappings.clear();
        app.name_layer(NameAction::New, "Temporary".into());
        app.confirm(Confirmation::DeleteLayer);
        assert!(app.cfg.assignments.is_empty());
        key(&mut app, 'z');
        assert_eq!(app.cfg.assignments[0].profile.layers.len(), 1);
        app.layer = 0;
        app.cfg.assignments[0].profile.layers.clear();
        app.cfg.assignments[0]
            .profile
            .mappings
            .insert("capslock".into(), "leftcontrol".into());
        app.set_output("inherit".into());
        assert!(app.cfg.assignments.is_empty());
    }
    #[test]
    fn all_action_cards_and_primary_review_remain_reachable_at_minimum_size() {
        let mut app = app();
        let mut terminal = Terminal::new(TestBackend::new(36, 16)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        assert!(app.hits.iter().any(|(_, h)| matches!(h, Hit::Review)));
        app.pick_output();
        terminal.draw(|f| app.draw(f)).unwrap();
        for i in 0..5 {
            assert!(
                app.hits
                    .iter()
                    .any(|(_, h)| matches!(h,Hit::Action(j)if *j==i))
            );
        }
        for (r, _) in &app.hits {
            assert!(r.right() <= 36 && r.bottom() <= 16);
        }
    }
    #[test]
    fn test_keys_is_explicit_and_never_runs_editor_shortcuts() {
        let mut app = app();
        let before = app.cfg.clone();
        key(&mut app, 't');
        assert!(app.testing);
        assert_eq!(key(&mut app, 'q'), Effect::None);
        assert_eq!(before, app.cfg);
        app.event(Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        assert!(!app.testing);
    }
}
