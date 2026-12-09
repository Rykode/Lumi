"""Turns Solar "outline" SVG icons into src/gfx/icons_data.rs: every shape flattened to a closed polyline on
a 24x24 grid, so the app needs no SVG parser.

    python -I tools/gen_icons.py <folder with the .svg files> <output .rs>

The SVGs come from https://api.iconify.design/solar/<name>.svg (Solar Icon Set by 480 Design,
CC BY 4.0, https://www.figma.com/community/file/1166831539721848736); the credit is copied into the output.
"""

import math
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

# file name (without .svg) -> constant name
ICONS = {
    "widget-bold": "GRID", "clipboard-text-bold": "CLIPBOARD", "settings-bold": "GEAR",
    "skip-previous-bold": "SKIP_BACK", "skip-next-bold": "SKIP_FORWARD", "play-bold": "PLAY", "pause-bold": "PAUSE",
    "volume-off-bold": "SPEAKER_X", "volume-small-bold": "SPEAKER_LOW", "volume-loud-bold": "SPEAKER_HIGH",
    "alt-arrow-down-bold": "CARET_DOWN", "alt-arrow-up-bold": "CARET_UP", "music-note-bold": "MUSIC_NOTE",
    "sun-2-bold": "SUN", "moon-bold": "MOON", "cloud-sun-bold": "CLOUD_SUN", "cloudy-moon-bold": "CLOUD_MOON",
    "cloud-bold": "CLOUD", "fog-bold": "CLOUD_FOG", "cloud-rain-bold": "CLOUD_RAIN",
    "cloud-snowfall-bold": "CLOUD_SNOW", "cloud-bolt-bold": "CLOUD_LIGHTNING", "check-circle-bold": "CHECK_CIRCLE",
    "square-arrow-up-bold": "CAPS", "microphone-3-bold": "MICROPHONE", "videocamera-record-bold": "CAMERA",
    "map-point-bold": "LOCATION", "text-field-bold": "CURSOR_TEXT", "bot-bold": "ROBOT", "calendar-bold": "CALENDAR",
    "pen-new-square-bold": "NOTE", "folder-bold": "FOLDER", "bell-bold": "BELL", "file-bold": "FILE",
    "download-square-bold": "DOWNLOAD", "refresh-bold": "REFRESH", "folder-open-bold": "FOLDER_OPEN",
    "copy-bold": "COPY", "alt-arrow-left-bold": "CARET_LEFT", "alt-arrow-right-bold": "CARET_RIGHT",
    "pin-bold": "PIN", "magnifer-bold": "SEARCH", "gallery-bold": "IMAGE", "palette-bold": "PALETTE",
    "eye-bold": "EYE",
}


def bezier(p0, p1, p2, p3, n=12):
    out = []
    for i in range(1, n + 1):
        t = i / n
        u = 1 - t
        out.append((
            u**3 * p0[0] + 3 * u * u * t * p1[0] + 3 * u * t * t * p2[0] + t**3 * p3[0],
            u**3 * p0[1] + 3 * u * u * t * p1[1] + 3 * u * t * t * p2[1] + t**3 * p3[1],
        ))
    return out


def quad(p0, p1, p2, n=10):
    return bezier(p0, (p0[0] + 2 / 3 * (p1[0] - p0[0]), p0[1] + 2 / 3 * (p1[1] - p0[1])),
                  (p2[0] + 2 / 3 * (p1[0] - p2[0]), p2[1] + 2 / 3 * (p1[1] - p2[1])), p2, n)


