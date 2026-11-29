//! Crash evidence.
//!
//! The title takes access violations that end the process before anything of
//! ours can say a word, so the mod keeps the last few dozen events in memory
//! and writes them out from an exception handler and a panic hook. Both go to
//! `crash.log` beside `scan.log`, with the faulting module, its offset inside
//! that module (the form the reverse-engineering notes use) and the registers.
//!
//! Nothing here allocates on a path that cannot fail: the ring is a short
//! `VecDeque`, and a handler that cannot take its lock still writes the fault
//! itself, just without the recent events.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, SetUnhandledExceptionFilter, EXCEPTION_CONTINUE_SEARCH,
    EXCEPTION_POINTERS,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;

/// How many recent events a crash dump carries.
const KEEP: usize = 60;
/// First-chance access violations kept before going quiet: the title uses SEH
/// for control flow, so these are routine and only a few are worth reading.
const FIRST_CHANCE_KEPT: usize = 40;

static EVENTS: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static START: OnceLock<std::time::Instant> = OnceLock::new();
static INSTALLED: AtomicBool = AtomicBool::new(false);
static FIRST_CHANCE: AtomicUsize = AtomicUsize::new(0);
/// Every access violation the title raises, handled or not. Noclip watches this:
/// the title faulting is the moment to stop asking it to teleport.
static FAULTS: AtomicUsize = AtomicUsize::new(0);

/// How many faults the title has raised so far.
pub fn faults() -> usize {
    FAULTS.load(Ordering::Relaxed)
}

fn uptime() -> f64 {
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
}

fn path() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("VIctory").join("crash.log")
}

/// Remembers one event for the next crash dump. Called from `say`.
pub fn note(line: &str) {
    let entry = format!("[{:9.3}] {line}", uptime());
    if let Ok(mut ring) = EVENTS.lock() {
        if ring.len() == KEEP {
            ring.pop_front();
        }
        ring.push_back(entry);
    }
}

fn recent(limit: usize) -> String {
    let mut out = String::new();
    if let Ok(ring) = EVENTS.try_lock() {
        for line in ring.iter().skip(ring.len().saturating_sub(limit)) {
            out.push_str("  ");
            out.push_str(line);
            out.push('\n');
        }
    } else {
        out.push_str("  (the event ring was busy)\n");
    }
    out
}

fn module_of(address: usize) -> Option<String> {
    let mut module: HMODULE = std::ptr::null_mut();
    // SAFETY: the address is ours to look up; the module handle is written only
    // on success, and the name buffer is owned by this call.
    let found = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            address as *const u16,
            &mut module,
        )
    };
    if found == 0 || module.is_null() {
        return None;
    }
    let mut name = [0u16; 260];
    // SAFETY: the buffer is 260 UTF-16 units, the length passed with it.
    let len = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) } as usize;
    if len == 0 {
        return None;
    }
    let name = String::from_utf16_lossy(&name[..len.min(name.len())]);
    let file = name.rsplit(['\\', '/']).next().unwrap_or(&name);
    Some(format!("{file}+{:#x}", address.wrapping_sub(module as usize)))
}

fn code_name(code: u32) -> &'static str {
    match code {
        0xC000_0005 => " (access violation)",
        0xC000_001D => " (illegal instruction)",
        0xC000_008C => " (array bounds)",
        0xC000_0094 => " (integer divide by zero)",
        0xC000_00FD => " (stack overflow)",
        0xC000_0409 => " (fast fail)",
        0xC000_0374 => " (failed to unwind)",
        _ => "",
    }
}

fn write(text: &str) {
    let path = path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = file.write_all(text.as_bytes());
        let _ = file.flush();
    }
    // The same lines in scan.log, so one file tells the whole story.
    for line in text.lines().filter(|line| !line.is_empty()) {
        crate::scan::log(line);
    }
}

