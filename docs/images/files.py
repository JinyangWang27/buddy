"""Writes PNG, animated PNG and GIF, with nothing but the standard library."""

import struct
import zlib
from collections import Counter
from pathlib import Path

Color = tuple[int, int, int]
Pixels = list[list[Color | None]]


def _chunk(kind: bytes, data: bytes) -> bytes:
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))


def _head(width: int, height: int, color_type: int) -> bytes:
    return b"\x89PNG\r\n\x1a\n" + _chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, color_type, 0, 0, 0))


def _packed(rows: list[bytes]) -> bytes:
    """Rows that are the same as the one above cost nothing. That is most of them, because each pixel is enlarged."""
    data = bytearray()
    before = None
    for row in rows:
        data += b"\2" + bytes(len(row)) if row == before else b"\0" + row
        before = row
    return zlib.compress(bytes(data), 9)


def _rows(picture: Pixels, scale: int, transparent: bool) -> list[bytes]:
    """The bytes of each row. Rows that are one object in `picture` are one here too."""
    rows: list[bytes] = []
    for i, line in enumerate(picture):
        if i and line is picture[i - 1]:
            rows += rows[-1:] * scale
            continue
        if transparent:
            row = b"".join(bytes((*c, 255) if c else (0, 0, 0, 0)) * scale for c in line)
        else:
            row = b"".join(bytes(c or (0, 0, 0)) * scale for c in line)
        rows += [row] * scale
    return rows


