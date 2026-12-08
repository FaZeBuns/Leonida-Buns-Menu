//! The Buns Menu panel, with Hydra's own settings linked into its pages.
//!
//! Hydra's separate overlay is off; this is the only panel. It paints sunset
//! chrome, the looping Buns banner, selection bands, border, particles and the
//! GDI typeface, then copies the picture onto the back buffer.
//!
//! The picture's buffers are allocated once, at the size of the frame, and are
//! never freed while drawing: D3D12 does not defer a release until the GPU is
//! done with it, so reallocating on a page change would pull the device out
//! from under the title. Pages of different heights share the same buffers and
//! only the copied band changes.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{COLORREF, POINT, RECT as WRECT, SIZE};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetCursorPos, GetForegroundWindow};
use windows::core::PCWSTR;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::Input::XboxController::{
    XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_DPAD_DOWN, XINPUT_GAMEPAD_DPAD_LEFT,
    XINPUT_GAMEPAD_DPAD_RIGHT, XINPUT_GAMEPAD_DPAD_UP, XINPUT_GAMEPAD_LEFT_SHOULDER,
    XINPUT_GAMEPAD_RIGHT_SHOULDER, XINPUT_STATE, XInputGetState,
};

use super::modart;
use super::modsettings;
use super::{Host, HostList, transition};
use victory_mods::keys::Key;
use victory_mods::menu::Kind;

/// Pictures rotated through, so a buffer still being read is never rewritten.
const SLOTS: usize = 3;

/// The keys the panel listens for, always: the menu ignores everything but
/// F7/F8 while it is closed.
const KEYS: [(i32, Key); 10] = [
    (0x77, Key::F8),
    // F1 opens the same panel, so the old habit still works.
    (0x70, Key::F8),
    (0x26, Key::Up),
    (0x28, Key::Down),
    (0x25, Key::Left),
    (0x27, Key::Right),
    (0x0D, Key::Enter),
    (0x1B, Key::Esc),
    // Backspace and Delete both go back a page, as the menu defines them.
    (0x08, Key::Delete),
    (0x2E, Key::Delete),
];

/// The header frame for the time since the panel first drew. The timing
/// comes from the banner itself, so a 10 fps bake and an 80 ms GIF both play
/// at their authored speed instead of being slowed to a fixed tick count.
fn banner_frame() -> usize {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    let elapsed = START.get_or_init(std::time::Instant::now).elapsed();
    victory_mods::banner::frame_at(elapsed.as_millis())
}

fn previous() -> &'static Mutex<[bool; 10]> {
    static PREV: OnceLock<Mutex<[bool; 10]>> = OnceLock::new();
    PREV.get_or_init(|| Mutex::new([false; 10]))
}

/// The controller buttons the panel understands. `LB + RB` is the open/close
/// chord; the D-pad and A/B mirror the keyboard menu controls.
const PAD_CHORD: u16 = XINPUT_GAMEPAD_LEFT_SHOULDER | XINPUT_GAMEPAD_RIGHT_SHOULDER;
const PAD_KEYS: [(u16, Key); 6] = [
    (XINPUT_GAMEPAD_DPAD_UP, Key::Up),
    (XINPUT_GAMEPAD_DPAD_DOWN, Key::Down),
    (XINPUT_GAMEPAD_DPAD_LEFT, Key::Left),
    (XINPUT_GAMEPAD_DPAD_RIGHT, Key::Right),
    (XINPUT_GAMEPAD_A, Key::Enter),
    (XINPUT_GAMEPAD_B, Key::Esc),
];

#[derive(Clone, Copy, Default)]
struct PadPrevious {
    buttons: u16,
    chord: bool,
}

fn pad_previous() -> &'static Mutex<PadPrevious> {
    static PREV: OnceLock<Mutex<PadPrevious>> = OnceLock::new();
    PREV.get_or_init(|| Mutex::new(PadPrevious::default()))
}

/// Reads the first connected XInput pad, if any. Slot 0 is the normal player
/// slot; the rest are checked because some setups enumerate there.
fn pad_buttons() -> Option<u16> {
    for slot in 0..4u32 {
        let mut state = XINPUT_STATE::default();
        // SAFETY: the API writes one XINPUT_STATE into the pointer.
        if unsafe { XInputGetState(slot, &mut state) } == 0 {
            return Some(state.Gamepad.wButtons);
        }
    }
    None
}

/// Controller buttons that went down since the previous poll, mapped to the
/// menu's existing keyboard actions.
fn pad_edges(buttons: u16, previous: u16) -> Vec<Key> {
    PAD_KEYS
        .iter()
        .filter(|(bit, _)| buttons & *bit != 0 && previous & *bit == 0)
        .map(|(_, key)| *key)
        .collect()
}