def arc(p0, rx, ry, rot, large, sweep, p1):
    """SVG elliptical arc from p0 to p1 as points (endpoint to centre conversion)."""
    if rx == 0 or ry == 0 or p0 == p1:
        return [p1]
    phi = math.radians(rot)
    cp, sp = math.cos(phi), math.sin(phi)
    dx, dy = (p0[0] - p1[0]) / 2, (p0[1] - p1[1]) / 2
    x1, y1 = cp * dx + sp * dy, -sp * dx + cp * dy
    rx, ry = abs(rx), abs(ry)
    lam = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry)
    if lam > 1:
        rx, ry = rx * math.sqrt(lam), ry * math.sqrt(lam)
    num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1
    den = rx * rx * y1 * y1 + ry * ry * x1 * x1
    k = math.sqrt(max(0.0, num / den)) * (-1 if large == sweep else 1)
    cx1, cy1 = k * rx * y1 / ry, -k * ry * x1 / rx
    cx = cp * cx1 - sp * cy1 + (p0[0] + p1[0]) / 2
    cy = sp * cx1 + cp * cy1 + (p0[1] + p1[1]) / 2

    def angle(ux, uy, vx, vy):
        a = math.atan2(ux * vy - uy * vx, ux * vx + uy * vy)
        return a

    t1 = angle(1, 0, (x1 - cx1) / rx, (y1 - cy1) / ry)
    dt = angle((x1 - cx1) / rx, (y1 - cy1) / ry, (-x1 - cx1) / rx, (-y1 - cy1) / ry)
    if not sweep and dt > 0:
        dt -= 2 * math.pi
    if sweep and dt < 0:
        dt += 2 * math.pi
    n = max(4, int(abs(dt) / math.radians(10)) + 1)
    pts = []
    for i in range(1, n + 1):
        a = t1 + dt * i / n
        x, y = rx * math.cos(a), ry * math.sin(a)
        pts.append((cp * x - sp * y + cx, sp * x + cp * y + cy))
    pts[-1] = p1
    return pts


def path_shapes(d):
    tokens = re.findall(r"[MmLlHhVvCcSsQqTtAaZz]|-?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?", d)
    shapes, cur, pos, start = [], None, (0.0, 0.0), (0.0, 0.0)
    i, cmd, last_c, last_q = 0, "", None, None

    def num():
        nonlocal i
        v = float(tokens[i])
        i += 1
        return v

    def flag():
        # Arc flags may be glued to the next number ("a2 2 0 011 1"): read one digit at a time.
        nonlocal i
        t = tokens[i]
        if len(t) > 1 and t[0] in "01" and "." not in t[:1]:
            tokens[i] = t[1:]
            return int(t[0])
        i += 1
        return int(float(t))

    while i < len(tokens):
        if re.match(r"[A-Za-z]", tokens[i]):
            cmd = tokens[i]
            i += 1
            if cmd in "Zz":
                if cur:
                    cur.append(start)
                    shapes.append(cur)
                    cur = None
                pos = start
                last_c = last_q = None
                continue
        rel = cmd.islower()
        c = cmd.upper()
        ox, oy = pos if rel else (0.0, 0.0)
        if c == "M":
            if cur and len(cur) > 1:
                shapes.append(cur)
            pos = (num() + ox, num() + oy)
            start = pos
            cur = [pos]
            cmd = "l" if rel else "L"
            last_c = last_q = None
            continue
        if cur is None:
            cur = [pos]
        if c == "L":
            pos = (num() + ox, num() + oy)
            cur.append(pos)
            last_c = last_q = None
        elif c == "H":
            pos = (num() + ox, pos[1])
            cur.append(pos)
            last_c = last_q = None
        elif c == "V":
            pos = (pos[0], num() + oy)
            cur.append(pos)
            last_c = last_q = None
        elif c == "C":
            p1 = (num() + ox, num() + oy)
            p2 = (num() + ox, num() + oy)
            p3 = (num() + ox, num() + oy)
            cur += bezier(pos, p1, p2, p3)
            pos, last_c, last_q = p3, p2, None
        elif c == "S":
            p1 = (2 * pos[0] - last_c[0], 2 * pos[1] - last_c[1]) if last_c else pos
            p2 = (num() + ox, num() + oy)
            p3 = (num() + ox, num() + oy)
            cur += bezier(pos, p1, p2, p3)
            pos, last_c, last_q = p3, p2, None
        elif c == "Q":
            p1 = (num() + ox, num() + oy)
            p2 = (num() + ox, num() + oy)
            cur += quad(pos, p1, p2)
            pos, last_q, last_c = p2, p1, None
        elif c == "T":
            p1 = (2 * pos[0] - last_q[0], 2 * pos[1] - last_q[1]) if last_q else pos
            p2 = (num() + ox, num() + oy)
            cur += quad(pos, p1, p2)
            pos, last_q, last_c = p2, p1, None
        elif c == "A":
            rx, ry, rot = num(), num(), num()
            large, sweep = flag(), flag()
            p1 = (num() + ox, num() + oy)
            cur += arc(pos, rx, ry, rot, large, sweep, p1)
            pos = p1
            last_c = last_q = None
    if cur and len(cur) > 1:
        shapes.append(cur)
    return shapes


