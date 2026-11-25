#!/usr/bin/env python3
"""Deterministic pure-stdlib rasterizer for the OpenCan application icon.

Matches the geometry and colours in docs/art/opencan-icon.svg and
crates/w2-ui/src/native/icon.rs so installers and bundles embed icons
generated at packaging time without checking binary images into git.
"""

import functools
import math
import pathlib
import stat
import struct
import zlib

REPO = pathlib.Path(__file__).resolve().parents[2]
SVG_PATH = "docs/art/opencan-icon.svg"

ART = 512.0
HALF = 256.0
CORNER = 112.0
INNER = HALF - CORNER
HALO_RADIUS = 200.0
OUTLINE_RADIUS = 56.0
BODY_RADIUS = 42.0
EYE_X = 436.0
EYE_Y = 200.0
EYE_RADIUS = 11.0

STRIPE_PERIOD = 64.0
STRIPE_WIDTH = 20.0
STRIPE_HALF = STRIPE_WIDTH * 0.5
STRIPE_ANGLE = math.radians(18.0)
STRIPE_COS = math.cos(STRIPE_ANGLE)
STRIPE_SIN = math.sin(STRIPE_ANGLE)

BACKGROUND = (108.0, 92.0, 231.0)     # #6c5ce7
HALO = (127.0, 112.0, 240.0)          # #7f70f0
OUTLINE = (29.0, 20.0, 70.0)          # #1d1446
STRIPE_LIGHT = (255.0, 126.0, 182.0)  # #ff7eb6
STRIPE_DARK = (255.0, 95.0, 162.0)    # #ff5fa2

# The worm's centre line: the SVG path's three cubic Beziers, with smooth (S)
# control points reflected.
SPINE_CURVES = (
    ((96.0, 330.0), (140.0, 200.0), (210.0, 200.0), (236.0, 300.0)),
    ((236.0, 300.0), (262.0, 400.0), (330.0, 410.0), (372.0, 290.0)),
    ((372.0, 290.0), (414.0, 170.0), (420.0, 170.0), (440.0, 196.0)),
)

ICO_SIZES = (16, 32, 48, 256)
ICNS_BLOCKS = ((b"ic07", 128), (b"ic08", 256))


def _build_spine_segments(steps=20):
    points = [SPINE_CURVES[0][0]]
    for p0, p1, p2, p3 in SPINE_CURVES:
        for step in range(1, steps + 1):
            t = step / steps
            u = 1.0 - t
            w0 = u * u * u
            w1 = 3.0 * u * u * t
            w2 = 3.0 * u * t * t
            w3 = t * t * t
            points.append((
                w0 * p0[0] + w1 * p1[0] + w2 * p2[0] + w3 * p3[0],
                w0 * p0[1] + w1 * p1[1] + w2 * p2[1] + w3 * p3[1],
            ))
    segments = []
    for (ax, ay), (bx, by) in zip(points, points[1:]):
        dx = bx - ax
        dy = by - ay
        segments.append((ax, ay, dx, dy, 1.0 / (dx * dx + dy * dy)))
    return tuple(segments)


