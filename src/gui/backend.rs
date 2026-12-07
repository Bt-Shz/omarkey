use crate::{
    devices::{self, Device},
    service::{self, Preview},
    storage,
};
use omarchy_keylayers::Config;
use std::{
    collections::BTreeMap,
    sync::{Arc, mpsc::Sender},
    thread,
};

pub trait Backend: Send + Sync {
    fn save(&self, cfg: &Config, demo: bool) -> Result<(), String>;
    fn save_preferences(&self, prefs: &BTreeMap<String, String>, demo: bool) -> Result<(), String>;
    fn devices(&self, demo: bool) -> Result<Vec<Device>, String>;
    fn review(&self, cfg: &Config, demo: bool) -> Result<String, String>;
    fn apply(&self, cfg: &Config) -> Result<Preview, String>;
    fn confirm(&self, token: &str) -> Result<(), String>;
    fn revert(&self, token: &str) -> Result<(), String>;
    fn disable(&self) -> Result<(), String>;
    fn status(&self, token: &str) -> Result<Preview, String>;
}

pub struct RealBackend;

impl Backend for RealBackend {
    fn save(&self, cfg: &Config, demo: bool) -> Result<(), String> {
        storage::save(cfg, demo)
    }

    fn save_preferences(&self, prefs: &BTreeMap<String, String>, demo: bool) -> Result<(), String> {
        storage::save_preferences(prefs, demo)
    }

    fn devices(&self, demo: bool) -> Result<Vec<Device>, String> {
        if demo {
            Ok(devices::demo_devices())
        } else {
            devices::devices().map_err(|e| e.to_string())
        }
    }

    fn review(&self, cfg: &Config, demo: bool) -> Result<String, String> {
        service::review(cfg, demo)
    }

    fn apply(&self, cfg: &Config) -> Result<Preview, String> {
        service::apply(cfg)
    }

    fn confirm(&self, token: &str) -> Result<(), String> {
        service::confirm(token)
    }

    fn revert(&self, token: &str) -> Result<(), String> {
        service::revert(token)
    }

    fn disable(&self) -> Result<(), String> {
        service::disable()
    }

    fn status(&self, token: &str) -> Result<Preview, String> {
        service::status(token)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveTaskKind {
    Save,
    Review,
    Apply,
    Confirm,
    Revert,
    Disable,
}

impl ActiveTaskKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Save => "Saving draft...",
            Self::Review => "Validating configuration and checking conflicts...",
            Self::Apply => "Applying 45s test (complete authentication if prompted)...",
            Self::Confirm => "Confirming active changes...",
            Self::Revert => "Reverting test changes...",
            Self::Disable => "Disabling tool-owned mappings...",
        }
    }
}

pub struct ActiveTask {
    pub id: u64,
    pub kind: ActiveTaskKind,
}

pub enum WorkerResult {
    Save {
        request_id: u64,
        saved_cfg: Config,
        close_after: bool,
        result: Result<(), String>,
    },
    SavePreferences {
        request_id: u64,
        result: Result<(), String>,
    },
    DeviceScan {
        request_id: u64,
        result: Result<Vec<Device>, String>,
    },
    Review {
        request_id: u64,
        result: Result<String, String>,
    },
    Apply {
        request_id: u64,
        applied_cfg: Config,
        result: Result<Preview, String>,
    },
    Confirm {
        request_id: u64,
        token: String,
        result: Result<(), String>,
    },
    Revert {
        request_id: u64,
        token: String,
        result: Result<(), String>,
    },
    Disable {
        request_id: u64,
        result: Result<(), String>,
    },
    StatusPoll {
        request_id: u64,
        token: String,
        result: Result<Preview, String>,
    },
}

pub fn spawn_worker(
    ctx: egui::Context,
    tx: Sender<WorkerResult>,
    backend: Arc<dyn Backend>,
    work: impl FnOnce(&dyn Backend) -> WorkerResult + Send + 'static,
) {
    thread::spawn(move || {
        let res = work(backend.as_ref());
        let _ = tx.send(res);
        ctx.request_repaint();
    });
}
