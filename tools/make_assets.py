# SPDX-FileCopyrightText: 2027 AniRoqp
# SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

"""Rebuilds assets/logo.png, assets/icon.ico and assets/icons.png.

    pip install resvg_py pillow
    python tools/make_assets.py

Icons follow the set on aniroqp.pages.dev: 24x24 grid, class f = filled, s = stroked,
b = the see-through layer behind. Brand marks (roblox, discord, github) are from simple-icons, CC0.
The order of ICONS must match `enum Icon` in src/ui/icons.rs.
"""
import base64, io, math, pathlib, re
import resvg_py
from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parent.parent / "assets"


def gear():
    pts, teeth = [], 8
    for i in range(teeth):
        a = 2 * math.pi * i / teeth
        for da, r in ((-0.27, 7.3), (-0.17, 9.6), (0.17, 9.6), (0.27, 7.3)):
            pts.append((12 + r * math.sin(a + da), 12 - r * math.cos(a + da)))
    outline = "M" + "L".join(f"{x:.2f} {y:.2f}" for x, y in pts) + "z"
    hole = "M12 8.7a3.3 3.3 0 1 0 0 6.6 3.3 3.3 0 0 0 0-6.6z"
    return f'<path class="f r" fill-rule="evenodd" d="{outline}{hole}"/>'


def star(cls):
    pts = []
    for i in range(10):
        r = 9 if i % 2 == 0 else 4.3
        a = math.pi * i / 5
        pts.append(f"{12 + r * math.sin(a):.2f} {12.6 - r * math.cos(a):.2f}")
    return f'<path class="{cls}" d="M{"L".join(pts)}z"/>'


def badge():
    d, n = "", 8
    for i in range(n + 1):
        a = 2 * math.pi * i / n
        x, y = 12 + 8.3 * math.sin(a), 12 - 8.3 * math.cos(a)
        d += f"M{x:.2f} {y:.2f}" if i == 0 else f"A3.6 3.6 0 0 1 {x:.2f} {y:.2f}"
    return (
        '<mask id="m"><rect width="24" height="24" fill="#fff"/><path d="m8 12.4 2.8 2.8 5.4-5.8" fill="none" '
        'stroke="#000" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round"/></mask>'
        f'<path class="f" mask="url(#m)" d="{d}z"/>'
    )


THUMB = (
    '<rect class="f b" x="3" y="10" width="4.2" height="10.4" rx="1.6"/>'
    '<path class="f" d="M8.8 10.6 12.4 4c.3-.6.9-.9 1.5-.8 1.2.2 2 1.4 1.7 2.6l-.8 3.4h4.2a2.1 2.1 0 0 1 2.1 2.5'
    'l-1.3 6.6a2.6 2.6 0 0 1-2.6 2.1h-5.8a2.6 2.6 0 0 1-2.6-2.6z"/>'
)
DISCORD = "M20.317 4.3698a19.7913 19.7913 0 00-4.8851-1.5152.0741.0741 0 00-.0785.0371c-.211.3753-.4447.8648-.6083 1.2495-1.8447-.2762-3.68-.2762-5.4868 0-.1636-.3933-.4058-.8742-.6177-1.2495a.077.077 0 00-.0785-.037 19.7363 19.7363 0 00-4.8852 1.515.0699.0699 0 00-.0321.0277C.5334 9.0458-.319 13.5799.0992 18.0578a.0824.0824 0 00.0312.0561c2.0528 1.5076 4.0413 2.4228 5.9929 3.0294a.0777.0777 0 00.0842-.0276c.4616-.6304.8731-1.2952 1.226-1.9942a.076.076 0 00-.0416-.1057c-.6528-.2476-1.2743-.5495-1.8722-.8923a.077.077 0 01-.0076-.1277c.1258-.0943.2517-.1923.3718-.2914a.0743.0743 0 01.0776-.0105c3.9278 1.7933 8.18 1.7933 12.0614 0a.0739.0739 0 01.0785.0095c.1202.099.246.1981.3728.2924a.077.077 0 01-.0066.1276 12.2986 12.2986 0 01-1.873.8914.0766.0766 0 00-.0407.1067c.3604.698.7719 1.3628 1.225 1.9932a.076.076 0 00.0842.0286c1.961-.6067 3.9495-1.5219 6.0023-3.0294a.077.077 0 00.0313-.0552c.5004-5.177-.8382-9.6739-3.5485-13.6604a.061.061 0 00-.0312-.0286zM8.02 15.3312c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9555-2.4189 2.157-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.9555 2.4189-2.1569 2.4189zm7.9748 0c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9554-2.4189 2.1569-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.946 2.4189-2.1568 2.4189Z"
GITHUB = "M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12"

