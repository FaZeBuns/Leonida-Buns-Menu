//! The menu's animated Buns Menu header, baked into the binary.
//!
//! The banner is laid out as `u32 frames`, `u32 width`, `u32 height`, then that
//! many frames of RGBA, row by row. The custom animation is baked offline, so
//! the runtime needs no image decoder at all. `build.rs` copies the shipped
//! `assets/banner.bin`; if that file is removed it writes a generated
//! placeholder instead.
//!
//! A player can replace the header without a rebuild. Drop an image in
//! `%LOCALAPPDATA%\VIctory\banners` and choose **Settings -> Appearance ->
//! Banner Art -> Import newest image**. PNG, JPEG, GIF (including animated
//! GIFs), BMP, TIFF and WebP are decoded with the `image` crate and normalised
//! to the banner size. **Export banner** writes PNG, JPG and GIF copies of the
//! current header into the same folder.

use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use image::codecs::gif::{GifDecoder, GifEncoder};
use image::imageops::FilterType;
use image::{AnimationDecoder, ColorType, Delay, Frame, ImageFormat, RgbaImage};

/// Every frame, already scaled (the generated fallback is 2 frames of 480 x 192).
static RAW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/banner.bin"));

/// The optional header read from disk. `reload` swaps the pointer; the old
/// allocation is intentionally left leaked so a frame already handed to the
/// renderer stays valid.
static CUSTOM: OnceLock<RwLock<Option<&'static [u8]>>> = OnceLock::new();

/// The size every imported image is normalised to. This matches the baked art
/// and the panel's aspect test.
const TARGET_WIDTH: u32 = 480;
const TARGET_HEIGHT: u32 = 192;
const MAX_FRAMES: usize = 240;
/// The default speed for a banner without stored frame timings. The baked
/// Buns header and old `banner.bin` files use this 100 ms cadence.
const DEFAULT_DELAY_MS: u32 = 100;
/// Cap a hyper-fast GIF at 30 fps so the panel cannot repaint every few
/// milliseconds; normal 80-100 ms GIFs keep their authored speed.
const MIN_DELAY_MS: u32 = 33;
const MAX_DELAY_MS: u32 = 1000;

/// The header in use: the player's file when it validates, otherwise the bake.
fn data() -> &'static [u8] {
    let slot = CUSTOM.get_or_init(|| RwLock::new(load()));
    let value = slot.read().unwrap_or_else(|e| e.into_inner());
    value.unwrap_or(RAW)
}

/// The local folder the player can drop images into.
pub fn dir() -> PathBuf {
    base().join("VIctory").join("banners")
}

/// Where the generated header is kept.
pub fn path() -> PathBuf {
    dir().join("banner.bin")
}

fn base() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

/// The pre-0.4.8.3 location, still read once when the folder is created.
fn legacy_path() -> PathBuf {
    base().join("VIctory").join("banner.bin")
}

/// Reads the banner file, if it is the right shape. The returned slice is
/// leaked so the renderer can keep its static frame references.
fn load() -> Option<&'static [u8]> {
    let bytes = std::fs::read(path()).ok()?;
    if !valid(&bytes) {
        return None;
    }
    Some(Box::leak(bytes.into_boxed_slice()))
}

/// Whether `bytes` is a complete banner.
fn valid(bytes: &[u8]) -> bool {
    if bytes.len() < 12 {
        return false;
    }
    let frames = word(bytes, 0);
    let width = word(bytes, 4);
    let height = word(bytes, 8);
    if frames == 0 || width == 0 || height == 0 || width > 4096 || height > 4096 {
        return false;
    }
    let Some(pixels) = width.checked_mul(height).and_then(|n| n.checked_mul(4)) else {
        return false;
    };
    let Some(expected) = frames
        .checked_mul(pixels)
        .and_then(|n| 12usize.checked_add(n))
    else {
        return false;
    };
    bytes.len() >= expected
}

