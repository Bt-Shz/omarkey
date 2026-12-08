use super::{KeylayersApp, Tab, backend::Backend, theme::AppTheme};
use crate::{
    devices::{self, Device},
    layouts::LayoutKind,
    service::Preview,
    storage,
};
use eframe::egui::{self, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};
use omarchy_keylayers::Config;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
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
        .with_theme(egui::Theme::Dark)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(120)
        .with_accessibility_check(true)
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

fn wait_for_idle(harness: &mut Harness<'_, KeylayersApp>, pred: impl Fn(&KeylayersApp) -> bool) {
    for _ in 0..80 {
        harness.step();
        if pred(harness.state()) {
            settle(harness);
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("Timed out waiting for DummyBackend worker completion");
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
fn explicit_device_choice_targets_all_editing_workspaces() {
    let backend: Arc<dyn Backend> = Arc::new(DummyBackend::demo());
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 820.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(120)
        .build_eframe(move |cc| {
            KeylayersApp::new(cc, storage::demo_config(), BTreeMap::new(), false, backend)
        });
    let ctx = harness.ctx.clone();
    harness.state_mut().trigger_device_scan(&ctx);
    wait_for_idle(&mut harness, |a| {
        !a.device_scan_in_flight && !a.connected_devices.is_empty()
    });
    assert_eq!(harness.state().tab, Tab::Devices);
    assert!(harness.state().selected_device_id.is_none());
    let external = synthetic_external_device();
    harness.state_mut().connected_devices.push(external.clone());
    settle(&mut harness);
    let choices: Vec<_> = harness.get_all_by_label("Select keyboard").collect();
    choices[1].click();
    settle(&mut harness);
    assert_eq!(harness.state().tab, Tab::Keyboard);
    assert_eq!(
        harness.state().selected_device_id.as_deref(),
        Some(external.id.as_str())
    );
    harness.state_mut().selected_key = "f".into();
    harness.state_mut().assign_selected_key_output("up");
    assert_eq!(
        harness
            .state()
            .current_assignment()
            .unwrap()
            .profile
            .mappings["f"],
        "up"
    );
    assert!(
        !harness.state().config.assignments[0]
            .profile
            .mappings
            .contains_key("f")
    );
    for tab in ["Layers", "Test", "Keyboard"] {
        harness.get_by_role_and_label(Role::Button, tab).click();
        settle(&mut harness);
        assert_eq!(
            harness.state().selected_device_id.as_deref(),
            Some(external.id.as_str())
        );
        assert!(harness.query_by_label("Change keyboard").is_some());
    }
    // Reordering discovery must preserve the explicit target.
    harness.state_mut().connected_devices.reverse();
    harness.state_mut().reconcile_selection();
    assert_eq!(
        harness.state().selected_device_id.as_deref(),
        Some(external.id.as_str())
    );
    // Losing a device with no saved draft must never select a different unit.
    harness
        .state_mut()
        .config
        .assignments
        .retain(|a| a.device != external.id);
    harness
        .state_mut()
        .connected_devices
        .retain(|d| d.id != external.id);
    harness.state_mut().reconcile_selection();
    assert!(harness.state().selected_device_id.is_none());
}

#[test]
fn theme_toggle_switches_dark_and_light_and_updates_ctx() {
    let mut harness = build_harness(egui::vec2(1280.0, 820.0), 1.0, false);
    settle(&mut harness);
    assert_eq!(harness.state().theme, AppTheme::Dark);
    assert_eq!(harness.ctx.theme(), egui::Theme::Dark);

    harness.get_by_label("More options").click();
    settle(&mut harness);
    assert!(harness.query_by_label_contains("Save draft").is_some());
    assert!(harness.query_by_label_contains("Undo").is_some());
    assert!(harness.query_by_label("Help & recovery").is_some());

    harness.get_by_label("Light appearance").click();
    settle(&mut harness);
    assert_eq!(harness.state().theme, AppTheme::Light);
    assert_eq!(harness.ctx.theme(), egui::Theme::Light);

    harness.get_by_label("More options").click();
    settle(&mut harness);
    harness.get_by_label("Dark appearance").click();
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

    assert!(harness.query_by_label("Make it your keyboard").is_some());
    assert!(
        harness
            .query_by_label_contains("Keycap Num Lock:")
            .is_some(),
        "Full-size ANSI layout should expose numpad keys"
    );

    harness
        .get_by_role_and_label(Role::Button, "Layers")
        .click();
    settle(&mut harness);
    assert_eq!(harness.state().tab, Tab::Layers);
    assert!(
        harness
            .query_by_role_and_label(Role::Label, "Layers")
            .is_some()
    );
    assert!(harness.query_by_label("Add layer").is_some());

    harness
        .get_by_role_and_label(Role::Button, "Devices")
        .click();
    settle(&mut harness);
    assert_eq!(harness.state().tab, Tab::Devices);
    assert!(
        harness
            .query_by_role_and_label(Role::Label, "Devices")
            .is_some()
    );

    harness.get_by_role_and_label(Role::Button, "Test").click();
    settle(&mut harness);
    assert_eq!(harness.state().tab, Tab::Test);
    assert!(harness.query_by_label("Test your keys").is_some());
    assert!(harness.query_by_label("Start testing").is_some());

    harness.get_by_label("More options").click();
    settle(&mut harness);
    harness.get_by_label("Help & recovery").click();
    settle(&mut harness);
    assert_eq!(harness.state().tab, Tab::Help);
    assert!(harness.query_by_label("Help & recovery").is_some());

    harness
        .get_by_role_and_label(Role::Button, "Keyboard")
        .click();
    settle(&mut harness);
    assert_eq!(harness.state().tab, Tab::Keyboard);
    assert!(harness.query_by_label("Make it your keyboard").is_some());
}

#[test]
fn keyboard_layer_selector_previews_and_edits_the_selected_map() {
    for size in [egui::vec2(1280.0, 820.0), egui::vec2(800.0, 600.0)] {
        let mut harness = build_harness(size, 1.0, false);
        harness.state_mut().config.assignments[0].profile.layers = vec![
            omarchy_keylayers::Layer {
                id: "navigation".into(),
                name: "Navigation".into(),
                hold: "leftalt".into(),
                mappings: BTreeMap::from([("f".into(), "right".into())]),
            },
            omarchy_keylayers::Layer {
                id: "symbols".into(),
                name: "Symbols".into(),
                hold: "leftmeta".into(),
                mappings: BTreeMap::from([("f".into(), "equal".into())]),
            },
        ];
        settle(&mut harness);
        let config = harness.state().config.clone();
        harness
            .get_by_role_and_label(Role::ComboBox, "View layer")
            .click();
        settle(&mut harness);
        harness.get_by_label("Navigation").click();
        settle(&mut harness);
        assert_eq!(harness.state().active_layer, 1);
        assert!(
            harness
                .query_by_label_contains("Keycap F: sends Right")
                .is_some()
        );
        assert!(
            harness
                .query_by_label_contains("Keycap Caps Lock: inherits normal remap")
                .is_some()
        );
        assert!(harness.query_by_label("Layer overrides").is_some());
        assert_eq!(
            harness.state().config,
            config,
            "Preview must not edit the draft"
        );
        harness
            .get_by_label_contains("Keycap Caps Lock:")
            .scroll_to_me();
        settle(&mut harness);
        harness.get_by_label_contains("Keycap Caps Lock:").click();
        settle(&mut harness);
        assert!(harness.query_by_label("Inherits Normal keys").is_some());
        assert!(
            harness
                .query_by_role_and_label(Role::Label, "Left Ctrl")
                .is_some()
        );
        assert!(harness.query_by_label("Use Normal keys").is_none());
        harness.get_by_label("Close key picker").click();
        settle(&mut harness);
        harness
            .get_by_role_and_label(Role::ComboBox, "View layer")
            .scroll_to_me();
        settle(&mut harness);
        harness
            .get_by_role_and_label(Role::ComboBox, "View layer")
            .click();
        settle(&mut harness);
        harness.get_by_label("Symbols").click();
        settle(&mut harness);
        assert_eq!(harness.state().active_layer, 2);
        assert!(
            harness
                .query_by_label_contains("Keycap F: sends Equal (=)")
                .is_some()
        );
        harness.get_by_label_contains("Keycap F:").scroll_to_me();
        settle(&mut harness);
        harness.get_by_label_contains("Keycap F:").click();
        settle(&mut harness);
        harness.state_mut().assign_selected_key_output("up");
        assert_eq!(
            harness.state().config.assignments[0].profile.layers[1].mappings["f"],
            "up"
        );
        assert_eq!(
            harness.state().config.assignments[0].profile.layers[0],
            config.assignments[0].profile.layers[0]
        );
        assert_eq!(
            harness.state().config.assignments[0].profile.mappings,
            config.assignments[0].profile.mappings
        );
        harness.get_by_label("Close key picker").click();
        settle(&mut harness);
        harness
            .get_by_role_and_label(Role::ComboBox, "View layer")
            .scroll_to_me();
        settle(&mut harness);
        harness
            .get_by_role_and_label(Role::ComboBox, "View layer")
            .click();
        settle(&mut harness);
        harness.get_by_label("Normal keys").click();
        settle(&mut harness);
        assert_eq!(harness.state().active_layer, 0);
        assert!(
            harness
                .query_by_label_contains("Keycap F: unchanged")
                .is_some()
        );
    }
}

#[test]
fn navigation_and_keyboard_are_centered_without_duplicate_controls() {
    for size in [egui::vec2(1280.0, 820.0), egui::vec2(800.0, 600.0)] {
        let mut harness = build_harness(size, 1.0, false);
        settle(&mut harness);
        let first = harness
            .get_by_role_and_label(Role::Button, "Keyboard")
            .rect();
        let last = harness.get_by_role_and_label(Role::Button, "Test").rect();
        let center = harness.ctx.content_rect().center().x;
        assert!(((first.left() + last.right()) * 0.5 - center).abs() < 1.0);
        assert!(
            (harness
                .get_by_label("Make it your keyboard")
                .rect()
                .center()
                .x
                - center)
                .abs()
                < 1.0
        );
        let left = harness.get_by_label_contains("Keycap Escape:").rect();
        let right = harness.get_by_label_contains("Keycap Pause:").rect();
        assert!(((left.left() + right.right()) * 0.5 - center).abs() < 1.0);
        assert!(harness.query_by_label("Keyboard device").is_none());
        assert!(
            harness
                .query_by_role_and_label(Role::Label, "Keyboard Studio")
                .is_none()
        );
    }
}

#[test]
fn tab_transitions_finish_and_reduced_motion_skips_the_fade() {
    let mut harness = build_harness(egui::vec2(1280.0, 820.0), 1.0, false);
    settle(&mut harness);
    let config = harness.state().config.clone();
    harness
        .get_by_role_and_label(Role::Button, "Layers")
        .click();
    harness.run_steps(2);
    assert_eq!(harness.state().tab, Tab::Layers);
    assert!(harness.state().transition_started.is_some());
    settle(&mut harness);
    assert!(harness.state().transition_started.is_none());
    harness.get_by_label("More options").click();
    settle(&mut harness);
    harness.get_by_label("Reduce motion").click();
    settle(&mut harness);
    assert!(harness.state().reduce_motion);
    // Close the options menu, then navigate without an animated intermediate frame.
    harness.key_press(egui::Key::Escape);
    settle(&mut harness);
    harness
        .get_by_role_and_label(Role::Button, "Keyboard")
        .click();
    harness.run_steps(2);
    assert_eq!(harness.state().tab, Tab::Keyboard);
    assert!(harness.state().transition_started.is_none());
    assert_eq!(harness.state().config, config);
}

#[test]
fn keyboard_assignment_dialog_remap_and_more_menu_actions_work() {
    let mut harness = build_harness(egui::vec2(1280.0, 820.0), 1.0, false);
    settle(&mut harness);

    let key_f = harness.get_by_label_contains("Keycap F:");
    key_f.scroll_to_me();
    settle(&mut harness);
    harness.get_by_label_contains("Keycap F:").click();
    settle(&mut harness);

    assert!(harness.state().assignment_popup_open);
    assert_eq!(harness.state().selected_key, "f");
    assert!(harness.query_by_label("Remap key").is_some());
    assert!(harness.query_by_label("Close key picker").is_some());
    assert!(harness.query_by_label("Done").is_none());
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Left Ctrl")
            .is_some()
    );
    assert!(
        harness
            .query_by_label("Left Ctrl [Modifier] (leftcontrol)")
            .is_none()
    );

    harness.get_by_label("Close key picker").click();
    settle(&mut harness);
    assert!(!harness.state().assignment_popup_open);
    assert!(
        !harness.state().config.assignments[0]
            .profile
            .mappings
            .contains_key("f")
    );

    harness.get_by_label_contains("Keycap F:").click();
    settle(&mut harness);
    let up_arrow = harness.get_by_role_and_label(Role::Button, "Up Arrow");
    up_arrow.scroll_to_me();
    settle(&mut harness);
    harness
        .get_by_role_and_label(Role::Button, "Up Arrow")
        .click();
    settle(&mut harness);

    assert!(!harness.state().assignment_popup_open);
    assert_eq!(
        harness.state().config.assignments[0]
            .profile
            .mappings
            .get("f"),
        Some(&"up".to_string())
    );
    assert!(harness.state().dirty());
    assert!(harness.query_by_label("Edit F").is_some());
    assert!(harness.query_by_label("Restore F").is_some());

    let restore_f = harness.get_by_label("Restore F");
    restore_f.scroll_to_me();
    settle(&mut harness);
    harness.get_by_label("Restore F").click();
    settle(&mut harness);
    assert!(
        !harness.state().config.assignments[0]
            .profile
            .mappings
            .contains_key("f")
    );

    harness.get_by_label("More options").click();
    settle(&mut harness);
    harness.get_by_label_contains("Undo").click();
    settle(&mut harness);
    assert_eq!(
        harness.state().config.assignments[0]
            .profile
            .mappings
            .get("f"),
        Some(&"up".to_string())
    );

    harness.get_by_label("More options").click();
    settle(&mut harness);
    harness.get_by_label_contains("Save draft").click();
    wait_for_idle(&mut harness, |s| !s.dirty() && s.active_task.is_none());
}

#[test]
fn layers_overview_preset_editor_and_settings_modal_flow() {
    let mut harness = build_harness(egui::vec2(1280.0, 820.0), 1.0, false);
    settle(&mut harness);

    harness
        .get_by_role_and_label(Role::Button, "Layers")
        .click();
    settle(&mut harness);
    assert_eq!(harness.state().tab, Tab::Layers);
    assert!(harness.query_by_label("No optional layers yet").is_some());

    harness.get_by_label("Add layer").click();
    settle(&mut harness);
    assert!(harness.state().layer_view.add_modal_open);
    assert!(harness.query_by_label("Close Add layer dialog").is_some());
    assert!(harness.query_by_label("Use ESDF").is_some());
    assert!(harness.query_by_label("Use Vim").is_some());
    assert!(harness.query_by_label("Use WASD").is_some());

    harness.get_by_label("Use ESDF").click();
    settle(&mut harness);
    assert!(!harness.state().layer_view.add_modal_open);
    assert_eq!(harness.state().tab, Tab::Layers);
    assert!(harness.state().layer_view.editing_layer_id.is_some());
    assert!(harness.query_by_label("Back").is_some());
    assert!(harness.query_by_label("ESDF navigation").is_some());
    assert!(harness.query_by_label("Current mappings").is_some());
    assert!(harness.query_by_label_contains("Keycap E:").is_some());

    harness.get_by_label("Current mappings").scroll_to_me();
    settle(&mut harness);
    let key_k = harness.get_by_label_contains("Keycap K:");
    key_k.scroll_to_me();
    settle(&mut harness);
    harness.get_by_label_contains("Keycap K:").click();
    settle(&mut harness);
    assert!(harness.state().assignment_popup_open);
    let pgup = harness.get_by_role_and_label(Role::Button, "Page Up");
    pgup.scroll_to_me();
    settle(&mut harness);
    harness
        .get_by_role_and_label(Role::Button, "Page Up")
        .click();
    settle(&mut harness);
    assert_eq!(
        harness.state().config.assignments[0].profile.layers[0]
            .mappings
            .get("k"),
        Some(&"pageup".to_string())
    );
    assert!(harness.query_by_label("Change mapping for K").is_some());

    harness
        .get_by_label("Layer settings for ESDF navigation")
        .click();
    settle(&mut harness);
    assert!(harness.state().layer_view.settings_modal_open);
    assert!(harness.query_by_label("Layer settings").is_some());
    assert!(harness.query_by_label("Close layer settings").is_some());
    assert!(harness.query_by_label("Delete layer").is_some());
    assert!(harness.query_by_label("Done").is_some());

    let hold_filter = harness.get_by_label("Filter hold keys");
    hold_filter.focus();
    hold_filter.type_text("space");
    settle(&mut harness);
    harness.get_by_role_and_label(Role::Button, "Space").click();
    settle(&mut harness);
    assert_eq!(
        harness.state().config.assignments[0].profile.layers[0].hold,
        "space"
    );

    let name_field = harness.get_by_label("Layer name");
    name_field.focus();
    name_field.type_text(" Plus");
    settle(&mut harness);
    harness.get_by_label("Rename").click();
    settle(&mut harness);
    assert_eq!(
        harness.state().config.assignments[0].profile.layers[0].name,
        "ESDF navigation Plus"
    );

    harness.get_by_label("Done").click();
    settle(&mut harness);
    assert!(!harness.state().layer_view.settings_modal_open);
    assert!(harness.query_by_label("Hold: Space").is_some());

    harness.get_by_label("Back").click();
    settle(&mut harness);
    assert!(harness.state().layer_view.editing_layer_id.is_none());
    assert!(
        harness
            .query_by_label("Edit layer ESDF navigation Plus")
            .is_some()
    );
}

#[test]
fn key_tester_records_logical_key_and_stops_on_escape() {
    let mut harness = build_harness(egui::vec2(1280.0, 820.0), 1.0, false);
    settle(&mut harness);

    assert!(harness.query_by_label("Start testing").is_none());
    assert!(harness.query_by_label("Test logical input").is_none());

    harness.get_by_role_and_label(Role::Button, "Test").click();
    settle(&mut harness);
    assert_eq!(harness.state().tab, Tab::Test);

    harness.get_by_label("Start testing").click();
    settle(&mut harness);
    assert!(harness.state().tester_active);
    assert!(harness.query_by_label("Stop testing").is_some());

    harness.key_press(egui::Key::A);
    settle(&mut harness);
    assert_eq!(harness.state().last_tested_key.as_deref(), Some("a"));
    assert!(harness.query_by_label("Last key: A").is_some());

    harness.key_press(egui::Key::Escape);
    settle(&mut harness);
    assert!(!harness.state().tester_active);
    assert!(harness.query_by_label("Start testing").is_some());
}

#[test]
#[ignore = "renders PNG screenshots into target/gui-review-tokyo for visual inspection"]
fn render_for_review() {
    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("gui-review-tokyo");
    std::fs::create_dir_all(&out_dir).expect("failed to create target/gui-review-tokyo");

    // 1. Tokyo Night defaults, plus the optional light appearance and assignment dialog.
    let mut wide = build_harness(egui::vec2(1280.0, 820.0), 1.0, true);
    settle(&mut wide);
    assert_eq!(wide.state().theme, AppTheme::Dark);
    set_app_theme(&mut wide, AppTheme::Light);
    save_review_png(&mut wide, &out_dir, "keyboard-light-1280x820.png");

    wide.get_by_label_contains("Keycap Caps Lock:").click();
    save_review_png(&mut wide, &out_dir, "assignment-light-1280x820.png");
    wide.get_by_label("Close key picker").click();
    settle(&mut wide);

    set_app_theme(&mut wide, AppTheme::Dark);
    save_review_png(&mut wide, &out_dir, "keyboard-dark-1280x820.png");

    // 2. Minimum 800x600 Light, Dark, and Assignment dialog
    let mut min_win = build_harness(egui::vec2(800.0, 600.0), 1.0, true);
    settle(&mut min_win);
    set_app_theme(&mut min_win, AppTheme::Light);
    save_review_png(&mut min_win, &out_dir, "keyboard-light-800x600.png");

    set_app_theme(&mut min_win, AppTheme::Dark);
    save_review_png(&mut min_win, &out_dir, "keyboard-dark-800x600.png");

    let caps_min = min_win.get_by_label_contains("Keycap Caps Lock:");
    caps_min.scroll_to_me();
    settle(&mut min_win);
    min_win.get_by_label_contains("Keycap Caps Lock:").click();
    save_review_png(&mut min_win, &out_dir, "assignment-dark-800x600.png");
    min_win.get_by_label("Close key picker").click();
    settle(&mut min_win);

    // 3. Full-size keyboard at 1280x820 and 800x600
    if let Some(fp) = wide.state().selected_device_fingerprint.clone() {
        wide.state_mut()
            .preferences
            .insert(fp, LayoutKind::AnsiFull.id().to_string());
    }
    save_review_png(&mut wide, &out_dir, "keyboard-fullsize-dark-1280x820.png");

    if let Some(fp) = min_win.state().selected_device_fingerprint.clone() {
        min_win
            .state_mut()
            .preferences
            .insert(fp, LayoutKind::AnsiFull.id().to_string());
    }
    save_review_png(&mut min_win, &out_dir, "keyboard-fullsize-dark-800x600.png");

    // Restore TKL layout for subsequent tab views
    if let Some(fp) = wide.state().selected_device_fingerprint.clone() {
        wide.state_mut()
            .preferences
            .insert(fp, LayoutKind::AnsiTkl.id().to_string());
    }
    if let Some(fp) = min_win.state().selected_device_fingerprint.clone() {
        min_win
            .state_mut()
            .preferences
            .insert(fp, LayoutKind::AnsiTkl.id().to_string());
    }

    // 4. Layers overview + editor + settings modal at 1280x820 (Light) and 800x600 (Dark)
    set_app_theme(&mut wide, AppTheme::Light);
    wide.get_by_role_and_label(Role::Button, "Layers").click();
    settle(&mut wide);
    wide.get_by_label("Add layer").click();
    settle(&mut wide);
    wide.get_by_label("Use ESDF").click();
    save_review_png(&mut wide, &out_dir, "layers-editor-light-1280x820.png");
    wide.get_by_label("Layer settings for ESDF navigation")
        .click();
    save_review_png(&mut wide, &out_dir, "layers-settings-light-1280x820.png");
    wide.get_by_label("Done").click();
    settle(&mut wide);
    wide.get_by_label("Back").click();
    save_review_png(&mut wide, &out_dir, "layers-light-1280x820.png");
    set_app_theme(&mut wide, AppTheme::Dark);
    save_review_png(&mut wide, &out_dir, "layers-dark-1280x820.png");
    wide.get_by_role_and_label(Role::Button, "Keyboard").click();
    settle(&mut wide);
    wide.get_by_role_and_label(Role::ComboBox, "View layer")
        .click();
    settle(&mut wide);
    wide.get_by_label("ESDF navigation").click();
    save_review_png(&mut wide, &out_dir, "keyboard-layer-dark-1280x820.png");

    min_win
        .get_by_role_and_label(Role::Button, "Layers")
        .click();
    settle(&mut min_win);
    min_win.get_by_label("Add layer").click();
    settle(&mut min_win);
    min_win.get_by_label("Use ESDF").click();
    save_review_png(&mut min_win, &out_dir, "layers-editor-dark-800x600.png");
    min_win
        .get_by_label("Layer settings for ESDF navigation")
        .click();
    save_review_png(&mut min_win, &out_dir, "layers-settings-dark-800x600.png");
    min_win.get_by_label("Done").click();
    settle(&mut min_win);
    min_win.get_by_label("Back").click();
    save_review_png(&mut min_win, &out_dir, "layers-dark-800x600.png");

    // 5. Devices tab (with synthetic external keyboard) at 1280x820 and 800x600
    set_app_theme(&mut wide, AppTheme::Light);
    wide.get_by_role_and_label(Role::Button, "Devices").click();
    wide.state_mut()
        .connected_devices
        .push(synthetic_external_device());
    save_review_png(&mut wide, &out_dir, "devices-light-1280x820.png");
    set_app_theme(&mut wide, AppTheme::Dark);
    save_review_png(&mut wide, &out_dir, "devices-dark-1280x820.png");

    min_win
        .get_by_role_and_label(Role::Button, "Devices")
        .click();
    min_win
        .state_mut()
        .connected_devices
        .push(synthetic_external_device());
    save_review_png(&mut min_win, &out_dir, "devices-dark-800x600.png");

    // 6. Test tab active at 1280x820 (Light) and 800x600 (Dark)
    set_app_theme(&mut wide, AppTheme::Light);
    wide.get_by_role_and_label(Role::Button, "Test").click();
    settle(&mut wide);
    save_review_png(&mut wide, &out_dir, "test-ready-light-1280x820.png");
    wide.get_by_label("Start testing").click();
    settle(&mut wide);
    wide.key_press(egui::Key::A);
    settle(&mut wide);
    wide.key_down(egui::Key::F);
    save_review_png(&mut wide, &out_dir, "test-active-light-1280x820.png");

    min_win.get_by_role_and_label(Role::Button, "Test").click();
    settle(&mut min_win);
    save_review_png(&mut min_win, &out_dir, "test-ready-dark-800x600.png");
    min_win.get_by_label("Start testing").click();
    settle(&mut min_win);
    min_win.key_press(egui::Key::A);
    settle(&mut min_win);
    min_win.key_down(egui::Key::F);
    save_review_png(&mut min_win, &out_dir, "test-active-dark-800x600.png");

    // 7. 150% zoom and 150% HiDPI at smallest supported window size (800x600)
    let mut zoom_min = build_harness(egui::vec2(800.0, 600.0), 1.0, true);
    set_app_theme(&mut zoom_min, AppTheme::Light);
    zoom_min.ctx.set_zoom_factor(1.5);
    save_review_png(
        &mut zoom_min,
        &out_dir,
        "keyboard-light-800x600-zoom150.png",
    );
    set_app_theme(&mut zoom_min, AppTheme::Dark);
    save_review_png(&mut zoom_min, &out_dir, "keyboard-dark-800x600-zoom150.png");
    zoom_min.get_by_label("Edit Caps Lock").scroll_to_me();
    settle(&mut zoom_min);
    zoom_min.get_by_label("Edit Caps Lock").click();
    settle(&mut zoom_min);
    assert!(zoom_min.state().assignment_popup_open);
    save_review_png(
        &mut zoom_min,
        &out_dir,
        "assignment-dark-800x600-zoom150.png",
    );
    zoom_min.get_by_label("Close key picker").click();
    settle(&mut zoom_min);
    zoom_min.get_by_role_and_label(Role::Button, "Test").click();
    save_review_png(
        &mut zoom_min,
        &out_dir,
        "test-ready-dark-800x600-zoom150.png",
    );

    let mut hidpi_min = build_harness(egui::vec2(800.0, 600.0), 1.5, true);
    set_app_theme(&mut hidpi_min, AppTheme::Light);
    save_review_png(
        &mut hidpi_min,
        &out_dir,
        "keyboard-light-800x600-hidpi150.png",
    );
    set_app_theme(&mut hidpi_min, AppTheme::Dark);
    save_review_png(
        &mut hidpi_min,
        &out_dir,
        "keyboard-dark-800x600-hidpi150.png",
    );
}
