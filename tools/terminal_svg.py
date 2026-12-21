#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""Run a command in a pseudo terminal and draw its coloured output as SVG.

    python3 tools/terminal_svg.py OUT.svg FONT_DIR -- command args...

The picture is the real output, colours included, in a graphite window and
set in MoritzCode (embedded as WOFF2 from FONT_DIR, the webfonts folder of
MadeByMoritz/fonts), so README pictures need no screenshot tool.
"""

from __future__ import annotations

import base64
import html
import os
import pty
import re
import subprocess
import sys

BG = "#141417"
FRAME = "#2a2a30"
TEXT = "#e8e8ec"
DIM = "#8d8d96"
PINK = "#ff3d81"
CW, LH, PAD = 9.6, 21, 22


def capture(cmd: list[str]) -> str:
    env = dict(os.environ, COLORTERM="truecolor", TERM="xterm-256color", COLUMNS="96")
    env.pop("NO_COLOR", None)
    master, slave = pty.openpty()
    p = subprocess.Popen(cmd, stdin=slave, stdout=slave, stderr=slave, env=env, close_fds=True)
    os.close(slave)
    out = b""
    while True:
        try:
            chunk = os.read(master, 65536)
        except OSError:
            break
        if not chunk:
            break
        out += chunk
    p.wait()
    return out.decode("utf-8", "replace").replace("\r\n", "\n")


def spans(text: str) -> list[list[tuple[str, dict]]]:
    lines: list[list[tuple[str, dict]]] = [[]]
    style: dict = {}
    for part in re.split(r"(\x1b\[[0-9;]*m)", text):
        m = re.fullmatch(r"\x1b\[([0-9;]*)m", part)
        if m:
            codes = [int(c) for c in m.group(1).split(";") if c] or [0]
            i = 0
            while i < len(codes):
                c = codes[i]
                if c == 0:
                    style = {}
                elif c == 1:
                    style["bold"] = True
                elif c == 2:
                    style["fill"] = DIM
                elif c == 38 and i + 4 < len(codes) + 1 and codes[i + 1] == 2:
                    style["fill"] = "#%02x%02x%02x" % tuple(codes[i + 2:i + 5])
                    i += 4
                elif c == 38 and codes[i + 1] == 5:
                    style["fill"] = PINK
                    i += 2
                i += 1
            continue
        for k, seg in enumerate(part.split("\n")):
            if k:
                lines.append([])
            if seg:
                lines[-1].append((seg, dict(style)))
    while lines and not lines[-1]:
        lines.pop()
    return lines


def svg(lines: list[list[tuple[str, dict]]], fonts: str, title: str) -> str:
    width = max((sum(len(s) for s, _ in ln) for ln in lines), default=40)
    w = int(width * CW + 2 * PAD)
    top = 40
    h = int(top + len(lines) * LH + PAD)
    reg = base64.b64encode(open(os.path.join(fonts, "MoritzCode-Regular.woff2"), "rb").read()).decode()
    bold = base64.b64encode(open(os.path.join(fonts, "MoritzCode-Bold.woff2"), "rb").read()).decode()
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">',
           "<style>",
           f"@font-face{{font-family:MC;src:url(data:font/woff2;base64,{reg}) format('woff2');font-weight:400}}",
           f"@font-face{{font-family:MC;src:url(data:font/woff2;base64,{bold}) format('woff2');font-weight:700}}",
           f"text{{font-family:MC,'Moritz Code','MoritzCode','DejaVu Sans Mono',monospace;font-size:16px;fill:{TEXT};white-space:pre}}",
           "</style>",
           f'<rect x="0.5" y="0.5" width="{w - 1}" height="{h - 1}" rx="12" fill="{BG}" stroke="{FRAME}"/>',
           f'<circle cx="22" cy="20" r="5" fill="{PINK}"/><circle cx="40" cy="20" r="5" fill="{FRAME}"/>'
           f'<circle cx="58" cy="20" r="5" fill="{FRAME}"/>',
           f'<text x="{w / 2}" y="25" text-anchor="middle" style="fill:{DIM};font-size:13px">{html.escape(title)}</text>']
    for n, ln in enumerate(lines):
        y = top + PAD / 2 + n * LH + 4
        parts = []
        for seg, st in ln:
            attrs = ""
            if "fill" in st:
                attrs += f' style="fill:{st["fill"]}"'
            if st.get("bold"):
                attrs += ' font-weight="700"'
            parts.append(f"<tspan{attrs}>{html.escape(seg)}</tspan>")
        out.append(f'<text x="{PAD}" y="{y}" xml:space="preserve">{"".join(parts)}</text>')
    out.append("</svg>")
    return "\n".join(out) + "\n"


def main() -> None:
    if len(sys.argv) < 5 or sys.argv[3] != "--":
        sys.exit(__doc__)
    out, fonts, cmd = sys.argv[1], sys.argv[2], sys.argv[4:]
    text = capture(cmd)
    title = os.environ.get("TITLE", " ".join(os.path.basename(c) if i == 0 else c for i, c in enumerate(cmd)))
    open(out, "w").write(svg(spans(text), fonts, title))
    print(f"terminal_svg: wrote {out}")


if __name__ == "__main__":
    main()