/// Controller input for the panel. The chord opens and closes it; while it is
/// open, the D-pad and A/B drive the same actions as the keyboard. Physical
/// pad input is muted in `victory-hle` while the panel is open so these presses
/// do not also move the player.
fn poll_pad() {
    let released = crate::MENU_RELEASES_INPUT.load(Ordering::Relaxed);
    let Some(buttons) = pad_buttons() else {
        if let Ok(mut was) = pad_previous().lock() {
            *was = PadPrevious::default();
        }
        return;
    };
    let Ok(mut was) = pad_previous().lock() else {
        return;
    };
    let chord = buttons & PAD_CHORD == PAD_CHORD;
    if !released {
        if chord && !was.chord {
            victory_mods::menu::key(Key::F8);
            victory_mods::menu::autosave();
        }
        if victory_mods::menu::visible() {
            for key in pad_edges(buttons, was.buttons) {
                victory_mods::menu::key(key);
                victory_mods::menu::autosave();
            }
        }
    }
    was.buttons = buttons;
    was.chord = chord;
}

fn poll_keys() {
    let Ok(mut was) = previous().lock() else {
        return;
    };
    for (index, (vk, key)) in KEYS.iter().enumerate() {
        // SAFETY: GetAsyncKeyState only reads keyboard state.
        let down = unsafe { GetAsyncKeyState(*vk) } < 0;
        if down && !was[index] {
            victory_mods::menu::key(*key);
            // Keyboard changes are saved on the same frame, not the next one.
            victory_mods::menu::autosave();
        }
        was[index] = down;
    }
}

/// Where the box sits on the frame, moved by dragging the mouse.
static MENU_BOX_X: AtomicI32 = AtomicI32::new(i32::MIN);
static MENU_BOX_Y: AtomicI32 = AtomicI32::new(i32::MIN);

/// A press in progress: where it started, where the cursor was, and whether it
/// has moved far enough to be a drag rather than a click.
struct Press {
    origin: (i32, i32),
    last: (i32, i32),
    moved: bool,
}

static DRAG: Mutex<Option<Press>> = Mutex::new(None);
/// A finished click, in the box's own pixels, waiting for the next frame.
static CLICK: Mutex<Option<(i32, i32)>> = Mutex::new(None);
/// Whether the right button went down since the last look.
static RIGHT_DOWN: AtomicBool = AtomicBool::new(false);

/// How far the cursor may move and still count as a click, in surface pixels.
const CLICK_SLOP: i32 = 4;

/// Whether our own window is in front, so a click on the desktop is not taken
/// for one on the menu.
fn ours_in_front() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let mut process = 0;
    // SAFETY: plain queries; room for the answer.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut process)) };
    process == std::process::id()
}

/// The right button: the back button, one page, or close at the root.
fn right_clicked() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_RBUTTON;
    // SAFETY: a plain query.
    let down = unsafe { GetAsyncKeyState(i32::from(VK_RBUTTON)) } < 0;
    if RIGHT_DOWN.swap(down, Ordering::Relaxed) || !down {
        return false;
    }
    ours_in_front()
}

fn take_click() -> Option<(i32, i32)> {
    CLICK.lock().ok().and_then(|mut click| click.take())
}

fn saved_box() -> Option<(i32, i32)> {
    let x = MENU_BOX_X.load(Ordering::Relaxed);
    let y = MENU_BOX_Y.load(Ordering::Relaxed);
    if x == i32::MIN || y == i32::MIN {
        return None;
    }
    Some((x, y))
}

fn box_path() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("VIctory").join("hydra_menu_box.pos")
}

fn load_box() {
    if let Ok(text) = std::fs::read_to_string(box_path()) {
        let mut parts = text.split_whitespace();
        if let (Some(x), Some(y)) = (parts.next(), parts.next()) {
            if let (Ok(x), Ok(y)) = (x.parse::<i32>(), y.parse::<i32>()) {
                MENU_BOX_X.store(x, Ordering::Relaxed);
                MENU_BOX_Y.store(y, Ordering::Relaxed);
            }
        }
    }
}

/// The cursor in the game's own surface pixels: through the client rectangle,
/// which absorbs window borders, DPI scaling and a window away from the corner.
fn cursor_in_surface(screen_w: u32, screen_h: u32) -> Option<(i32, i32)> {
    let mut cursor = POINT::default();
    if unsafe { GetCursorPos(&mut cursor) }.is_err() {
        return None;
    }
    {
        use windows::Win32::Graphics::Gdi::ClientToScreen;
        let window = unsafe { GetForegroundWindow() };
        let mut origin = POINT::default();
        let mut client = WRECT::default();
        if unsafe { ClientToScreen(window, &mut origin) }.as_bool()
            && unsafe { GetClientRect(window, &mut client) }.is_ok()
        {
            let cw = (client.right - client.left).max(1) as f32;
            let ch = (client.bottom - client.top).max(1) as f32;
            let sx = cw / screen_w.max(1) as f32;
            let sy = ch / screen_h.max(1) as f32;
            cursor.x = (((cursor.x - origin.x) as f32) / sx) as i32;
            cursor.y = (((cursor.y - origin.y) as f32) / sy) as i32;
        }
    }
    Some((cursor.x, cursor.y))
}