def write_png(path: Path, picture: Pixels, scale: int) -> None:
    """Pixels that are `None` are transparent."""
    rows = _rows(picture, scale, True)
    data = _head(len(rows[0]) // 4, len(rows), 6) + _chunk(b"IDAT", _packed(rows)) + _chunk(b"IEND", b"")
    path.write_bytes(data)


def _box(frame: Pixels, before: Pixels) -> tuple[int, int, int, int]:
    """The part that has changed, as left, top, right and bottom."""
    pairs = list(zip(frame, before, strict=True))
    changed = [y for y, (new, old) in enumerate(pairs) if new != old]
    if not changed:
        return 0, 0, 1, 1
    different = {id(new): (new, old) for new, old in (pairs[y] for y in changed)}.values()
    columns = range(len(frame[0]))
    left = next(x for x in columns if any(new[x] != old[x] for new, old in different))
    right = next(x for x in reversed(columns) if any(new[x] != old[x] for new, old in different))
    return left, changed[0], right + 1, changed[-1] + 1


def write_apng(path: Path, frames: list[Pixels], delays: list[int], scale: int) -> None:
    """Delays are in milliseconds. It repeats forever."""
    width, height = len(frames[0][0]), len(frames[0])
    data = _head(width * scale, height * scale, 2) + _chunk(b"acTL", struct.pack(">II", len(frames), 0))
    number = 0
    for i, frame in enumerate(frames):
        left, top, right, bottom = _box(frame, frames[i - 1]) if i else (0, 0, width, height)
        place = [n * scale for n in (right - left, bottom - top, left, top)]
        data += _chunk(b"fcTL", struct.pack(">IIIIIHHBB", number, *place, delays[i], 1000, 0, 0))
        number += 1
        area = [row[left * scale * 3 : right * scale * 3] for row in _rows(frame[top:bottom], scale, False)]
        if i == 0:
            data += _chunk(b"IDAT", _packed(area))
        else:
            data += _chunk(b"fdAT", struct.pack(">I", number) + _packed(area))
            number += 1
    path.write_bytes(data + _chunk(b"IEND", b""))


def _palette(colors: Counter[Color], room: int) -> dict[Color, Color]:
    """At most `room` colors that stand for all of them: the boxes that spread most are split at their middle."""
    boxes = [list(colors)]
    while len(boxes) < room:

        def spread(box: list[Color]) -> tuple[int, int]:
            return max((max(c[k] for c in box) - min(c[k] for c in box), k) for k in range(3))

        # A box counts more if more of the picture is in it, but a small thing keeps its colors too.
        worst = max(boxes, key=lambda box: spread(box)[0] * sum(colors[c] for c in box) ** 0.25)
        reach, channel = spread(worst)
        if reach == 0:
            break
        boxes.remove(worst)
        worst.sort(key=lambda c: (c[channel], c))
        middle = (worst[0][channel] + worst[-1][channel]) / 2
        cut = next(i for i, c in enumerate(worst) if c[channel] > middle)
        boxes += [worst[:cut], worst[cut:]]
    stands_for = {}
    for box in boxes:
        count = sum(colors[c] for c in box)
        mean = tuple(round(sum(c[k] * colors[c] for c in box) / count) for k in range(3))
        stands_for |= dict.fromkeys(box, (mean[0], mean[1], mean[2]))
    return stands_for


def _lzw(indexes: bytes) -> bytes:
    """The compression of GIF, for 8 bits a pixel."""
    clear, end = 256, 257
    packed = bytearray()
    bits = held = 0
    size = 9
    codes = {bytes([i]): i for i in range(256)}
    following = 258

    def put(code: int) -> None:
        nonlocal bits, held
        held |= code << bits
        bits += size
        while bits >= 8:
            packed.append(held & 255)
            held >>= 8
            bits -= 8

    put(clear)
    run = b""
    for i in range(len(indexes)):
        longer = run + indexes[i : i + 1]
        if longer in codes:
            run = longer
            continue
        put(codes[run])
        if following < 4096:
            codes[longer] = following
            following += 1
            if following > 1 << size and size < 12:
                size += 1
        else:
            put(clear)
            codes = {bytes([i]): i for i in range(256)}
            following, size = 258, 9
        run = indexes[i : i + 1]
    put(codes[run])
    put(end)
    if bits:
        packed.append(held & 255)
    return bytes(packed)


def write_gif(path: Path, scenes: list[list[Pixels]], delays: list[int], scale: int) -> None:
    """Each scene is a run of frames that share a palette. Delays are in milliseconds. It repeats forever."""
    width, height = len(scenes[0][0][0]), len(scenes[0][0])
    data = bytearray()
    waits = iter(delays)
    before: Pixels = [[None] * width for _ in range(height)]
    for number, scene in enumerate(scenes):
        counts = Counter(c for frame in scene for line in frame for c in line if c)
        stands_for = _palette(counts, 255)
        table = sorted(set(stands_for.values()))
        places = {c: i for i, c in enumerate(table)}
        colors = b"".join(map(bytes, table)).ljust(768, b"\0")
        if number == 0:
            data += b"GIF89a" + struct.pack("<HHBBB", width * scale, height * scale, 0xF7, 0, 0) + colors
            data += b"\x21\xff\x0bNETSCAPE2.0\x03\x01" + struct.pack("<H", 0) + b"\0"
        for frame in scene:
            shown: Pixels = []
            for y, line in enumerate(frame):
                is_repeated = y > 0 and line is frame[y - 1]
                shown.append(shown[-1] if is_repeated else [stands_for[c] if c else None for c in line])
            left, top, right, bottom = _box(shown, before)
            area = bytearray()
            for new, old in zip(shown[top:bottom], before[top:bottom], strict=True):
                pairs = zip(new[left:right], old[left:right], strict=True)
                # 255 lets the frame before show through.
                line = b"".join(bytes([255 if a == b or a is None else places[a]]) * scale for a, b in pairs)
                area += line * scale
            data += b"\x21\xf9\x04" + struct.pack("<BHBB", 0b101, round(next(waits) / 10), 255, 0)
            place = [n * scale for n in (left, top, right - left, bottom - top)]
            data += b"\x2c" + struct.pack("<HHHHB", *place, 0x87 if number else 0)
            data += (colors if number else b"") + b"\x08"
            packed = _lzw(bytes(area))
            for i in range(0, len(packed), 255):
                part = packed[i : i + 255]
                data += bytes([len(part)]) + part
            data += b"\0"
            before = shown
    path.write_bytes(bytes(data) + b"\x3b")
