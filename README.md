# Keyboard Studio · Omarchy Keylayers

A native graphical editor (`eframe` 0.38) for keyboard remapping on Omarchy. Reassign ordinary keys, swap modifiers, or add optional hold layers. An application launcher and Omarchy plugin open the desktop window directly; `keyd` handles input after confirmation, so the editor does not need to stay open.

Target: Omarchy 4.5.0, Linux/systemd, `keyd` 2.6.0 or newer, Wayland or X11 with a Vulkan runtime, and Polkit. Automated GUI, keyd parser/engine, recovery, and native-package checks run locally. Live graphical authentication, physical keyboard behavior, reboot/power-loss recovery, and touchpad interaction still require release validation before general distribution.

## Activate your real keyboard

```bash
cd /path/to/omarchyKeyboard
makepkg -fsi
omarchy-keylayers
```

`-f` rebuilds the current source even when a package with the same version already exists. Installing the package updates both the GUI and the privileged helper; an older installed helper may share version `0.1.0` while lacking the required format/protocol probes. Run the editor without `--demo`.

The editor opens in **Devices**. Click **Select keyboard** on your real keyboard; this choice becomes the editing target across Keyboard and Layers, and provides the diagram in Test. Its name remains visible with **Change keyboard**. Assign a key, then **Review changes → Start 45s test**, authenticate, test in another application, and choose **Keep changes**. The helper starts keyd during the test and enables it after confirmation. Saving a draft alone never activates it. Demo drafts stay separate; create or import a profile for the real device.

## Native GUI editor

- The header omits branding and the duplicate keyboard picker; device selection lives in **Devices**. Tab selection glides over 160 ms while the new workspace fades in. **More options → Reduce motion** disables these transitions for the session.
- Four focused tabs: **Keyboard**, **Layers**, **Devices**, and **Test**. Help, appearance, draft saving, and undo live in **More options** (`⋯`).
- Clickable physical keycaps open a searchable assignment dialog. Geist typography, centered pill navigation, and a Tokyo Night default with an optional light appearance keep the workspace uncluttered.
- Larger Geist Semibold page and section headings separate titles from supporting text. The key tester uses a filled, icon-led **Start testing** control.
- **View layer**, above the keyboard on the right, switches between **Normal keys** and your named layers. The diagram shows that layer's overrides and inherited normal remaps; edits and the list below follow the selected layer. Selecting a layer only previews the draft; it does not activate a hold on your physical keyboard.
- Ordinary key and modifier reassignment (**Normal** remapping) is primary; no layer is needed.
- Optional named momentary hold layers on any safe key, with **ESDF**, **Vim** (HJKL), and **WASD** presets.
- Searchable output picker, **Undo**, and **Restore** actions for draft edits.
- Separate **Save draft** and **Review changes** workflows with a 45-second test and independent rollback.
- Logical key tester showing post-remap input received by the window (not device-specific raw input).
- Approximate ANSI/ISO geometry suggestions and per-device layout preferences (`ANSI TKL`, `ISO TKL`, `ANSI full-size`, `ISO full-size`, `ANSI 60%`).
- Physical key mappings independent of the active typing language, plus conservative conflict diagnostics and versioned TOML import/export.

The **ESDF** preset consumes **Right Alt** while held (`F → Right`, `D → Down`, `S → Left`, `E → Up`, `G → Home`, `H → End`). Right Alt no longer acts as Alt/AltGr or dictation on the assigned keyboard. There is no tap/hold timeout (ordinary key-repeat delay is configured by the compositor), and Shift/Ctrl combine with navigation keys.

Start in **Keyboard**: click a physical keycap and pick what it sends in the dialog. Existing remaps appear below the diagram; their pencil and trash icons edit or restore individual keys. **Layers** has its own overview, editor, and settings dialog. **Devices** contains layout and connection details. **Test** visualizes input without editing mappings.

The editor excludes arbitrary commands, macros, application-specific mappings, tap/hold behavior, chord outputs, and wildcard device assignment. **Escape**, **Enter**, and **Backspace** remain protected source keys for recovery. Unmapped normal keys keep their original behavior. Identical keyboards can share a `keyd` ID; review every affected device before applying.