/// Where the cursor is inside the box, but only when it moved since the last
/// look: a resting mouse leaves the arrow keys in charge.
fn hover_point(box_w: u32, box_h: u32, screen_w: u32, screen_h: u32) -> Option<(i32, i32)> {
    static HOVER: Mutex<Option<(i32, i32)>> = Mutex::new(None);
    if !ours_in_front() {
        return None;
    }
    let (cx, cy) = cursor_in_surface(screen_w, screen_h)?;
    let (bx, by) = saved_box().unwrap_or((60, 60));
    let at = (cx - bx, cy - by);
    let mut last = HOVER.lock().ok()?;
    let inside = at.0 >= 0 && at.1 >= 0 && at.0 < box_w as i32 && at.1 < box_h as i32;
    if !inside {
        *last = None;
        return None;
    }
    if *last == Some(at) {
        return None;
    }
    *last = Some(at);
    Some(at)
}

/// Drags the box while the left button is held over it, and remembers where it
/// was left. The cursor is read from the system: this runs inside the present,
/// where there is no window to receive mouse messages.
fn drag_box(box_w: u32, box_h: u32, screen_w: u32, screen_h: u32) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_LBUTTON;
    if saved_box().is_none() {
        load_box();
    }
    if let Some((x, y)) = saved_box() {
        let gone = x >= screen_w as i32
            || y >= screen_h as i32
            || x + box_w as i32 <= 0
            || y + box_h as i32 <= 0;
        if gone {
            MENU_BOX_X.store(60, Ordering::Relaxed);
            MENU_BOX_Y.store(60, Ordering::Relaxed);
        }
    }
    let Some((cursor_x, cursor_y)) = cursor_in_surface(screen_w, screen_h) else {
        return;
    };
    let held = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) } < 0;
    let Ok(mut drag) = DRAG.lock() else { return };
    let (bx, by) = saved_box().unwrap_or((60, 60));
    if held {
        match drag.as_mut() {
            None => {
                // Only a press that begins over the box touches it; anywhere
                // else on the screen the menu stays put.
                let inside = cursor_x >= bx
                    && cursor_x < bx + box_w as i32
                    && cursor_y >= by
                    && cursor_y < by + box_h as i32;
                if inside {
                    *drag = Some(Press {
                        origin: (cursor_x, cursor_y),
                        last: (cursor_x, cursor_y),
                        moved: false,
                    });
                }
            }
            Some(press) => {
                if !press.moved
                    && (cursor_x - press.origin.0).abs() + (cursor_y - press.origin.1).abs()
                        > CLICK_SLOP
                {
                    press.moved = true;
                }
                if press.moved {
                    let x = (bx + cursor_x - press.last.0)
                        .clamp(0, (screen_w as i32 - box_w as i32).max(0));
                    let y = (by + cursor_y - press.last.1)
                        .clamp(0, (screen_h as i32 - box_h as i32).max(0));
                    MENU_BOX_X.store(x, Ordering::Relaxed);
                    MENU_BOX_Y.store(y, Ordering::Relaxed);
                }
                press.last = (cursor_x, cursor_y);
            }
        }
    } else if let Some(press) = drag.take() {
        if !press.moved {
            if let Ok(mut click) = CLICK.lock() {
                *click = Some((press.origin.0 - bx, press.origin.1 - by));
            }
        }
        if let Some((x, y)) = saved_box() {
            let path = box_path();
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, format!("{x} {y}"));
        }
    }
}

/// The typeface's colour for a line, from the same palette as the chrome.
fn left_colour(kind: Kind) -> [u8; 3] {
    modart::left_colour(kind)
}

/// The typeface's colour for the value column.
fn right_colour(kind: Kind) -> [u8; 3] {
    modart::right_colour(kind)
}

fn colourref(rgb: [u8; 3]) -> COLORREF {
    COLORREF(u32::from(rgb[0]) | (u32::from(rgb[1]) << 8) | (u32::from(rgb[2]) << 16))
}

