# Keylayers native GUI replacement

Status: native Rust GUI replacement (`eframe` 0.38, no TUI) implemented and verified locally. Updated 2026-12-07. Live Polkit and physical-device release checks remain.

- **Completed in working tree**: `Cargo.toml`/`Cargo.lock` updated to `eframe` 0.38, `egui_kittest` 0.38 (`eframe`, `snapshot`, `wgpu`), and `rust-version = "1.95"`; `src/main.rs` switched to direct GUI launch (`gui::launch`) and CLI subcommands (`--demo`, `doctor`, `status`, `disable`, `export`, `import`, `--version`, `--help`); `src/storage.rs` extracted for draft/preference persistence; `Launcher.qml`, `packaging/omarchy-keylayers.desktop` (`Terminal=false`), `PKGBUILD` (Polkit/Wayland/X11/Vulkan runtime dependencies), and `.gitignore` updated.
- **Completed**: native editor, storage migration, bounded service workers, helper GUI protocol check, graphical authentication policy, direct launchers, headless interaction tests, and dark/light screenshots. Legacy TUI modules and preview scripts removed; `scripts/cli_smoke.py` covers retained CLI commands.
- **Remaining before release**: manually validate graphical `pkexec`/Polkit flows and physical-device/VM release gates. No live keyboard mappings changed during implementation.

Local verification: 64 Rust tests passed (16 core, 43 editor/storage/service, 5 helper), 32 namespace-isolated helper integrations passed, strict Clippy and optimized release build passed, CLI smoke passed, plugin and desktop entries validated. Fourteen offscreen screenshots reviewed; an isolated native Wayland demo window opened successfully. Authentication against the live installed helper was intentionally left to the release checks below.

## Outcome

Replace the terminal UI completely with a native desktop application built on `eframe` 0.38: select an attached keyboard, click physical keycaps on an interactive diagram, inspect and search outputs in a right-hand assignment inspector, save drafts separately from reviewing and applying, and run an independent 45-second test with graphical Polkit authentication. Normal key/modifier remapping is primary; hold layers are optional. Keep `keyd >= 2.6.0` as the remapping engine and the existing Omarchy plugin and desktop entry as direct GUI launchers.

Target user flow:

1. Launch the GUI directly (`omarchy-keylayers`, desktop launcher, or Omarchy plugin) or run `--demo` for an isolated sandbox.
2. Choose an attached keyboard and approximate diagram geometry in **Devices** (or save a manual layout override).
3. In **Keyboard** (opened by default), click a physical keycap and use the right-hand inspector to search and assign a key or modifier output, **Undo** edits, or **Restore** a key to its original behavior.
4. Optionally open **Layers** to create named momentary hold layers on any safe key (or load ESDF, Vim, or WASD presets) without activating them in the editor.
5. **Save draft** locally without altering system mappings, or open **Review & apply** to resolve diagnostics, inspect exact proposed changes and affected devices, authenticate via graphical `pkexec`/Polkit, and start the independent 45-second test with **Keep** or **Revert**.

## Installed design skills

Installed locally for GUI architecture, styling, and testing:

| Local skill | Source | Role |
| --- | --- | --- |
| `~/.codex/skills/egui` | [gregorycarnegie/egui-agent-skills](https://github.com/gregorycarnegie/egui-agent-skills) | Immediate-mode patterns, `eframe::App` lifecycle, panel/widget pitfalls |
| `~/.codex/skills/egui-ui-design` | [gregorycarnegie/egui-agent-skills](https://github.com/gregorycarnegie/egui-agent-skills) | Layout hierarchy, primary actions, contrast, wording, keyboard accessibility |
| `~/.codex/skills/egui-kittest` | [gregorycarnegie/egui-agent-skills](https://github.com/gregorycarnegie/egui-agent-skills) | Headless `Harness`, AccessKit queries, input simulation, offscreen snapshots |
| `~/.codex/skills/eframe-project` | [gregorycarnegie/egui-agent-skills](https://github.com/gregorycarnegie/egui-agent-skills) | `eframe` dependencies, renderer/window features, app setup |
| `~/.codex/skills/frontend-design` | Existing local skill | Restraint, typography, cohesive visual polish |

Note on crate versions: the installed `egui-agent-skills` document `egui` `0.36`, whereas this project locks `eframe`, `egui`, and `egui_kittest` at `0.38.0` in `Cargo.toml` and `Cargo.lock`. Check actual `0.38` APIs against the Cargo registry source before relying on `0.36`-specific signatures. Follow project constraints over skill defaults.

## Architecture and product decisions

- **Native GUI stack**: `eframe` 0.38 (`wgpu`/Vulkan, Wayland + X11, `accesskit`), Rust `>= 1.95`, `Cargo.lock`, `keyd >= 2.6.0`, `polkit`, `systemd`. No TUI (`ratatui`/`crossterm`), no `--ascii`, and no `--render-demo`.
- **Module layout**:
  - `src/lib.rs`: v3 schema, v1/v2 migration, validation, `keyd` config generation, conflict diagnostics (unchanged backend authority).
  - `src/devices.rs`: `/sys/class/input` discovery, full key-capability bitsets, stable fingerprints, hotplug refresh.
  - `src/layouts.rs`: bundled ANSI/ISO TKL, Full-size, and 60% fractional-unit key geometry and capability-based suggestions.
  - `src/storage.rs`: XDG-aware `config.toml` and `ui.toml` persistence, demo isolation (`demo/`), legacy backup preservation, 64 KiB draft cap.
  - `src/main.rs`: `--plugin-version` check, direct GUI launch (`gui::launch(demo)`), and non-TUI CLI subcommands (`doctor`, `status`, `disable`, `export`, `import`, `--version`, `--help`).
  - `src/gui.rs` and `src/gui/`: `eframe::App` state, four tabs (**Keyboard**, **Layers**, **Devices**, **Help**), clickable keycaps, right-hand inspector (assignment dialog in small windows), searchable outputs, Undo/Restore, draft/apply separation, logical key tester, and headless interaction/render tests.
  - `src/service.rs` (to be implemented): graphical `pkexec`/Polkit helper invocation, bounded apply/confirm/revert/status/disable handoff without blocking the UI thread.
  - `src/bin/omarchy-keylayers-helper.rs`: root-owned privileged installer (`/usr/lib/omarchy-keylayers/helper`) preserving the 256 KiB limit, validation, `/etc/keyd/omarchy-keylayers-*.conf` ownership, `/var/lib/omarchy-keylayers/` journals, and independent 45-second systemd rollback.
- **Direct launchers**: `packaging/omarchy-keylayers.desktop` (`Terminal=false`) and `Launcher.qml` (`Quickshell.execDetached(["omarchy-keylayers", "--plugin-version", "0.1.0"])`) launch the GUI directly.
- **Logical key tester only**: visualizes logical key events received by the GUI window after `keyd` and compositor processing. Clearly labeled as post-remap window input, not device-specific physical capture. Does not open raw evdev nodes or stop `keyd`.
- **Scope exclusions preserved**: no arbitrary commands, macros, tap/hold overload, chord outputs, wildcard device assignment, or QML settings panel; Escape, Enter, and Backspace remain protected source keys.

## GUI interaction and visual specification

- **Top navigation**: four tabs — **Keyboard**, **Layers**, **Devices**, **Help** — plus visible draft status (saved vs unsaved changes), active test/rollback status when pending, **Save draft**, and **Review & apply** controls.
- **Keyboard tab**:
  - Primary workspace: interactive physical keyboard diagram with clickable keycaps showing physical legends as primary labels and remapped outputs/indicators clearly distinguished.
  - Right-hand assignment inspector: selected physical key, current effective output (`This key → Sends`), plain-language explanation, searchable output picker (letters, digits, named keys, sided modifiers), **Undo**, and **Restore**.
  - Logical key tester toggle/strip: highlights logical keys delivered to the window post-remap without triggering editing shortcuts or claiming physical device provenance.
- **Layers tab**:
  - Optional named momentary layers (`id` separate from display `name`), each with a unique safe hold key (any supported key except Escape, Enter, Backspace, and never colliding with a normal remap or another layer's hold key).
  - Create, rename, and delete layers with undo support. Preset buttons add a separate layer (**ESDF**, **Vim**, **WASD**) and reject mappings conflicting with existing hold keys. A conflicting default trigger is left unassigned for the user to choose.
  - Selecting a layer edits its mappings only and never activates it on the physical keyboard.
- **Devices tab**:
  - Attached keyboard list showing human-readable names, `vendor:product` keyd selectors, connection status, and shared-selector warnings when identical devices share an ID.
  - Manual diagram layout selector (`ANSI TKL`, `ISO TKL`, `ANSI full-size`, `ISO full-size`, `ANSI 60%`) saved per device in `ui.toml`, clearly marking automatic suggestions as approximate.
  - Device/profile management (assign/remove draft assignment, diagnostics overview, disable active tool-owned mappings).
- **Help tab**:
  - Concise summary of how normal remaps vs optional layers work, protected recovery keys (**Backspace + Escape + Enter**), logical key tester limitations, Polkit/rollback guarantees, and CLI recovery (`omarchy-keylayers disable`).
- **Review & apply modal/view**:
  - Runs `diagnostics` and refuses apply while conflicts or incomplete layers exist.
  - Shows per-device proposed changes, affected physical devices for each `vendor:product` selector, and generated `keyd` config preview.
  - Triggers graphical `pkexec` authentication via `service.rs` on a background worker so the GUI stays responsive, then tracks helper-reported test deadline and exposes **Keep** / **Revert** controls.

## Device, schema, and recovery invariants

Retain all backend guarantees established in v3:

- **Three separate identities**: attached sysfs interface (`name`, `bus`, `vendor:product`, `phys`/`uniq`/path fingerprint, full capability bitsets), `keyd` selector (`vendor:product` interactively; backend accepts `vendor:product:hash`), and presentation geometry (`ui.toml`). Never persist `eventN` as identity.
- **Schema & migration**: v3 TOML (`config.toml`), 16 device assignments, 256 normal remaps per device, 8 optional layers with 64 mappings each, 64 KiB draft/import limit, 256 KiB helper request limit. V1/v2 configs migrate in memory and preserve `config.v1.backup.toml` / `config.v2.backup.toml` on first explicit save.
- **Ownership & rollback**: `GENERATED_HEADER` (`# Managed by omarchy-keylayers v1. Do not edit.\n`) and `omarchy-keylayers-` prefix remain unchanged; helper active/pending journals remain unchanged; boot recovery via `omarchy-keylayers-recover.service` and 45-second independent rollback worker remain unchanged.
- **Diagnostics**: conservative refusal of any foreign `.conf` in `/etc/keyd/` (including disjoint profiles), symlinks, single-key Hyprland bindings on consumed keys, and per-device Hyprland XKB settings that `keyd`'s virtual keyboard would bypass.

## Verification and acceptance

### Automated checks

- `bash scripts/check.sh`: formatting (`cargo fmt --all -- --check`), unit and `egui_kittest` headless UI tests (`cargo test --locked`), Clippy (`-D warnings`), release build, and `omarchy plugin validate .`.
- `cargo test --bin omarchy-keylayers gui::tests -- --nocapture`: headless interaction checks for keycap selection, remapping, layers, modal states, tester isolation, serialized saves, and worker guards.
- `cargo test --bin omarchy-keylayers gui::visual_tests::render_for_review -- --ignored --nocapture`: PNG renders under `target/gui-review/` covering dark/light themes, small windows, full-size diagrams, tabs, and 150% zoom.
- `python scripts/integration.py --require`: 32 namespace-isolated helper backend tests (with optional real `keyd` parser and pinned `keyd` 2.6.0 multilayer engine fixture).
- `python scripts/cli_smoke.py`: isolated exports, overwrite protection, canceled imports, flag-like names, XDG paths, usage, and plugin compatibility checks.

### Manual & hardware release gates remaining

- **Visual GUI inspection**: offscreen dark/light and 150% zoom screenshots reviewed locally; verify additional desktop/GPU environments before release.
- **Graphical Polkit (`pkexec`) manual test**: verify authentication prompt appearance, user cancel handling, authorization failure recovery, and live 45-second Keep/Revert/expiry transitions without freezing the window.
- **Isolated VM / physical device validation**: verify actual emitted events, sided modifier release order, active typing languages, multi-layer holds, suspend/resume, reboot recovery (`omarchy-keylayers-recover.service`), GUI window loss during active test, touchpad disable-while-typing, and package removal cleanup (`pre_remove`).
- **Marketplace publication**: publish aligned plugin/package release after hardware and Polkit validation pass.

### Done means

- Native `eframe` 0.38 GUI replaces all TUI code (`src/ui.rs`, `src/input.rs`, `tui_smoke.py`, `tui_preview.py` removed/replaced with `gui.rs`, `service.rs`, `cli_smoke.py`).
- All four tabs (**Keyboard**, **Layers**, **Devices**, **Help**), clickable keycaps, right-hand inspector, searchable outputs, Undo/Restore, separate **Save draft** and **Review & apply**, optional layers, and logical key tester work cleanly via mouse and keyboard.
- `bash scripts/check.sh`, `cargo test --bin omarchy-keylayers gui::tests -- --nocapture`, `scripts/cli_smoke.py`, and `python scripts/integration.py --require` pass after final implementation.
- Graphical `pkexec`/Polkit flow and physical/VM validation pass before general distribution; `README.md`, `PLAN.md`, and `CHANGELOG.md` match verified behavior.