fn describe(kind: &str, code: u32, at: usize, info: *const EXCEPTION_POINTERS) {
    let mut text = String::new();
    text.push_str("\n=== VIctory crash ===\n");
    text.push_str(&format!("kind: {kind}\n"));
    text.push_str(&format!("uptime: {:.2} s\n", uptime()));
    text.push_str(&format!("code: {code:#010x}{}\n", code_name(code)));
    text.push_str(&format!(
        "address: {at:#x}{}\n",
        module_of(at)
            .map(|module| format!(" in {module}"))
            .unwrap_or_default()
    ));
    if !info.is_null() {
        // SAFETY: the pointers belong to the exception the system just passed us.
        let context = unsafe { (*info).ContextRecord };
        if !context.is_null() {
            // SAFETY: as above; the context is the faulting thread's.
            let context = unsafe { &*context };
            text.push_str(&format!(
                "rip: {:#x}{}\n",
                context.Rip,
                module_of(context.Rip as usize)
                    .map(|module| format!(" in {module}"))
                    .unwrap_or_default()
            ));
            text.push_str(&format!(
                "rsp: {:#x} rbp: {:#x} rax: {:#x} rbx: {:#x}\n",
                context.Rsp, context.Rbp, context.Rax, context.Rbx
            ));
        }
        // SAFETY: the record is the one the system handed over.
        let record = unsafe { (*info).ExceptionRecord };
        if !record.is_null() {
            // SAFETY: non-null, and valid for this exception.
            let record = unsafe { &*record };
            let params: Vec<String> = record
                .ExceptionInformation
                .iter()
                .take(2)
                .map(|value| format!("{value:#x}"))
                .collect();
            if !params.is_empty() {
                text.push_str(&format!("information: {}\n", params.join(" ")));
            }
            text.push_str(&format!("flags: {:#x}\n", record.ExceptionFlags));
        }
    }
    // SAFETY: reads this thread's id only.
    text.push_str(&format!("thread: {}\n", unsafe { GetCurrentThreadId() }));
    text.push_str("recent:\n");
    text.push_str(&recent(30));
    write(&text);
}

unsafe extern "system" fn first_chance(info: *mut EXCEPTION_POINTERS) -> i32 {
    if !info.is_null() {
        // SAFETY: the system passes a live exception record.
        let record = unsafe { (*info).ExceptionRecord };
        if !record.is_null() {
            // SAFETY: non-null and valid for this exception.
            let record = unsafe { &*record };
            let code = record.ExceptionCode as u32;
            if code == 0xC000_0005 {
                FAULTS.fetch_add(1, Ordering::Relaxed);
            }
            if code == 0xC000_0005 && FIRST_CHANCE.fetch_add(1, Ordering::Relaxed) < FIRST_CHANCE_KEPT
            {
                describe(
                    "first-chance access violation",
                    code,
                    record.ExceptionAddress as usize,
                    info as *const EXCEPTION_POINTERS,
                );
            }
        }
    }
    EXCEPTION_CONTINUE_SEARCH
}

unsafe extern "system" fn unhandled(info: *const EXCEPTION_POINTERS) -> i32 {
    if !info.is_null() {
        // SAFETY: the system passes a live exception record.
        let record = unsafe { (*info).ExceptionRecord };
        if !record.is_null() {
            // SAFETY: non-null and valid for this exception.
            let record = unsafe { &*record };
            describe(
                "unhandled exception",
                record.ExceptionCode as u32,
                record.ExceptionAddress as usize,
                info,
            );
        }
    }
    // Let the title's own crash reporter run after we have written ours.
    EXCEPTION_CONTINUE_SEARCH
}

/// Installs the handlers once. Safe to call from any thread; later calls do
/// nothing.
pub fn install() {
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = START.set(std::time::Instant::now());
    note(&format!(
        "crashlog: handlers installed; title image base {:#x}",
        crate::scan::image_base()
    ));
    // SAFETY: both take a function pointer and return a token or the previous
    // handler; neither is given a pointer we keep.
    unsafe {
        AddVectoredExceptionHandler(1, Some(first_chance));
        SetUnhandledExceptionFilter(Some(unhandled));
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let mut text = String::new();
        text.push_str("\n=== VIctory panic ===\n");
        text.push_str(&format!("panic: {info}\n"));
        text.push_str("recent:\n");
        text.push_str(&recent(30));
        write(&text);
        previous(info);
    }));
    note("crashlog: handlers installed");
}
