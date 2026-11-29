//! The menu's header: the frame sequence, small enough to carry in the binary.
//!
//! The banner is laid out as `u32 frames`, `u32 width`, `u32 height`, then that
//! many frames of RGBA, row by row. It was made from the extracted video once,
//! offline, so the runtime needs no image decoder at all.
//!
//! The original file is not distributed. `build.rs` copies a local
//! `assets/banner.bin` when one exists and otherwise writes a generated
//! placeholder, so the crate builds from a clean clone.

/// Every frame, already scaled (the generated fallback is 2 frames of 480 x 192).
static RAW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/banner.bin"));

/// The four bytes at `at` as a number.
fn word(at: usize) -> usize {
    let bytes = [RAW[at], RAW[at + 1], RAW[at + 2], RAW[at + 3]];
    u32::from_le_bytes(bytes) as usize
}

/// How many frames the header loops through.
pub fn count() -> usize {
    word(0)
}

/// A frame's width and height in pixels.
pub fn size() -> (usize, usize) {
    (word(4), word(8))
}

/// Frame `index` (taken modulo the count, so it loops) as RGBA.
pub fn frame(index: usize) -> Option<(usize, usize, &'static [u8])> {
    let frames = count();
    if frames == 0 {
        return None;
    }
    let (width, height) = size();
    let stride = width * height * 4;
    let start = 12 + (index % frames) * stride;
    let bytes = RAW.get(start..start + stride)?;
    Some((width, height, bytes))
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
