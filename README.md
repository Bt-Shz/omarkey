# Keyboard Studio · Omarchy Keylayers

A visual terminal editor for keyboard remapping on Omarchy. Reassign ordinary keys, change modifier keys, or add optional hold layers. A small Omarchy plugin launches the editor; keyd handles input after a mapping is confirmed, so the editor need not remain open.

Initial target: Omarchy 4.5.0, Linux/systemd, keyd 2.6.0 or newer. This is an early implementation: live input, rollback under real power failure, touchpad compatibility, and marketplace publication require validation before general distribution. No application can guarantee compatibility with every future system update.

## Visual editor

- Visual keyboard editing with mouse selection and keyboard navigation.
- Ordinary key and modifier reassignment without a layer key.
- Optional named momentary layers, with a choice of activation keys.
- ESDF, Vim HJKL, and WASD presets; configurable hold key.
- Generic ANSI/ISO geometry suggestions and saved manual layout choices.
- Optional terminal key capture and recent/pressed-key feedback.
- Physical key mappings independent of the active typing language.
- Configuration validation and conservative conflict diagnostics.
- Review before applying; a 45-second test period with independent rollback.
- Versioned TOML preset import/export.

The ESDF preset consumes Right Alt while held: F → Right, D → Down, S → Left, E → Up, G → Home, H → End. Right Alt no longer acts as Alt/AltGr or dictation on the assigned keyboard. There is no tap/hold activation timeout. Ordinary key-repeat delay is configured separately by the compositor. Shift/Ctrl combine with navigation keys.

Start in **Normal keys**: select a physical key, choose **Change key**, then pick the key or modifier it should send. **Restore original** removes that override. The keyboard keeps its physical labels; the inspector explains the selected key's behavior. **Layers** is an optional section for mappings that apply only while another key is held.

The editor excludes arbitrary commands, macros, application-specific mappings, tap/hold behavior, chord outputs, and wildcard device assignment. Escape, Enter and Backspace remain protected source keys for recovery. Unmapped normal keys keep their original behavior. Identical keyboards may share a keyd ID; review every affected device before applying.

Each layer has its own consumed hold key. Editing a layer never activates it. When several layers are held, keyd resolves a mapped key from the most recently activated layer containing that binding, falling through other active layers and Base. Real-device modifier and release-order validation remains required before general distribution.

Up to 256 normal remaps and eight optional layers are supported per keyboard, with up to 64 mappings per layer. A supported letter, number, modifier or special key can activate a layer, except the three recovery keys. Each layer needs a distinct trigger. A trigger cannot also have a normal remap. Incomplete layers can be saved but must be completed or removed before applying.

Keyboard capabilities do not reveal exact physical geometry. Layout suggestions are labeled approximate; choose the matching ANSI/ISO size manually when necessary. Split/custom layouts can use the key list. Geometry is a presentation preference and never changes mappings.

Terminal capture receives logical input after remapping and cannot identify the originating physical keyboard. Enhanced terminals can report press/release and some standalone modifiers; other terminals show brief recent-key feedback. Diagram selection and searchable key pickers work without capture. The editor does not listen to raw input devices or stop keyd to capture keys.

## How to use it

### Open the real editor

Build and install the native package using the instructions below, then run `omarchy-keylayers` or launch Keylayers from the application launcher. `--demo` is a separate sandbox: it has a synthetic keyboard and cannot apply changes to your real keyboard.

The package contains both the editor and its privileged helper. Running a newly built editor beside an older installed helper is enough to explore the UI, but applying changes requires reinstalling the matching native package with `makepkg -si`.

### Choose your keyboard and its diagram

1. Click the keyboard dropdown and choose the device you want to change. A laptop's built-in keyboard may be named **AT Translated Set 2 keyboard** rather than the laptop model.
2. Click the layout dropdown and choose the closest physical diagram. **Full-size** includes a numpad; **TKL** omits it; **60%** is compact. **ANSI** has a horizontal Enter key; **ISO** has a tall Enter key and an extra key beside Left Shift.
3. Check that the keys you intend to edit are shown in the expected positions. Layout choice changes the drawing, not the keyboard's language or mappings.

An automatically suggested layout is an approximation. Linux drivers can advertise ISO/numpad keys that are absent from the actual keyboard, especially on laptops. Choose the correct template manually when the suggestion is wrong; the choice is saved for that device. Custom/split geometry is not inferred automatically.

