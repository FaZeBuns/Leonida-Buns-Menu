"""Find references to an image RVA and disassemble around them.

Usage: python tools/xrefs.py <image> 0x6780471 [--raw]

Looks for RIP-relative instructions that point straight at the address, and for
8-byte little-endian pointers to it (tables of string pointers). With --raw it
also searches for a 4-byte pointer (32-bit tables).
"""

import struct
import sys

import pefile
from capstone import CS_ARCH_X86, CS_MODE_64, Cs


def disassemble_at(data, table, base, rva, before=0x60, after=0x90):
    for name, virtual_at, size, raw_at in table:
        if virtual_at <= rva < virtual_at + size:
            start = raw_at + (rva - virtual_at) - before
            chunk = data[max(0, start) : start + before + after]
            va = base + rva - before
            md = Cs(CS_ARCH_X86, CS_MODE_64)
            md.detail = False
            for insn in md.disasm(chunk, va):
                print(f"  0x{insn.address:x}: {insn.mnemonic} {insn.op_str}")
            return
    print("  (rva not mapped in any section)")


def main():
    path = sys.argv[1]
    target_rva = int(sys.argv[2], 16)
    raw = "--raw" in sys.argv
    pe = pefile.PE(path, fast_load=True)
    base = pe.OPTIONAL_HEADER.ImageBase
    data = open(path, "rb").read()
    table = []
    for section in pe.sections:
        name = section.Name.rstrip(b"\0").decode(errors="replace")
        table.append(
            (
                name,
                section.VirtualAddress,
                max(section.Misc_VirtualSize, section.SizeOfRawData),
                section.PointerToRawData,
            )
        )
    target = base + target_rva
    print(f"image base 0x{base:x}, target 0x{target:x}")

    # Straight pointers anywhere in the file.
    for width, label in ((8, "u64"), (4, "u32")):
        if width == 4 and not raw:
            continue
        needle = struct.pack("<I" if width == 4 else "<Q", target)
        at = data.find(needle)
        found = 0
        while at != -1 and found < 12:
            for name, virtual_at, size, raw_at in table:
                if raw_at <= at < raw_at + size:
                    print(f"  {label} pointer at rva 0x{virtual_at + (at - raw_at):x} ({name})")
                    break
            found += 1
            at = data.find(needle, at + 1)

    # RIP-relative instructions aimed at the target.
    text = next(s for s in pe.sections if b".text" in s.Name)
    blob = text.get_data()
    va0 = base + text.VirtualAddress
    forms = [
        bytes([0x48, 0x8D, 0x0D]),
        bytes([0x48, 0x8D, 0x15]),
        bytes([0x48, 0x8D, 0x05]),
        bytes([0x48, 0x8D, 0x1D]),
        bytes([0x48, 0x8D, 0x35]),
        bytes([0x4C, 0x8D, 0x05]),
        bytes([0x4C, 0x8D, 0x0D]),
        bytes([0x4C, 0x8D, 0x15]),
        bytes([0x48, 0x8B, 0x0D]),
        bytes([0x48, 0x8B, 0x15]),
        bytes([0x48, 0x8B, 0x05]),
        bytes([0x4C, 0x8B, 0x05]),
        bytes([0x4C, 0x8B, 0x0D]),
    ]
    hits = []
    for form in forms:
        at = blob.find(form)
        while at != -1 and len(hits) < 20:
            disp = struct.unpack_from("<i", blob, at + 3)[0]
            if va0 + at + 7 + disp == target:
                hits.append(va0 + at)
            at = blob.find(form, at + 1)
    print(f"{len(hits)} rip-relative reference(s)")
    radius = 0x50
    for hit in hits[:6]:
        print(f"--- reference at 0x{hit:x} ---")
        for name, virtual_at, size, raw_at in table:
            if virtual_at <= hit - base < virtual_at + size:
                start = raw_at + (hit - base - virtual_at) - radius
                chunk = data[max(0, start) : start + radius * 2]
                md = Cs(CS_ARCH_X86, CS_MODE_64)
                md.detail = False
                for insn in md.disasm(chunk, hit - radius):
                    print(f"  0x{insn.address:x}: {insn.mnemonic} {insn.op_str}")
                break


if __name__ == "__main__":
    main()
