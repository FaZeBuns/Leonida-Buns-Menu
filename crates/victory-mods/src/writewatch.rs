//! Who writes the health field, and from where.
//!
//! Writing the field does not hold: the title recomputes it and clamps whatever
//! is there back to its own value. So the store itself has to be found. A guard
//! page does not work here — the page holding the field is read by the engine
//! every frame, so the guard faults thousands of times a second and stalls the
//! title (measured: the run froze and had to be killed). A hardware data
//! breakpoint is the right tool: DR0–DR3 trap only on a write to the exact
//! address, cost nothing otherwise, and there are four of them, so every
//! candidate field can be watched at once.
//!
//! A data breakpoint reports one instruction *after* the store, so the resume
//! point, the return address on the stack and the routine the caller entered
//! (decoded from the `call rel32` five bytes before that return address) are
//! what gets recorded, together with the bytes leading up to the resume point so
//! the store is visible in the log.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, CONTEXT, EXCEPTION_POINTERS, GetThreadContext, SetThreadContext,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32, Module32First, Module32Next, TH32CS_SNAPMODULE,
    TH32CS_SNAPMODULE32, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThreadId, OpenThread, ResumeThread, SuspendThread,
    THREAD_GET_CONTEXT, THREAD_SET_CONTEXT, THREAD_SUSPEND_RESUME,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible,
};

const STATUS_SINGLE_STEP: u32 = 0x8000_0004;
const CONTEXT_DEBUG_REGISTERS: u32 = 0x0010_0010;
const SLOTS: usize = 4;
/// How many accesses to record before the watch closes.
const HITS: usize = 16;
/// How long the watch runs.
const WINDOW: Duration = Duration::from_secs(20);
/// How often to hand the registers to threads that started after the arm.
const REFRESH: Duration = Duration::from_millis(250);

static ADDRS: [AtomicUsize; SLOTS] = [
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
];
static SEEN: AtomicUsize = AtomicUsize::new(0);
/// Traps that were the pin coming back, not the title's own number.
static SKIPPED: AtomicUsize = AtomicUsize::new(0);
static DONE: AtomicBool = AtomicBool::new(false);
/// What the watched field is supposed to be, so a hit can be compared against
/// the value the fall test measured instead of being taken on trust.
static LABEL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
/// Held writers stand down while the watch is armed: their stores would be
/// logged as the title's.
static PAUSED: AtomicBool = AtomicBool::new(false);
/// Read/write instead of write-only. A wallet the HUD draws from is read every
/// frame, and the reads name the routine that builds the displayed amount.
static READ: AtomicBool = AtomicBool::new(false);
/// Read hits are logged once per distinct instruction, so a per-frame reader
/// does not fill the log with its own address.
const DISTINCT: usize = 8;
static RIP_LEDGER: [AtomicUsize; DISTINCT] = [
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
];
static DISTINCT_SEEN: AtomicUsize = AtomicUsize::new(0);

/// Whether the holders should stand down right now.
pub fn paused() -> bool {
    PAUSED.load(Ordering::Relaxed)
}

/// `GetThreadContext` wants a 16-byte aligned context.
#[repr(align(16))]
struct Aligned(CONTEXT);

fn dr7() -> u64 {
    let mut value = 0u64;
    let rw = if READ.load(Ordering::SeqCst) { 0b11 } else { 0b01 };
    for slot in 0..SLOTS {
        if ADDRS[slot].load(Ordering::SeqCst) == 0 {
            continue;
        }
        value |= 1 << slot; // L: local enable
        value |= rw << (16 + slot * 4); // RW: writes only, or reads and writes
        value |= 0b11 << (18 + slot * 4); // LEN: four bytes
    }
    value
}

/// The module an address belongs to, and how far into it. A hit outside the
/// title's own image is only hookable once it can be named this way.
fn module_of(addr: usize) -> Option<(String, usize)> {
    // SAFETY: a snapshot handle, closed below, and entries read from it.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(
            TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32,
            GetCurrentProcessId(),
        );
        if snapshot.is_null() {
            return None;
        }
        let mut entry: MODULEENTRY32 = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<MODULEENTRY32>() as u32;
        let mut found = None;
        let mut more = Module32First(snapshot, &mut entry) != 0;
        while more {
            let start = entry.modBaseAddr as usize;
            let size = entry.modBaseSize as usize;
            if addr >= start && addr < start + size {
                let name: String = entry
                    .szModule
                    .iter()
                    .take_while(|c| **c != 0)
                    .map(|c| *c as u8 as char)
                    .collect();
                found = Some((name, addr - start));
                break;
            }
            more = Module32Next(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        found
    }
}

