# Keylayers visual editor redesign

Status: general keyboard remapping redesign implemented and audited locally. Updated 2026-12-07. Host keyboard mappings unchanged; hardware release validation remains outstanding.

## Implementation checkpoint

- Implemented visual key reassignment, mouse hit testing, spatial navigation, layer tabs/settings, explicit presets, undo/redo, draft guards and scrollable error/review views.
- V3 adds normal key and modifier mappings alongside optional layers. V1/v2 migration preserves existing layers and backs up original drafts on explicit save. Canonical validated key names retain a bounded representation; no general behavior framework is needed.
- Added device metadata/fingerprints, hotplug refresh, approximate ANSI/ISO layout suggestions and manual layout preferences. No exact-model catalog is bundled yet; automatic geometry remains explicitly approximate.
- Added negotiated terminal capture/feedback and terminal-mode cleanup. Physical device capture remains deferred because keyd grabs active devices.
- Added an isolated `--demo`, wide/compact/list layouts, ASCII mode and live PTY preview tooling. Demo saves use a separate configuration directory and cannot activate system mappings.
- Preserved independent rollback and ownership markers; added bounded helper status receipts, fresh connection checks at Apply and full old/proposed file review.
- Verification passed: 56 Rust tests, 32 isolated helper integrations, sided-modifier engine checks, real PTY mouse/capture/migration/termination flows, CLI edge cases, Clippy, release build and visual inspection of full-size keyboards, action cards and modifier pickers. See README for reproducible commands.

Audit fixes: intermediate-width full-size keycaps, distinct numpad labels, non-overlapping compact rows, suggested-layout labels, preview exit/error visibility, bounded service queries, modified-shortcut diagnostics, external-signal terminal cleanup, explicit demo paths, XDG-only setups and incomplete portable draft imports. Local Git history records the baseline and grouped fixes; the audit tag is a development checkpoint, not a hardware-validated release.

Remaining before general distribution: actual hardware/VM validation, exact board definitions where justified, physical-capture feasibility, and marketplace publication. A QML GUI, chord outputs, macros and firmware tooling remain outside this implementation.

## Outcome

Turn the existing Rust TUI into a visual keyboard editor: select a keyboard, select a physical key, choose what it sends, review, then test. Normal remapping is primary; layers are optional. Keep keyd as the remapping engine and the existing Omarchy plugin as the launcher.

Target experience:

1. Select an attached keyboard; see its recognized or user-confirmed geometry.
2. Open Normal keys initially; optionally switch to named momentary layers.
3. Click a drawn key or navigate to it with the keyboard.
4. Choose a key or modifier through labeled visual action cards; capture is an optional shortcut.
5. Assign a layer's hold key, with clear consequences for its ordinary modifier behavior.
6. Save a draft, inspect changes, start the independent 45-second test, Keep or Revert.

## Installed design skills

Installed globally, available to Codex on the next turn:

| Local skill | Source | Role |
| --- | --- | --- |
| `/home/shz/.codex/skills/tui-design` | [gfargo/tui-design-skill](https://github.com/gfargo/tui-design-skill/tree/main/plugins/tui-design/skills/tui-design) | Primary workflow; Ratatui/Crossterm, responsive layouts, input, testing, terminal lifecycle |
| `/home/shz/.codex/skills/tui-visual-design` | [hyperb1iss/hyperskills](https://github.com/hyperb1iss/hyperskills/tree/main/skills/tui-design) | Supporting visual catalog; keycaps, glyphs, focus, restrained color |

Both upstream skills use `tui-design`; the second skill's directory and frontmatter name were changed to `tui-visual-design` to avoid collision. Both descriptions were quoted and frontmatter YAML parsed successfully. References were retained. No upstream scripts were executed; installation used Codex's skill-installer helper.

Use the primary skill for implementation decisions; supporting skill supplies visual options. Follow project constraints over either skill. Do not introduce a framework, dependencies, animation, or a neon palette merely because a reference suggests one.

## Evidence and constraints

Three agents independently reviewed architecture, reference interactions, and device/input feasibility. Findings below combine their reports with local inspection.

### Baseline before redesign

| Area | Existing behavior | Required change |
| --- | --- | --- |
| `src/main.rs` | Startup sysfs enumeration, one text panel, blocking pickers, key-press events only | Visual editor state, mouse hit testing, spatial navigation, device refresh, capability-aware input |
| `src/lib.rs` | Strict v1 config; one `Profile { name, hold, mappings }` per device | Versioned multi-layer model, migration, typed actions, expanded validation/generation |
| Device discovery | Name, VID:PID, A/Z capability heuristic; no geometry | Better metadata and grouping; separate attachment, apply selector, geometry |
| Presets | Enter cycles presets, replacing custom edits | Explicit load/replace action with undo |
| Helper | Validates and generates keyd config; parser check; independent recovery | Preserve transaction boundary; extend schema validation only where required |
| Omarchy integration | `manifest.json` + `Launcher.qml` launch TUI | Retain launcher; no QML settings panel in this redesign |
| Tests | Unit/render tests, PTY smoke, isolated helper integration | Extend existing checks with layers, geometry, interaction, migration and input fixtures |

Baseline limits were 16 assignments, 64 mappings per profile and four hold keys. V3 supports 256 normal remaps plus eight optional layers with 64 mappings each, modifier outputs and broader triggers. Escape/Enter/Backspace remain protected source keys; chord outputs remain unsupported.

### What the reference actually establishes

[Keymap Editor](https://nickcoutsos.github.io/keymap-editor/) is the interaction reference, not a backend to adopt. Its documented layouts come from board definitions (`info.json`) or inferred ZMK matrix transforms. This is not universal detection of a connected keyboard's exact physical geometry. The public repository explicitly lags the hosted application; source-backed interaction observations are not a complete audit of the current hosted UI.

Borrow layer selection, contextual reassignment, searchable value picking, stable geometry across layers, and action labels on keycaps. Do not import ZMK behavior trees, firmware building/flashing, GitHub account integration, macros, combos, or a generic keyboard framework.

### Physical input limits

- Terminal events are delivered logical input after remapping/compositor processing. They do not identify which attached keyboard produced an event.
- Enhanced terminal protocols can supply more key identities and release events. Availability must be negotiated and tested, including through tmux.
- keyd grabs assigned physical devices. A parallel evdev reader cannot simply observe those grabbed inputs; `keyd monitor` while keyd runs observes remapped output. Do not present either as universal physical capture.
- Linux key capabilities and HID reports do not guarantee physical key positions, sizes, split geometry, or printed legends.

These limits affect feature labeling and implementation order, not whether visual editing is possible.

## Product decisions

- Keep Rust, Ratatui 0.30, Crossterm 0.29, Cargo.lock, keyd, native packaging and plugin launcher.
- Full-screen editor with a device selector, Normal keys view, optional Layers section, keyboard canvas and always-visible selected-key inspector.
- Normal keys are editable and require no layer trigger. Support modifier swaps and ordinary remaps, such as Caps Lock to Left Ctrl.
- Support multiple independent momentary layers; create, rename, duplicate, delete. Stable machine IDs separate from display names.
- Layer selection is editor state. It never changes live mappings. Active system configuration and selected draft layer have separate labels.
- A layer trigger consumes that key while held, as today. No implicit tap action, overload, latch, one-shot, or toggle behavior.
- Separate a key used to activate a layer from a modifier emitted by a mapping. UI must not call both simply “mod”.
- Ordinary actions are a supported key, modifier or Restore original. Compile modifiers to keyd's native representation internally; do not expose that implementation as a custom layer. Validate emitted events. Chords remain later scope.
- Every pointer action has a keyboard path. Capture is optional; diagram and searchable picker always work.
- Edits remain local drafts. Existing review/test/Keep/Revert and recovery rules remain authoritative.

## Interaction and visual specification

### Main loop

- Device controls show readable names. Technical scope and capture details belong in Details/Help.
- Normal keys is selected initially. Layers is optional, with trigger settings and presets inside that section.
- Physical legends stay primary on keycaps; assigned actions are secondary. Do not replace source names with cryptic markers.
- Click selects a key. The inspector shows This key -> Sends, a plain explanation, and labeled icon buttons for Change, Restore and press-to-select. Enter opens action cards; pickers support mouse rows and keyboard navigation.
- Reassigning updates the selected draft binding only. Escape cancels without losing the prior value. Removing an override means inherit, not “disable key”.
- Session undo/redo records semantic edits, including trigger changes, preset replacement and layer deletion. Unsaved changes are visible; quitting offers Save/Discard/Cancel only when needed.
- Layer deletion shows its trigger and changed bindings. Duplicating a layer copies mappings but requires a new unique trigger before application.
- Search/capture/modals own input exclusively: typing `q`, `s`, or `a` must not quit, save or apply. Captured repeat events cannot create duplicate edits.
- Footer derives from action definitions and current mode. Escape closes/cancels/backtracks; root quit is explicit. Keep/Revert remain reachable during preview.

### Appearance

Calm developer-tool feel: terminal theme foreground/background, restrained accent, consistent alignment, subtle separators, legible key labels. Keyboard drawing is the main visual; no mandatory splash, oversized ASCII logo, decorative charts or animation.

Define semantic styles: normal text, secondary text, focus, selected key, remapped key, layer trigger, pressed/recent key, warning, error. Distinguish states without color. Selected and pressed are separate states; inspector explains both when they overlap. Unicode keycaps have an ASCII fallback; Nerd Fonts are optional.

Wide composition: retain physical legends, keep layers secondary and show the inspector below the keyboard. Icons always have readable labels:

```text
KEYBOARD STUDIO       [Internal keyboard]          Draft saved
[ Normal keys ] [ Layers (optional) ]
1 SELECT A KEY                                    [Test keys]

  [Esc] [F1] [F2] ...
  [`] [1] [2] ...
  [Tab] [Q] [W] [E] [R] ...
  [Caps] [A] [S] [D] [F] ...
  [Ctrl] [Super] [Alt] [Space] [Right Alt]

2 CHOOSE WHAT IT SENDS
[ Caps Lock ] -> [ Left Ctrl ]
Hold Caps Lock to use Left Ctrl.
[Change key] [Restore] [Pick by pressing]

[Undo] [Save draft] [Review & apply] [Help]
```

At 80x24: compact canvas where readable; inspector below; device selector and layer controls remain available. Full-size or split geometries may require a viewport or list, never unreadable shrinking.

At 60x24: default single-pane mapping list; optional keyboard viewport follows selection. Layer/device editors open as separate views. Preserve selection/scroll when returning to wide mode.

```text
KEYBOARD STUDIO                             Draft saved
[Normal keys] [Layers]
Physical key         Sends
> Caps Lock          Left Ctrl
  F                  F

[ Caps Lock ] -> [ Left Ctrl ]
Hold Caps Lock to use Left Ctrl.
[Change key] [Restore] [Pick by pressing]
[Save draft] [Review & apply] [Help]
```

Test 120x36, 100x30, 80x24, 60x24, rapid resize and transient zero areas. Define the hard minimum after measuring actual essential controls; below it show recovery/quit instructions without losing drafts. Do not hardcode a minimum that unnecessarily prevents list editing.

## Device and layout model

Keep three identities separate:

1. Attached device/interface: name, bus, vendor/product, sysfs parent, physical path and optional serial/unique ID, supported keys.
2. keyd selector: backend ID and all physical interfaces/devices it matches. Full keyd IDs are not guaranteed serial identities; identical units may still share IDs.
3. Geometry: physical key IDs, canonical Linux/keyd names and fractional-unit rectangles, independent of output labels or typing language.

Resolver precedence:

1. Saved explicit user choice for a sufficiently stable local fingerprint.
2. Verified, unambiguous known-model definition.
3. Capability-assisted generic suggestion, clearly labeled approximate.
4. Unknown geometry: choose a generic template or use the key list.

Start with a small bundled set: ANSI full-size, ANSI TKL and ISO counterparts, plus a compact template only when its exact variant is explicit. Add JIS/split/ortholinear definitions only with verified fixtures; list editing remains available meanwhile. Avoid a layout authoring framework. Geometry selection changes presentation only.

Never persist `eventN` as identity. Group composite interfaces cautiously; metadata is evidence, not permission to merge unrelated devices. Parse capability bitsets completely rather than only their lowest word. Reject ambiguous exact-model matches instead of guessing. Do not confuse typing-language legends with physical geometry.

Refresh attachment state periodically through the existing loop first; preserve selection by stable metadata and retain disconnected drafts. Disconnect clears highlights/capture and requires revalidation before applying. Show all devices affected by a keyd selector; do not imply independent assignments for identical selector IDs.

Persist presentation preferences in a separate versioned ordinary-user file, proposed `ui.toml` beside `config.toml`. Do not send geometry, UI state or input observations to the privileged helper. Portable preset exports carry layer behavior, not device assignments or local fingerprints.

## Layer schema, migration and compilation

- V3 schema: device assignment -> profile -> normal mappings plus bounded optional layers. Each layer has stable ID, display name, activation key and mappings. Use canonical supported key names, never arbitrary keyd expression strings.
- Limits: 16 device assignments, 256 normal remaps per device, eight optional layers with 64 mappings each, bounded names/IDs and total serialized size. Draft load/import cap is 64 KiB; helper request cap is 256 KiB. Enforce serialized limits before saving.
- Separate editable draft validity from apply-ready validity. A newly created layer may lack a trigger or mappings while being edited; Apply stays disabled with exact diagnostics. The helper independently rejects incomplete/invalid requests.
- Decode v1 explicitly and convert its hold/mappings to one Navigation layer in memory. Preserve behavior and keyd output semantics. Opening a file does not rewrite or apply it.
- On first explicit v3 save, preserve the original v1/v2 draft in a non-overwriting backup, then use atomic save. Handle existing backups and failed writes without discarding drafts. Import v1/v2 profiles; export v3; reject unknown future versions.
- Never use display names as keyd section syntax. Generate deterministic safe IDs and canonical key names. Validate duplicates, triggers, reserved sources, bounds and unsupported actions in both ordinary code and helper.
- Reject duplicate activation keys, normal-remap/trigger conflicts and activation-key remaps inside layers. Preserve recovery restrictions. Broader triggers and modifier outputs require parser and actual engine tests.
- Multi-hold behavior is a release gate: test keyd 2.6+ precedence, conflicting mappings, modifier inheritance and both release orders. Document measured backend semantics; do not invent last-held-wins behavior or synthesize composite layers. If semantics cannot be made predictable, defer shipping multilayer activation rather than simulate it in the TUI.
- Extend diagnostics over all triggers: consumed Alt/AltGr/Ctrl behavior, dictation/language switches, per-device XKB settings and existing conservative foreign-keyd checks.
- Preserve legacy generated-file ownership recognition: `GENERATED_HEADER` currently contains literal `v1` and participates in ownership checks. Schema version changes must not cause old managed files to become “foreign”.
- Do not migrate helper Active/Pending recovery journals: they store generated file text. Existing recovery must remain able to restore the previous configuration across an editor upgrade.

## Capture and pressed-key feedback

Implement distinct capabilities, visibly labeled:

| Mode | What it can establish | Fallback |
| --- | --- | --- |
| Terminal recent input | Logical key delivered to this terminal | Brief pulse, never described as physically held |
| Enhanced terminal input | Additional identities and press/repeat/release when negotiated | Clear state on focus loss/reentry; recent pulse if releases unavailable |
| Physical device input, later | Canonical physical events from a specific accessible ungrabbed device | Unavailable while keyd owns the grab unless a cooperative solution is proven |

Capture flow: choose source/trigger/output intent -> show input source and limitations -> accept an unambiguous supported candidate -> show canonical candidate -> confirm or cancel. Arming capture and confirming its candidate are separate steps. During armed output capture, Enter/Escape are candidate keys rather than accept/cancel; expose a separate visible Cancel control and reserved cancellation chord. The ordinary picker remains the fallback for collisions or unavailable keys. If a logical letter cannot be related safely to a physical source under the current language/remapping, require diagram/name selection. Do not guess non-Latin or punctuation mappings from text.

Standalone left/right modifier capture is conditional. The layer trigger picker remains available even if the terminal does not deliver a bare modifier. Terminal input cannot be attributed to the selected physical keyboard; show feedback as terminal input rather than a verified device test.

Use a single Crossterm input owner; no competing readers. Clear pressed state on focus loss, disconnect, capture cancellation, terminal handoff/reinitialization and session exit. Timeout cleanup is a stale-state safeguard, not proof of physical release. Ignore pasted text in capture; do not let captured keys trigger editor commands.

Raw capture is a separate feasibility spike, not a prerequisite or promise: no silent keyd stop, broad input-group membership/udev grants, permanent listener, exclusive device grab or uinput injection. A future temporary reader must validate selected-device provenance, limit protocol data and lifetime, avoid logging key streams, and clean up on denial/unplug/parent death. It still needs a solution for keyd's grab before it can work on active assignments.

## Implementation sequence

Each phase ends with reviewable artifacts and focused checks. No release/version bump solely for this plan.

| Phase | Work and likely files | Exit condition |
| --- | --- | --- |
| 1. Baseline and prototype | Re-run current checks before code work; use synthetic device fixtures. Extract only necessary editor state/rendering from `src/main.rs` into `src/ui/`. Build wide/narrow mock states with existing single-layer data. | Visually inspected keyboard, inspector and list fallback; existing behavior/recovery still passes |
| 2. Geometry and devices | Add `src/devices.rs`, small `src/layouts.rs`/bundled data as needed. Separate selectors, device fingerprints, geometry; fixture-driven refresh and overrides. | Unknown, identical, composite and disconnected devices handled honestly; no host input permissions needed |
| 3. Direct reassignment | Shared draw/hit rectangles, spatial keyboard navigation, contextual binding picker, explicit preset replacement, dirty state and undo/redo. | Same edit possible via mouse and keyboard; no destructive Enter-to-cycle behavior |
| 4. General remapping and optional layers | Extend `src/lib.rs`, migrations, compiler and diagnostics for normal/modifier outputs; redesign controls around key selection and action cards. | V1/v2 behavior preserved, v3 round-trips, parser and engine verify modifier output, arbitrary triggers and multi-hold behavior |
| 5. Capture and feedback | Negotiate terminal features, explicit capture state, recent/held distinctions; lifecycle owner for mouse/paste/focus/keyboard modes. | Legacy and enhanced terminals both usable; no claims of physical capture through keyd |
| 6. Review and Omarchy polish | Human diff per device/layer/key, generated text detail, Keep/Revert layout; README/CHANGELOG; packaging assets if introduced. | Existing launcher opens redesigned TUI; matching-version checks and independent rollback intact |
| Later, gated | Physical capture coexistence prototype; optional QML panel only if TUI interaction proves inadequate | Hardware evidence and explicit scope decision before privileged capture or GUI implementation |

Keep `src/main.rs` as CLI/launch composition. Simple state/actions/render functions are enough; no generic component framework, async runtime or dependency additions by default. Keep disk/process work out of rendering. Run slow discovery/diagnostics through narrowly scoped work if profiling shows blocking, with stale-result identity checks.

Preserve the helper as the only system-change authority. It receives behavior configuration, validates again and generates keyd text itself. Do not let the editor supply arbitrary files or expressions. Maintain exact helper/plugin/native version compatibility checks.

Every newly enabled terminal mode must be restored on exit, error, panic and external authentication handoff. Ratatui restoration alone does not undo application-enabled mouse/paste/keyboard flags. Pause input/capture before sudo and restore modes only after returning. UI countdown is informative; independent helper/systemd state determines expiry and recovery.

Status must have evidence: the current helper returns an apply token only, and the editor starts its timer before authentication. Design a bounded transaction receipt/status interface that reports helper-owned deadline and pending/confirmed state without exposing journals or arbitrary file access. Until implemented, label countdown as estimated and system state as unknown when not observed. A saved draft or running keyd is not proof that this draft is confirmed. Reentry after authentication must refresh state rather than display a stale timer.

## Validation and acceptance

### Automated checks during implementation

- Model tests: v1/v2 migration equivalence, v3 import/export, unknown-field/version rejection, serialized-size/save/reopen bounds, normal/modifier outputs, draft/apply validity, layer conflicts, deterministic generation and ownership compatibility.
- Geometry/device fixtures: non-overlapping key rectangles, stable IDs, key widths, missing files, complete bitsets, virtual devices, duplicate interfaces/IDs, hotplug reordering, override persistence and ambiguity.
- State/render tests: selecting layers never applies; reassign/cancel/undo/redo; deletion and preset replacement; focus restoration; mouse clicks on keys versus gaps; narrow/zero sizes; monochrome/ASCII; Unicode width; dirty quit and preview actions.
- Input tests: legacy/enhanced capabilities, repeat/release handling, bare modifiers when available, unsupported capture, non-Latin input, paste rejection, no global actions during modal capture, stale highlight clearing.
- Extend `scripts/tui_smoke.py` with deterministic device injection and mouse/keyboard flows, save/reopen, migration, resize, modal handling and terminal-mode cleanup.
- Extend `scripts/integration.py` for multilayer apply/rollback, invalid actions before writes, legacy managed files, transaction status/deadline after delayed authentication and existing recovery scenarios. Validate generated output against actual keyd parser when available.

Required existing commands after implementation:

```bash
bash scripts/check.sh
python scripts/tui_smoke.py
python scripts/integration.py --require
```

Inspect actual terminal screenshots at wide, 80x24 and 60-column sizes; compare alignment, keycap readability, focus and errors. Record terminal/capabilities used. Add one short demonstration of device -> layer -> key edit -> review, with no live remapping needed for the visual review. Avoid browser automation on a logged-in Chrome profile.

### Hardware/VM release gate

Use an isolated VM or disposable keyboard before changing daily-driver mappings. Test actual emitted events, modifiers, active typing languages, simultaneous holds, release order, suspend/reconnect, reboot and terminal loss during preview, touchpad disable-while-typing, package cleanup and recovery. Cover internal/USB/wireless/composite/identical devices and supported ANSI/ISO/compact layouts. Mocked tests do not establish hardware compatibility.

### Done means

- Recognized or manually selected geometry follows the chosen device; uncertain geometry is labeled.
- Multiple named layers can be edited without activation; consumed triggers and backend application scope are explicit.
- A key can be reassigned without scrolling a source list; mouse and keyboard flows are equivalent.
- Capture/highlighting work only to their stated capabilities; missing support never prevents editing.
- Saving, review, test, Keep, Revert, timeout and restart recovery preserve existing guarantees.
- Wide and narrow terminal flows are visually verified; README, controls, schema examples and changelog match shipped behavior.

## Sources for implementation

- [Keymap Editor](https://nickcoutsos.github.io/keymap-editor/) and [public repository](https://github.com/nickcoutsos/keymap-editor)
- [Keyboard layout definitions](https://github.com/nickcoutsos/keymap-editor/wiki/Defining-keyboard-layouts) and [public-source status](https://github.com/nickcoutsos/keymap-editor/wiki/Source-Code-Updates)
- [Layer selection](https://github.com/nickcoutsos/keymap-editor/blob/main/app/src/Keyboard/LayerSelector.js), [key interaction](https://github.com/nickcoutsos/keymap-editor/blob/main/app/src/Keyboard/Keys/Key.js), [value picker](https://github.com/nickcoutsos/keymap-editor/blob/main/app/src/ValuePicker/index.js)
- [keyd documentation](https://github.com/rvaiya/keyd), [v2.6.0 device identity source](https://github.com/rvaiya/keyd/blob/v2.6.0/src/device.c)
- [Linux HID introduction](https://docs.kernel.org/hid/hidintro.html), [input subsystem](https://docs.kernel.org/driver-api/input.html)
- [Crossterm 0.29 keyboard flags](https://docs.rs/crossterm/0.29.0/crossterm/event/struct.KeyboardEnhancementFlags.html), [Kitty keyboard protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/)
- [Omarchy shell plugins](https://omarchy.org/manual/shell-plugins/)

Recheck API/backend claims against the project's locked versions when implementing. Any copied layout data must have compatible licensing and retained attribution; drawing inspiration does not require copying reference code or assets.
