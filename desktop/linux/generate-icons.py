#!/usr/bin/env python3
"""Generate native icon sizes from the shipped artwork and validate the catalog.

#4179 — The installer/package must fail when an app has no icon or route, an
app id is duplicated, or the registry cannot be resolved. Icons are derived
from the existing artwork only (botapp/icons/icon.png and the inline SVG
markup in 01_registry.js); no network or third-party Python package is used.

Outputs under --out:
  png/<size>/general-bots.png        host icon sizes (Linux hicolor)
  general-bots.ico                   multi-resolution Windows icon
  general-bots.icns                  multi-resolution macOS icon
  apps/general-bots-<id>.svg         per-app themed scalable vector icon
  apps/<size>/general-bots-<id>.png  per-app raster sizes
  apps/general-bots-<id>.ico         per-app multi-resolution Windows icon

Usage:
  python3 desktop/linux/generate-icons.py --root . --out /tmp/icons
"""

import argparse
import os
import re
import struct
import sys
import zlib

SIZES = (16, 24, 32, 48, 64, 128, 256)
ICNS_SIZES = ((16, b"icp4"), (32, b"icp5"), (64, b"icp6"), (128, b"ic07"), (256, b"ic08"), (512, b"ic09"))

REGISTRY_LINE = re.compile(
    r'id:\s*"([^"]+)".*?color:\s*"([^"]+)".*?icon:\s*\'([^\']*)\''
)


class CatalogError(Exception):
    pass


def read_registry(root):
    path = os.path.join(root, "botui", "ui", "suite", "js", "window-manager", "01_registry.js")
    with open(path, "r", encoding="utf-8") as handle:
        source = handle.read()
    apps = {}
    for line in source.splitlines():
        match = REGISTRY_LINE.search(line)
        if not match:
            continue
        app_id, color, icon = match.group(1), match.group(2), match.group(3).strip()
        if app_id in apps:
            raise CatalogError(f"duplicate registry app id: {app_id}")
        apps[app_id] = {"color": color, "icon": icon, "line": line}
    if not apps:
        raise CatalogError("registry parse found no apps")
    return apps


def read_catalog(path):
    if not os.path.isfile(path):
        raise CatalogError(f"missing desktop app catalog: {path}")
    rows = []
    with open(path, "r", encoding="utf-8") as handle:
        for index, raw in enumerate(handle):
            line = raw.rstrip("\n")
            if index == 0 or not line:
                continue
            parts = line.split("\t")
            if len(parts) != 4:
                raise CatalogError(f"malformed app row: {line!r}")
            rows.append({"id": parts[0], "title": parts[1], "route": parts[2], "category": parts[3]})
    return rows


def validate(root, catalog_path):
    registry = read_registry(root)
    rows = read_catalog(catalog_path)
    seen = set()
    for row in rows:
        app_id = row["id"]
        if app_id in seen:
            raise CatalogError(f"duplicate desktop app id: {app_id}")
        seen.add(app_id)
        app = registry.get(app_id)
        if not app:
            raise CatalogError(f"desktop app {app_id} is not in the registry")
        if not app["icon"]:
            raise CatalogError(f"missing icon for {app_id}")
        route = row["route"].split("?", 1)[0]
        target = os.path.join(root, "botui", "ui", route.lstrip("/"))
        if not os.path.isfile(target):
            raise CatalogError(f"missing route for {app_id}: {row['route']}")
    return registry, rows


def paeth(a, b, c):
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    if pb <= pc:
        return b
    return c


def decode_png(path):
    with open(path, "rb") as handle:
        data = handle.read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise CatalogError(f"not a PNG: {path}")
    pos = 8
    idat = bytearray()
    width = height = bit_depth = color_type = None
    while pos < len(data):
        length = struct.unpack(">I", data[pos:pos + 4])[0]
        kind = data[pos + 4:pos + 8]
        chunk = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            width, height, bit_depth, color_type, _, _, interlace = struct.unpack(">IIBBBBB", chunk)
            if bit_depth != 8 or color_type not in (2, 6) or interlace != 0:
                raise CatalogError("icon.png must be 8-bit non-interlaced RGB/RGBA")
        elif kind == b"IDAT":
            idat.extend(chunk)
        elif kind == b"IEND":
            break
    channels = 4 if color_type == 6 else 3
    stride = width * channels
    raw = zlib.decompress(bytes(idat))
    pixels = bytearray(height * stride)
    offset = 0
    for y in range(height):
        filt = raw[offset]
        offset += 1
        row = bytearray(raw[offset:offset + stride])
        offset += stride
        prev = pixels[(y - 1) * stride:y * stride] if y else bytearray(stride)
        for x in range(stride):
            left = row[x - channels] if x >= channels else 0
            up = prev[x]
            up_left = prev[x - channels] if x >= channels else 0
            if filt == 1:
                row[x] = (row[x] + left) & 0xFF
            elif filt == 2:
                row[x] = (row[x] + up) & 0xFF
            elif filt == 3:
                row[x] = (row[x] + ((left + up) >> 1)) & 0xFF
            elif filt == 4:
                row[x] = (row[x] + paeth(left, up, up_left)) & 0xFF
            elif filt != 0:
                raise CatalogError(f"unsupported PNG filter {filt}")
        pixels[y * stride:(y + 1) * stride] = row
    if channels == 3:
        rgba = bytearray(width * height * 4)
        for index in range(width * height):
            rgba[index * 4:index * 4 + 3] = pixels[index * 3:index * 3 + 3]
            rgba[index * 4 + 3] = 255
        return width, height, rgba
    return width, height, pixels