fn named(addr: usize) -> String {
    match module_of(addr) {
        Some((module, offset)) => format!("{module}+0x{offset:x}"),
        None => format!("0x{addr:x}"),
    }
}

fn apply_thread(tid: u32) -> bool {
    // SAFETY: every handle is closed on each path below.
    unsafe {
        let handle = OpenThread(
            THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_SET_CONTEXT,
            0,
            tid,
        );
        if handle.is_null() {
            return false;
        }
        if SuspendThread(handle) == u32::MAX {
            CloseHandle(handle);
            return false;
        }
        let mut context = Aligned(std::mem::zeroed());
        context.0.ContextFlags = CONTEXT_DEBUG_REGISTERS;
        let got = GetThreadContext(handle, &mut context.0) != 0;
        if got {
            context.0.ContextFlags = CONTEXT_DEBUG_REGISTERS;
            context.0.Dr0 = ADDRS[0].load(Ordering::SeqCst) as u64;
            context.0.Dr1 = ADDRS[1].load(Ordering::SeqCst) as u64;
            context.0.Dr2 = ADDRS[2].load(Ordering::SeqCst) as u64;
            context.0.Dr3 = ADDRS[3].load(Ordering::SeqCst) as u64;
            context.0.Dr7 = dr7();
            context.0.Dr6 = 0;
            SetThreadContext(handle, &context.0);
        }
        ResumeThread(handle);
        CloseHandle(handle);
        got
    }
}

fn clear_thread(tid: u32) {
    // SAFETY: same as above; the registers are simply zeroed.
    unsafe {
        let handle = OpenThread(
            THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_SET_CONTEXT,
            0,
            tid,
        );
        if handle.is_null() {
            return;
        }
        if SuspendThread(handle) == u32::MAX {
            CloseHandle(handle);
            return;
        }
        let mut context = Aligned(std::mem::zeroed());
        context.0.ContextFlags = CONTEXT_DEBUG_REGISTERS;
        if GetThreadContext(handle, &mut context.0) != 0 {
            context.0.ContextFlags = CONTEXT_DEBUG_REGISTERS;
            context.0.Dr0 = 0;
            context.0.Dr1 = 0;
            context.0.Dr2 = 0;
            context.0.Dr3 = 0;
            context.0.Dr7 = 0;
            context.0.Dr6 = 0;
            SetThreadContext(handle, &context.0);
        }
        ResumeThread(handle);
        CloseHandle(handle);
    }
}

/// Runs `visit` over every thread of this process.
fn threads(mut visit: impl FnMut(u32)) -> usize {
    // SAFETY: a snapshot handle, closed at the end, and entries read from it.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot.is_null() {
            return 0;
        }
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        let mut count = 0usize;
        let mut more = Thread32First(snapshot, &mut entry) != 0;
        while more {
            // Suspending the thread that is doing the arming is the one case
            // that can stop the arming itself, so it is always left alone.
            if entry.th32OwnerProcessID == GetCurrentProcessId()
                && entry.th32ThreadID != GetCurrentThreadId()
            {
                visit(entry.th32ThreadID);
                count += 1;
            }
            more = Thread32Next(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        count
    }
}

/// Finds the thread that owns this process's largest visible window: the one
/// the title rebuilds the HUD on.
fn window_thread() -> Option<u32> {
    struct Find {
        pid: u32,
        tid: u32,
        area: i64,
    }
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the Find this call passes to EnumWindows.
        let find = unsafe { &mut *(lparam as *mut Find) };
        let mut pid = 0u32;
        // SAFETY: both write only their own output for a window handle the
        // system just supplied.
        let tid = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid != find.pid || unsafe { IsWindowVisible(hwnd) } == 0 {
            return 1;
        }
        // SAFETY: a plain output structure for the call below.
        let mut rect: windows_sys::Win32::Foundation::RECT = unsafe { std::mem::zeroed() };
        // SAFETY: as above; the rectangle is ours.
        if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
            return 1;
        }
        let area = (rect.right - rect.left) as i64 * (rect.bottom - rect.top) as i64;
        if area > find.area {
            find.area = area;
            find.tid = tid;
        }
        1
    }
    let mut find = Find {
        // SAFETY: reads this process's id only.
        pid: unsafe { GetCurrentProcessId() },
        tid: 0,
        area: 0,
    };
    // SAFETY: the callback only touches the Find passed as lparam, and the
    // enumeration is synchronous.
    unsafe { EnumWindows(Some(visit), &mut find as *mut _ as LPARAM) };
    (find.tid != 0).then_some(find.tid)
}

/// Arms the watch on up to four fields and starts recording their writers.
pub fn arm(fields: &[usize], label: &str) -> String {
    arm_mode(fields, label, false, false)
}

