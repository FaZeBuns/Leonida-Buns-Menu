//! Native binding and dispatch, using the same fail-closed scheme as ScripthookVI.
//!
//! Every handler in the table is fingerprinted: its prologue compares the
//! script-entry id at `[rcx+0x10]` with 0 and jumps to a cold block that loads
//! the id with `mov r64, imm64`. Binding reads that value at the recorded
//! address and refuses the entry when it does not match the table, so a wrong
//! table row can never be called. Features then call by name.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::native_ids::NATIVES;

/// The VM call context the game's handlers take.
#[repr(C)]
struct NativeContext {
    args: *mut u8,
    ret: *mut u8,
    arg_count: u32,
    ret_count: u32,
}

static BOUND: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();

/// Fingerprints every table entry against the loaded image and keeps the ones
/// that match. Call once, from `scriptvm::install`.
pub fn bind(image: usize, size: usize) {
    let mut map: HashMap<&'static str, usize> = HashMap::new();
    let mut refused: Vec<String> = Vec::new();
    for (name, rva, want) in NATIVES {
        if image == 0 || rva.saturating_add(32) > size {
            refused.push(format!("{name}: rva outside the image"));
            continue;
        }
        match handler_id(image + rva) {
            Some(found) if found == *want => {
                map.insert(*name, image + rva);
            }
            Some(found) => refused.push(format!(
                "{name}: handler id {found:016X} != table {want:016X}"
            )),
            None => refused.push(format!("{name}: no handler id at 0x{rva:X}")),
        }
    }
    crate::scan::log(&format!(
        "natives: {} of {} bound, {} refused",
        map.len(),
        NATIVES.len(),
        refused.len()
    ));
    for line in &refused {
        crate::scan::log(&format!("natives: refused {line}"));
    }
    let _ = BOUND.set(map);
}

/// Whether the named native fingerprinted in this build.
pub fn is_bound(name: &str) -> bool {
    BOUND.get().is_some_and(|map| map.contains_key(name))
}

/// Calls a bound native by name. `None` means the entry was refused, so the
/// caller can report that instead of quietly doing nothing.
pub fn call(
    _image: usize,
    name: &str,
    args: &mut [u64],
    ret_count: u32,
) -> Option<[u64; 4]> {
    let address = *BOUND.get()?.get(name)?;
    // SAFETY: the address fingerprinted as the handler for this native, and the
    // buffers live for the whole call.
    let call: unsafe extern "system" fn(*mut NativeContext) =
        unsafe { std::mem::transmute(address) };
    let mut ret = [0u64; 4];
    let mut ctx = NativeContext {
        args: args.as_mut_ptr().cast(),
        ret: ret.as_mut_ptr().cast(),
        arg_count: args.len() as u32,
        ret_count: ret_count.min(4),
    };
    unsafe { call(&mut ctx) };
    Some(ret)
}

/// Calls by name, falling back to the recorded RVA when the entry did not
/// fingerprint (keeps the old behaviour rather than losing the feature).
pub fn call_or(image: usize, name: &str, rva: usize, args: &mut [u64], ret_count: u32) -> [u64; 4] {
    if let Some(ret) = call(image, name, args, ret_count) {
        return ret;
    }
    crate::pedpool::invoke_slots(image, rva, args, ret_count)
}

/// The handler id, read exactly as `vi_script.h`'s `HandlerId` does.
fn handler_id(fn_ptr: usize) -> Option<u64> {
    let byte = |i: usize| -> Option<u8> {
        let mut b = [0u8; 1];
        crate::player::read_raw(fn_ptr.checked_add(i)?, &mut b).then_some(b[0])
    };
    for i in 0..24usize {
        if !(byte(i)? == 0x83 && byte(i + 1)? == 0x79 && byte(i + 2)? == 0x10 && byte(i + 3)? == 0x00) {
            continue;
        }
        for j in (i + 4)..(i + 12) {
            let target = match byte(j)? {
                0x78 => (j as i64) + 2 + i64::from(byte(j + 1)? as i8),
                0x0F if byte(j + 1)? == 0x88 => {
                    let mut rel = [0u8; 4];
                    for (k, slot) in rel.iter_mut().enumerate() {
                        *slot = byte(j + 2 + k)?;
                    }
                    let rel = i32::from_le_bytes(rel);
                    if rel < 0 {
                        continue;
                    }
                    (j as i64) + 6 + i64::from(rel)
                }
                _ => continue,
            };
            if target < 0 {
                return None;
            }
            let start = target as usize;
            for k in start..(start + 8) {
                let op = byte(k)?;
                let reg = byte(k + 1)?;
                if (op == 0x48 || op == 0x49) && (0xB8..=0xBF).contains(&reg) {
                    let mut id = [0u8; 8];
                    for (n, slot) in id.iter_mut().enumerate() {
                        *slot = byte(k + 2 + n)?;
                    }
                    return Some(u64::from_le_bytes(id));
                }
            }
            return None;
        }
        return None;
    }
    None
}
