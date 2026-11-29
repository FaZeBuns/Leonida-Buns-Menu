//! The menu banner is optional.
//!
//! A local `assets/banner.bin` wins when it is present. That file is not
//! distributed because it is derived from the title's video, so a clean clone
//! would otherwise fail at `include_bytes!`. In that case this writes a small
//! generated placeholder into `OUT_DIR`, which is what the crate embeds.

use std::env;
use std::fs;
use std::path::PathBuf;

/// The placeholder's shape. The menu tests require at least two frames, a
/// width of 480 or more, and a 2.5:1-or-taller aspect ratio.
const WIDTH: u32 = 480;
const HEIGHT: u32 = 192;
const FRAMES: u32 = 2;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/banner.bin");

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set by Cargo"));
    let generated = out.join("banner.bin");
    let local = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"))
        .join("assets")
        .join("banner.bin");

    if local.is_file() {
        fs::copy(&local, &generated).expect("copy the local banner.bin");
        return;
    }

    let mut bytes = Vec::with_capacity((12 + FRAMES * WIDTH * HEIGHT * 4) as usize);
    bytes.extend_from_slice(&FRAMES.to_le_bytes());
    bytes.extend_from_slice(&WIDTH.to_le_bytes());
    bytes.extend_from_slice(&HEIGHT.to_le_bytes());

    for frame in 0..FRAMES {
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                // A quiet Leonida sunset: deep blue-violet, warming to the
                // lower right, with a thin accent line every 96 pixels.
                let r = 18 + (x * 42 / WIDTH) + frame * 4;
                let g = 12 + (y * 26 / HEIGHT) + frame * 2;
                let b = 46 + ((x + y) * 34 / (WIDTH + HEIGHT)) + frame * 12;
                let a = if (x + 24 + frame * 16) % 96 < 3 {
                    255
                } else {
                    236
                };
                bytes.extend_from_slice(&[r as u8, g as u8, b as u8, a]);
            }
        }
    }

    fs::write(&generated, bytes).expect("write the generated banner.bin");
}