/// Loads a player's header now, so the first frame already uses it.
pub fn install() {
    let folder = dir();
    let _ = std::fs::create_dir_all(&folder);
    if !path().is_file() {
        if let Ok(bytes) = std::fs::read(legacy_path()) {
            let _ = std::fs::write(path(), bytes);
        }
    }
    reload();
}

/// Reloads the custom banner after an import, export or reset.
pub fn reload() {
    let loaded = load();
    let slot = CUSTOM.get_or_init(|| RwLock::new(None));
    *slot.write().unwrap_or_else(|e| e.into_inner()) = loaded;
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

/// The duration of one frame in milliseconds. Imported GIFs carry their own
/// timing table after the pixels; older banners use the baked 100 ms cadence.
pub fn delay(index: usize) -> u32 {
    let bytes = data();
    let frames = word(bytes, 0);
    if frames == 0 {
        return DEFAULT_DELAY_MS;
    }
    let (width, height) = (word(bytes, 4), word(bytes, 8));
    let Some(stride) = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(4))
    else {
        return DEFAULT_DELAY_MS;
    };
    let Some(table) = frames
        .checked_mul(stride)
        .and_then(|pixels| 12usize.checked_add(pixels))
    else {
        return DEFAULT_DELAY_MS;
    };
    let Some(at) = table.checked_add((index % frames) * 4) else {
        return DEFAULT_DELAY_MS;
    };
    if at + 4 > bytes.len() {
        return DEFAULT_DELAY_MS;
    }
    let ms = word(bytes, at);
    if ms == 0 {
        DEFAULT_DELAY_MS
    } else {
        (ms as u32).clamp(MIN_DELAY_MS, MAX_DELAY_MS)
    }
}

/// Picks the frame that should be visible after `elapsed_ms`, using each
/// frame's own delay. This keeps the baked 10 fps banner and imported GIFs at
/// their authored speed instead of slowing every image to the old fixed rate.
pub fn frame_at(elapsed_ms: u128) -> usize {
    let frames = count();
    if frames <= 1 {
        return 0;
    }
    let total: u128 = (0..frames).map(|index| u128::from(delay(index))).sum();
    if total == 0 {
        return 0;
    }
    let mut at = elapsed_ms % total;
    for index in 0..frames {
        let ms = u128::from(delay(index));
        if at < ms {
            return index;
        }
        at -= ms;
    }
    frames - 1
}

/// Extensions the importer accepts. `image` must have the corresponding
/// feature enabled; unsupported files are reported rather than guessed.
const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "webp"];

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Every image the banner picker offers, newest first. Generated `export.*`
/// copies are left out so they do not crowd the player's own files.
pub fn images() -> Vec<PathBuf> {
    let _ = std::fs::create_dir_all(dir());
    let Ok(entries) = std::fs::read_dir(dir()) else {
        return Vec::new();
    };
    let mut images: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && is_image(path)
                && !path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .is_some_and(|stem| stem.eq_ignore_ascii_case("export"))
        })
        .collect();
    images.sort_by(|a, b| {
        let modified = |path: &Path| path.metadata().and_then(|m| m.modified()).ok();
        modified(b)
            .cmp(&modified(a))
            .then_with(|| a.file_name().cmp(&b.file_name()))
    });
    images
}

/// The newest image the player put in the banner folder.
fn newest_image() -> Option<PathBuf> {
    images().into_iter().next()
}