ICONS = {
    "Home": '<path class="f" d="M10.9 3.9a1.7 1.7 0 0 1 2.2 0l6.6 5.5c.5.4.8 1 .8 1.7v7.6a1.9 1.9 0 0 1-1.9 1.9h-3.7v-4.9a1.4 1.4 0 0 0-1.4-1.4h-3a1.4 1.4 0 0 0-1.4 1.4v4.9H5.4a1.9 1.9 0 0 1-1.9-1.9v-7.6c0-.7.3-1.3.8-1.7z"/>',
    "Charts": '<rect class="f b" x="3.6" y="11.5" width="4.6" height="9" rx="1.7"/><rect class="f" x="9.7" y="3.6" width="4.6" height="16.9" rx="1.7"/><rect class="f b" x="15.8" y="8" width="4.6" height="12.5" rx="1.7"/>',
    "User": '<circle class="f" cx="12" cy="7.9" r="4.3"/><path class="f b" d="M3.9 19.2c.5-3.6 3.8-5.8 8.1-5.8s7.6 2.2 8.1 5.8c.1.9-.6 1.7-1.5 1.7H5.4c-.9 0-1.6-.8-1.5-1.7z"/>',
    "Users": '<circle class="f" cx="9" cy="8.4" r="3.7"/><path class="f" d="M2.2 18.4c.4-3.1 3.2-4.9 6.8-4.9s6.4 1.8 6.8 4.9c.1.8-.5 1.5-1.3 1.5h-11c-.8 0-1.4-.7-1.3-1.5z"/><circle class="f b" cx="16.9" cy="8.9" r="3"/><path class="f b" d="M17.3 13.6c2.6.1 4.4 1.6 4.7 4 .1.8-.5 1.4-1.2 1.4h-3.2c-.1-2-1-3.9-2.4-5.1.6-.2 1.4-.3 2.1-.3z"/>',
    "Shirt": '<path class="f" d="M8.4 3.6c.6 1.7 1.9 2.6 3.6 2.6s3-.9 3.6-2.6l4.7 2c.5.2.8.7.8 1.2l.4 3.5c.1.7-.4 1.3-1.1 1.4l-2.5.3v7a1.6 1.6 0 0 1-1.6 1.6H7.7a1.6 1.6 0 0 1-1.6-1.6v-7l-2.5-.3c-.7-.1-1.2-.7-1.1-1.4l.4-3.5c0-.5.3-1 .8-1.2z"/>',
    "Bell": '<path class="f" d="M12 3.2a6 6 0 0 1 6 6v3.5l1.6 2.7c.5.9-.1 2-1.1 2h-13c-1 0-1.6-1.1-1.1-2L6 12.7V9.2a6 6 0 0 1 6-6z"/><path class="f b" d="M9.2 18.9h5.6a2.8 2.8 0 0 1-5.6 0z"/>',
    "Gear": gear(),
    "Search": '<circle class="s" cx="10.8" cy="10.8" r="6"/><path class="s" d="m15.4 15.4 4.4 4.4"/>',
    "Play": '<path class="f" d="M7.6 6.2a1.7 1.7 0 0 1 2.6-1.5l8.6 5.8a1.8 1.8 0 0 1 0 3l-8.6 5.8a1.7 1.7 0 0 1-2.6-1.5z"/>',
    "Star": star("f r"),
    "StarLine": star("s"),
    "Like": THUMB,
    "Dislike": f'<g transform="rotate(180 12 12)">{THUMB}</g>',
    "Check": '<path class="s" d="m5.5 12.6 4.2 4.2 8.8-9.4"/>',
    "Close": '<path class="s" d="m7 7 10 10M17 7 7 17"/>',
    "Back": '<path class="s" d="M14.6 5.6 8.2 12l6.4 6.4"/>',
    "Forward": '<path class="s" d="m9.4 5.6 6.4 6.4-6.4 6.4"/>',
    "Down": '<path class="s" d="m6 9.6 6 6 6-6"/>',
    "Out": '<path class="s" d="M7.6 16.4 16 8M9.4 7.4h7.2v7.2"/>',
    "Refresh": '<path class="s" d="M18.9 8.2A7.8 7.8 0 1 0 19.8 13M19.6 4.2v4.4h-4.4"/>',
    "Plus": '<path class="s" d="M12 5.5v13M5.5 12h13"/>',
    "Trash": '<path class="f b" d="M6 8.6h12l-.8 10a2.6 2.6 0 0 1-2.6 2.4H9.4a2.6 2.6 0 0 1-2.6-2.4z"/><path class="s" d="M4.6 6.4h14.8M9.4 6V4.8c0-.9.7-1.6 1.6-1.6h2c.9 0 1.6.7 1.6 1.6V6"/>',
    "Verified": badge(),
    "Robux": '<path class="s" d="M12 3.4 19.4 7.7v8.6L12 20.6 4.6 16.3V7.7z"/><rect class="f" x="9.4" y="9.4" width="5.2" height="5.2" rx="1"/>',
    "Clock": '<circle class="f b" cx="12" cy="12" r="9.2"/><path class="s" d="M12 7v5.2l3.3 2"/>',
    "Server": '<rect class="f" x="3.4" y="4" width="17.2" height="7" rx="2.3"/><rect class="f b" x="3.4" y="13" width="17.2" height="7" rx="2.3"/>',
    "Pass": '<path class="f" d="M3.4 7.6a2.2 2.2 0 0 1 2.2-2.2h12.8a2.2 2.2 0 0 1 2.2 2.2v2a2.4 2.4 0 0 0 0 4.8v2a2.2 2.2 0 0 1-2.2 2.2H5.6a2.2 2.2 0 0 1-2.2-2.2v-2a2.4 2.4 0 0 0 0-4.8z"/>',
    "Exit": '<path class="s b" d="M10 4.6H7a2.6 2.6 0 0 0-2.6 2.6v9.6A2.6 2.6 0 0 0 7 19.4h3"/><path class="s" d="M10.4 12h9.2M16 8.2l3.8 3.8-3.8 3.8"/>',
    "Edit": '<path class="s" d="m5 19 .9-4L15.6 5.3a2.1 2.1 0 0 1 3 3L8.9 18z"/>',
    "Cpu": '<rect class="f b" x="5.4" y="5.4" width="13.2" height="13.2" rx="3.2"/><rect class="f" x="9" y="9" width="6" height="6" rx="1.5"/><path class="s" style="stroke-width:1.8" d="M9.4 2.9v2M14.6 2.9v2M9.4 19.1v2M14.6 19.1v2M2.9 9.4h2M2.9 14.6h2M19.1 9.4h2M19.1 14.6h2"/>',
    "Sliders": '<path class="s b" d="M4 7.5h16M4 16.5h16"/><circle class="f" cx="9" cy="7.5" r="2.9"/><circle class="f" cx="15.5" cy="16.5" r="2.9"/>',
    "Photo": '<rect class="f b" x="3" y="4.4" width="18" height="15.2" rx="3.6"/><circle class="f" cx="8.4" cy="9.2" r="1.9"/><path class="f" d="m3 16.6 4.2-3.9a1.6 1.6 0 0 1 2.2 0l2.5 2.4 3.4-3.9a1.6 1.6 0 0 1 2.4 0l3.3 3.7V16a3.6 3.6 0 0 1-3.6 3.6H6.6A3.6 3.6 0 0 1 3 16z"/>',
    "Down2": '<path class="s" d="M12 4v10M7.9 10.3 12 14.4l4.1-4.1"/><path class="s b" d="M4.8 19.4h14.4"/>',
    "Cube": '<path class="f r" d="M12 3.4 19.3 7.5 12 11.6 4.7 7.5z"/><path class="f r" opacity=".68" d="M4 9.5l7 3.9v7l-7-3.9z"/><path class="f r" opacity=".4" d="M20 9.5l-7 3.9v7l7-3.9z"/>',
    "Roblox": ("-3 -3 30 30", '<path class="f" d="M18.926 23.998 0 18.892 5.075.002 24 5.108ZM15.348 10.09l-5.282-1.453-1.414 5.273 5.282 1.453z"/>'),
    "Discord": ("-2 -2 28 28", f'<path class="f" d="{DISCORD}"/>'),
    "GitHub": ("-2 -2 28 28", f'<path class="f" d="{GITHUB}"/>'),
    "Up": '<path class="s" d="m6 14.4 6-6 6 6"/>',
    "Undo": '<path class="s" d="M8.6 5 4.8 8.8l3.8 3.8M5.4 8.8h8.2a5 5 0 0 1 0 10H9"/>',
    "Redo": '<path class="s" d="m15.4 5 3.8 3.8-3.8 3.8M18.6 8.8h-8.2a5 5 0 0 0 0 10H15"/>',
    "Minus": '<path class="s" d="M6 12h12"/>',
    "Grow": '<rect class="s" x="6" y="6" width="12" height="12" rx="3"/>',
    "Shrink": '<rect class="s" x="5" y="8.6" width="10.4" height="10.4" rx="2.8"/><path class="s" d="M9 5h7a3 3 0 0 1 3 3v7"/>',
    "Eye": '<path class="s" d="M2.8 12C4.9 8 8.2 6 12 6s7.100 2 9.200 6c-2.100 4-5.400 6-9.200 6s-7.100-2-9.200-6z"/><circle class="f" cx="12" cy="12" r="2.9"/>',
    "EyeOff": '<path class="s b" d="M2.800 12C4.900 8 8.200 6 12 6s7.100 2 9.200 6c-2.100 4-5.400 6-9.200 6s-7.100-2-9.200-6z"/><path class="s" d="M5 19 19 5"/>',
    "Grip": '<circle class="f" cx="9" cy="6" r="1.7"/><circle class="f" cx="15" cy="6" r="1.7"/><circle class="f" cx="9" cy="12" r="1.7"/><circle class="f" cx="15" cy="12" r="1.7"/><circle class="f" cx="9" cy="18" r="1.7"/><circle class="f" cx="15" cy="18" r="1.7"/>',
    "Globe": '<circle class="s" cx="12" cy="12" r="8.4"/><path class="s b" d="M3.800 12h16.400M12 3.600c2.600 2.400 3.800 5.200 3.800 8.400s-1.200 6-3.800 8.400c-2.600-2.400-3.800-5.200-3.800-8.400s1.200-6 3.800-8.400z"/>',
    "Bolt": '<path class="f r" d="M13.400 3 5.600 13.400h5.200L10 21l8.400-10.800h-5.600z"/>',
    "Bag": '<mask id="m"><rect width="24" height="24" fill="#fff"/><path d="M8.300 10.300v.5a3.700 3.700 0 0 0 7.400 0v-.5" fill="none" stroke="#000" stroke-width="2.100" stroke-linecap="round"/></mask><path class="f r" mask="url(#m)" d="M6.400 5.600h11.200c.8 0 1.400.5 1.500 1.300l1.400 11.300a2.200 2.200 0 0 1-2.200 2.500H5.700a2.200 2.200 0 0 1-2.200-2.500L4.900 6.900c.1-.8.700-1.300 1.500-1.300z"/>',
}
CELL, COLS = 64, 8
STYLE = (
    "<style>.f{fill:#fff}.s{fill:none;stroke:#fff;stroke-width:2.4;stroke-linecap:round;stroke-linejoin:round}"
    ".r{stroke:#fff;stroke-width:1.1;stroke-linejoin:round}.b{opacity:.48}</style>"
)