def rect_shape(x, y, w, h, rx, ry):
    rx = min(rx or ry or 0, w / 2)
    ry = min(ry or rx or 0, h / 2)
    if rx == 0:
        return [(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)]
    d = (f"M{x + rx} {y}H{x + w - rx}A{rx} {ry} 0 0 1 {x + w} {y + ry}V{y + h - ry}"
         f"A{rx} {ry} 0 0 1 {x + w - rx} {y + h}H{x + rx}A{rx} {ry} 0 0 1 {x} {y + h - ry}"
         f"V{y + ry}A{rx} {ry} 0 0 1 {x + rx} {y}Z")
    return path_shapes(d)[0]


def convert(svg):
    shapes = []
    root = ET.fromstring(svg)
    for el in root.iter():
        tag = el.tag.split("}")[-1]
        g = lambda k, default=0.0: float(el.get(k, default))
        if tag == "path":
            shapes += path_shapes(el.get("d"))
        elif tag == "line":
            shapes.append([(g("x1"), g("y1")), (g("x2"), g("y2"))])
        elif tag in ("polyline", "polygon"):
            nums = [float(v) for v in re.findall(r"-?\d*\.?\d+", el.get("points"))]
            pts = list(zip(nums[0::2], nums[1::2]))
            if tag == "polygon" and pts[0] != pts[-1]:
                pts.append(pts[0])
            shapes.append(pts)
        elif tag == "rect":
            shapes.append(rect_shape(g("x"), g("y"), g("width"), g("height"), g("rx"), g("ry")))
        elif tag in ("circle", "ellipse"):
            rx = g("r") if tag == "circle" else g("rx")
            ry = g("r") if tag == "circle" else g("ry")
            cx, cy = g("cx"), g("cy")
            pts = [(cx + rx * math.cos(a), cy + ry * math.sin(a))
                   for a in (2 * math.pi * k / 32 for k in range(33))]
            pts[-1] = pts[0]
            shapes.append(pts)
    k = 24.0 / float(root.get("viewBox").split()[2])
    return [[(x * k, y * k) for x, y in shape] for shape in shapes]


def main():
    src, out = Path(sys.argv[1]), Path(sys.argv[2])
    lines = [
        "//! Icons from the Solar Icon Set, outline (https://www.figma.com/community/file/1166831539721848736),",
        "//! by 480 Design, licensed under CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/), flattened to",
        "//! closed polylines on a 24x24 grid by tools/gen_icons.py. Fill them with the even-odd rule.",
        "//! The icons are used as they are, only converted to polylines.",
        "",
        "#![allow(clippy::approx_constant)]",
        "",
        "pub type Icon = &'static [&'static [(f32, f32)]];",
        "",
    ]
    for name, const in ICONS.items():
        shapes = convert((src / f"{name}.svg").read_text(encoding="utf-8"))
        lines.append(f"pub const {const}: Icon = &[")
        for shape in shapes:
            pts = ", ".join(f"({x:.3f}, {y:.3f})" for x, y in shape)
            lines.append(f"    &[{pts}],")
        lines.append("];")
        lines.append("")
    out.write_text(chr(10).join(lines), encoding="utf-8", newline=chr(10))
    print(f"wrote {out}")


main()