/// Arms the watch on up to four fields and records the instructions that read
/// them, one log line per distinct instruction.
pub fn arm_read(fields: &[usize], label: &str) -> String {
    arm_mode(fields, label, true, false)
}

/// Arms a write watch on the window thread only: used for the cached HUD text,
/// which is built there and must not stall the rest of the engine.
pub fn arm_window(fields: &[usize], label: &str) -> String {
    arm_mode(fields, label, false, true)
}

fn arm_mode(fields: &[usize], label: &str, read: bool, window_only: bool) -> String {
    if DONE.load(Ordering::SeqCst) || SEEN.load(Ordering::SeqCst) > 0 {
        return format!("already watched ({} hit(s))", SEEN.load(Ordering::SeqCst));
    }
    READ.store(read, Ordering::SeqCst);
    let mut listed = Vec::new();
    for (slot, at) in fields.iter().take(SLOTS).enumerate() {
        ADDRS[slot].store(*at, Ordering::SeqCst);
        listed.push(format!("{at:#x}"));
    }
    if listed.is_empty() {
        return "nothing to watch".into();
    }
    let _ = LABEL.set(label.to_owned());
    PAUSED.store(true, Ordering::Relaxed);
    // SAFETY: a plain registration of a function with the signature the system
    // calls on an exception.
    unsafe { AddVectoredExceptionHandler(1, Some(handler)) };
    // A read watch normally needs only the thread that owns the window: that is
    // where the HUD is built, and arming every engine thread can stall the
    // title. VICTORY_MONEY_HWATCH_ALL widens it when the reader is elsewhere.
    let only = if window_only
        || (read && std::env::var_os("VICTORY_MONEY_HWATCH_ALL").is_none())
    {
        window_thread()
    } else {
        None
    };
    crate::scan::log(&format!(
        "watch: arming {} for {label}",
        only.map(|tid| format!("window thread {tid}"))
            .unwrap_or_else(|| "every thread".to_owned())
    ));
    let count = match only {
        Some(tid) => {
            apply_thread(tid);
            1
        }
        None => threads(|tid| {
            apply_thread(tid);
        }),
    };
    crate::scan::log(&format!("watch: armed {count} thread(s) for {label}"));
    std::thread::spawn(move || {
        let start = Instant::now();
        // The registers are handed out once. Re-applying them means suspending
        // the title's threads from this one every REFRESH, and a thread stopped
        // while it holds a heap lock stalls the handler (and the title) for
        // good — that is what hung the previous run, which never got to its
        // close line.
        while start.elapsed() < WINDOW && !DONE.load(Ordering::SeqCst) {
            std::thread::sleep(REFRESH);
        }
        DONE.store(true, Ordering::SeqCst);
        threads(clear_thread);
        PAUSED.store(false, Ordering::Relaxed);
        crate::scan::log(&format!(
            "watch: closed after {:.1} s with {} field hit(s), {} pin write(s) skipped",
            start.elapsed().as_secs_f32(),
            SEEN.load(Ordering::SeqCst),
            SKIPPED.load(Ordering::SeqCst)
        ));
    });
    format!(
        "watch: {} DR0-{} on {} over {count} thread(s), window {} s; watching {label}",
        if read { "read/write" } else { "write" },
        listed.len().saturating_sub(1),
        listed.join(", "),
        WINDOW.as_secs()
    )
}