def render(svg, size):
    png = resvg_py.svg_to_bytes(svg_string=svg, width=size, height=size)
    return Image.open(io.BytesIO(bytes(png))).convert("RGBA")


def icons():
    rows = math.ceil(len(ICONS) / COLS)
    atlas = Image.new("RGBA", (COLS * CELL, rows * CELL), (255, 255, 255, 0))
    for i, art in enumerate(ICONS.values()):
        box, body = art if isinstance(art, tuple) else ("-0.75 -0.75 25.5 25.5", art)
        img = render(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{box}">{STYLE}{body}</svg>', CELL)
        img = Image.merge("RGBA", (*Image.new("RGB", img.size, "white").split(), img.getchannel("A")))
        atlas.paste(img, (i % COLS * CELL, i // COLS * CELL))
    atlas.save(ROOT / "icons.png", optimize=True)


def logo(size, small=False):
    """The owner's Discord picture on the bio page's rounded glass tile. Small sizes crop closer to the face."""
    im = Image.open(pathlib.Path(__file__).with_name("avatar.png")).convert("RGB")
    w = im.width
    box = (0.03, 0.1, 0.83, 0.9) if small else (0, 0, 1, 1)
    im = im.resize((1024, 1024), Image.LANCZOS, box=tuple(v * w for v in box))
    buf = io.BytesIO()
    im.save(buf, "PNG")
    face = base64.b64encode(buf.getvalue()).decode()
    r = 118
    edge = "" if small else (
        f'<rect width="512" height="512" fill="url(#shine)" clip-path="url(#tile)"/>'
        f'<rect x="5" y="5" width="502" height="502" rx="{r - 5}" fill="none" stroke="url(#edge)" stroke-width="10"/>'
    )
    svg = f"""<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 512 512"><defs>
<clipPath id="tile"><rect width="512" height="512" rx="{r}"/></clipPath>
<linearGradient id="shine" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#fff" stop-opacity=".2"/><stop offset=".4" stop-color="#fff" stop-opacity="0"/><stop offset=".72" stop-color="#0a5cff" stop-opacity="0"/><stop offset="1" stop-color="#0a5cff" stop-opacity=".34"/></linearGradient>
<linearGradient id="edge" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#fff" stop-opacity=".95"/><stop offset=".5" stop-color="#58b0ff"/><stop offset="1" stop-color="#0a6cf0"/></linearGradient></defs>
<image clip-path="url(#tile)" width="512" height="512" xlink:href="data:image/png;base64,{face}"/>{edge}</svg>"""
    return render(svg, size)


def main():
    icons()
    logo(512).resize((256, 256), Image.LANCZOS).save(ROOT / "logo.png", optimize=True)
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    frames = [logo(s * 4, small=s <= 32).resize((s, s), Image.LANCZOS) for s in sizes]
    frames[-1].save(ROOT / "icon.ico", format="ICO", append_images=frames[:-1], sizes=[(s, s) for s in sizes])


if __name__ == "__main__":
    main()