/// GDI typeface into the RGBA picture: Bahnschrift SemiBold, the left column
/// and the right-aligned values, in the row kinds' colours.
fn gdi_rows(picture: &mut [u8], w: u32, h: u32, rows: &[modart::Row], lay: &modart::Layout) {
    // SAFETY: a private memory DC and a DIB of our own; every handle checked.
    unsafe {
        let screen = CreateCompatibleDC(None);
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut local = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        if let Ok(dib) = CreateDIBSection(Some(screen), &local, DIB_RGB_COLORS, &mut bits, None, 0)
        {
            if !bits.is_null() {
                let target = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
                for i in (0..(w * h * 4) as usize).step_by(4) {
                    target[i] = picture[i + 2];
                    target[i + 1] = picture[i + 1];
                    target[i + 2] = picture[i];
                    target[i + 3] = 255;
                }
                let previous = SelectObject(screen, dib.into());
                let face_name = victory_mods::menu::font_face();
                let face: Vec<u16> = format!("{face_name}\u{0}").encode_utf16().collect();
                let font = CreateFontW(
                    -(lay.line_h * 3 / 4),
                    0,
                    0,
                    0,
                    600,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_TT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    CLEARTYPE_QUALITY,
                    (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
                    PCWSTR(face.as_ptr()),
                );
                let old_font = SelectObject(screen, font.into());
                SetBkMode(screen, TRANSPARENT);
                let right_x = w as i32 - lay.pad;
                for (i, row) in rows.iter().enumerate() {
                    let y = lay.text_top + i as i32 * lay.line_h;
                    if !row.text.is_empty() {
                        let wide: Vec<u16> = row.text.encode_utf16().collect();
                        SetTextColor(screen, colourref(left_colour(row.kind)));
                        let _ = TextOutW(screen, lay.left, y, &wide);
                    }
                    if !row.right.is_empty() {
                        let wide: Vec<u16> = row.right.encode_utf16().collect();
                        let mut extent = SIZE::default();
                        let _ = GetTextExtentPoint32W(screen, &wide, &mut extent);
                        SetTextColor(screen, colourref(right_colour(row.kind)));
                        let _ = TextOutW(screen, right_x - extent.cx, y, &wide);
                    }
                }
                SelectObject(screen, old_font);
                let _ = DeleteObject(font.into());
                for i in (0..(w * h * 4) as usize).step_by(4) {
                    picture[i] = target[i + 2];
                    picture[i + 1] = target[i + 1];
                    picture[i + 2] = target[i];
                    picture[i + 3] = 255;
                }
                SelectObject(screen, previous);
                let _ = DeleteObject(dib.into());
            }
        }
        let _ = DeleteDC(screen);
    }
}

/// The menu's own type pass: wrap the panel's lines, then draw them.
fn paint_text(picture: &mut [u8], w: u32, h: u32, lines: &[victory_mods::menu::Line], unit: f32) {
    let lay = modart::layout(w, h, lines, unit);
    let rows = modart::wrap(lines, lay.columns);
    gdi_rows(picture, w, h, &rows, &lay);
}

/// Turns an RGBA picture into one upload's worth of pixels, in swap chain order.
fn picture_bytes(picture: &[u8], w: u32, h: u32, pitch: u32, order: [usize; 3]) -> Vec<u8> {
    let mut pixels = vec![0u8; pitch as usize * h as usize];
    for (row, chunk) in picture.chunks_exact(w as usize * 4).enumerate() {
        let to = row * pitch as usize;
        for (x, px) in chunk.chunks_exact(4).enumerate() {
            let spot = to + x * 4;
            pixels[spot] = px[order[0]];
            pixels[spot + 1] = px[order[1]];
            pixels[spot + 2] = px[order[2]];
            pixels[spot + 3] = 255;
        }
    }
    pixels
}

/// One picture's buffers, allocated once for the life of the frame size.
struct Surface {
    uploads: Vec<(ID3D12Resource, *mut u8)>,
    card: ID3D12Resource,
    turn: usize,
    fresh: bool,
    used: bool,
    pitch: u32,
    size: (u32, u32),
    format: DXGI_FORMAT,
}

// SAFETY: free-threaded resources, written only under the presenter's lock.
unsafe impl Send for Surface {}

impl Surface {
    fn new(host: &Host, size: (u32, u32), format: DXGI_FORMAT) -> Option<Surface> {
        let pitch = (size.0 * 4).next_multiple_of(256);
        let bytes = u64::from(pitch) * u64::from(size.1);
        let uploads = (0..SLOTS)
            .map(|_| host.upload_buffer(bytes))
            .collect::<Option<Vec<_>>>()?;
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut card: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a buffer.
        unsafe {
            host.device
                .CreateCommittedResource(
                    &heap,
                    D3D12_HEAP_FLAG_NONE,
                    &desc,
                    D3D12_RESOURCE_STATE_COMMON,
                    None,
                    &mut card,
                )
                .ok()?;
        }
        Some(Surface {
            uploads,
            card: card?,
            turn: 0,
            fresh: false,
            used: false,
            pitch,
            size,
            format,
        })
    }

    /// `picture` is `pitch * used_h` bytes in the swap chain's order.
    fn write(&mut self, picture: &[u8]) {
        self.turn = (self.turn + 1) % SLOTS;
        let (_, at) = self.uploads[self.turn];
        // SAFETY: an upload buffer of exactly this size, and a picture built for it.
        unsafe {
            std::ptr::copy_nonoverlapping(picture.as_ptr(), at, picture.len());
        }
        self.fresh = true;
    }

    fn copy(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        at: (i32, i32),
        picture_h: u32,
        (width, height): (u32, u32),
    ) {
        if at.0 >= width as i32 || at.1 >= height as i32 || at.0 <= -1 || at.1 <= -1 {
            return;
        }
        let at = (at.0.max(0) as u32, at.1.max(0) as u32);
        let w = self.size.0.min(width - at.0);
        let h = picture_h.min(self.size.1).min(height - at.1);
        // SAFETY: an open list and live resources; the box lies within both.
        unsafe {
            if std::mem::take(&mut self.fresh) {
                if std::mem::replace(&mut self.used, true) {
                    list.ResourceBarrier(&[transition(
                        &self.card,
                        D3D12_RESOURCE_STATE_COPY_SOURCE,
                        D3D12_RESOURCE_STATE_COPY_DEST,
                    )]);
                }
                list.CopyResource(&self.card, &self.uploads[self.turn].0);
                list.ResourceBarrier(&[transition(
                    &self.card,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                )]);
            }
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&self.card),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: self.format,
                            Width: self.size.0,
                            Height: self.size.1,
                            Depth: 1,
                            RowPitch: self.pitch,
                        },
                    },
                },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(back),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    SubresourceIndex: 0,
                },
            };
            let part = D3D12_BOX {
                left: 0,
                top: 0,
                front: 0,
                right: w,
                bottom: h,
                back: 1,
            };
            list.CopyTextureRegion(&to, at.0, at.1, 0, &from, Some(&part));
        }
    }
}

