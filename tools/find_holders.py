"""Find 8-byte pointers to a set of live string addresses.

    python tools/find_holders.py <pid> 0x9a977e0ec 0x9a9c952cc

One pass over every committed region of the target process. For each pointer
found it prints the holder address and 128 bytes around it, so the object that
owns the HUD text can be read off the data.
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
        yield base, size, mbi.State
        at = base + size


def read(handle, at, size):
    buf = ctypes.create_string_buffer(size)
    got = ctypes.c_size_t()
    ok = k32.ReadProcessMemory(handle, ctypes.c_void_p(at), buf, size, ctypes.byref(got))
    return buf.raw[: got.value] if ok else None


def main():
    pid = int(sys.argv[1])
    start = int(sys.argv[2], 0)
    end = int(sys.argv[3], 0)
    strings = [int(a, 0) for a in sys.argv[4:]]
    wanted = {struct.pack("<Q", at): at for at in strings}
    print(f"pid {pid}: {len(strings)} string(s)")
    handle = k32.OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, False, pid)
    if not handle:
        raise SystemExit(f"OpenProcess failed: {ctypes.get_last_error()}")
    chunk = 0x400000
    holders = []
    scanned = 0
    for base, size, state in regions(handle, start, end):
        if state != MEM_COMMIT or size == 0:
            continue
        at = base
        while at < base + size:
            want = min(chunk, base + size - at)
            data = read(handle, at, want)
            if data:
                scanned += len(data)
                for needle, target in wanted.items():
                    pos = data.find(needle)
                    while pos != -1:
                        holders.append((at + pos, target))
                        pos = data.find(needle, pos + 8)
            at += want
    print(f"scanned {scanned/1073741824:.1f} GiB, {len(holders)} holder(s)")
    for holder, target in holders[:60]:
        around = read(handle, max(0, holder - 64), 192) or b""
        qwords = []
        for i in range(0, len(around) - 7, 8):
            value = struct.unpack_from("<Q", around, i)[0]
            qwords.append(f"{value:016x}")
        where = holder - 64
        print(f"holder {holder:#x} -> {target:#x}; qwords from {where:#x}:")
        print("  " + " ".join(qwords))
    k32.CloseHandle(handle)


if __name__ == "__main__":
    main()
