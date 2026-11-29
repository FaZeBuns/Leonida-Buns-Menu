"""Read-only scan of a running victory.exe for money state.

    python tools/live_money.py <pid> [start end]

Looks in the movie heap window for the live cash/bank pair (594 next to 2480)
and for the cached HUD strings "$594" and "$2,480". For each string it also
looks for 8-byte pointers to it and dumps the 96 bytes around the pointer, which
is where the text object that owns the string lives.
"""

import ctypes
import ctypes.wintypes as w
import struct
import sys

PROCESS_QUERY_INFORMATION = 0x0400
PROCESS_VM_READ = 0x0010
MEM_COMMIT = 0x1000

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.OpenProcess.restype = w.HANDLE
k32.OpenProcess.argtypes = [w.DWORD, w.BOOL, w.DWORD]
k32.CloseHandle.argtypes = [w.HANDLE]
k32.ReadProcessMemory.restype = w.BOOL
k32.ReadProcessMemory.argtypes = [
    w.HANDLE, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t,
    ctypes.POINTER(ctypes.c_size_t),
]
k32.VirtualQueryEx.restype = ctypes.c_size_t
k32.VirtualQueryEx.argtypes = [w.HANDLE, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t]


class MBI(ctypes.Structure):
    _fields_ = [
        ("BaseAddress", ctypes.c_void_p),
        ("AllocationBase", ctypes.c_void_p),
        ("AllocationProtect", w.DWORD),
        ("PartitionId", w.WORD),
        ("RegionSize", ctypes.c_size_t),
        ("State", w.DWORD),
        ("Protect", w.DWORD),
        ("Type", w.DWORD),
    ]


def regions(handle, start, end):
    at = start
    mbi = MBI()
    while at < end:
        got = k32.VirtualQueryEx(handle, ctypes.c_void_p(at), ctypes.byref(mbi), ctypes.sizeof(mbi))
        if not got:
            break
        base = mbi.BaseAddress or 0
        size = mbi.RegionSize
        if size == 0:
            break
        yield base, size, mbi.State, mbi.Protect, mbi.Type
        at = base + size


def read(handle, at, size):
    buf = ctypes.create_string_buffer(size)
    got = ctypes.c_size_t()
    ok = k32.ReadProcessMemory(handle, ctypes.c_void_p(at), buf, size, ctypes.byref(got))
    if not ok:
        return None
    return buf.raw[: got.value]


def main():
    pid = int(sys.argv[1])
    start = int(sys.argv[2], 0) if len(sys.argv) > 2 else 0x900000000
    end = int(sys.argv[3], 0) if len(sys.argv) > 3 else 0xA00000000
    handle = k32.OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, False, pid)
    if not handle:
        raise SystemExit(f"OpenProcess failed: {ctypes.get_last_error()}")
    print(f"pid {pid}, window {start:#x}..{end:#x}")
    strings = [b"$594\x00", b"$2,480\x00"]
    hits = {needle: [] for needle in strings}
    pairs = []
    scanned = 0
    chunk = 0x400000
    for base, size, state, protect, kind in regions(handle, start, end):
        if state != MEM_COMMIT or size == 0:
            continue
        at = base
        while at < base + size:
            want = min(chunk, base + size - at)
            data = read(handle, at, want)
            if data:
                scanned += len(data)
                for needle in strings:
                    pos = data.find(needle)
                    while pos != -1:
                        hits[needle].append(at + pos)
                        pos = data.find(needle, pos + 1)
                pos = data.find(struct.pack("<i", 594))
                while pos != -1 and len(pairs) < 80:
                    window = data[max(0, pos - 0x2000): pos + 0x2000]
                    bank = struct.pack("<i", 2480)
                    if bank in window:
                        pairs.append(at + pos)
                    pos = data.find(struct.pack("<i", 594), pos + 4)
            at += want
    print(f"scanned {scanned/1048576:.1f} MiB")
    print(f"cash/bank pairs: {len(pairs)}")
    for at in pairs[:40]:
        print(f"  pair cash at {at:#x}")
    for needle in strings:
        print(f"string {needle!r}: {len(hits[needle])} hit(s)")
        for at in hits[needle][:20]:
            around = read(handle, max(0, at - 32), 96) or b""
            text = "".join(chr(b) if 32 <= b < 127 else "." for b in around)
            print(f"  {at:#x}: {text}")
    # Pointers to the first few strings, then a dump around each holder.
    if "pointers" not in sys.argv:
        k32.CloseHandle(handle)
        return
    for needle in strings:
        for at in hits[needle][:4]:
            packed = struct.pack("<Q", at)
            holders = []
            for base, size, state, protect, kind in regions(handle, start, end):
                if state != MEM_COMMIT:
                    continue
                inner = base
                while inner < base + size and len(holders) < 6:
                    data = read(handle, inner, min(chunk, base + size - inner))
                    if data:
                        pos = data.find(packed)
                        while pos != -1 and len(holders) < 6:
                            holders.append(inner + pos)
                            pos = data.find(packed, pos + 8)
                    inner += min(chunk, base + size - inner)
            print(f"pointers to {at:#x}: {len(holders)}")
            for holder in holders:
                around = read(handle, max(0, holder - 48), 128) or b""
                ints = " ".join(f"{v:016x}" for v in struct.unpack_from("<16Q", around) if len(around) >= 128)
                print(f"  holder {holder:#x}: {ints}")
    k32.CloseHandle(handle)


if __name__ == "__main__":
    main()