/// Reads one image (or every GIF frame), scales it to the banner size and
/// returns the `banner.bin` bytes.
fn image_bytes(path: &Path) -> Result<(Vec<u8>, usize), String> {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut frames: Vec<Vec<u8>> = Vec::new();
    let mut delays: Vec<u32> = Vec::new();
    if ext == "gif" {
        let file =
            std::fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
        let decoder = GifDecoder::new(BufReader::new(file))
            .map_err(|e| format!("decode GIF {}: {e}", path.display()))?;
        // Decode lazily and stop after the frame cap; collecting a long GIF
        // first would hold every full-size source frame in memory.
        for frame in decoder.into_frames().take(MAX_FRAMES) {
            let frame = frame.map_err(|e| format!("read GIF frames {}: {e}", path.display()))?;
            let (numerator, denominator) = frame.delay().numer_denom_ms();
            let ms = if numerator == 0 {
                DEFAULT_DELAY_MS
            } else {
                (f64::from(numerator) / f64::from(denominator.max(1)))
                    .round()
                    .clamp(f64::from(MIN_DELAY_MS), f64::from(MAX_DELAY_MS)) as u32
            };
            delays.push(ms);
            let buffer = frame.into_buffer();
            let scaled =
                image::imageops::resize(&buffer, TARGET_WIDTH, TARGET_HEIGHT, FilterType::Lanczos3);
            frames.push(scaled.into_raw());
        }
    } else {
        let image = image::open(path).map_err(|e| format!("decode {}: {e}", path.display()))?;
        let scaled = image::imageops::resize(
            &image.to_rgba8(),
            TARGET_WIDTH,
            TARGET_HEIGHT,
            FilterType::Lanczos3,
        );
        frames.push(scaled.into_raw());
        delays.push(DEFAULT_DELAY_MS);
    }
    if frames.is_empty() {
        return Err(format!("{} has no frames", path.display()));
    }
    let count = frames.len() as u32;
    let mut bytes = Vec::with_capacity(
        12 + frames.len() * (TARGET_WIDTH * TARGET_HEIGHT * 4) as usize + delays.len() * 4,
    );
    bytes.extend_from_slice(&count.to_le_bytes());
    bytes.extend_from_slice(&TARGET_WIDTH.to_le_bytes());
    bytes.extend_from_slice(&TARGET_HEIGHT.to_le_bytes());
    for frame in &frames {
        bytes.extend_from_slice(frame);
    }
    // Optional timing table, one little-endian millisecond count per frame.
    for delay in &delays {
        bytes.extend_from_slice(&delay.to_le_bytes());
    }
    Ok((bytes, frames.len()))
}

/// Imports one image from the banner folder and makes it live.
pub fn import_path(source: &Path) -> Result<String, String> {
    let _ = std::fs::create_dir_all(dir());
    let (bytes, frames) = image_bytes(source)?;
    std::fs::write(path(), bytes).map_err(|e| format!("save {}: {e}", path().display()))?;
    reload();
    let name = source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("image");
    Ok(format!(
        "imported {name} ({frames} frame{}) into {}",
        if frames == 1 { "" } else { "s" },
        path().display()
    ))
}

/// Imports the newest image in the banner folder and makes it live.
pub fn import_newest() -> Result<String, String> {
    let source = newest_image().ok_or_else(|| {
        format!(
            "no image in {} (drop PNG, JPG, GIF, BMP, TIFF or WebP there)",
            dir().display()
        )
    })?;
    import_path(&source)
}

/// Writes the current banner as PNG, JPG and animated GIF in the banner folder.
pub fn export_all() -> Result<String, String> {
    let _ = std::fs::create_dir_all(dir());
    let (width, height, first) = frame(0).ok_or_else(|| "banner has no frame".to_owned())?;
    let width = width as u32;
    let height = height as u32;
    let png = dir().join("export.png");
    image::save_buffer_with_format(
        &png,
        first,
        width,
        height,
        ColorType::Rgba8,
        ImageFormat::Png,
    )
    .map_err(|e| format!("write {}: {e}", png.display()))?;

    let jpg = dir().join("export.jpg");
    let mut rgb = Vec::with_capacity(first.len() / 4 * 3);
    for pixel in first.chunks_exact(4) {
        rgb.extend_from_slice(&pixel[..3]);
    }
    image::save_buffer_with_format(
        &jpg,
        &rgb,
        width,
        height,
        ColorType::Rgb8,
        ImageFormat::Jpeg,
    )
    .map_err(|e| format!("write {}: {e}", jpg.display()))?;

    let gif = dir().join("export.gif");
    let file = std::fs::File::create(&gif).map_err(|e| format!("write {}: {e}", gif.display()))?;
    let mut encoder = GifEncoder::new(BufWriter::new(file));
    let frames = count();
    for index in 0..frames {
        let Some((fw, fh, data)) = frame(index) else {
            continue;
        };
        let buffer = RgbaImage::from_raw(fw as u32, fh as u32, data.to_vec())
            .ok_or_else(|| "banner frame has the wrong size".to_owned())?;
        let image_frame = Frame::from_parts(
            buffer,
            0,
            0,
            Delay::from_numer_denom_ms(delay(index), 1),
        );
        encoder
            .encode_frame(image_frame)
            .map_err(|e| format!("write {}: {e}", gif.display()))?;
    }
    Ok(format!("exported PNG, JPG and GIF to {}", dir().display()))
}