fn swap_order(format: DXGI_FORMAT) -> Option<[usize; 3]> {
    match format {
        DXGI_FORMAT_R8G8B8A8_UNORM => Some([0, 1, 2]),
        DXGI_FORMAT_B8G8R8A8_UNORM => Some([2, 1, 0]),
        _ => None,
    }
}

pub(super) struct ModPanel {
    surface: Option<Surface>,
    /// Surfaces replaced by a frame-size change stay alive: a queued command
    /// list may still be reading them, and D3D12 will not wait.
    retired: Vec<Surface>,
    painted: Option<String>,
    settings_ready: bool,
    release_was_down: bool,
}

impl ModPanel {
    pub(super) fn new() -> ModPanel {
        ModPanel {
            surface: None,
            retired: Vec::new(),
            painted: None,
            settings_ready: false,
            release_was_down: false,
        }
    }

    /// Draws the panel over `back` when the menu is open.
    pub(super) fn draw(
        &mut self,
        menu: &mut super::menu::Menu,
        host: &Host,
        list: &HostList,
        back: &ID3D12Resource,
        (width, height): (u32, u32),
        format: DXGI_FORMAT,
    ) {
        poll_keys();
        poll_pad();
        // F5 while the panel is open hands the mouse and keyboard to the title
        // and takes them back; the panel stays up either way, so the same key
        // can be used to look at what the menu is doing to the game.
        let f5 = unsafe { GetAsyncKeyState(0x74) } < 0;
        if victory_mods::menu::visible() {
            if f5 && !self.release_was_down {
                let next = !crate::MENU_RELEASES_INPUT.load(Ordering::Relaxed);
                crate::MENU_RELEASES_INPUT.store(next, Ordering::Relaxed);
                victory_mods::pedpool::notify(if next {
                    "Input: game — F5 switches to the menu"
                } else {
                    "Input: menu — F5 switches to the game"
                });
            }
        } else {
            crate::MENU_RELEASES_INPUT.store(false, Ordering::Relaxed);
        }
        self.release_was_down = f5;
        // While this panel is up it owns the keyboard, mouse and physical pad,
        // so the title sees neither arrows, clicks nor controller navigation
        // (a click would otherwise be LMB = RT under `VICTORY_KBM_GTA`). The
        // flag is Hydra's own, the one its menu used. Closed, nothing is
        // suppressed.
        crate::SETTINGS_MENU_OPEN.store(victory_mods::menu::visible(), Ordering::Relaxed);
        // The size the title actually presents, read from the back buffer it
        // hands us; shown on Hydra > Hydra Output so the number is never a
        // guess.
        let presented = unsafe { back.GetDesc() };
        victory_mods::menu::set_readout(
            "frame",
            format!("{}x{}", presented.Width, presented.Height),
        );
        // Once per size, a line in %LOCALAPPDATA%\VIctory so the presented
        // size can be checked from outside the title.
        static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let key = (presented.Width << 32) | u64::from(presented.Height);
        if LAST.swap(key, Ordering::Relaxed) != key {
            let base = std::env::var_os("LOCALAPPDATA")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            let dir = base.join("VIctory");
            let _ = std::fs::create_dir_all(&dir);
            let text = format!(
                "back buffer {}x{}\nVICTORY_OUTPUT={}\nVICTORY_RENDER_SCALE={}\n",
                presented.Width,
                presented.Height,
                std::env::var("VICTORY_OUTPUT").unwrap_or_default(),
                std::env::var("VICTORY_RENDER_SCALE").unwrap_or_default(),
            );
            let _ = std::fs::write(dir.join("hydra-output.txt"), text);
        }
        if !self.settings_ready {
            modsettings::install(menu);
            self.settings_ready = true;
        }
        if !victory_mods::menu::visible() || width == 0 || height == 0 {
            return;
        }
        modsettings::sync(menu);
        let Some(order) = swap_order(format) else {
            return;
        };
        if right_clicked() {
            victory_mods::menu::key(Key::Esc);
            victory_mods::menu::autosave();
        }
        // The panel's base size on the same output: 378 units wide at a
        // 540-line screen, times the menu's own
        // "Menu scale" switch (0.25x to 3x). At 1080p and 1x that is 756 px
        // and 34 px lines; the old 660 x height/720 was 990 px with 25 px
        // lines, which is what made it look like a blown-up 720p panel.
        let base = (height / 540).max(1) as f32;
        let factor = match victory_mods::menu::choice("render.scale") {
            Some("0.25x") => 0.25,
            Some("0.5x") => 0.5,
            Some("0.75x") => 0.75,
            Some("1.5x") => 1.5,
            Some("2x") => 2.0,
            Some("2.5x") => 2.5,
            Some("3x") => 3.0,
            _ => 1.0,
        };
        let unit = base * factor;
        let width_factor = victory_mods::menu::width_factor().clamp(0.5, 2.0);
        let panel_w = ((378.0 * unit * width_factor).round().max(64.0) as u32).min(width.max(64));
        let (lines, first_entry, entry_count) = modart::fitted_lines(panel_w, height, unit);
        if lines.is_empty() {
            return;
        }
        let lay = modart::layout(panel_w, height, &lines, unit);
        let panel_h = (lay.panel_h as u32)
            .max(1)
            .min(height.saturating_sub(24))
            .max(1);

        let size = (panel_w, panel_h);
        let stale = self
            .surface
            .as_ref()
            .map(|s| s.size != size || s.format != format)
            .unwrap_or(true);
        if stale {
            if let Some(old) = self.surface.take() {
                self.retired.push(old);
            }
            self.surface = Surface::new(host, size, format);
            self.painted = None;
        }
        let Some(surface) = self.surface.as_mut() else {
            return;
        };

        // The box's size, not the screen's: this rectangle is the drag handle.
        drag_box(panel_w, panel_h, width, height);
        let saved = saved_box().unwrap_or((60, 60));
        // Free keeps the dragged box; the position rows snap it to an edge.
        let at = match victory_mods::menu::choice("menu.pos.x") {
            Some("left") => (16, saved.1),
            Some("center") => (((width as i32 - panel_w as i32) / 2).max(0), saved.1),
            Some("right") => ((width as i32 - panel_w as i32 - 16).max(0), saved.1),
            _ => saved,
        };
        let at = match victory_mods::menu::choice("menu.pos.y") {
            Some("top") => (at.0, 16),
            Some("middle") => (at.0, ((height as i32 - panel_h as i32) / 2).max(0)),
            Some("bottom") => (at.0, (height as i32 - panel_h as i32 - 16).max(0)),
            _ => at,
        };

        // A click lands on the row under it and does what Enter would; a mouse
        // that moved highlights the row it is over. Line 0 is the breadcrumb, so
        // the entry is one less than the line.
        let rows = modart::wrap(&lines, lay.columns);
        let entry_at = |cy: i32| -> Option<usize> {
            if cy < lay.text_top {
                return None;
            }
            let row = ((cy - lay.text_top) / lay.line_h.max(1)) as usize;
            let local = rows.get(row)?.line.checked_sub(1)?;
            (local < entry_count).then_some(first_entry + local)
        };
        if let Some((_, cy)) = take_click() {
            if let Some(entry) = entry_at(cy) {
                victory_mods::menu::click(entry);
                victory_mods::menu::autosave();
            }
        }
        if let Some((_, hy)) = hover_point(panel_w, panel_h, width, height) {
            if let Some(entry) = entry_at(hy) {
                victory_mods::menu::point_at(entry);
            }
        }

        let frame = banner_frame();
        let mut key = String::with_capacity(256);
        for line in &lines {
            key.push_str(&line.text);
            key.push('\u{1}');
            key.push_str(&line.right);
            key.push('\u{2}');
        }
        key.push_str(&format!("{panel_w}x{panel_h}/{frame}"));

        if self.painted.as_deref() != Some(key.as_str()) {
            // Chrome without type: GDI writes the type over it afterwards.
            let mut picture = modart::rasterise_chrome(panel_w, panel_h, &lines, unit);
            modart::draw_header(
                &mut picture,
                panel_w as usize,
                panel_h as usize,
                frame,
                lay.header_h.max(0) as usize,
            );
            modart::draw_particles(
                &mut picture,
                panel_w as usize,
                panel_h as usize,
                lay.header_h.max(0) as usize,
            );
            modart::draw_border(&mut picture, panel_w as usize, panel_h as usize);
            paint_text(&mut picture, panel_w, panel_h, &lines, unit);
            let pixels = picture_bytes(&picture, panel_w, panel_h, surface.pitch, order);
            surface.write(&pixels);
            self.painted = Some(key);
        }

        surface.copy(&list.list, back, at, panel_h, (width, height));
    }
}

