#!/usr/bin/env python3
"""Exercise the real helper in an unprivileged user/mount namespace and chroot.

Only the keyd/systemd boundaries are mocked. Never runs the helper against host
paths, never invokes sudo. Pass --require to fail instead of skip without unshare.
"""
import os
import json
import hashlib
import io
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest
import urllib.request
import zipfile

REPO = Path(__file__).resolve().parents[1]
HELPER = "/usr/lib/omarchy-keylayers/helper"
STATE = "var/lib/omarchy-keylayers"
CONFIG = "etc/keyd"
NAME = "omarchy-keylayers-0001-0001.conf"
KEYD_ENGINE = REPO / "target/keyd-fixture/usr/bin/test-io"
REQUEST = '''version = 1
[[assignments]]
device = "0001:0001"
[assignments.profile]
version = 1
name = "test"
hold = "rightalt"
[assignments.profile.mappings]
f = "right"
'''
MULTILAYER = '''version = 2
[[assignments]]
device = "0001:0001"
[assignments.profile]
version = 2
name = "two layers"
[[assignments.profile.layers]]
id = "nav"
name = "Navigation"
hold = "rightalt"
[assignments.profile.layers.mappings]
f = "right"
g = "home"
[[assignments.profile.layers]]
id = "symbols"
name = "Symbols"
hold = "capslock"
[assignments.profile.layers.mappings]
f = "minus"
'''
GENERAL = '''version = 3
[[assignments]]
device = "0001:0001"
[assignments.profile]
version = 3
name = "Everyday keys"
layers = []
[assignments.profile.mappings]
capslock = "leftcontrol"
leftalt = "leftmeta"
leftmeta = "leftalt"
a = "b"
kp0 = "kpenter"
'''
GENERAL_WITH_LAYER = '''version = 3
[[assignments]]
device = "0001:0001"
[assignments.profile]
version = 3
name = "Remapping with optional layer"
[assignments.profile.mappings]
capslock = "leftcontrol"
[[assignments.profile.layers]]
id = "navigation"
name = "Navigation"
hold = "space"
[assignments.profile.layers.mappings]
h = "left"
f = "leftshift"
'''


def prepare_keyd_engine():
    """Explicit opt-in fixture; compile the pinned engine without input-device code."""
    url = "https://codeload.github.com/rvaiya/keyd/zip/refs/tags/v2.6.0"
    with urllib.request.urlopen(url, timeout=30) as response:
        archive = response.read(4 * 1024 * 1024)
    expected = "88e44dc1d6a75ef6570bd0488aec00ea2ab1d9ef2f7d722ef82695156c02e7dd"
    if hashlib.sha256(archive).hexdigest() != expected:
        raise RuntimeError("keyd v2.6.0 fixture archive checksum mismatch")
    source = REPO / "target/keyd-engine-src-v2.6.0"
    with zipfile.ZipFile(io.BytesIO(archive)) as zipped:
        for member in zipped.namelist():
            relative = Path(member).relative_to("keyd-2.6.0")
            if ".." in relative.parts or relative.is_absolute():
                raise RuntimeError("unsafe source archive path")
            if (str(relative).startswith("src/") and relative.suffix in {".c", ".h"}) or str(relative) == "t/test-io.c":
                path = source / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(zipped.read(member))
    KEYD_ENGINE.parent.mkdir(parents=True, exist_ok=True)
    files = ["t/test-io.c", "src/keyboard.c", "src/string.c", "src/macro.c", "src/config.c",
             "src/log.c", "src/ini.c", "src/keys.c", "src/unicode.c"]
    subprocess.run(["cc", '-DDATA_DIR=""', "-o", str(KEYD_ENGINE), *files], cwd=source, check=True)
    print("Prepared checksummed keyd v2.6.0 in-memory engine fixture", flush=True)

