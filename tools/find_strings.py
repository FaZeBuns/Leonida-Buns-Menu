"""Find strings in the title image and print their image-relative addresses.

Usage: python tools/find_strings.py <image.dll> [pattern]

The crash reports and the reverse-engineering notes both use image RVAs, so the
file offset of every hit is converted through the PE section table.
"""

import re
import struct
import sys


def sections(data):
    lfanew = struct.unpack_from("<I", data, 0x3C)[0]
    coff = lfanew + 4
    count = struct.unpack_from("<H", data, coff + 2)[0]
    optional = struct.unpack_from("<H", data, coff + 16)[0]
    table = coff + 20 + optional
    found = []
    for index in range(count):
        at = table + index * 40
        name = data[at : at + 8].rstrip(b"\0").decode(errors="replace")
        virtual_size, virtual_at, raw_size, raw_at = struct.unpack_from("<IIII", data, at + 8)
        found.append((name, virtual_at, max(virtual_size, raw_size), raw_at))
    return found


def rva_of(offset, table):
    for _name, virtual_at, size, raw_at in table:
        if raw_at <= offset < raw_at + size:
            return virtual_at + (offset - raw_at)
    return None


def main():
    path = sys.argv[1]
    pattern = sys.argv[2] if len(sys.argv) > 2 else r"money|cash|bank|wallet"
    data = open(path, "rb").read()
    table = sections(data)
    wanted = re.compile(pattern.encode(), re.IGNORECASE)
    seen = 0
    for match in re.finditer(rb"[\x20-\x7e]{4,}", data):
        text = match.group()
        if not wanted.search(text):
            continue
        rva = rva_of(match.start(), table)
        if rva is None:
            continue
        print(f"{rva:#x}  {text.decode(errors='replace')[:120]}")
        seen += 1
        if seen >= 80:
            break
    print(f"-- {seen} hit(s)")


if __name__ == "__main__":
    main()
