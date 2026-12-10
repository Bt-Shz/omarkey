#!/usr/bin/env python3
"""Headless CLI regression checks. Isolated drafts; never applies mappings."""
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib

repo = Path(__file__).resolve().parents[1]
binary = repo / "target/debug/omarkey"
subprocess.run(["cargo", "build", "--locked", "--bin", "omarkey"], cwd=repo, check=True)

with tempfile.TemporaryDirectory(prefix="keylayers-cli-") as directory:
    env = {"PATH": os.defpath, "XDG_CONFIG_HOME": directory}
    destination = Path(directory) / "export.toml"
    subprocess.run([str(binary), "export", "ESDF", str(destination)], env=env, check=True)
    assert tomllib.loads(destination.read_text())["name"] == "ESDF"
    sentinel = destination.read_bytes()
    repeat = subprocess.run([str(binary), "export", "ESDF", str(destination)], env=env, capture_output=True)
    assert repeat.returncode != 0 and destination.read_bytes() == sentinel

    settings = Path(directory) / "omarchy-keylayers"
    settings.mkdir()
    config = settings / "config.toml"
    config.write_text('''version=3
[[assignments]]
device="0001:0001"
[assignments.profile]
version=3
name="ESDF"
layers=[]
[assignments.profile.mappings]
f="up"
[[assignments]]
device="0002:0002"
[assignments.profile]
version=3
name="--demo"
layers=[]
[assignments.profile.mappings]
f="down"
''')
    subprocess.run([str(binary), "export", "ESDF", "--demo"], cwd=directory, env=env, check=True)
    assert tomllib.loads((Path(directory) / "--demo").read_text())["mappings"]["f"] == "up"
    named_export = Path(directory) / "named.toml"
    subprocess.run([str(binary), "export", "--demo", str(named_export)], env=env, check=True)
    assert tomllib.loads(named_export.read_text())["mappings"]["f"] == "down"

    # An incomplete layer is a valid draft. Cancel before assigning a device.
    draft = Path(directory) / "--ascii"
    draft.write_text('''version=3
name="Draft"
[mappings]
capslock="leftcontrol"
[[layers]]
id="symbols"
name="Symbols"
hold=""
[layers.mappings]
''')
    before = config.read_bytes()
    oversized = Path(directory) / "oversized.toml"
    oversized.write_bytes(b"x" * (65536 + 1))
    fifo = Path(directory) / "import.fifo"
    os.mkfifo(fifo)
    for path, message in [(oversized, "Import too large"), (fifo, "Import must be a regular file")]:
        rejected = subprocess.run([str(binary), "import", str(path)], env=env, text=True,
                                  capture_output=True, timeout=2)
        assert rejected.returncode != 0 and message in rejected.stderr, rejected.stderr
        assert config.read_bytes() == before
    result = subprocess.run([str(binary), "import", "--ascii"], input="invalid-id\n", cwd=directory,
                            env=env, text=True, capture_output=True)
    assert result.returncode != 0 and "Choose keyboard ID" in result.stdout, result.stderr
    assert config.read_bytes() == before
    unknown = subprocess.run([str(binary), "unknown-command"], env=env, text=True, capture_output=True)
    assert unknown.returncode != 0 and "Usage:" in unknown.stderr
    help_result = subprocess.run([str(binary), "--help"], env=env, text=True, capture_output=True)
    assert help_result.returncode == 0 and "Saving a draft does not activate it" in help_result.stdout
    assert "Usage: omarkey [COMMAND]" in help_result.stdout
    mismatch = subprocess.run([str(binary), "--plugin-version", "99"], env=env, text=True, capture_output=True)
    assert mismatch.returncode != 0 and "Plugin version differs" in mismatch.stderr
    print("PASS CLI: XDG without HOME, export overwrite protection, bounded regular-file imports, flag-like names, incomplete import, usage and version checks")