unsafe extern "system" fn handler(info: *mut EXCEPTION_POINTERS) -> i32 {
    const CONTINUE_SEARCH: i32 = 0;
    const CONTINUE_EXECUTION: i32 = -1;
    if info.is_null() {
        return CONTINUE_SEARCH;
    }
    // SAFETY: the system passes a valid pointer for the duration of the call.
    let record = unsafe { (*info).ExceptionRecord };
    let context = unsafe { (*info).ContextRecord };
    if record.is_null() || context.is_null() {
        return CONTINUE_SEARCH;
    }
    if unsafe { (*record).ExceptionCode } as u32 != STATUS_SINGLE_STEP {
        return CONTINUE_SEARCH;
    }
    let ctx = unsafe { &mut *(context as *mut CONTEXT) };
    let which = (ctx.Dr6 & 0xF) as usize;
    // Whether it was ours or someone else's, the status has to be cleared or the
    // same report repeats for ever.
    ctx.Dr6 = 0;
    if which == 0 || which > SLOTS || DONE.load(Ordering::SeqCst) {
        return CONTINUE_EXECUTION;
    }
    let slot = which - 1;
    let at = ADDRS[slot].load(Ordering::SeqCst);
    if at == 0 {
        return CONTINUE_EXECUTION;
    }
    let reading = READ.load(Ordering::SeqCst);
    // Our own holder writes the pin every 12 ms and the title copies it around,
    // so most traps are the pin coming back. Only a write of some other value is
    // the title's own number, and that is the one worth recording.
    let mut word = [0u8; 4];
    let value = if crate::player::read_raw(at, &mut word) {
        f32::from_le_bytes(word)
    } else {
        f32::NAN
    };
    if !reading && (value - 5000.0).abs() < 0.5 {
        SKIPPED.fetch_add(1, Ordering::SeqCst);
        return CONTINUE_EXECUTION;
    }
    let ip = ctx.Rip as usize;
    if reading {
        // One line per instruction: a HUD reader fires every frame and would
        // otherwise use the whole budget on itself.
        for slot in 0..DISTINCT {
            let known = RIP_LEDGER[slot].load(Ordering::SeqCst);
            if known == ip {
                SEEN.fetch_add(1, Ordering::SeqCst);
                return CONTINUE_EXECUTION;
            }
            if known == 0
                && RIP_LEDGER[slot]
                    .compare_exchange(0, ip, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                let index = DISTINCT_SEEN.fetch_add(1, Ordering::SeqCst);
                if index >= DISTINCT {
                    return CONTINUE_EXECUTION;
                }
                break;
            }
        }
        if DISTINCT_SEEN.load(Ordering::SeqCst) >= DISTINCT {
            DONE.store(true, Ordering::SeqCst);
        }
    }
    let seen = SEEN.fetch_add(1, Ordering::SeqCst);
    if !reading && seen >= HITS {
        return CONTINUE_EXECUTION;
    }
    let sp = ctx.Rsp as usize;
    let base = crate::scan::image_base();
    // The faulting thread is in the middle of a loop, not at a call boundary,
    // so the top of the stack is not a return address (it read as 0). Walk up a
    // little and take the first slot that points into the title's image.
    let mut frame = [0u8; 8];
    let mut caller = 0usize;
    let mut slots = Vec::new();
    for index in 0..24usize {
        if !crate::player::read_raw(sp + index * 8, &mut frame) {
            break;
        }
        let value = u64::from_le_bytes(frame) as usize;
        if index < 8 {
            slots.push(format!("{value:#x}"));
        }
        if caller == 0 && module_of(value).is_some() && value != 0 {
            caller = value;
        }
    }
    // The caller called something just before it will return: a `call rel32`
    // sits five bytes back, and its displacement names the routine it entered.
    let mut target = 0usize;
    if caller > 5 {
        let mut op = [0u8; 5];
        if crate::player::read_raw(caller - 5, &mut op) && op[0] == 0xE8 {
            let rel = i32::from_le_bytes([op[1], op[2], op[3], op[4]]);
            target = (caller as isize + rel as isize) as usize;
        }
    }
    // The registers of the instruction that wrote: for a copy routine the
    // source and destination are right there, and the source is where the
    // authoritative number lives.
    let regs = format!(
        "rax {:x} rbx {:x} rcx {:x} rdx {:x} rsi {:x} rdi {:x} r8 {:x} r9 {:x}",
        ctx.Rax as usize, ctx.Rbx as usize, ctx.Rcx as usize, ctx.Rdx as usize,
        ctx.Rsi as usize, ctx.Rdi as usize, ctx.R8 as usize, ctx.R9 as usize
    );
    // The store is the instruction that just ran, so it is in the bytes leading
    // up to the resume point.
    let mut before = [0u8; 16];
    let op = if ip > 16 && crate::player::read_raw(ip - 16, &mut before) {
        before.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
    } else {
        "?".into()
    };
    crate::scan::log(&format!(
        "watch: {} {} on field {at:#x} (now {value:.1}, expected {}), access at {ip:#x} \
         = {} (title rva {:#x}), caller {caller:#x} = {}, routine {target:#x} = {}, \
         bytes before access {op}, regs [{regs}], stack {}",
        if reading { "read" } else { "hit" },
        seen + 1,
        LABEL.get().map(String::as_str).unwrap_or("-"),
        named(ip),
        ip.wrapping_sub(base),
        named(caller),
        named(target),
        slots.join(" ")
    ));
    if !reading && seen + 1 >= HITS {
        DONE.store(true, Ordering::SeqCst);
    }
    CONTINUE_EXECUTION
}

/// What the panel and the log say about it.
pub fn status() -> String {
    format!(
        "{} field hit(s){}",
        SEEN.load(Ordering::SeqCst),
        if DONE.load(Ordering::SeqCst) { ", closed" } else { "" }
    )
}
