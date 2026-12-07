use super::{KeylayersApp, Tab, backend::Backend, theme::AppTheme};
use crate::{
    devices::{self, Device},
    layouts::LayoutKind,
    service::Preview,
    storage,
};
use eframe::egui;
use egui_kittest::{Harness, kittest::Queryable};
use omarchy_keylayers::Config;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Arc,
};

/// In-memory test backend returning synthetic demo devices with zero host I/O or helper calls.
struct DummyBackend {
    devices: Vec<Device>,
}

impl DummyBackend {
    fn demo() -> Self {
        Self {
            devices: devices::demo_devices(),
        }
    }
}

impl Backend for DummyBackend {
    fn save(&self, _cfg: &Config, _demo: bool) -> Result<(), String> {
        Ok(())
    }

    fn save_preferences(
        &self,
        _prefs: &BTreeMap<String, String>,
        _demo: bool,
    ) -> Result<(), String> {
        Ok(())
    }

    fn devices(&self, _demo: bool) -> Result<Vec<Device>, String> {
        Ok(self.devices.clone())
    }

    fn review(&self, _cfg: &Config, _demo: bool) -> Result<String, String> {
        Ok("Synthetic review summary (dummy backend; no host inspection)".into())
    }

    fn apply(&self, _cfg: &Config) -> Result<Preview, String> {
        Err("Apply is disabled in DummyBackend".into())
    }

    fn confirm(&self, _token: &str) -> Result<(), String> {
        Ok(())
    }

    fn revert(&self, _token: &str) -> Result<(), String> {
        Ok(())
    }

    fn disable(&self) -> Result<(), String> {
        Ok(())
    }

    fn status(&self, token: &str) -> Result<Preview, String> {
        Ok(Preview {
            token: token.to_string(),
            remaining: Some(45),
            state: "pending".into(),
        })
    }
}

fn build_harness(
    size: egui::Vec2,
    pixels_per_point: f32,
    with_gpu: bool,
) -> Harness<'static, KeylayersApp> {
    let backend: Arc<dyn Backend> = Arc::new(DummyBackend::demo());
    let mut builder = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(pixels_per_point)
        .with_render_cursor(false);
    if with_gpu {
        builder = builder.wgpu();
    }
    builder.build_eframe(move |cc| {
        KeylayersApp::for_tests(
            cc,
            storage::demo_config(),
            devices::demo_devices(),
            BTreeMap::new(),
            true,
            backend,
        )
    })
}

fn set_app_theme(harness: &mut Harness<'_, KeylayersApp>, theme: AppTheme) {
    harness.state_mut().theme = theme;
    harness.ctx.set_theme(theme.to_egui());
}

fn settle(harness: &mut Harness<'_, KeylayersApp>) {
    harness.run_steps(3);
    harness.run();
}

fn save_review_png(harness: &mut Harness<'_, KeylayersApp>, out_dir: &Path, filename: &str) {
    settle(harness);
    let path = out_dir.join(filename);
    let image = harness.render().expect("wgpu render failed");
    image.save(&path).expect("failed to save visual review PNG");
    eprintln!("Saved review screenshot: {}", path.display());
}

fn synthetic_external_device() -> Device {
    Device {
        id: "046d:c31c".into(),
        name: "Synthetic External USB Keyboard".into(),
        fingerprint: "usb/046d:c31c/synthetic".into(),
        connected: true,
        keys: (1..=104).collect::<BTreeSet<u16>>(),
        phys: "usb-0000:00:14.0-2/input0".into(),
        uniq: "SYNTH-002".into(),
    }
}

#[test]
fn theme_toggle_switches_dark_and_light_and_updates_ctx() {
    let mut harness = build_harness(egui::vec2(1280.0, 820.0), 1.0, false);
    settle(&mut harness);
    assert_eq!(harness.state().theme, AppTheme::Dark);
    assert_eq!(harness.ctx.theme(), egui::Theme::Dark);

    harness.get_by_label("Theme: Dark").click();
    settle(&mut harness);
    assert_eq!(harness.state().theme, AppTheme::Light);
    assert_eq!(harness.ctx.theme(), egui::Theme::Light);

    harness.get_by_label("Theme: Light").click();
    settle(&mut harness);
    assert_eq!(harness.state().theme, AppTheme::Dark);
    assert_eq!(harness.ctx.theme(), egui::Theme::Dark);
}

#[test]
fn tabs_and_fullsize_layout_settle_with_strict_accessibility() {
    let mut harness = build_harness(egui::vec2(1280.0, 820.0), 1.0, false);
    if let Some(fp) = harness.state().selected_device_fingerprint.clone() {
        harness
            .state_mut()
            .preferences
            .insert(fp, LayoutKind::AnsiFull.id().to_string());
    }
    settle(&mut harness);

    assert!(
        harness
            .query_by_label_contains("Keycap Num Lock:")
            .is_some(),
        "Full-size ANSI layout should expose numpad keys"
    );

    harness.get_by_label("Layers").click();
    settle(&mut harness);
    assert_eq!(harness.state().tab, Tab::Layers);
    assert!(
        harness
            .query_by_label_contains("Optional layers for")
            .is_some()
    );

    harness.get_by_label("Devices").click();
    settle(&mut harness);
    assert_eq!(harness.state().tab, Tab::Devices);
    assert!(
        harness
            .query_by_label("Keyboards & diagram preferences")
            .is_some()
    );

    harness.get_by_label("Help").click();
    settle(&mut harness);
    assert_eq!(harness.state().tab, Tab::Help);
    assert!(harness.query_by_label("Help & Recovery").is_some());

    harness.get_by_label("Keyboard").click();
    settle(&mut harness);
    assert_eq!(harness.state().tab, Tab::Keyboard);
}