SYSTEMCTL = '''#!/bin/sh
echo "$*" >> /run/mock/calls
if test -f "/run/mock/fail-$1"; then echo 'service query failed' >&2; exit 2; fi
if test -f "/run/mock/hang-$1"; then exec /usr/bin/sleep 60; fi
case "$1" in
is-active) if test -f /run/mock/running; then echo active; else echo inactive; exit 3; fi;;
is-enabled) if test -f /run/mock/enabled; then echo enabled; else echo disabled; exit 1; fi;;
start)
  if test "$2" = omarchy-keylayers-recover.service; then
    if ! test -f /run/mock/recovery-started; then
      /usr/lib/omarchy-keylayers/helper recover || exit $?
      : > /run/mock/recovery-started
    fi
  else
    # Simulate keyd's dependency on the RemainAfterExit recovery service.
    /usr/bin/systemctl start omarchy-keylayers-recover.service || exit $?
    : > /run/mock/running
  fi;;
stop) /usr/bin/rm -f /run/mock/running;;
enable) if test "$2" = keyd.service; then : > /run/mock/enabled; fi;;
disable) /usr/bin/rm -f /run/mock/enabled;;
*) exit 1;;
esac
'''
KEYD = '''#!/bin/sh
echo "keyd $*" >> /run/mock/calls
if test "$1" = check && test -f /run/mock/fail-check; then exit 1; fi
if test "$1" = reload && test -f /run/mock/fail-reload && ! test -f /run/mock/reload-failed; then
  : > /run/mock/reload-failed
  exit 1
fi
'''
SYSTEMD_RUN = '''#!/bin/sh
echo "systemd-run $*" >> /run/mock/calls
while test "$#" -gt 0 && test "$1" != /usr/lib/omarchy-keylayers/helper; do shift; done
test "$#" -gt 0 || exit 1
"$@" > /run/mock/worker-log 2>&1 &
echo "$!" >> /run/mock/workers
'''


def install_binary(source, destination):
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(source, destination)
    output = subprocess.run(["ldd", str(source)], text=True, capture_output=True, check=False)
    for dependency in re.findall(r"(?:=> )?(/[^\s()]+)", output.stdout):
        path = ROOT / dependency.lstrip("/")
        path.parent.mkdir(parents=True, exist_ok=True)
        if not path.exists():
            shutil.copy2(dependency, path)


ROOT = None


