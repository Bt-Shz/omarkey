#!/usr/bin/env python3
"""Exercise visual editing in a real PTY; synthetic device, isolated drafts, no apply."""
import fcntl
import os
from pathlib import Path
import pty
import select
import signal
import struct
import subprocess
import tempfile
import termios
import time
import tomllib

repo = Path(__file__).resolve().parents[1]
binary = repo / "target/debug/omarchy-keylayers"
subprocess.run(["cargo", "build", "--locked", "--bin", "omarchy-keylayers"], cwd=repo, check=True)
with tempfile.TemporaryDirectory(prefix="keylayers-tui-") as directory:
    normal = Path(directory) / "omarchy-keylayers/config.toml"
    normal.parent.mkdir(parents=True)
    sentinel = "version = 999 # normal user draft must be preserved\n"
    normal.write_text(sentinel)
    demo_path = normal.parent / "demo/config.toml"
    demo_path.parent.mkdir()
    legacy = '''version = 1
[[assignments]]
device = "0001:0001"
[assignments.profile]
version = 1
name = "ESDF"
hold = "rightalt"
[assignments.profile.mappings]
f = "right"
d = "down"
s = "left"
e = "up"
g = "home"
h = "end"
'''
    demo_path.write_text(legacy)
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 36, 120, 0, 0))
    initial = termios.tcgetattr(slave)
    process = subprocess.Popen([str(binary), "--demo"], stdin=slave, stdout=slave, stderr=slave,
                               env={**os.environ, "XDG_CONFIG_HOME": directory, "TERM": "xterm-256color"})
    output = bytearray()

    def pump(seconds):
        until = time.monotonic() + seconds
        while time.monotonic() < until:
            if select.select([master], [], [], 0.02)[0]:
                chunk = os.read(master, 65536)
                output.extend(chunk)
                if b"\x1b[6n" in chunk:
                    os.write(master, b"\x1b[1;1R")
                if b"\x1b[?u" in chunk:
                    os.write(master, b"\x1b[?0u")
                if b"\x1b[c" in chunk:
                    os.write(master, b"\x1b[?1;2c")

    def send(keys):
        os.write(master, keys)
        pump(0.12)

    try:
        pump(0.5)
        # Click Change, then the Modifier action card and a filtered picker row.
        # The selected physical key is Caps Lock; no layer activation is needed.
        for keys in [b"\x1b[<0;5;32M", b"\x1b[<0;30;14M", b"left ctrl", b"\x1b[<0;30;13M", b"s"]:
            send(keys)
        path = Path(directory) / "omarchy-keylayers/demo/config.toml"
        assert path.exists(), "Demo did not save isolated draft"
        assert normal.read_text() == sentinel, "Demo touched normal draft"
        assert (path.parent / "config.v1.backup.toml").read_text() == legacy, "Original v1 draft not preserved"
        profile = tomllib.loads(path.read_text())["assignments"][0]["profile"]
        assert profile["version"] == 3, profile
        assert profile["mappings"]["capslock"] == "leftcontrol", profile
        assert profile["layers"][0]["hold"] == "rightalt", profile
        assert profile["layers"][0]["mappings"]["f"] == "right", profile

        # Normal F remap is independent of the existing Navigation layer.
        # q belongs to picker search, rather than global Quit.
        for keys in [b"p", b"f", b"\r", b"\r", b"\r", b"upq", b"\x7f", b"\r", b"s"]:
            send(keys)
        profile = tomllib.loads(path.read_text())["assignments"][0]["profile"]
        assert profile["mappings"]["f"] == "up", profile
        assert profile["layers"][0]["mappings"]["f"] == "right", profile

        # New named layer, activation modifier, terminal-assisted source selection.
        for keys in [b"n", b"Symbols", b"\r", b"h", b"space", b"\r", b"p", b"j", b"\r", b"\r", b"\r", b"home", b"\r", b"z", b"y", b"s"]:
            send(keys)
        profile = tomllib.loads(path.read_text())["assignments"][0]["profile"]
        layer = profile["layers"][1]
        assert layer["name"] == "Symbols" and layer["hold"] == "space", layer
        assert layer["mappings"]["j"] == "home", layer
        for keys in [b"v", b"ansi tkl", b"\r", b"a", b"A"]:
            send(keys)
        prefs = Path(directory) / "omarchy-keylayers/demo/ui.toml"
        assert prefs.exists(), "Layout preference not saved separately"
        assert b"Demo: system changes are" in output and b"disabled." in output, "Demo did not refuse activation"

        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 60, 0, 0))
        process.send_signal(signal.SIGWINCH)
        pump(0.1)
        send(b"?")
        send(b"\x03")  # Ctrl+C closes help rather than leaking into editor.
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 6, 20, 0, 0))
        process.send_signal(signal.SIGWINCH)
        pump(0.1)
        send(b"q")
        assert process.wait(timeout=3) == 0
        assert termios.tcgetattr(slave) == initial, "terminal settings were not restored"
        for teardown in [b"\x1b[?1000l", b"\x1b[?2004l", b"\x1b[?1004l"]:
            assert teardown in output, f"missing terminal-mode teardown: {teardown!r}"
        before_reopen = len(output)
        process = subprocess.Popen([str(binary), "--demo"], stdin=slave, stdout=slave, stderr=slave,
                                   env={**os.environ, "XDG_CONFIG_HOME": directory, "TERM": "xterm-256color"})
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 36, 120, 0, 0))
        pump(0.5)
        assert b"Normal keys" in output[before_reopen:], "Reopen did not start with ordinary remapping"
        send(b"l")
        assert b"Symbols" in output[before_reopen:], "Saved demo layers did not reopen"
        send(b"q")
        assert process.wait(timeout=3) == 0
        assert termios.tcgetattr(slave) == initial, "Reopened terminal settings not restored"
        assert normal.read_text() == sentinel, "Demo reopen touched normal draft"
        print("PASS real PTY: clickable modifier card and picker, ordinary remap independent of layers, v1 migration, arbitrary layer trigger, undo/redo, isolated save/reopen, layout preference, demo apply refusal, resize, cleanup")
    except Exception:
        print(output[-5000:].decode(errors="replace"))
        raise
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        os.close(master)
        os.close(slave)