/// Removes the custom banner and falls back to the baked art.
pub fn reset() -> Result<String, String> {
    // Also clear the pre-0.4.8.3 copy, or the next launch's one-time migration
    // would copy it straight back into the new folder.
    let _ = std::fs::remove_file(legacy_path());
    match std::fs::remove_file(path()) {
        Ok(()) => {
            reload();
            Ok("custom banner removed; using the baked banner".to_owned())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            reload();
            Ok("already using the baked banner".to_owned())
        }
        Err(e) => Err(format!("remove {}: {e}", path().display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_has_frames_and_loops() {
        assert!(count() > 1, "the sequence was baked in");
        let (width, height) = size();
        assert!(
            width >= 480 && height >= 120,
            "baked at a size worth downscaling"
        );
        assert!(
            height * 5 >= width * 2,
            "tall enough to hold the whole logo"
        );
        let (_, _, first) = frame(0).unwrap();
        assert_eq!(first.len(), width * height * 4);
        // Past the end it wraps rather than failing.
        let (_, _, wrapped) = frame(count()).unwrap();
        assert_eq!(wrapped.as_ptr(), first.as_ptr());
        assert!(frame(usize::MAX).is_some());
        assert_eq!(delay(0), DEFAULT_DELAY_MS, "the bake has no timing table");
        assert_eq!(frame_at(0), 0);
        assert_eq!(frame_at(100), 1);
        assert_eq!(frame_at(100 * count() as u128), 0);
    }

    #[test]
    fn bad_banner_bytes_are_rejected() {
        assert!(!valid(&[]));
        assert!(!valid(&[1, 0, 0, 0, 1, 0, 0, 0]));
    }

    #[test]
    fn png_and_animated_gif_become_banner_frames() {
        let dir = std::env::temp_dir().join(format!("victory-banner-image-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let png = dir.join("still.png");
        image::save_buffer(&png, &[220, 120, 40, 255], 1, 1, ColorType::Rgba8).unwrap();
        let (bytes, frames) = image_bytes(&png).unwrap();
        assert_eq!(frames, 1);
        assert!(valid(&bytes));
        assert_eq!(size_of_banner(&bytes), (TARGET_WIDTH, TARGET_HEIGHT));

        let gif = dir.join("loop.gif");
        let file = std::fs::File::create(&gif).unwrap();
        let mut encoder = GifEncoder::new(BufWriter::new(file));
        for shade in [40u8, 200] {
            let buffer = RgbaImage::from_pixel(4, 4, image::Rgba([shade, 90, 20, 255]));
            encoder
                .encode_frame(Frame::from_parts(
                    buffer,
                    0,
                    0,
                    Delay::from_numer_denom_ms(80, 1),
                ))
                .unwrap();
        }
        drop(encoder);
        let (bytes, frames) = image_bytes(&gif).unwrap();
        assert_eq!(frames, 2);
        assert!(valid(&bytes));
        let table = bytes.len() - frames * 4;
        let first = u32::from_le_bytes(bytes[table..table + 4].try_into().unwrap());
        let second = u32::from_le_bytes(bytes[table + 4..table + 8].try_into().unwrap());
        assert_eq!((first, second), (80, 80), "GIF delays are kept");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn size_of_banner(bytes: &[u8]) -> (u32, u32) {
        (
            u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        )
    }
}