### Example: make Caps Lock act as Ctrl

1. Stay in **Normal keys**. No layer is needed.
2. Click **Caps Lock** in the diagram. The inspector below shows **Caps Lock → Caps Lock** if it is unchanged.
3. Click **Change key**, then **Act as a modifier**.
4. Click **Left Ctrl** in the list, or type `ctrl` to filter it and press Enter.
5. The inspector now shows **Caps Lock → Left Ctrl**. This is a draft: your actual keyboard has not changed yet.

For an ordinary remap, use **Send another key** instead. For example, select F and choose Up arrow. Modifier choices are sided: Left/Right Ctrl, Shift, Alt and Super/Windows are distinct.

You can use arrows to select a key, Enter to open its actions, and Escape to go back. **Undo** reverses a draft edit. **Pick by pressing** is optional and uses the input reaching the terminal; clicking the diagram is the reliable fallback when remapping or language settings make capture ambiguous.

### Save, test and keep a remap

**Save draft** stores your work for later; it does not activate it. To activate:

1. Click **Review & apply**. Resolve any listed conflicts, then read the proposed changes and the affected device IDs. One ID can match multiple identical keyboards.
2. Choose **Start 45s test**. Authenticate in the terminal when prompted. The independent recovery worker is armed before the new configuration is installed.
3. Test in another application: for the example, hold Caps Lock and press C or another familiar Ctrl shortcut. Check the keys and modifiers you changed.
4. Return to the editor and choose **Keep changes** before the test expires, or **Revert now** to undo it. An unconfirmed test is scheduled for automatic rollback even if the editor closes.

**Test keys** on the main screen is different: it visualizes input the terminal receives now. It does not simulate draft mappings or activate them. Press Escape to finish that input test.

### Restore keys or use optional layers

- To restore one key, select it and choose **Restore**. Review and apply that draft to change the active configuration. Restoring the last remap removes this tool's assignment for that keyboard.
- To remove all active mappings owned by this tool, close any dialog and press `d`, then confirm **Disable**; or run `omarchy-keylayers disable` from a working terminal.
- To add a layer, select its intended trigger, open **Change key → Hold a layer**, then choose or create the layer. Give it a name and assign keys within it. For example, hold F12 for a Navigation layer in which H/J/K/L send arrow keys.
- A layer trigger is consumed while held; it has no automatic tap action. It cannot also be an ordinary remap. Use **Layers → Settings** to change its trigger, rename it, duplicate it, or delete it. In a layer, **Use normal key** removes that layer's override and falls back to Normal keys.

If input becomes unusable, keyd's emergency sequence is **Backspace + Escape + Enter**. Those source keys remain protected by this editor. More recovery details are below.

## Build and install

Rust and Cargo are build dependencies; if missing, install a Rust toolchain through mise. Runtime keyd must use the Arch package, because it needs system service integration. Build as the ordinary user, never as root:

```bash
cd /path/to/omarchyKeyboard
cargo build --release --locked
cargo test --locked
makepkg -si
```

`makepkg -si` builds a local Arch package and asks for package-install authentication when necessary. Installing the package does not activate a keyboard mapping. Launch `omarchy-keylayers` or select Keylayers from the application launcher.

The plugin checkout and native package are separate installations. After publishing the source repository, users can add its Git URL with `omarchy plugin add <repository-url> --enable`. The root manifest and QML entry point are directly compatible with Omarchy's plugin loader. Plugin installation does not execute build scripts or install the native binaries. Keep the plugin and native package versions aligned.

Launch the installed plugin explicitly:

```bash
omarchy-shell shell summon shz.keylayers '{}'
```

The plugin launches the Rust TUI in Omarchy's default terminal. The launcher supplies its version to the TUI, which refuses mismatched plugin/native versions. Before a privileged action, the TUI checks the installed helper's package version and configuration format. Rebuild and reinstall the native package after updating this checkout; an older helper cannot apply v3 configurations even if its package version is still `0.1.0`.

## CLI

```text
omarchy-keylayers
omarchy-keylayers --demo
omarchy-keylayers --ascii
omarchy-keylayers --help
omarchy-keylayers doctor
omarchy-keylayers status
omarchy-keylayers export <name> <file>
omarchy-keylayers import <file>
omarchy-keylayers disable
```

