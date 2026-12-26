#!/usr/bin/env python3
"""Generate TSUKIYOMI macOS AppIcon.iconset PNGs using Python stdlib only."""

import math
import os
import struct
import sys
import zlib


def render_rgba(size: int) -> bytes:
    buf = bytearray(size * size * 4)
    s = float(size)

    for y in range(size):
        fy = (y + 0.5) / s
        by = abs(fy - 0.5) - 0.34
        dy_m = fy - 0.43
        dy_m2 = dy_m * dy_m
        b1y = abs(fy - 0.62) - 0.028
        b2y = abs(fy - 0.74) - 0.026
        cut1_y = abs(fy - 0.62) - 0.055
        row_off = y * size * 4

        for x in range(size):
            fx = (x + 0.5) / s
            bx = abs(fx - 0.5) - 0.34
            d_bg = math.hypot(max(bx, 0.0), max(by, 0.0)) + min(max(bx, by), 0.0) - 0.14
            bg_a = min(1.0, max(0.0, 0.5 - d_bg * s))
            if bg_a <= 0.0:
                continue

            rim = min(1.0, max(0.0, 1.0 - (abs(d_bg) * s) / 1.15)) * 0.25
            r = 14.0 + rim * 70.0
            g = 15.0 + rim * 72.0
            b = 18.0 + rim * 82.0

            dx_m = fx - 0.50
            d_moon = math.sqrt(dx_m * dx_m + dy_m2) - 0.26
            moon_a = min(1.0, max(0.0, 0.5 - d_moon * s))
            if moon_a > 0.0:
                inv = 1.0 - moon_a
                r = r * inv + 229.0 * moon_a
                g = g * inv + 77.0 * moon_a
                b = b * inv + 46.0 * moon_a

            cut1_x = abs(fx - 0.50) - 0.30
            cut1_a = min(1.0, max(0.0, 0.5 - max(cut1_x, cut1_y) * s))
            if cut1_a > 0.0:
                inv = 1.0 - cut1_a
                r = r * inv + 14.0 * cut1_a
                g = g * inv + 15.0 * cut1_a
                b = b * inv + 18.0 * cut1_a

            b1x = abs(fx - 0.50) - 0.25
            d_b1 = math.hypot(max(b1x, 0.0), max(b1y, 0.0)) + min(max(b1x, b1y), 0.0) - 0.014
            b1_a = min(1.0, max(0.0, 0.5 - d_b1 * s))

            b2x = abs(fx - 0.50) - 0.16
            d_b2 = math.hypot(max(b2x, 0.0), max(b2y, 0.0)) + min(max(b2x, b2y), 0.0) - 0.014
            b2_a = min(1.0, max(0.0, 0.5 - d_b2 * s))

            fg_a = b1_a if b1_a > b2_a else b2_a
            if fg_a > 0.0:
                inv = 1.0 - fg_a
                r = r * inv + 240.0 * fg_a
                g = g * inv + 242.0 * fg_a
                b = b * inv + 245.0 * fg_a

            idx = row_off + x * 4
            buf[idx] = int(round(r))
            buf[idx + 1] = int(round(g))
            buf[idx + 2] = int(round(b))
            buf[idx + 3] = int(round(bg_a * 255.0))

    return bytes(buf)


def write_png(path: str, size: int, rgba: bytes) -> None:
    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    stride = size * 4
    raw = bytearray()
    for y in range(size):
        raw.append(0)  # Filter type: None
        raw.extend(rgba[y * stride : (y + 1) * stride])

    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )
    with open(path, "wb") as f:
        f.write(png)


def main() -> None:
    out_dir = sys.argv[1] if len(sys.argv) > 1 else "AppIcon.iconset"
    os.makedirs(out_dir, exist_ok=True)

    targets = [
        ("icon_16x16.png", 16),
        ("icon_16x16@2x.png", 32),
        ("icon_32x32.png", 32),
        ("icon_32x32@2x.png", 64),
        ("icon_128x128.png", 128),
        ("icon_128x128@2x.png", 256),
        ("icon_256x256.png", 256),
        ("icon_256x256@2x.png", 512),
        ("icon_512x512.png", 512),
        ("icon_512x512@2x.png", 1024),
    ]

    cache: dict[int, bytes] = {}
    for filename, sz in targets:
        if sz not in cache:
            cache[sz] = render_rgba(sz)
        write_png(os.path.join(out_dir, filename), sz, cache[sz])


if __name__ == "__main__":
    main()