#[cfg(test)]
mod dump {
    /// Renders chrome plus the GDI typeface to a raw file, without the title.
    #[test]
    fn dump_gdi() {
        if std::env::var_os("MODPANEL_DUMP").is_none() {
            return;
        }
        victory_mods::menu::install_default();
        let lines = victory_mods::menu::lines();
        let (w, unit) = (756u32, 2.0f32);
        let lay = super::modart::layout(w, 1080, &lines, unit);
        let h = lay.panel_h as u32;
        let mut px = super::modart::rasterise_chrome(w, h, &lines, unit);
        super::modart::draw_header(
            &mut px,
            w as usize,
            h as usize,
            0,
            lay.header_h.max(0) as usize,
        );
        super::modart::draw_particles(
            &mut px,
            w as usize,
            h as usize,
            lay.header_h.max(0) as usize,
        );
        super::modart::draw_border(&mut px, w as usize, h as usize);
        super::paint_text(&mut px, w, h, &lines, unit);
        let dir = std::env::temp_dir();
        std::fs::write(dir.join("modpanel.rgba"), &px).unwrap();
        std::fs::write(dir.join("modpanel.size"), format!("{w} {h}")).unwrap();
    }
}

/// The FPS box: dark plate, accent rule, ten seconds of trace and
/// three lines of type. Its own buffers, so it never touches the menu's.
pub(super) struct HudPanel {
    surface: Option<Surface>,
    retired: Vec<Surface>,
    painted: Option<String>,
    history: Vec<f32>,
    frames: u32,
    since: std::time::Instant,
    seq: u64,
}