Each layer has its own consumed hold key. Selecting or editing a layer in the editor never activates it on your keyboard. When several layers are held, `keyd` resolves a mapped key from the most recently activated layer containing that binding, falling through other active layers and the base map. Real-device modifier and release-order validation remains required before general distribution.

Up to 16 device assignments, 256 normal remaps per keyboard, and 8 optional layers with up to 64 mappings per layer are supported. Any supported letter, number, modifier, or named key can activate a layer, except Escape, Enter, and Backspace. Each layer needs a distinct hold key, and a hold key cannot also have a normal remap or be remapped inside a layer. Incomplete layers can be saved in drafts, but must have a hold key and at least one mapping before applying.

Linux input capabilities do not reveal exact physical key positions or sizes. Layout suggestions are approximate; choose the closest ANSI/ISO diagram in **Devices** (or save your manual layout choice per device). Geometry is a presentation preference and never changes mappings.

The logical key tester reads events delivered to the GUI window after `keyd` and compositor processing. It cannot identify which physical keyboard produced a key, and it does not listen to raw input devices or stop `keyd`. Clicking physical keycaps and using the searchable output picker always work without using the key tester.

## How to use it

### Launch the editor or demo

Build and install the native package with `makepkg -fsi` (see below), then launch **Keyboard Studio** from the application launcher or run:

```bash
omarchy-keylayers
```

To run directly from a source checkout:

```bash
cargo run --bin omarchy-keylayers -- --demo
cargo run --bin omarchy-keylayers
```

- `--demo` opens an isolated sandbox with a synthetic keyboard and stores drafts under `omarchy-keylayers/demo/`; it cannot change system mappings.
- Running with no flag targets your real attached keyboards. Exploring drafts works from `cargo run`, but **applying changes to real devices requires installing the matching native package with `makepkg -fsi`** so `/usr/lib/omarchy-keylayers/helper` is installed and matches the editor version.

### Choose your keyboard and diagram

1. Open **Devices**, choose the keyboard you want to edit, and click **Select keyboard**. The card shows **Selected**; other editing tabs use that keyboard until you choose another. A laptop's built-in keyboard may appear as **AT Translated Set 2 keyboard** rather than the laptop model.
2. Pick the closest physical diagram (`ANSI TKL`, `ISO TKL`, `ANSI full-size`, `ISO full-size`, or `ANSI 60%`). **Full-size** includes a numpad, **TKL** omits it, **60%** is compact; **ANSI** has a horizontal Enter key, while **ISO** has a tall Enter key and an extra key beside Left Shift.
3. Verify that the keys you want to edit appear where expected. Linux drivers can advertise ISO or numpad keys that a laptop lacks; manual layout choices are saved per device in `ui.toml` and only affect the drawing.

### Example: make Caps Lock act as Left Ctrl

1. Stay in the **Keyboard** tab with **View layer → Normal keys** selected (no layer needed).
2. Click **Caps Lock** in the keyboard diagram.
3. In the assignment dialog, search `ctrl` and select **Left Ctrl**. The dialog closes after a successful assignment. Modifier outputs are sided (`Left`/`Right` Ctrl, Shift, Alt, and Meta/Super are distinct).
4. Press **Ctrl+Z** or choose **More options → Undo** to reverse an edit. The trash icon beside a remap restores its original behavior. Your actual keyboard does not change until you apply.

For an ordinary key remap (such as making `F` send `Up`), select **F** and pick **Up** from the searchable outputs.

### Save, test, and keep a remap

- **More options → Save draft** (or **Ctrl+S**) writes your local draft (`config.toml`) without changing active system mappings.
- To activate changes on your keyboard:
  1. Click **Review changes**, resolve any listed conflicts, and check the proposed changes and every affected device ID (identical units can share one ID). Expand **Configuration details** to inspect generated files.
  2. Start the 45-second test and approve the graphical Polkit (`pkexec`) authentication prompt. An independent systemd rollback worker is armed before `keyd` configuration files are written.
  3. Test the changed keys or modifiers in another window. The confirmation dialog stays open in the editor.
  4. Return to the editor and click **Keep changes** before the test expires, or **Revert now**. The countdown is an estimate; the helper owns the deadline. **Refresh status** performs an explicit authenticated check; the editor never opens recurring authentication prompts. Unconfirmed changes are scheduled for independent rollback, including if the GUI closes.

### Optional layers and disabling mappings

