//! The menu's animated Buns Menu header, baked into the binary.
//!
//! The banner is laid out as `u32 frames`, `u32 width`, `u32 height`, then that
//! many frames of RGBA, row by row. The custom animation is baked offline, so
//! the runtime needs no image decoder at all. `build.rs` copies the shipped
//! `assets/banner.bin`; if that file is removed it writes a generated
//! placeholder instead.
//!
//! A player can replace the header without a rebuild: drop a file with the same
//! layout at `%LOCALAPPDATA%\VIctory\banner.bin`. It is validated before use,
//! and a missing or damaged file falls back to the baked art.

use std::sync::OnceLock;

/// Every frame, already scaled (the generated fallback is 2 frames of 480 x 192).
static RAW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/banner.bin"));

/// The optional header read from disk, or `None` when there is no valid one.
static CUSTOM: OnceLock<Option<Vec<u8>>> = OnceLock::new();

/// The header in use: the player's file when it validates, otherwise the bake.
fn data() -> &'static [u8] {
    match CUSTOM.get_or_init(load) {
        Some(bytes) => bytes.as_slice(),
        None => RAW,
    }
}

/// Reads `%LOCALAPPDATA%\VIctory\banner.bin`, if it is the right shape.
fn load() -> Option<Vec<u8>> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let bytes = std::fs::read(base.join("VIctory").join("banner.bin")).ok()?;
    if bytes.len() < 12 {
        return None;
    }
    let frames = word(&bytes, 0);
    let width = word(&bytes, 4);
    let height = word(&bytes, 8);
    if frames == 0 || width == 0 || height == 0 || width > 4096 || height > 4096 {
        return None;
    }
    let pixels = width.checked_mul(height)?.checked_mul(4)?;
    let expected = 12usize.checked_add(frames.checked_mul(pixels)?)?;
    if bytes.len() < expected {
        return None;
    }
    Some(bytes)
}

/// Loads a player's header now, so the first frame already uses it.
pub fn install() {
    let _ = data();
}

/// The four bytes at `at` as a number.
fn word(bytes: &[u8], at: usize) -> usize {
    let bytes = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
    u32::from_le_bytes(bytes) as usize
}

/// How many frames the header loops through.
pub fn count() -> usize {
    word(data(), 0)
}

/// A frame's width and height in pixels.
pub fn size() -> (usize, usize) {
    let bytes = data();
    (word(bytes, 4), word(bytes, 8))
}

/// Frame `index` (taken modulo the count, so it loops) as RGBA.
pub fn frame(index: usize) -> Option<(usize, usize, &'static [u8])> {
    let bytes = data();
    let frames = count();
    if frames == 0 {
        return None;
    }
    let (width, height) = size();
    let stride = width * height * 4;
    let start = 12 + (index % frames) * stride;
    let frame = bytes.get(start..start + stride)?;
    Some((width, height, frame))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_has_frames_and_loops() {
        assert!(count() > 1, "the sequence was baked in");
        let (width, height) = size();
        assert!(width >= 480 && height >= 120, "baked at a size worth downscaling");
        assert!(height * 5 >= width * 2, "tall enough to hold the whole logo");
        let (_, _, first) = frame(0).unwrap();
        assert_eq!(first.len(), width * height * 4);
        // Past the end it wraps rather than failing.
        let (_, _, wrapped) = frame(count()).unwrap();
        assert_eq!(wrapped.as_ptr(), first.as_ptr());
        assert!(frame(usize::MAX).is_some());
    }
}
