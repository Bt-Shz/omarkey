#!/usr/bin/env python3
"""Render live --demo PTY frames; requires tmux and Pillow, never installs packages."""

from __future__ import annotations

import argparse
from functools import lru_cache
import math
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import tempfile
import time
import unicodedata
import uuid

from PIL import Image, ImageDraw, ImageFont


ROOT = Path(__file__).resolve().parent.parent
SGR = re.compile(r"\x1b\[([0-9;:]*)m")
PALETTE = (
    "#1b1d23", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#abb2bf",
    "#5c6370", "#ff7a85", "#b3e596", "#ffda96", "#85c7ff", "#e599ff", "#7cdbe7", "#ffffff",
)
DEFAULT_FG = "#d8dee9"
DEFAULT_BG = "#151922"


def color(index: int) -> str:
    if index < 16:
        return PALETTE[max(0, index)]
    if index < 232:
        levels = (0, 95, 135, 175, 215, 255)
        index -= 16
        return "#{:02x}{:02x}{:02x}".format(
            levels[index // 36], levels[index // 6 % 6], levels[index % 6]
        )
    level = min(255, 8 + (index - 232) * 10)
    return f"#{level:02x}{level:02x}{level:02x}"


def font_path(bold: bool = False) -> str:
    family = "monospace:style=Bold" if bold else "monospace"
    result = subprocess.run(
        ["fc-match", "-f", "%{file}", family], capture_output=True, text=True, check=True,
        timeout=3,
    )
    path = result.stdout.strip()
    if not Path(path).is_file():
        raise RuntimeError("No installed monospace font found")
    return path


@lru_cache(maxsize=256)
def symbol_font(char: str, bold: bool):
    family = f"monospace:charset={ord(char):x}" + (":style=Bold" if bold else "")
    result = subprocess.run(["fc-match", "-f", "%{file}", family], capture_output=True, text=True, check=True, timeout=3)
    try:
        return ImageFont.truetype(result.stdout.strip(), 16)
    except OSError:
        return ImageFont.truetype(font_path(bold), 16)


def render(frame: str, width: int, height: int, destination: Path) -> None:
    regular = ImageFont.truetype(font_path(), 16)
    bold_font = ImageFont.truetype(font_path(True), 16)
    cw = math.ceil(regular.getlength("M"))
    ch = 22
    margin = 18
    title_h = 32
    image = Image.new("RGB", (width * cw + margin * 2, height * ch + margin * 2 + title_h), DEFAULT_BG)
    draw = ImageDraw.Draw(image)
    draw.text((margin, 8), f"PTY frame rendering | {width} x {height} | demo | preview palette", font=regular, fill="#8892a5")

    fg, bg, bold, reverse, dim, underline = DEFAULT_FG, DEFAULT_BG, False, False, False, False
    for row, line in enumerate(frame.splitlines()[:height]):
        column = 0
        position = 0
        while position < len(line) and column < width:
            match = SGR.match(line, position)
            if match:
                codes = [int(value) if value else 0 for value in match.group(1).replace(":", ";").split(";")]
                i = 0
                while i < len(codes):
                    code = codes[i]
                    if code == 0:
                        fg, bg, bold, reverse, dim, underline = DEFAULT_FG, DEFAULT_BG, False, False, False, False
                    elif code == 1:
                        bold = True
                    elif code == 2:
                        dim = True
                    elif code == 4:
                        underline = True
                    elif code == 7:
                        reverse = True
                    elif code == 22:
                        bold = dim = False
                    elif code == 24:
                        underline = False
                    elif code == 27:
                        reverse = False
                    elif code == 39:
                        fg = DEFAULT_FG
                    elif code == 49:
                        bg = DEFAULT_BG
                    elif 30 <= code <= 37:
                        fg = color(code - 30)
                    elif 40 <= code <= 47:
                        bg = color(code - 40)
                    elif 90 <= code <= 97:
                        fg = color(code - 90 + 8)
                    elif 100 <= code <= 107:
                        bg = color(code - 100 + 8)
                    elif code in (38, 48) and i + 2 < len(codes):
                        selected = None
                        if codes[i + 1] == 5:
                            selected = color(codes[i + 2])
                            i += 2
                        elif codes[i + 1] == 2 and i + 4 < len(codes):
                            selected = "#{:02x}{:02x}{:02x}".format(*codes[i + 2:i + 5])
                            i += 4
                        if selected is not None:
                            if code == 38:
                                fg = selected
                            else:
                                bg = selected
                    i += 1
                position = match.end()
                continue
            char = line[position]
            position += 1
            if unicodedata.combining(char):
                continue
            cells = 2 if unicodedata.east_asian_width(char) in ("W", "F") else 1
            foreground, background = (bg, fg) if reverse else (fg, bg)
            if dim:
                rgb = tuple(int(foreground[n:n + 2], 16) for n in (1, 3, 5))
                foreground = "#{:02x}{:02x}{:02x}".format(*(round(channel * 0.7) for channel in rgb))
            x, y = margin + column * cw, title_h + margin + row * ch
            draw.rectangle((x, y, x + cells * cw - 1, y + ch - 1), fill=background)
            font = symbol_font(char, bold) if ord(char) > 127 else (bold_font if bold else regular)
            draw.text((x, y), char, font=font, fill=foreground)
            if underline:
                draw.line((x, y + ch - 3, x + cells * cw - 1, y + ch - 3), fill=foreground)
            column += cells
    image.save(destination)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/debug/omarchy-keylayers")
    parser.add_argument("--output", type=Path, default=ROOT / "target/previews")
    parser.add_argument("--color", action="store_true", help="Enable color only in the isolated preview, overriding NO_COLOR")
    parser.add_argument("--states", action="store_true", help="Also capture the selected-key actions and modifier picker")
    parser.add_argument("--layout", choices=("ansi-tkl", "iso-tkl", "ansi-full", "iso-full", "ansi-60"), help="Use this geometry in the isolated demo")
    parser.add_argument("--size", action="append", metavar="COLSxROWS", help="Capture this terminal size; repeat for several sizes")
    args = parser.parse_args()
    sizes = []
    for value in args.size or ("120x36", "80x24", "60x24"):
        try:
            width, height = map(int, value.lower().split("x"))
        except ValueError:
            parser.error(f"Invalid terminal size: {value}")
        if not (36 <= width <= 300 and 16 <= height <= 150):
            parser.error("Terminal sizes must be between 36x16 and 300x150")
        sizes.append((width, height))
    binary = args.binary.resolve()
    if not binary.is_file() or not os.access(binary, os.X_OK):
        parser.error(f"Build the demo executable first: cargo build --locked ({binary})")
    if not shutil.which("tmux") or not shutil.which("fc-match"):
        parser.error("tmux and fontconfig are required")
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    socket = "keylayers-preview-" + uuid.uuid4().hex
    with tempfile.TemporaryDirectory(prefix="keylayers-preview-") as temporary:
        if args.layout:
            preferences = Path(temporary) / "omarchy-keylayers/demo/ui.toml"
            preferences.parent.mkdir(parents=True)
            preferences.write_text(f'version=1\n[layouts]\n"demo/ansi-tkl"="{args.layout}"\n')
        env = os.environ.copy()
        env["XDG_CONFIG_HOME"] = temporary
        env["COLORTERM"] = "truecolor"
        if args.color:
            env.pop("NO_COLOR", None)
        prefix = ["tmux", "-L", socket, "-f", "/dev/null"]

        def tmux(*command: str, check: bool = True) -> subprocess.CompletedProcess[str]:
            return subprocess.run(prefix + list(command), capture_output=True, text=True, env=env, check=check, timeout=3)

        def capture(*, ansi: bool, height: int) -> str:
            options = ["-e"] if ansi else []
            return tmux("capture-pane", "-p", *options, "-t", "preview:0.0", "-S", "0", "-E", str(height - 1)).stdout

        try:
            tmux("new-session", "-d", "-s", "preview", "-x", "120", "-y", "36",
                 "-c", str(ROOT), shlex.join([str(binary), "--demo"]))
            tmux("set-option", "-g", "status", "off")
            deadline = time.monotonic() + 5
            while True:
                initial = capture(ansi=False, height=36)
                if any(title in initial.upper() for title in ("KEYLAYERS", "KEYBOARD STUDIO")):
                    break
                if time.monotonic() >= deadline:
                    raise RuntimeError(f"Demo did not render its header within five seconds. Last frame:\n{initial}")
                time.sleep(0.1)
            for width, height in sizes:
                tmux("resize-window", "-t", "preview:0", "-x", str(width), "-y", str(height))
                time.sleep(0.5)
                frame = capture(ansi=True, height=height)
                plain = capture(ansi=False, height=height)
                if not any(title in plain.upper() for title in ("KEYLAYERS", "KEYBOARD STUDIO")):
                    raise RuntimeError(f"Demo header disappeared after resize to {width}x{height}")
                basename = output / f"keylayers-{width}x{height}"
                basename.with_suffix(".ansi").write_text(frame)
                basename.with_suffix(".txt").write_text(plain)
                render(frame, width, height, basename.with_suffix(".png"))
                print(basename.with_suffix(".png"))
            if args.states:
                tmux("resize-window", "-t", "preview:0", "-x", "120", "-y", "36")
                tmux("send-keys", "-t", "preview:0.0", "Enter")
                for name, keys in (("actions", ()), ("modifiers", ("Down", "Enter"))):
                    for key in keys:
                        tmux("send-keys", "-t", "preview:0.0", key)
                    time.sleep(0.3)
                    frame = capture(ansi=True, height=36)
                    plain = capture(ansi=False, height=36)
                    basename = output / f"keylayers-{name}"
                    basename.with_suffix(".ansi").write_text(frame)
                    basename.with_suffix(".txt").write_text(plain)
                    render(frame, 120, 36, basename.with_suffix(".png"))
                    print(basename.with_suffix(".png"))
        finally:
            try:
                tmux("kill-server", check=False)
            except subprocess.TimeoutExpired:
                pass


if __name__ == "__main__":
    main()
