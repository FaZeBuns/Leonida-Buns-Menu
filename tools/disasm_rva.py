"""Disassemble around an image-relative address.

Usage: python tools/disasm_rva.py <image.dll> 0x4bb21e9 [before] [after]

The crash reports name offsets inside `victory-image-*.dll`; this reads the PE
section table to turn one into a file offset and prints the instructions around
it, with the faulting one marked.
"""

import struct
import sys

from capstone import CS_ARCH_X86, CS_MODE_64, Cs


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
        virtual_size, virtual_at, raw_size, raw_at = struct.unpack_from(
            "<IIII", data, at + 8
        )
        found.append((name, virtual_at, max(virtual_size, raw_size), raw_at))
    return found


def main():
    path = sys.argv[1]
    target = int(sys.argv[2], 16)
    before = int(sys.argv[3], 16) if len(sys.argv) > 3 else 0x40
    after = int(sys.argv[4], 16) if len(sys.argv) > 4 else 0xC0
    data = open(path, "rb").read()
    start = max(0, target - before)
    offset = None
    for name, virtual_at, size, raw_at in sections(data):
        if virtual_at <= start < virtual_at + size:
            offset = raw_at + (start - virtual_at)
            print(f"section {name}: rva {virtual_at:#x} size {size:#x} at {raw_at:#x}")
            break
    if offset is None:
        print("rva is not inside any section")
        return
    code = data[offset : offset + before + after]
    machine = Cs(CS_ARCH_X86, CS_MODE_64)
    for insn in machine.disasm(code, start):
        mark = ">>" if insn.address == target else "  "
        print(f"{mark} {insn.address:08x}: {insn.mnemonic:8s} {insn.op_str}")


if __name__ == "__main__":
    main()