- In **Layers**, click **Add layer**, then create a custom layer or select an **ESDF**, **Vim**, or **WASD** preset. Its editor stays in Layers. Use the gear icon to rename it or choose a safe hold key; click its diagram to assign layer mappings.
- A layer's hold key is consumed while held (with no automatic tap action) and cannot also have a normal remap.
- To observe input, open **Test → Start testing**; Escape stops the test. It reports input received by this window after system remapping, rather than simulating drafts.
- To remove all active mappings owned by this tool, use **More options → Help & recovery → Disable active mappings** or run from a working terminal:

```bash
omarchy-keylayers disable
```

If input becomes unusable, press `keyd`'s emergency sequence **Backspace + Escape + Enter** (these source keys stay protected). More recovery details are below.

## Build and install

Requirements:

- **Build**: Rust `>= 1.95` and Cargo (install via `mise` or `rustup` if missing).
- **Runtime**: `keyd >= 2.6.0` (Arch package with systemd integration), `polkit` with a running desktop authentication agent, `systemd`, Wayland (`wayland`, `libxkbcommon`) or X11 (`libx11`, `libxcb`), a Vulkan runtime/driver, and `fontconfig`. Authentication uses the desktop agent; terminal password fallback is disabled.

Build and package as an ordinary user, never as root:

```bash
cd /path/to/omarchyKeyboard
cargo build --release --locked
cargo test --locked
makepkg -fsi
```

`makepkg -fsi` installs `/usr/bin/omarchy-keylayers`, `/usr/lib/omarchy-keylayers/helper`, the Polkit authentication policy, systemd recovery units, and the **Keyboard Studio** desktop entry (`Terminal=false`). Installing the package does not activate any keyboard mapping. The GUI requires helper protocol 1; reinstall the package after this GUI rewrite even when the package version still reads `0.1.0`.

### Launchers and Omarchy plugin

Both the desktop entry (`packaging/omarchy-keylayers.desktop`) and the Omarchy menu plugin (`Launcher.qml`) launch the native GUI directly without opening a terminal. After publishing the source repository, users can add the plugin via:

```bash
omarchy plugin add <repository-url> --enable
omarchy-shell shell summon shz.keylayers '{}'
```

Plugin installation does not build or install the native package. `Launcher.qml` passes `--plugin-version` to `omarchy-keylayers`, which refuses mismatched plugin and native package versions. Whenever you update this checkout, rebuild and reinstall the native package with `makepkg -fsi` so the installed helper matches the GUI and schema version.

## CLI and TOML schema

```text
omarchy-keylayers
omarchy-keylayers --demo
omarchy-keylayers --help
omarchy-keylayers --version
omarchy-keylayers doctor
omarchy-keylayers status
omarchy-keylayers disable
omarchy-keylayers export <name> <file>
omarchy-keylayers import <file>
```

- `doctor` prints configuration diagnostics and detected keyboard IDs/names without changing mappings.
- `status` prints `keyd` service activity and any `/etc/keyd/omarchy-keylayers-*.conf` files.
- `export <name> <file>` searches saved assignments before built-in presets (`ESDF`, `Vim`, `WASD`) and writes a portable profile TOML without device IDs; it refuses to overwrite an existing file.
- `import <file>` validates a portable profile (up to 64 KiB), prompts in the terminal for an attached keyboard ID, and saves it to your draft without applying it.

Drafts live in `$XDG_CONFIG_HOME/omarchy-keylayers/config.toml` (default `~/.config/omarchy-keylayers/config.toml`), and layout preferences live in `ui.toml`. `--demo` uses the separate `demo/` subdirectory.

Version 1 and 2 drafts and portable profiles are migrated in memory on load without rewriting the file; the first explicit save preserves the original as `config.v1.backup.toml` or `config.v2.backup.toml` before writing v3. Draft files and imports are bounded to 64 KiB; the privileged helper independently bounds requests to 256 KiB and re-validates everything.

Example v3 draft:

```toml
version = 3

[[assignments]]
device = "0001:0001"

[assignments.profile]
version = 3
name = "My keyboard"

[assignments.profile.mappings]
capslock = "leftcontrol"
rightalt = "rightcontrol"

[[assignments.profile.layers]]
id = "nav"
name = "Navigation"
hold = "space"

[assignments.profile.layers.mappings]
f = "right"
d = "down"
s = "left"
e = "up"
g = "home"
h = "end"
```