`doctor` and `status` inspect the setup without activating mappings. Imported presets contain no device assignments. Review a profile and select a keyboard before applying it.

`--demo` opens a synthetic keyboard with system changes disabled; its drafts and layout preferences use the separate `omarchy-keylayers/demo/` configuration directory. `--ascii` uses ASCII drawing characters. Select an attached device with `b`, then edit its layers and physical keys:

| Key | Action |
| --- | --- |
| Tab / Shift+Tab | Move focus between layer strip, keys and device selection |
| Arrows | Navigate the focused control; narrow terminals use a scrollable key list |
| Click a key / arrows | Select a physical key; the inspector shows what it sends |
| Enter / **Change key** | Open action cards for another key, a modifier, capture, restore or an optional layer |
| `b` / `v` | Choose keyboard / physical layout |
| `l` / **Layers** | Open optional layers; Normal keys always remains available |
| `[` / `]` | Switch the optional layer being edited, without activating it |
| `n` / `N` | Create / duplicate a layer; duplicates need a distinct hold key |
| `r` / `X` | Rename / delete the selected layer |
| `h` | Choose the selected layer's hold key |
| `o` / Settings | Manage the selected optional layer |
| `P` | Load a preset into an optional layer; confirmation protects custom mappings |
| `i` | Remove the selected override and inherit its normal behavior |
| `x` | Remove the selected keyboard's draft assignment |
| `p` / `c` | Capture a logical terminal key to select a source / assign an output |
| `t` / **Test keys** | Show received key presses without executing editor shortcuts; Escape finishes testing |
| `z` / `y` | Undo / redo draft edits |
| `s` | Save the draft without changing active mappings |
| `a` | Run diagnostics and open a scrollable configuration review; uppercase `A` starts the test |
| `d` | Confirm removal of this tool's active mappings |
| `k` / `r` | During preview, keep or revert the mapping |
| F1 / `?` | Show help and additional controls |
| Esc | Cancel or close the current editor; does not quit at the root |
| `q` / Ctrl+C | Quit, with Save/Discard/Cancel for unsaved edits; Ctrl+C cancels a modal |
| Ctrl+Z | Suspend after restoring terminal modes; resume with shell job control |

Click action cards and picker rows directly, or use arrows and Enter. Type in a picker to search; Escape cancels. During armed capture, Enter and Escape are candidate keys; Ctrl+C cancels, and a separate confirmation accepts the candidate. The configuration review supports scrolling and Escape to cancel. Quitting during a test leaves independent rollback armed.

Save drafts in `$XDG_CONFIG_HOME/omarchy-keylayers/config.toml` (default `~/.config/omarchy-keylayers/config.toml`); presentation choices live in `ui.toml`. Export searches saved assignments before built-in presets by profile name; the destination must not already exist. Import prompts for an attached keyboard ID and saves a draft without applying it.

Version 1 and 2 drafts and portable profiles are migrated in memory. Opening a draft does not rewrite or apply it. The first explicit save preserves the original as `config.v1.backup.toml` or `config.v2.backup.toml` before writing v3. Draft files are limited to 64 KiB; the helper separately bounds incoming requests to 256 KiB and validates the configuration itself.

Example v3 draft with normal remapping and an optional layer:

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

The example device ID is illustrative; use your attached keyboard's ID. A portable exported preset contains only the profile fields, with no surrounding `assignments` table or device ID.

The interactive selector currently uses `vendor:product` device IDs. Full `vendor:product:hash` selectors are accepted by the configuration backend, but the editor cannot yet correlate those hashes to attached interfaces and conservatively treats them as disconnected. Exact physical-model detection and independent assignment of identical keyboards remain limitations.

## Configuration and recovery

The ordinary-user editor delegates system changes to the packaged, root-owned helper through terminal authentication. It never runs the TUI as root or installs a passwordless authorization rule. Keyd files use the `omarchy-keylayers-*.conf` namespace in `/etc/keyd/`; transaction state belongs to `/var/lib/omarchy-keylayers/`. Existing unrelated files are not merged or replaced.