impl HudPanel {
    pub(super) fn new() -> HudPanel {
        HudPanel {
            surface: None,
            retired: Vec::new(),
            painted: None,
            history: Vec::new(),
            frames: 0,
            since: std::time::Instant::now(),
            seq: 0,
        }
    }

    pub(super) fn draw(
        &mut self,
        host: &Host,
        list: &HostList,
        back: &ID3D12Resource,
        (width, height): (u32, u32),
        format: DXGI_FORMAT,
    ) {
        let toast = victory_mods::pedpool::toast();
        let fps_on = victory_mods::menu::toggle("overlay.fps");
        // A notification is drawn over whatever is on screen, panel included;
        // the FPS box only when the panel is closed and it is switched on.
        if toast.is_none() && (victory_mods::menu::visible() || !fps_on) {
            return;
        }
        let Some(order) = swap_order(format) else {
            return;
        };
        self.frames += 1;
        let elapsed = self.since.elapsed();
        if elapsed >= std::time::Duration::from_millis(200) {
            let fps = self.frames as f32 / elapsed.as_secs_f32().max(0.001);
            self.frames = 0;
            self.since = std::time::Instant::now();
            self.history.push(fps);
            // Ten seconds of it, five samples a second.
            if self.history.len() > 50 {
                self.history.remove(0);
            }
            self.seq += 1;
        }
        let fps = self.history.last().copied().unwrap_or(0.0);
        if fps <= 0.0 && toast.is_none() {
            return;
        }
        let ms = 1000.0 / fps;
        let lowest = self.history.iter().copied().fold(f32::MAX, f32::min);
        let highest = self.history.iter().copied().fold(0.0f32, f32::max);
        let average = self.history.iter().sum::<f32>() / self.history.len().max(1) as f32;
        let scale = if toast.is_some() {
            match victory_mods::menu::choice("overlay.toast.scale") {
                Some("small") => 2,
                Some("large") => 4,
                _ => 3,
            }
        } else {
            match victory_mods::menu::choice("overlay.size") {
                Some("small") => 2,
                Some("large") => 4,
                Some("extra large") => 6,
                _ => 3,
            }
        };
        let lines = match toast.clone() {
            Some(text) => vec![victory_mods::menu::Line {
                text,
                right: String::new(),
                kind: Kind::Title,
            }],
            None => vec![
                victory_mods::menu::Line {
                    text: format!("{fps:.0} FPS"),
                    right: String::new(),
                    kind: Kind::Title,
                },
                victory_mods::menu::Line {
                    text: format!("FRAME {ms:.1} MS"),
                    right: String::new(),
                    kind: Kind::Note,
                },
                victory_mods::menu::Line {
                    text: format!("AVG {average:.0}  MIN {lowest:.0}  MAX {highest:.0}"),
                    right: String::new(),
                    kind: Kind::Note,
                },
            ],
        };
        let lay = if toast.is_some() {
            modart::toast_layout(&lines, scale)
        } else {
            modart::hud_layout(&lines, scale)
        };
        let w = lay.panel_w.max(1) as u32;
        let h = lay.panel_h.max(1) as u32;
        let size = (w, h);
        let stale = self
            .surface
            .as_ref()
            .map(|s| s.size != size || s.format != format)
            .unwrap_or(true);
        if stale {
            if let Some(old) = self.surface.take() {
                self.retired.push(old);
            }
            self.surface = Surface::new(host, size, format);
            self.painted = None;
        }
        let Some(surface) = self.surface.as_mut() else {
            return;
        };
        let key = format!("{}/{}/{toast:?}", lay.scale, self.seq);
        if self.painted.as_deref() != Some(key.as_str()) {
            let mut picture = if toast.is_some() {
                modart::rasterise_toast(w, h, lay.scale)
            } else {
                modart::rasterise_hud(w, h, &self.history, lines.len(), lay.scale)
            };
            let rows: Vec<modart::Row> = lines
                .iter()
                .map(|line| modart::Row {
                    line: 0,
                    text: line.text.clone(),
                    right: String::new(),
                    kind: line.kind,
                })
                .collect();
            gdi_rows(&mut picture, w, h, &rows, &lay);
            let pixels = picture_bytes(&picture, w, h, surface.pitch, order);
            surface.write(&pixels);
            self.painted = Some(key);
        }
        let margin = 18;
        // A notification sits centred at the top for its moment; the FPS box
        // keeps the corner it was given.
        let (x, y) = if toast.is_some() {
            ((width as i32 - w as i32) / 2, margin)
        } else {
            match victory_mods::menu::choice("overlay.corner") {
                Some("top right") => (width as i32 - w as i32 - margin, margin),
                Some("bottom left") => (margin, height as i32 - h as i32 - margin),
                Some("bottom right") => (
                    width as i32 - w as i32 - margin,
                    height as i32 - h as i32 - margin,
                ),
                _ => (margin, margin),
            }
        };
        surface.copy(&list.list, back, (x.max(0), y.max(0)), h, (width, height));
    }
}