The device ID above is illustrative; use your attached keyboard's ID. Portable exported profiles contain only the profile fields (`version`, `name`, `mappings`, `layers`) with no `assignments` table or device ID.

### Device selection limitations

The interactive selector uses `vendor:product` IDs. The backend accepts full `vendor:product:hash` selectors, but the editor cannot yet correlate those hashes to attached interfaces and conservatively treats hashed selectors as disconnected. Identical keyboards sharing a `vendor:product` ID share one `keyd` selector and cannot be assigned independently through the UI.

## Security, conflicts, and recovery

- **Privilege boundary**: The GUI runs strictly as your ordinary user and never invokes `sudo` inside a terminal or installs passwordless rules. System changes are delegated via graphical `pkexec` (Polkit) to `/usr/lib/omarchy-keylayers/helper`, which owns `omarchy-keylayers-*.conf` files in `/etc/keyd/` and transaction journals in `/var/lib/omarchy-keylayers/`.
- **Conflict diagnostics**: Before applying, resolve diagnostics covering existing `keyd` profiles, Hyprland single-key bindings (such as Right Alt dictation) on consumed keys, and per-device Hyprland XKB settings. Activation refuses any foreign `.conf` file in `/etc/keyd/`—including disjoint profiles—and never merges or replaces unrelated files. Because `keyd` exposes a virtual keyboard, per-device compositor settings matching the physical keyboard name may be bypassed; confirmed mappings apply system-wide across consoles and login sessions.
- **Independent 45s rollback and boot recovery**: Applying arms an independent systemd rollback worker before modifying `/etc/keyd/`. Closing the GUI does not cancel rollback. Unfinished transactions are recovered before `keyd` starts at boot via `omarchy-keylayers-recover.service`. External edits to managed files block automatic rollback and require manual resolution.
- **Service restoration**: The helper records whether `keyd` was originally enabled and running, and restores that state when disabling this tool's mappings (unless another configuration adopted the service). It also reverts any pending test before disabling confirmed mappings.
- **Package removal and laptops**: Disabling or removing the Omarchy plugin does **not** disable `keyd` mappings. Always disable mappings before uninstalling the native package; if `pre_remove` cleanup fails and `pacman` continues removal, reinstall the package to regain the helper and disable cleanly. Laptop users should verify touchpad disable-while-typing behavior after enabling `keyd`.

## Development checks

```bash
bash scripts/check.sh
cargo test --locked
cargo test --bin omarchy-keylayers gui::tests -- --nocapture
cargo test --bin omarchy-keylayers gui::visual_tests::render_for_review -- --ignored --nocapture
python scripts/cli_smoke.py
python scripts/integration.py --require
```

- `scripts/check.sh` runs formatting (`cargo fmt --all -- --check`), `cargo test --locked` (including `egui_kittest` headless UI tests), Clippy (`-D warnings`), a release build, and `omarchy plugin validate .`.
- `gui::tests` exercises GUI interactions without a display. The ignored `render_for_review` test uses a GPU or Mesa software renderer to write dark/light, full-size, small-window, dialog, and 150% zoom PNGs under `target/gui-review-tokyo/` for visual inspection.
- `scripts/integration.py --require` runs 32 namespace-isolated helper backend tests inside an unprivileged user/mount namespace and chroot with keyd/systemd boundaries mocked (`--require` turns missing namespace support into a failure instead of a skip). If `target/keyd-fixture/usr/bin/keyd` is present, it also checks generated configs against the real `keyd` parser, and the optional pinned `keyd` 2.6.0 engine fixture (`--prepare-keyd-engine HelperIntegration.test_multilayer_engine_events`) tests multilayer precedence, fallthrough, and modifier inheritance in memory without accessing host devices.
- `scripts/cli_smoke.py` checks headless CLI exports, overwrite protection, canceled imports, flag-like filenames, XDG paths, usage, and plugin version errors. Terminal smoke and preview scripts have been removed.

Use an isolated VM or disposable keyboard before live privileged testing. Verify emitted events, modifier release ordering, active typing layouts, key repeat, suspend/resume, real reboot recovery, Polkit cancellation/timeout, package removal, and touchpad behavior before any release.