def resize(width, height, rgba, size):
    out = bytearray(size * size * 4)
    for y in range(size):
        y0 = y * height // size
        y1 = max(y0 + 1, (y + 1) * height // size)
        for x in range(size):
            x0 = x * width // size
            x1 = max(x0 + 1, (x + 1) * width // size)
            total = [0, 0, 0, 0]
            count = 0
            for sy in range(y0, min(y1, height)):
                for sx in range(x0, min(x1, width)):
                    base = (sy * width + sx) * 4
                    for channel in range(4):
                        total[channel] += rgba[base + channel]
                    count += 1
            base = (y * size + x) * 4
            for channel in range(4):
                out[base + channel] = total[channel] // max(count, 1)
    return out


def encode_png(size, rgba):
    def chunk(kind, payload):
        return struct.pack(">I", len(payload)) + kind + payload + struct.pack(">I", zlib.crc32(kind + payload) & 0xFFFFFFFF)

    raw = bytearray()
    stride = size * 4
    for y in range(size):
        raw.append(0)
        raw.extend(rgba[y * stride:(y + 1) * stride])
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(bytes(raw), 3))
        + chunk(b"IEND", b"")
    )


def write_ico(path, images):
    entries = []
    offset = 6 + 16 * len(images)
    for size, png in images:
        entries.append(struct.pack("<BBBBHHII", 0 if size >= 256 else size, 0 if size >= 256 else size, 0, 0, 1, 32, len(png), offset))
        offset += len(png)
    with open(path, "wb") as handle:
        handle.write(struct.pack("<HHH", 0, 1, len(images)))
        for entry in entries:
            handle.write(entry)
        for _, png in images:
            handle.write(png)


def write_icns(path, type_images):
    payload = bytearray()
    for kind, data in type_images:
        payload.extend(kind + struct.pack(">I", len(data) + 8) + data)
    with open(path, "wb") as handle:
        handle.write(b"icns" + struct.pack(">I", len(payload) + 8) + bytes(payload))


def parse_color(value, fallback=(100, 116, 139)):
    text = str(value or "").strip().lstrip("#")
    if len(text) == 3:
        text = "".join(ch * 2 for ch in text)
    if len(text) != 6:
        return fallback
    try:
        return tuple(int(text[index:index + 2], 16) for index in (0, 2, 4))
    except ValueError:
        return fallback


def tint(width, height, rgba, color):
    red, green, blue = color
    out = bytearray(rgba)
    for index in range(0, len(out), 4):
        alpha = out[index + 3]
        if alpha == 0:
            continue
        luminance = (out[index] * 299 + out[index + 1] * 587 + out[index + 2] * 114) // 1000
        mix = 0.75
        out[index] = int(out[index] * (1 - mix) + (red * luminance // 255) * mix)
        out[index + 1] = int(out[index + 1] * (1 - mix) + (green * luminance // 255) * mix)
        out[index + 2] = int(out[index + 2] * (1 - mix) + (blue * luminance // 255) * mix)
    return out


def app_svg(app):
    color = app["color"] or "#64748b"
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 24 24" '
        'fill="none" stroke="' + color + '" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">'
        + app["icon"]
        + "</svg>\n"
    )


def write_icon_set(out, width, height, base_rgba):
    sizes = {}
    for size in SIZES:
        sizes[size] = resize(width, height, base_rgba, size)
    png_dir = os.path.join(out, "png")
    for size in SIZES:
        os.makedirs(os.path.join(png_dir, str(size)), exist_ok=True)
        with open(os.path.join(png_dir, str(size), "general-bots.png"), "wb") as handle:
            handle.write(encode_png(size, sizes[size]))
    ico_images = []
    for size in SIZES:
        png = encode_png(size, sizes[size])
        ico_images.append((size, png))
    write_ico(os.path.join(out, "general-bots.ico"), ico_images)
    icns_images = []
    for size, kind in ICNS_SIZES:
        if size in sizes:
            rgba = sizes[size]
        else:
            rgba = resize(width, height, base_rgba, size)
        icns_images.append((kind, encode_png(size, rgba)))
    write_icns(os.path.join(out, "general-bots.icns"), icns_images)

    apps_dir = os.path.join(out, "apps")
    os.makedirs(apps_dir, exist_ok=True)
    return sizes


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=".")
    parser.add_argument("--out", default=None)
    parser.add_argument("--catalog", default=None)
    parser.add_argument("--validate-only", action="store_true")
    args = parser.parse_args()
    root = os.path.abspath(args.root)
    catalog = args.catalog or os.path.join(root, "desktop", "linux", "apps.tsv")
    try:
        registry, rows = validate(root, catalog)
        if args.validate_only:
            print(f"catalog valid: {len(rows)} apps")
            return 0
        if not args.out:
            raise CatalogError("--out is required unless --validate-only is used")
        out = os.path.abspath(args.out)
        base_path = os.path.join(root, "botapp", "icons", "icon.png")
        if not os.path.isfile(base_path):
            raise CatalogError("missing base artwork botapp/icons/icon.png")
        width, height, base_rgba = decode_png(base_path)
        os.makedirs(out, exist_ok=True)
        base_sizes = write_icon_set(out, width, height, base_rgba)
        apps_dir = os.path.join(out, "apps")
        for row in rows:
            app_id = row["id"]
            app = registry[app_id]
            color = parse_color(app["color"])
            with open(os.path.join(apps_dir, f"general-bots-{app_id}.svg"), "w", encoding="utf-8") as handle:
                handle.write(app_svg(app))
            ico_images = []
            for size in SIZES:
                rgba = tint(size, size, base_sizes[size], color)
                ico_images.append((size, encode_png(size, rgba)))
            write_ico(os.path.join(apps_dir, f"general-bots-{app_id}.ico"), ico_images)
        print(f"generated icons for {len(rows)} apps from {width}x{height} artwork")
    except CatalogError as error:
        print(f"icon generation failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
