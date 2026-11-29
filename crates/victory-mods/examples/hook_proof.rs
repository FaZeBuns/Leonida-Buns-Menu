//! A hook, end to end, with nothing else running.
//!
//! Places a small function in a page we allocate, calls it, hooks it, calls it
//! again so the detour runs, calls the trampoline to show the original still
//! works, prints the menu's own hooks readout, then removes the hook and shows
//! the bytes are back.
//!
//! Run with: `cargo run -p victory-mods --example hook_proof`

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use victory_mods::hooks::{installed, JUMP_LEN};
use victory_mods::{menu, Code, Hook, Kind};

/// `mov rax, rcx; add rax, 1`, seven nops, `ret`: fourteen bytes of whole
/// instructions for a fourteen-byte jump to replace, nothing relative to move,
/// and a `ret` left in place to resume at.
const TARGET: [u8; 15] = [
    0x48, 0x8B, 0xC1, // mov rax, rcx
    0x48, 0x83, 0xC0, 0x01, // add rax, 1
    0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, // nop
    0xC3, // ret
];

static RAN: AtomicU64 = AtomicU64::new(0);
static TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);

/// What the hook sends the function to. Same signature as the target, so it can
/// stand in for it: it counts its own calls, runs the original through the
/// trampoline, and adds 1000 so its result cannot be mistaken for the original.
extern "system" fn detour(x: u64) -> u64 {
    RAN.fetch_add(1, Ordering::SeqCst);
    let at = TRAMPOLINE.load(Ordering::SeqCst);
    // SAFETY: set from `Hook::trampoline`, for this exact function.
    let original: extern "system" fn(u64) -> u64 = unsafe { std::mem::transmute(at) };
    original(x) + 1000
}

fn bytes_at(at: usize, len: usize) -> String {
    // SAFETY: the caller names a live page.
    let bytes = unsafe { std::slice::from_raw_parts(at as *const u8, len) };
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn main() -> anyhow::Result<()> {
    println!("hook engine, end to end");
    println!("=======================\n");

    let code = Code::new(&TARGET)?;
    // SAFETY: our own bytes, with the signature the code implements.
    let target: extern "system" fn(u64) -> u64 = unsafe { std::mem::transmute(code.address()) };
    println!(
        "target        {:#x}  {}",
        code.address(),
        bytes_at(code.address(), TARGET.len())
    );
    println!("call (plain)  {:>6}   target(20), adds one", target(20));

    // SAFETY: our own code, which no other thread runs.
    let hook = unsafe {
        Hook::install("on_tick", code.address(), detour as *const () as usize, JUMP_LEN)?
    };
    TRAMPOLINE.store(hook.trampoline(), Ordering::SeqCst);

    println!(
        "\nhook          \"{}\" over {} bytes at {:#x}",
        "on_tick",
        JUMP_LEN,
        hook.target()
    );
    println!("trampoline    {:#x}", hook.trampoline());
    println!(
        "target now    {:#x}  {}",
        code.address(),
        bytes_at(code.address(), JUMP_LEN)
    );
    println!("                     FF 25 = jmp [rip+0], then the detour's address\n");

    println!(
        "call (hooked) {:>6}   detour ran {} time(s), it called the trampoline and added 1000",
        target(20),
        RAN.load(Ordering::SeqCst)
    );
    // SAFETY: the trampoline is the target's first instructions.
    let original: extern "system" fn(u64) -> u64 = unsafe { std::mem::transmute(hook.trampoline()) };
    println!("call (tramp)  {:>6}   the original, called directly", original(20));
    println!(
        "call (hooked) {:>6}   detour ran {} time(s) in total",
        target(20),
        RAN.load(Ordering::SeqCst)
    );

    menu::install_default();
    menu::refresh_readouts();
    menu::global().stack = vec![0, 1];
    println!("\nthe menu's MODS page, as the overlay rasterises it:");
    for line in menu::lines() {
        if matches!(line.kind, Kind::Title | Kind::Header) {
            continue;
        }
        println!("  {:?}: {}", line.kind, line.text);
    }

    let name = hook.detour();
    drop(hook);
    println!(
        "\nhook removed  detour was {name:#x}"
    );
    println!(
        "target back   {:#x}  {}",
        code.address(),
        bytes_at(code.address(), TARGET.len())
    );
    println!("call (plain)  {:>6}   bytes restored", target(20));
    println!(
        "\nhooks installed now: {}, detours run: {}",
        installed().len(),
        RAN.load(Ordering::SeqCst)
    );
    Ok(())
}
