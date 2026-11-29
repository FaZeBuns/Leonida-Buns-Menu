"""Turn a raw RGBA dump from the panel tests into a PNG for inspection."""

import os
import struct
import sys
import tempfile
import zlib

TMP = tempfile.gettempdir()


def read(name):
    size_path = os.path.join(TMP, name + ".size")
    raw_path = os.path.join(TMP, name + ".rgba")
    with open(size_path) as f:
        w, h = (int(v) for v in f.read().split())
    with open(raw_path, "rb") as f:
        px = f.read()
    assert len(px) == w * h * 4, (len(px), w, h)
    return w, h, px


def png(w, h, px, path):
    rows = b"".join(
        b"\x00" + px[y * w * 4:(y + 1) * w * 4] for y in range(h)
    )

    def chunk(tag, data):
        body = tag + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    out = b"\x89PNG\r\n\x1a\n"
    out += chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
    out += chunk(b"IDAT", zlib.compress(rows, 9))
    out += chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(out)
    print(f"{path}: {w}x{h}, {len(out)} bytes")


for name in sys.argv[1:] or ["modpanel"]:
    w, h, px = read(name)
    png(w, h, px, os.path.join(os.path.dirname(os.path.abspath(__file__)), name + "_preview.png"))