#[cfg(test)]
mod pad_input {
    use super::*;

    #[test]
    fn dpad_and_face_buttons_map_to_menu_keys() {
        let keys = pad_edges(
            XINPUT_GAMEPAD_DPAD_UP
                | XINPUT_GAMEPAD_DPAD_DOWN
                | XINPUT_GAMEPAD_DPAD_LEFT
                | XINPUT_GAMEPAD_DPAD_RIGHT
                | XINPUT_GAMEPAD_A
                | XINPUT_GAMEPAD_B,
            0,
        );
        assert_eq!(
            keys,
            vec![
                Key::Up,
                Key::Down,
                Key::Left,
                Key::Right,
                Key::Enter,
                Key::Esc,
            ]
        );
    }

    #[test]
    fn held_buttons_do_not_repeat() {
        assert!(pad_edges(XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_A).is_empty());
        assert_eq!(pad_edges(XINPUT_GAMEPAD_A, 0), vec![Key::Enter]);
    }

    #[test]
    fn opening_chord_needs_both_shoulders() {
        assert_eq!(
            PAD_CHORD,
            XINPUT_GAMEPAD_LEFT_SHOULDER | XINPUT_GAMEPAD_RIGHT_SHOULDER
        );
        assert_ne!(XINPUT_GAMEPAD_LEFT_SHOULDER & PAD_CHORD, PAD_CHORD);
        assert_eq!(PAD_CHORD & PAD_CHORD, PAD_CHORD);
    }
}

#[cfg(test)]
mod dump_hud {
    /// Renders the ported FPS box from sample frames, without the title.
    #[test]
    fn dump_hud() {
        if std::env::var_os("MODHUD_DUMP").is_none() {
            return;
        }
        let scale = 3;
        let lines = vec![
            victory_mods::menu::Line {
                text: "59 FPS".to_owned(),
                right: String::new(),
                kind: victory_mods::menu::Kind::Title,
            },
            victory_mods::menu::Line {
                text: "FRAME 16.9 MS".to_owned(),
                right: String::new(),
                kind: victory_mods::menu::Kind::Note,
            },
            victory_mods::menu::Line {
                text: "AVG 58  MIN 41  MAX 62".to_owned(),
                right: String::new(),
                kind: victory_mods::menu::Kind::Note,
            },
        ];
        let lay = super::modart::hud_layout(&lines, scale);
        let (w, h) = (lay.panel_w as u32, lay.panel_h as u32);
        let history: Vec<f32> = (0..40)
            .map(|i| 52.0 + (i as f32 * 0.7).sin() * 8.0)
            .collect();
        let mut px = super::modart::rasterise_hud(w, h, &history, lines.len(), scale);
        let rows: Vec<super::modart::Row> = lines
            .iter()
            .map(|l| super::modart::Row {
                line: 0,
                text: l.text.clone(),
                right: String::new(),
                kind: l.kind,
            })
            .collect();
        super::gdi_rows(&mut px, w, h, &rows, &lay);
        let dir = std::env::temp_dir();
        std::fs::write(dir.join("modhud.rgba"), &px).unwrap();
        std::fs::write(dir.join("modhud.size"), format!("{w} {h}")).unwrap();
    }
}

#[cfg(test)]
mod dump_hydra {
    use victory_mods::keys::Key;
    use victory_mods::menu;

    /// The Hydra page as the panel draws it, without the title.
    #[test]
    fn dump_hydra_page() {
        if std::env::var_os("MODHYDRA_DUMP").is_none() {
            return;
        }
        menu::install_default();
        let mut hydra = super::super::menu::Menu::new();
        super::super::modsettings::install(&mut hydra);
        menu::key(Key::F8);
        // Home, then Self and Vehicles before Hydra in the root.
        for _ in 0..2 {
            menu::key(Key::Down);
        }
        menu::key(Key::Enter);
        let lines = menu::lines();
        let (w, unit) = (756u32, 2.0f32);
        let lay = super::modart::layout(w, 1080, &lines, unit);
        let h = lay.panel_h as u32;
        let mut px = super::modart::rasterise_chrome(w, h, &lines, unit);
        super::modart::draw_header(
            &mut px,
            w as usize,
            h as usize,
            0,
            lay.header_h.max(0) as usize,
        );
        super::modart::draw_particles(
            &mut px,
            w as usize,
            h as usize,
            lay.header_h.max(0) as usize,
        );
        super::modart::draw_border(&mut px, w as usize, h as usize);
        super::paint_text(&mut px, w, h, &lines, unit);
        let dir = std::env::temp_dir();
        std::fs::write(dir.join("modhydra.rgba"), &px).unwrap();
        std::fs::write(dir.join("modhydra.size"), format!("{w} {h}")).unwrap();
        std::fs::write(
            dir.join("modhydra.lines"),
            lines
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>()
                .join(
                    "
",
                ),
        )
        .unwrap();
    }
}