#[test]
fn key_tester_records_logical_key_and_stops_on_escape() {
    let mut harness = build_harness(egui::vec2(1280.0, 820.0), 1.0, false);
    settle(&mut harness);

    harness.get_by_label("Test logical input").click();
    settle(&mut harness);
    assert!(harness.state().tester_active);

    harness.key_press(egui::Key::A);
    settle(&mut harness);
    assert_eq!(harness.state().last_tested_key.as_deref(), Some("a"));

    harness.key_press(egui::Key::Escape);
    settle(&mut harness);
    assert!(!harness.state().tester_active);
}

#[test]
#[ignore = "renders PNG screenshots into target/gui-review for visual inspection"]
fn render_for_review() {
    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("gui-review");
    std::fs::create_dir_all(&out_dir).expect("failed to create target/gui-review");

    // 1. Native GUI Dark & Light at 1280x820
    let mut wide = build_harness(egui::vec2(1280.0, 820.0), 1.0, true);
    set_app_theme(&mut wide, AppTheme::Dark);
    save_review_png(&mut wide, &out_dir, "keyboard-dark-1280x820.png");

    set_app_theme(&mut wide, AppTheme::Light);
    save_review_png(&mut wide, &out_dir, "keyboard-light-1280x820.png");

    // 2. Native GUI Dark & Light at minimum 800x600
    let mut min_win = build_harness(egui::vec2(800.0, 600.0), 1.0, true);
    set_app_theme(&mut min_win, AppTheme::Dark);
    save_review_png(&mut min_win, &out_dir, "keyboard-dark-800x600.png");
    min_win.get_by_label("Change Caps Lock").click();
    save_review_png(&mut min_win, &out_dir, "assignment-dark-800x600.png");
    min_win.get_by_label("Done").click();
    settle(&mut min_win);

    set_app_theme(&mut min_win, AppTheme::Light);
    save_review_png(&mut min_win, &out_dir, "keyboard-light-800x600.png");

    // 3. Full-size keyboard at 1280x820 and 800x600
    set_app_theme(&mut wide, AppTheme::Dark);
    if let Some(fp) = wide.state().selected_device_fingerprint.clone() {
        wide.state_mut()
            .preferences
            .insert(fp, LayoutKind::AnsiFull.id().to_string());
    }
    save_review_png(&mut wide, &out_dir, "keyboard-fullsize-dark-1280x820.png");

    set_app_theme(&mut min_win, AppTheme::Dark);
    if let Some(fp) = min_win.state().selected_device_fingerprint.clone() {
        min_win
            .state_mut()
            .preferences
            .insert(fp, LayoutKind::AnsiFull.id().to_string());
    }
    save_review_png(&mut min_win, &out_dir, "keyboard-fullsize-dark-800x600.png");

    // 4. Layers tab (with ESDF preset layer populated) at 1280x820 and 800x600
    wide.get_by_label("Layers").click();
    settle(&mut wide);
    wide.get_by_label("+ ESDF preset").click();
    save_review_png(&mut wide, &out_dir, "layers-dark-1280x820.png");

    min_win.get_by_label("Layers").click();
    settle(&mut min_win);
    min_win.get_by_label("+ ESDF preset").click();
    save_review_png(&mut min_win, &out_dir, "layers-dark-800x600.png");

    // 5. Devices tab (with synthetic external keyboard) at 1280x820 and 800x600
    wide.get_by_label("Devices").click();
    wide.state_mut()
        .connected_devices
        .push(synthetic_external_device());
    save_review_png(&mut wide, &out_dir, "devices-dark-1280x820.png");

    min_win.get_by_label("Devices").click();
    min_win
        .state_mut()
        .connected_devices
        .push(synthetic_external_device());
    save_review_png(&mut min_win, &out_dir, "devices-dark-800x600.png");

    // 6. 150% zoom at smallest supported window size (800x600)
    let mut zoom_min = build_harness(egui::vec2(800.0, 600.0), 1.0, true);
    zoom_min.ctx.set_zoom_factor(1.5);
    save_review_png(&mut zoom_min, &out_dir, "keyboard-dark-800x600-zoom150.png");
    zoom_min.get_by_label("Change Caps Lock").click();
    save_review_png(
        &mut zoom_min,
        &out_dir,
        "assignment-dark-800x600-zoom150.png",
    );

    let mut hidpi_min = build_harness(egui::vec2(800.0, 600.0), 1.5, true);
    save_review_png(
        &mut hidpi_min,
        &out_dir,
        "keyboard-dark-800x600-hidpi150.png",
    );
}