Before activation, resolve diagnostics concerning existing keyd profiles, Right Alt dictation, language-switch shortcuts, or device-specific XKB remaps. Activation conservatively refuses any foreign keyd `.conf` file, including disjoint profiles; the editor never migrates or merges them. Keyd exposes a virtual keyboard, which may bypass compositor settings that match the physical keyboard's name. Automatic compositor migration is outside this editor's scope. Confirmed mappings apply system-wide, including consoles and other login sessions.

Applying starts an independent systemd rollback worker before changing the keyd files. Confirm the test within 45 seconds to retain it. Closing the terminal or losing the editor does not cancel that worker. Unfinished transactions are recovered before keyd starts at boot. External modifications prevent unsafe restoration and require manual resolution.

The helper records keyd's original running/enabled state and restores it when disabling the tool's mappings, provided another configuration has not adopted the service. It also reverts any pending preview before disabling confirmed mappings.

If input becomes unusable, keyd's emergency sequence is **Backspace + Escape + Enter**. Keep these keys available. From a working terminal, disable this tool's mappings:

```bash
omarchy-keylayers disable
```

Disabling/removing the Omarchy launcher alone does **not** disable keyd mappings. Disable mappings before removing the native package. The package's removal hook attempts cleanup, but pacman does not guarantee that a failed scriptlet aborts removal. Resolve cleanup errors before removing the package; if it has already been removed, reinstall it to recover access to the helper. Other keyd profiles and user settings must remain intact.

Laptop users should verify touchpad disable-while-typing after enabling keyd. The editor does not silently alter libinput quirks. Resolve any required compatibility fix explicitly before relying on the configuration.

## Development checks

```bash
bash scripts/check.sh
python scripts/tui_smoke.py
python scripts/integration.py --require
python scripts/tui_preview.py
```

Checks build and test the Rust code and validate the Omarchy manifest. The pseudo-terminal smoke test uses a synthetic keyboard and isolated drafts to exercise editing, saving, resize, quitting, and terminal restoration. The integration suite runs the real helper inside an unprivileged user/mount namespace and chroot, with keyd/systemd boundaries mocked. `--require` makes missing namespace support a failure rather than a skip. These checks do not install software or change host keyboard mappings.

The optional preview script requires installed `tmux`, fontconfig and Python Pillow. It captures live demo frames in its own tmux server at 120x36, 80x24 and 60x24, then writes ANSI, text and rendered PNG frames to `target/previews/`. It uses an isolated configuration and does not touch existing tmux sessions. `--color` enables the preview palette even when `NO_COLOR` is set, only inside that isolated preview. `--states` also captures the action cards and modifier picker. Use `--layout iso-full --size 128x40` to reproduce a full-size keyboard at an intermediate terminal width; repeat `--size` for several sizes. For a plain render without a terminal, use `omarchy-keylayers --render-demo 120 36`.

Integration scenarios include validation/reload failures, partial writes, boot recovery, terminal-independent expiry, ownership checks, symlinks, external edits, interrupted commit finalization, pending-preview disable, original service-state restoration, legacy configuration migration, multiple layers and preserving unrelated configurations. If an extracted Arch keyd binary is present at `target/keyd-fixture/usr/bin/keyd`, the integration suite also validates generated output against its real parser without installing keyd.

The optional pinned keyd 2.6.0 engine fixture tests layer precedence, fallthrough, held-key release and Shift/Ctrl inheritance entirely in memory. Prepare and run it with:

```bash
python scripts/integration.py --require --prepare-keyd-engine HelperIntegration.test_multilayer_engine_events
```

Preparation downloads checksummed upstream source into `target/` and compiles its test engine. Ordinary integration runs include this scenario when the fixture exists; otherwise that scenario reports a skip. This does not start keyd or access keyboard devices.

Use an isolated VM or disposable keyboard for live privileged testing. Before a release, test emitted events, key-release ordering, modifiers, both language layouts, repeat, suspend/resume, real reboot recovery, terminal loss during preview, package removal, and touchpad behavior. Compare latency against the same mapping configured directly in keyd; the Rust editor must not intercept typing events. Namespace tests and parser checks do not establish hardware compatibility or exercise the actual systemd service manager.

Updates replace packaged binaries and the launcher without automatically reapplying mappings. Configuration lives outside `/usr/share/omarchy/`. Keep backups of your profiles and retain `Cargo.lock` for repeatable dependency resolution.