def _build_segment_grid(segments):
    buckets = [[] for _ in range(256)]
    margin = OUTLINE_RADIUS + 32.0
    for seg in segments:
        ax, ay, dx, dy, _ = seg
        bx = ax + dx
        by = ay + dy
        x0 = max(0, int((min(ax, bx) - margin) // 32.0))
        x1 = min(15, int((max(ax, bx) + margin) // 32.0))
        y0 = max(0, int((min(ay, by) - margin) // 32.0))
        y1 = min(15, int((max(ay, by) + margin) // 32.0))
        for gy in range(y0, y1 + 1):
            base = gy * 16
            for gx in range(x0, x1 + 1):
                buckets[base + gx].append(seg)
    return tuple(tuple(bucket) for bucket in buckets)


_SEGMENTS = _build_spine_segments()
_SEGMENT_GRID = _build_segment_grid(_SEGMENTS)


@functools.lru_cache(maxsize=None)
def _rasterize_rgba(size: int) -> bytes:
    if not isinstance(size, int) or isinstance(size, bool) or size <= 0 or size > 1024:
        raise ValueError(f"Unsupported icon size: {size!r}")
    px = ART / size
    inv_px = size / ART
    coords = tuple((index + 0.5) * px for index in range(size))
    use_grid = size >= 8
    max_out_d2 = (OUTLINE_RADIUS + 0.5 * px) ** 2
    max_eye_d2 = (EYE_RADIUS + 0.5 * px) ** 2
    half_period = STRIPE_PERIOD * 0.5
    bg_r, bg_g, bg_b = BACKGROUND
    halo_r, halo_g, halo_b = HALO
    out_r, out_g, out_b = OUTLINE
    light_r, light_g, light_b = STRIPE_LIGHT
    dark_r, dark_g, dark_b = STRIPE_DARK
    grid = _SEGMENT_GRID
    all_segs = _SEGMENTS
    hypot = math.hypot
    sqrt = math.sqrt

    rgba = bytearray(size * size * 4)
    offset = 0
    for y in coords:
        ay = abs(y - HALF)
        rdy = ay - INNER
        gy16 = (int(y) >> 5) * 16
        ey = y - EYE_Y
        ey2 = ey * ey
        hy = y - HALF
        for x in coords:
            ax = abs(x - HALF)
            rdx = ax - INNER
            if rdx > 0.0 and rdy > 0.0:
                tile_d = hypot(rdx, rdy) - CORNER
            else:
                tile_d = (ax if ax > ay else ay) - HALF
            tile_cov = 0.5 - tile_d * inv_px
            if tile_cov <= 0.0:
                offset += 4
                continue
            alpha = 255 if tile_cov >= 1.0 else round(tile_cov * 255.0)

            halo_cov = 0.5 - (hypot(x - HALF, hy) - HALO_RADIUS) * inv_px
            if halo_cov <= 0.0:
                r, g, b = bg_r, bg_g, bg_b
            elif halo_cov >= 1.0:
                r, g, b = halo_r, halo_g, halo_b
            else:
                inv = 1.0 - halo_cov
                r = bg_r * inv + halo_r * halo_cov
                g = bg_g * inv + halo_g * halo_cov
                b = bg_b * inv + halo_b * halo_cov

            segs = grid[gy16 + (int(x) >> 5)] if use_grid else all_segs
            if segs:
                min_d2 = 1e18
                for sax, say, sdx, sdy, sinv in segs:
                    ox = x - sax
                    oy = y - say
                    t = (ox * sdx + oy * sdy) * sinv
                    if t <= 0.0:
                        d2 = ox * ox + oy * oy
                    elif t >= 1.0:
                        dx = ox - sdx
                        dy = oy - sdy
                        d2 = dx * dx + dy * dy
                    else:
                        dx = ox - t * sdx
                        dy = oy - t * sdy
                        d2 = dx * dx + dy * dy
                    if d2 < min_d2:
                        min_d2 = d2
                if min_d2 < max_out_d2:
                    worm_d = sqrt(min_d2)
                    out_cov = 0.5 - (worm_d - OUTLINE_RADIUS) * inv_px
                    if out_cov > 0.0:
                        if out_cov >= 1.0:
                            r, g, b = out_r, out_g, out_b
                        else:
                            inv = 1.0 - out_cov
                            r = r * inv + out_r * out_cov
                            g = g * inv + out_g * out_cov
                            b = b * inv + out_b * out_cov
                        body_cov = 0.5 - (worm_d - BODY_RADIUS) * inv_px
                        if body_cov > 0.0:
                            col = (x * STRIPE_COS - y * STRIPE_SIN) % STRIPE_PERIOD
                            wrapped = (col - STRIPE_HALF + half_period) % STRIPE_PERIOD - half_period
                            dark_cov = 0.5 - (abs(wrapped) - STRIPE_HALF) * inv_px
                            if dark_cov <= 0.0:
                                sr, sg, sb = light_r, light_g, light_b
                            elif dark_cov >= 1.0:
                                sr, sg, sb = dark_r, dark_g, dark_b
                            else:
                                dinv = 1.0 - dark_cov
                                sr = light_r * dinv + dark_r * dark_cov
                                sg = light_g * dinv + dark_g * dark_cov
                                sb = light_b * dinv + dark_b * dark_cov
                            if body_cov >= 1.0:
                                r, g, b = sr, sg, sb
                            else:
                                binv = 1.0 - body_cov
                                r = r * binv + sr * body_cov
                                g = g * binv + sg * body_cov
                                b = b * binv + sb * body_cov

            ex = x - EYE_X
            ed2 = ex * ex + ey2
            if ed2 < max_eye_d2:
                eye_cov = 0.5 - (sqrt(ed2) - EYE_RADIUS) * inv_px
                if eye_cov >= 1.0:
                    r, g, b = out_r, out_g, out_b
                elif eye_cov > 0.0:
                    einv = 1.0 - eye_cov
                    r = r * einv + out_r * eye_cov
                    g = g * einv + out_g * eye_cov
                    b = b * einv + out_b * eye_cov

            rgba[offset] = round(r)
            rgba[offset + 1] = round(g)
            rgba[offset + 2] = round(b)
            rgba[offset + 3] = alpha
            offset += 4
    return bytes(rgba)


def _png_chunk(tag: bytes, data: bytes) -> bytes:
    return (
        struct.pack(">I", len(data))
        + tag
        + data
        + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    )


@functools.lru_cache(maxsize=None)
def png_bytes(size: int) -> bytes:
    """Return a deterministic RGBA PNG of the OpenCan icon at `size` x `size`."""
    rgba = _rasterize_rgba(size)
    stride = size * 4
    scanlines = bytearray((stride + 1) * size)
    for row in range(size):
        dst = row * (stride + 1)
        src = row * stride
        scanlines[dst] = 0
        scanlines[dst + 1:dst + 1 + stride] = rgba[src:src + stride]
    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    idat = zlib.compress(bytes(scanlines), level=9)
    return (
        b"\x89PNG\r\n\x1a\n"
        + _png_chunk(b"IHDR", ihdr)
        + _png_chunk(b"IDAT", idat)
        + _png_chunk(b"IEND", b"")
    )


def _ico_dib_frame(size: int) -> bytes:
    rgba = _rasterize_rgba(size)
    stride = size * 4
    xor_mask = bytearray(size * stride)
    and_stride = ((size + 31) // 32) * 4
    and_mask = bytearray(size * and_stride)
    for y in range(size):
        src_row = (size - 1 - y) * stride
        dst_row = y * stride
        mask_row = y * and_stride
        for x in range(size):
            si = src_row + x * 4
            di = dst_row + x * 4
            alpha = rgba[si + 3]
            xor_mask[di] = rgba[si + 2]
            xor_mask[di + 1] = rgba[si + 1]
            xor_mask[di + 2] = rgba[si]
            xor_mask[di + 3] = alpha
            if alpha == 0:
                and_mask[mask_row + (x >> 3)] |= 0x80 >> (x & 7)
    header = struct.pack(
        "<IiiHHIIiiII",
        40,
        size,
        size * 2,
        1,
        32,
        0,
        len(xor_mask) + len(and_mask),
        0,
        0,
        0,
        0,
    )
    return header + bytes(xor_mask) + bytes(and_mask)


@functools.lru_cache(maxsize=None)
def ico_bytes() -> bytes:
    """Return a deterministic multi-size Windows ICO (16, 32, 48 DIB + 256 PNG)."""
    frames = [
        (size, png_bytes(size) if size >= 256 else _ico_dib_frame(size))
        for size in ICO_SIZES
    ]
    header = struct.pack("<HHH", 0, 1, len(frames))
    offset = 6 + 16 * len(frames)
    directory = bytearray()
    payload = bytearray()
    for size, data in frames:
        dim = 0 if size >= 256 else size
        directory.extend(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset))
        payload.extend(data)
        offset += len(data)
    return header + bytes(directory) + bytes(payload)


@functools.lru_cache(maxsize=None)
def icns_bytes() -> bytes:
    """Return a deterministic macOS ICNS container (128x128 ic07 and 256x256 ic08 PNGs)."""
    chunks = []
    for ostype, size in ICNS_BLOCKS:
        png = png_bytes(size)
        chunks.append(ostype + struct.pack(">I", 8 + len(png)) + png)
    body = b"".join(chunks)
    return b"icns" + struct.pack(">I", 8 + len(body)) + body


def svg_bytes(root=REPO) -> bytes:
    """Read the owned OpenCan SVG icon from `root`."""
    path = pathlib.Path(root) / SVG_PATH
    metadata = path.lstat()
    if not stat.S_ISREG(metadata.st_mode):
        raise ValueError(f"Icon SVG must be a regular file: {path}")
    data = path.read_bytes()
    if not data.lstrip().startswith(b"<svg"):
        raise ValueError(f"Icon SVG must start with <svg: {path}")
    return data