class HelperIntegration(unittest.TestCase):
    def setUp(self):
        global ROOT
        self.temporary = tempfile.TemporaryDirectory(prefix="keylayers-integration-")
        self.root = ROOT = Path(self.temporary.name)
        for directory in ["etc/keyd", STATE, "usr/bin", "usr/lib/omarchy-keylayers", "run/mock", "bin", "dev"]:
            (self.root / directory).mkdir(parents=True, exist_ok=True)
        os.chmod(self.root / STATE, 0o700)
        install_binary(REPO / "target/debug/omarchy-keylayers-helper", self.root / HELPER.lstrip("/"))
        install_binary("/bin/sh", self.root / "bin/sh")
        install_binary("/usr/bin/rm", self.root / "usr/bin/rm")
        install_binary("/usr/bin/sleep", self.root / "usr/bin/sleep")
        # A bind mount preserves urandom's uniqueness across multiple transactions.
        for device in ["urandom", "null"]:
            (self.root / "dev" / device).touch()
            subprocess.run(["mount", "--bind", f"/dev/{device}", str(self.root / "dev" / device)], check=True)
        for name, content in [("systemctl", SYSTEMCTL), ("keyd", KEYD), ("systemd-run", SYSTEMD_RUN)]:
            path = self.root / "usr/bin" / name
            path.write_text(content)
            path.chmod(0o755)

    def tearDown(self):
        pids = self.root / "run/mock/workers"
        if pids.exists():
            for pid in pids.read_text().split():
                try:
                    command = Path(f"/proc/{int(pid)}/cmdline").read_bytes()
                    if HELPER.encode() in command and b"worker" in command:
                        os.kill(int(pid), signal.SIGTERM)
                except (ProcessLookupError, FileNotFoundError):
                    pass
        for device in ["urandom", "null"]:
            subprocess.run(["umount", str(self.root / "dev" / device)], check=True)
        self.temporary.cleanup()

    def invoke(self, *args, request=None, success=True, uid="1000"):
        def enter():
            os.chroot(self.root)
            os.chdir("/")
        result = subprocess.run([HELPER, *args], input=request, text=True, capture_output=True,
                                env={"SUDO_UID": uid, "PATH": "/usr/bin:/bin"}, preexec_fn=enter, timeout=8)
        if success:
            self.assertEqual(result.returncode, 0, result.stderr)
        else:
            self.assertNotEqual(result.returncode, 0, result.stdout)
        return result.stdout.strip()

    def apply(self, request=REQUEST):
        return self.invoke("apply", request=request)

    def pending(self):
        return self.root / STATE / "pending.json"

    def managed(self):
        return {p.name: p.read_text() for p in (self.root / CONFIG).glob("omarchy-keylayers-*.conf")}

    def test_confirm_and_explicit_rollback(self):
        first = self.apply()
        keyd = REPO / "target/keyd-fixture/usr/bin/keyd"
        if keyd.is_file():
            checked = subprocess.run([str(keyd), "check", str(self.root / CONFIG / NAME)], capture_output=True, text=True, timeout=5)
            self.assertEqual(checked.returncode, 0, checked.stderr)
        self.invoke("confirm", first)
        baseline = self.managed()
        second = self.apply(REQUEST.replace('f = "right"', 'f = "left"'))
        self.assertNotEqual(self.managed(), baseline)
        self.invoke("rollback", second)
        self.assertEqual(self.managed(), baseline)
        self.assertFalse(self.pending().exists())

    def test_check_failure_does_not_change_keyboard(self):
        (self.root / "run/mock/fail-check").touch()
        self.invoke("apply", request=REQUEST, success=False)
        self.assertFalse(self.managed())
        self.assertFalse(self.pending().exists())

    def test_service_query_failures_preserve_original_state_before_apply(self):
        (self.root / "run/mock/running").touch()
        (self.root / "run/mock/enabled").touch()
        for operation in ("is-active", "is-enabled"):
            with self.subTest(operation=operation):
                failure = self.root / "run/mock" / f"fail-{operation}"
                failure.touch()
                self.invoke("apply", request=GENERAL, success=False)
                self.assertFalse(self.managed())
                self.assertFalse(self.pending().exists())
                self.assertTrue((self.root / "run/mock/running").exists())
                self.assertTrue((self.root / "run/mock/enabled").exists())
                failure.unlink()

    def test_hung_service_queries_are_bounded_before_apply(self):
        for operation in ("is-active", "is-enabled"):
            with self.subTest(operation=operation):
                marker = self.root / "run/mock" / f"hang-{operation}"
                marker.touch()
                started = time.monotonic()
                self.invoke("apply", request=GENERAL, success=False)
                self.assertLess(time.monotonic() - started, 7)
                self.assertFalse(self.managed())
                self.assertFalse(self.pending().exists())
                marker.unlink()

    def test_hung_worker_query_releases_lock_and_retains_recovery_journal(self):
        token = self.apply(GENERAL)
        journal = json.loads(self.pending().read_text())
        journal["deadline"] = 0
        self.pending().write_text(json.dumps(journal))
        marker = self.root / "run/mock/hang-is-enabled"
        marker.touch()
        started = time.monotonic()
        self.invoke("worker", token, success=False)
        self.assertLess(time.monotonic() - started, 7)
        self.assertTrue(self.pending().exists())
        marker.unlink()
        self.invoke("recover", uid="0")
        self.assertFalse(self.pending().exists())
        self.assertFalse(self.managed())

    def test_multilayer_upgrade_of_legacy_managed_config_and_rollback(self):
        first = self.apply()
        self.invoke("confirm", first)
        baseline = self.managed()
        token = self.apply(MULTILAYER)
        generated = self.managed()[NAME]
        self.assertIn("rightalt = layer(nav)\ncapslock = layer(symbols)", generated)
        self.assertIn("[symbols]\nf = minus", generated)
        keyd = REPO / "target/keyd-fixture/usr/bin/keyd"
        if keyd.is_file():
            checked = subprocess.run([str(keyd), "check", str(self.root / CONFIG / NAME)],
                                     capture_output=True, text=True, timeout=5)
            self.assertEqual(checked.returncode, 0, checked.stderr)
        self.invoke("rollback", token)
        self.assertEqual(self.managed(), baseline)

    def test_base_remapping_needs_no_custom_layers_and_rolls_back(self):
        token = self.apply(GENERAL)
        generated = self.managed()[NAME]
        self.assertIn("capslock = layer(control)", generated)
        self.assertIn("leftalt = layer(meta)", generated)
        self.assertIn("leftmeta = layer(alt)", generated)
        self.assertNotIn("[nav", generated)
        keyd = REPO / "target/keyd-fixture/usr/bin/keyd"
        if keyd.is_file():
            checked = subprocess.run([str(keyd), "check", str(self.root / CONFIG / NAME)],
                                     capture_output=True, text=True, timeout=5)
            self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        self.invoke("rollback", token)
        self.assertFalse(self.managed())

    def test_every_named_output_compiles_for_real_keyd_parser(self):
        keyd = REPO / "target/keyd-fixture/usr/bin/keyd"
        if not keyd.is_file():
            self.skipTest("extracted keyd parser fixture unavailable")
        declaration = (REPO / "src/lib.rs").read_text().split("pub const NAMED_KEYS:", 1)[1].split("];", 1)[0]
        keys = re.findall(r'"([^"]+)"', declaration)
        replacements = {"esc": "a", "enter": "b", "backspace": "c"}
        request = '''version=3
[[assignments]]
device="0001:0001"
[assignments.profile]
version=3
name="All named outputs"
layers=[]
[assignments.profile.mappings]
''' + "".join(f'{replacements.get(key, key)}="{key}"\n' for key in keys)
        token = self.apply(request)
        checked = subprocess.run([str(keyd), "check", str(self.root / CONFIG / NAME)],
                                 capture_output=True, text=True, timeout=5)
        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        self.invoke("rollback", token)

    def test_base_and_optional_layer_conflicts_rejected_before_writes(self):
        for request in [GENERAL.replace('capslock = "leftcontrol"', 'esc = "leftcontrol"'),
                        GENERAL.replace('a = "b"', 'a = "command(echo bad)"'),
                        GENERAL_WITH_LAYER.replace('capslock = "leftcontrol"', 'space = "leftcontrol"'),
                        GENERAL_WITH_LAYER.replace('hold = "space"', 'hold = "enter"')]:
            self.invoke("apply", request=request, success=False)
            self.assertFalse(self.managed())
            self.assertFalse(self.pending().exists())
            self.assertFalse((self.root / "run/mock/calls").exists())

    def test_general_remap_engine_events_and_optional_space_layer(self):
        if not KEYD_ENGINE.is_file():
            self.skipTest("use --prepare-keyd-engine to build the pinned in-memory engine fixture")
        token = self.apply(GENERAL)
        cases = {
            "ordinary_key": ("a down\na up\n", "b down\nb up\n"),
            "caps_is_control": ("capslock down\nx down\nx up\ncapslock up\n", "leftcontrol down\nx down\nx up\nleftcontrol up\n"),
            "alt_is_super": ("leftalt down\nx down\nx up\nleftalt up\n", "leftmeta down\nx down\nx up\nleftmeta up\n"),
            "super_is_alt": ("leftmeta down\nx down\nx up\nleftmeta up\n", "leftalt down\nx down\nx up\nleftalt up\n"),
            "numpad": ("kp0 down\nkp0 up\n", "kpenter down\nkpenter up\n"),
        }
        self.engine_cases(cases)
        self.invoke("rollback", token)
        for modifier in ["rightcontrol", "rightshift", "rightmeta", "rightalt"]:
            token = self.apply(GENERAL.replace('capslock = "leftcontrol"', f'capslock = "{modifier}"'))
            cases = {
                f"{modifier}_combo": (
                    "capslock down\nx down\nx up\ncapslock up\n",
                    f"{modifier} down\nx down\nx up\n{modifier} up\n"),
                f"{modifier}_release_while_key_held": (
                    "capslock down\nx down\ncapslock up\nx up\n",
                    f"{modifier} down\nx down\n{modifier} up\nx up\n"),
                f"{modifier}_alone": (
                    "capslock down\ncapslock up\n",
                    f"{modifier} down\n{modifier} up\n"),
            }
            self.engine_cases(cases)
            self.invoke("rollback", token)
        token = self.apply(GENERAL_WITH_LAYER)
        cases = {
            "space_is_only_layer_hold": ("space down\nh down\nh up\nspace up\n", "left down\nleft up\n"),
            "mapped_modifier_combines_with_optional_layer": ("capslock down\nspace down\nh down\nh up\nspace up\ncapslock up\n", "leftcontrol down\nleft down\nleft up\nleftcontrol up\n"),
            "layer_modifier_output_released_after_trigger": ("space down\nf down\nspace up\nf up\n", "leftshift down\nleftshift up\n"),
        }
        self.engine_cases(cases)
        self.invoke("rollback", token)

    def engine_cases(self, cases):
        for name, (events, expected) in cases.items():
            fixture = self.root / "run/mock" / f"{name}.t"
            fixture.write_text(events + "\n" + expected)
            result = subprocess.run([str(KEYD_ENGINE), str(self.root / CONFIG / NAME), str(fixture)],
                                    capture_output=True, text=True, timeout=5)
            self.assertEqual(result.returncode, 0, f"{name}: {result.stdout}\n{result.stderr}")

    def test_multilayer_invalid_requests_rejected_before_transactions(self):
        for request in [MULTILAYER.replace('hold = "capslock"', 'hold = "rightalt"'),
                        MULTILAYER.replace('f = "minus"', 'f = "command(echo bad)"'),
                        MULTILAYER.replace('id = "symbols"', 'id = "main"'),
                        MULTILAYER.replace('hold = "capslock"', 'hold = ""')]:
            self.invoke("apply", request=request, success=False)
            self.assertFalse(self.managed())
            self.assertFalse(self.pending().exists())
            self.assertFalse((self.root / "run/mock/calls").exists())

    def test_multilayer_engine_events(self):
        if not KEYD_ENGINE.is_file():
            self.skipTest("use --prepare-keyd-engine to build the pinned in-memory engine fixture")
        token = self.apply(MULTILAYER)
        cases = {
            "release_older_first": (
                "rightalt down\nf down\nf up\ncapslock down\nf down\nf up\nrightalt up\nf down\nf up\ncapslock up\nf down\nf up\n",
                "right down\nright up\n- down\n- up\n- down\n- up\nf down\nf up\n"),
            "release_newer_first": (
                "rightalt down\ncapslock down\nf down\nf up\ncapslock up\nf down\nf up\nrightalt up\n",
                "- down\n- up\nright down\nright up\n"),
            "fallthrough": (
                "rightalt down\ncapslock down\ng down\ng up\ncapslock up\nrightalt up\n",
                "home down\nhome up\n"),
            "held_output_release": (
                "rightalt down\nf down\ncapslock down\nrightalt up\nf up\ncapslock up\n",
                "right down\nright up\n"),
            "shift_inheritance": (
                "leftshift down\nrightalt down\nf down\nf up\nrightalt up\nleftshift up\n",
                "leftshift down\nright down\nright up\nleftshift up\n"),
            "control_inheritance": (
                "leftcontrol down\nrightalt down\nf down\nf up\nrightalt up\nleftcontrol up\n",
                "leftcontrol down\nright down\nright up\nleftcontrol up\n"),
        }
        for name, (events, expected) in cases.items():
            fixture = self.root / "run/mock" / f"{name}.t"
            fixture.write_text(events + "\n" + expected)
            result = subprocess.run([str(KEYD_ENGINE), str(self.root / CONFIG / NAME), str(fixture)],
                                    capture_output=True, text=True, timeout=5)
            self.assertEqual(result.returncode, 0, f"{name}: {result.stdout}\n{result.stderr}")
        self.invoke("rollback", token)

    def test_status_receipt_is_bounded_authorized_and_observes_deadline(self):
        token = self.apply(MULTILAYER)
        journal = json.loads(self.pending().read_text())
        receipt = json.loads(self.invoke("status", token))
        self.assertEqual(set(receipt), {"state", "deadline", "remaining"})
        self.assertEqual(receipt["state"], "pending")
        self.assertEqual(receipt["deadline"], journal["deadline"])
        self.assertGreater(receipt["remaining"], 0)
        self.assertLessEqual(receipt["remaining"], 45)
        self.invoke("status", token, success=False, uid="1001")
        unknown = json.loads(self.invoke("status", "0" * 32))
        self.assertEqual(unknown, {"state": "unknown", "deadline": None, "remaining": 0})
        self.invoke("confirm", token)
        self.assertEqual(json.loads(self.invoke("status", token))["state"], "unknown")

    def test_reload_failure_restores_previous_files(self):
        (self.root / "run/mock/fail-reload").touch()
        self.invoke("apply", request=REQUEST, success=False)
        self.assertFalse(self.managed())
        self.assertFalse(self.pending().exists())
        self.assertFalse((self.root / "run/mock/running").exists())

    def test_boot_recovery_and_partial_write(self):
        self.apply()
        (self.root / CONFIG / NAME).unlink()
        self.invoke("recover", uid="0")
        self.assertFalse(self.managed())
        self.assertFalse(self.pending().exists())

    def test_foreign_added_does_not_prevent_rollback(self):
        token = self.apply()
        foreign = self.root / CONFIG / "foreign.conf"
        foreign.write_text("[ids]\n0002:0002\n")
        self.invoke("rollback", token)
        self.assertFalse(self.managed())
        self.assertTrue(foreign.exists())

    def test_symlink_rejected_without_touching_target(self):
        target = self.root / "run/mock/precious"
        target.write_text("unchanged")
        (self.root / CONFIG / NAME).symlink_to("/run/mock/precious")
        self.invoke("apply", request=REQUEST, success=False)
        self.assertEqual(target.read_text(), "unchanged")

    def test_external_edit_refuses_rollback_and_preserves_journal(self):
        token = self.apply()
        path = self.root / CONFIG / NAME
        path.write_text("administrator edit")
        self.invoke("rollback", token, success=False)
        self.assertEqual(path.read_text(), "administrator edit")
        self.assertTrue(self.pending().exists())

    def test_wrong_owner_cannot_confirm_or_rollback(self):
        token = self.apply()
        self.invoke("confirm", token, success=False, uid="1001")
        self.invoke("rollback", token, success=False, uid="1001")
        self.assertTrue(self.pending().exists())
        self.invoke("rollback", token)

    def test_disable_during_pending_preview(self):
        self.apply()
        self.invoke("disable")
        self.assertFalse(self.managed())
        self.assertFalse(self.pending().exists())

    def test_independent_worker_reverts_without_terminal(self):
        started = time.monotonic()
        self.apply()
        self.assertTrue(self.managed())
        while self.pending().exists() and time.monotonic() - started < 50:
            time.sleep(0.25)
        self.assertFalse(self.pending().exists(), "independent worker did not roll back within 50 seconds")
        self.assertFalse(self.managed())
        self.assertFalse((self.root / "run/mock/running").exists())

    def test_expired_confirmation_reverts(self):
        token = self.apply()
        journal = json.loads(self.pending().read_text())
        journal["deadline"] = 0
        self.pending().write_text(json.dumps(journal))
        self.invoke("confirm", token, success=False)
        self.assertFalse(self.managed())
        self.assertFalse(self.pending().exists())

    def test_committed_journal_recovers_after_finalization_crash(self):
        self.apply()
        expected = self.managed()
        journal = json.loads(self.pending().read_text())
        journal["committed"] = True
        self.pending().write_text(json.dumps(journal))
        self.invoke("recover", uid="0")
        self.assertEqual(self.managed(), expected)
        self.assertFalse(self.pending().exists())
        active = json.loads((self.root / STATE / "active.json").read_text())
        self.assertEqual(active["files"], expected)

    def test_disable_restores_initially_stopped_disabled_service(self):
        token = self.apply()
        self.invoke("confirm", token)
        self.assertTrue((self.root / "run/mock/enabled").exists())
        self.invoke("disable")
        self.assertFalse(self.managed())
        self.assertFalse((self.root / "run/mock/enabled").exists())
        self.assertFalse((self.root / "run/mock/running").exists())

    def test_clearing_final_remap_restores_service_and_future_ownership(self):
        token = self.apply(GENERAL)
        self.invoke("confirm", token)
        token = self.apply('version=3\nassignments=[]\n')
        self.invoke("confirm", token)
        self.assertFalse(self.managed())
        self.assertFalse((self.root / "run/mock/enabled").exists())
        self.assertFalse((self.root / "run/mock/running").exists())
        self.invoke("disable")
        token = self.apply(GENERAL)
        self.invoke("confirm", token)
        self.invoke("disable")
        self.assertFalse((self.root / "run/mock/enabled").exists())
        self.assertFalse((self.root / "run/mock/running").exists())

    def test_clearing_final_remap_rollback_keeps_previous_mapping_active(self):
        token = self.apply(GENERAL)
        self.invoke("confirm", token)
        baseline = self.managed()
        token = self.apply('version=3\nassignments=[]\n')
        self.invoke("rollback", token)
        self.assertEqual(self.managed(), baseline)
        self.assertTrue((self.root / "run/mock/enabled").exists())
        self.assertTrue((self.root / "run/mock/running").exists())

    def test_clearing_final_remap_preserves_preexisting_or_adopted_service(self):
        for was_enabled, was_running in [(True, True), (True, False), (False, True)]:
            with self.subTest(enabled=was_enabled, running=was_running):
                for name, present in [("enabled", was_enabled), ("running", was_running)]:
                    path = self.root / "run/mock" / name
                    if present:
                        path.touch()
                    else:
                        path.unlink(missing_ok=True)
                token = self.apply(GENERAL)
                self.invoke("confirm", token)
                token = self.apply('version=3\nassignments=[]\n')
                self.invoke("confirm", token)
                self.assertFalse(self.managed())
                self.assertEqual((self.root / "run/mock/enabled").exists(), was_enabled)
                self.assertEqual((self.root / "run/mock/running").exists(), was_running)

    def test_committed_clear_recovers_service_cleanup_after_crash(self):
        token = self.apply(GENERAL)
        self.invoke("confirm", token)
        self.apply('version=3\nassignments=[]\n')
        journal = json.loads(self.pending().read_text())
        journal["committed"] = True
        self.pending().write_text(json.dumps(journal))
        self.invoke("recover", uid="0")
        self.assertFalse(self.managed())
        self.assertFalse(self.pending().exists())
        self.assertFalse((self.root / "run/mock/enabled").exists())
        self.assertFalse((self.root / "run/mock/running").exists())

    def test_clearing_final_remap_preserves_service_adopted_by_foreign_config(self):
        token = self.apply(GENERAL)
        self.invoke("confirm", token)
        token = self.apply('version=3\nassignments=[]\n')
        foreign = self.root / CONFIG / "foreign.conf"
        foreign.write_text("[ids]\n0002:0002\n")
        self.invoke("confirm", token)
        self.assertTrue(foreign.exists())
        self.assertTrue((self.root / "run/mock/enabled").exists())
        self.assertTrue((self.root / "run/mock/running").exists())

    def test_disable_preserves_initially_running_enabled_service(self):
        (self.root / "run/mock/enabled").touch()
        (self.root / "run/mock/running").touch()
        token = self.apply()
        self.invoke("confirm", token)
        self.invoke("disable")
        self.assertFalse(self.managed())
        self.assertTrue((self.root / "run/mock/enabled").exists())
        self.assertTrue((self.root / "run/mock/running").exists())

    def test_disable_preserves_foreign_config_and_adopted_service(self):
        token = self.apply()
        self.invoke("confirm", token)
        foreign = self.root / CONFIG / "foreign.conf"
        foreign.write_text("[ids]\n0002:0002\n")
        self.invoke("disable")
        self.assertFalse(self.managed())
        self.assertTrue(foreign.exists())
        self.assertTrue((self.root / "run/mock/enabled").exists())
        self.assertTrue((self.root / "run/mock/running").exists())

    def test_file_permissions_allow_doctor_but_protect_journal(self):
        token = self.apply()
        self.assertEqual((self.root / CONFIG / NAME).stat().st_mode & 0o777, 0o644)
        self.assertEqual(self.pending().stat().st_mode & 0o777, 0o600)
        self.assertEqual((self.root / STATE).stat().st_mode & 0o777, 0o700)
        self.invoke("rollback", token)


if __name__ == "__main__":
    if "--prepare-keyd-engine" in sys.argv:
        prepare_keyd_engine()
        sys.argv.remove("--prepare-keyd-engine")
    if "--inside" not in sys.argv:
        check = subprocess.run(["unshare", "-Ur", "-m", "true"], capture_output=True)
        if check.returncode:
            print("SKIP: unprivileged user/mount namespaces are unavailable", file=sys.stderr)
            sys.exit(1 if "--require" in sys.argv else 0)
        subprocess.run(["cargo", "build", "--locked", "--bin", "omarchy-keylayers-helper"], cwd=REPO, check=True)
        selected = [arg for arg in sys.argv[1:] if not arg.startswith("--")]
        sys.exit(subprocess.run(["unshare", "-Ur", "-m", sys.executable, str(Path(__file__).resolve()), "--inside", *selected], cwd=REPO).returncode)
    unittest.main(argv=[sys.argv[0], *[arg for arg in sys.argv[1:] if arg != "--inside"]], verbosity=2)
