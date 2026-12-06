//! Hydra's GTA-style keyboard + mouse stand-in pad and mouse-look lock, shared
//! by every runtime the Buns menu is built into.
//!
//! The title reads pads, so a keyboard/mouse player is fed a synthetic pad:
//! keys press buttons and the left stick, the mouse drives the right stick,
//! LMB/RMB are the triggers and MMB is RB (`VICTORY_KBM_GTA`, on here; `=0`
//! turns it off, `VICTORY_MOUSE_SENS` and `VICTORY_MOUSE_INVERT_Y` tune the
//! look). Backtick/tilde locks mouse-look, Esc/P releases it, and the Windows key
//! is swallowed by a low-level hook so the Start menu never opens. This is the
//! same table, smoothing and lock behaviour Hydra's `gameinput` uses.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, ClipCursor, DispatchMessageW, GetClientRect, GetCursorPos, GetForegroundWindow,
    GetMessageW, GetWindowThreadProcessId, SetCursorPos, SetWindowsHookExW, ShowCursor,
    TranslateMessage, UnhookWindowsHookEx, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP,
    WM_SYSKEYDOWN, WM_SYSKEYUP,
};

/// Gamepad buttons; the title maps each bit to one of its pad buttons. The
/// same layout as every runtime's `PadState`.
const MENU: u32 = 0x1;
const VIEW: u32 = 0x2;
const A: u32 = 0x4;
const B: u32 = 0x8;
const X: u32 = 0x10;
const Y: u32 = 0x20;
const UP: u32 = 0x40;
const DOWN: u32 = 0x80;
const LEFT: u32 = 0x100;
const RIGHT: u32 = 0x200;
const LEFT_SHOULDER: u32 = 0x400;
const RIGHT_SHOULDER: u32 = 0x800;
const LEFT_STICK: u32 = 0x1000;
const RIGHT_STICK: u32 = 0x2000;

/// Hydra's GTA keyboard table, target for target: the user's own PadForge
/// "ReBuns" profile. Left stick stays W/A/S/D; the right stick is the mouse
/// (or I/J/K/L); triggers come from LMB (RT) and RMB (LT), MMB is RB.
const GTA_BUTTONS: [(i32, u32); 24] = [
    (0x1B, MENU),           // Esc: pause menu (Start)
    (0xBC, MENU),           // , : pause menu (Start)
    (0x08, B),              // Backspace: cancel / back (B)
    (0x09, LEFT_SHOULDER),  // Tab: weapon wheel / holster (LB)
    (b'Q' as i32, LEFT_SHOULDER),
    (b'E' as i32, RIGHT_SHOULDER),
    (b'R' as i32, X),
    (b'T' as i32, RIGHT),
    (0x0D, A),              // Enter: accept (A)
    (0x20, A),              // Space: jump / climb (A)
    (0xA2, RIGHT_STICK),    // Left Ctrl: crouch / look behind (R3)
    (b'C' as i32, RIGHT_STICK),
    (b'F' as i32, Y),
    (0xA0, LEFT_STICK),     // Left Shift: run / sprint (L3)
    (b'Z' as i32, DOWN),
    (b'X' as i32, B),
    (b'V' as i32, VIEW),
    (b'M' as i32, VIEW),
    (b'B' as i32, UP),
    (b'N' as i32, LEFT),
    (0x26, UP),             // arrows
    (0x28, DOWN),
    (0x25, LEFT),
    (0x27, RIGHT),
];

/// A gamepad reading in the layout every runtime's `PadState` uses.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pad {
    pub buttons: u32,
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub left_x: f32,
    pub left_y: f32,
    pub right_x: f32,
    pub right_y: f32,
}

impl Pad {
    /// Two readings as one: buttons of both, and of each axis the one pushed
    /// further (Hydra's `merged`).
    pub fn merged(mut self, other: Pad) -> Pad {
        fn further(a: f32, b: f32) -> f32 {
            if b.abs() > a.abs() { b } else { a }
        }
        self.buttons |= other.buttons;
        self.left_trigger = further(self.left_trigger, other.left_trigger);
        self.right_trigger = further(self.right_trigger, other.right_trigger);
        self.left_x = further(self.left_x, other.left_x);
        self.left_y = further(self.left_y, other.left_y);
        self.right_x = further(self.right_x, other.right_x);
        self.right_y = further(self.right_y, other.right_y);
        self
    }
}

/// Exponentially smoothed mouse-delta to right-stick velocity converter, with
/// Hydra's constants: 0.022 base sensitivity, 45 ms half-life and a 0.015
/// resting deadzone, so a flick survives a slow next frame.
#[derive(Debug, Default)]
pub struct MouseLook {
    vx: f32,
    vy: f32,
}

impl MouseLook {
    const BASE_SENS: f32 = 0.022;
    const HALF_LIFE_SECS: f32 = 0.045;
    const DEADZONE: f32 = 0.015;

    pub fn reset(&mut self) {
        self.vx = 0.0;
        self.vy = 0.0;
    }

    pub fn stick(&self) -> (f32, f32) {
        (self.vx, self.vy)
    }

    pub fn step(&mut self, dx: i32, dy: i32, dt: Duration, sens: f32, invert_y: bool) -> (f32, f32) {
        let dt_secs = dt.as_secs_f32().clamp(0.001, 0.25);
        let decay = 0.5_f32.powf(dt_secs / Self::HALF_LIFE_SECS);
        let scale = Self::BASE_SENS * sens;
        let y_sign = if invert_y { 1.0 } else { -1.0 };
        self.vx = (self.vx * decay + dx as f32 * scale).clamp(-1.0, 1.0);
        self.vy = (self.vy * decay + dy as f32 * scale * y_sign).clamp(-1.0, 1.0);
        if dx == 0 && self.vx.abs() < Self::DEADZONE {
            self.vx = 0.0;
        }
        if dy == 0 && self.vy.abs() < Self::DEADZONE {
            self.vy = 0.0;
        }
        (self.vx, self.vy)
    }
}

/// Whether the stand-in pad feeds the title. On unless `VICTORY_KBM_GTA=0`
/// (Hydra opts in with `=1`; the fork runtimes are the keyboard/mouse builds,
/// so their default is on and the value still turns it off).
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| match std::env::var("VICTORY_KBM_GTA") {
        Ok(value) => !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "no" | "off"
        ),
        Err(_) => true,
    })
}

fn mouse_sens() -> f32 {
    static SENS: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *SENS.get_or_init(|| {
        std::env::var("VICTORY_MOUSE_SENS")
            .ok()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(1.0)
    })
}

fn mouse_invert_y() -> bool {
    static INVERT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *INVERT.get_or_init(|| {
        std::env::var("VICTORY_MOUSE_INVERT_Y")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
    })
}

fn down(vk: i32) -> bool {
    // SAFETY: plain async key state query.
    (unsafe { GetAsyncKeyState(vk) }) < 0
}

/// Keyboard alone: the GTA table's buttons, W/A/S/D on the left stick and
/// I/J/K/L on the right (Hydra's `fallback_for(keys, true)`). Injected for
/// tests.
pub fn keyboard_pad(held: &dyn Fn(i32) -> bool) -> Pad {
    let on = |vk: i32| if held(vk) { 1.0 } else { 0.0 };
    Pad {
        buttons: GTA_BUTTONS
            .iter()
            .filter(|(vk, _)| held(*vk))
            .fold(0, |all, (_, bit)| all | bit),
        left_trigger: 0.0,
        right_trigger: 0.0,
        left_x: on(b'D' as i32) - on(b'A' as i32),
        left_y: on(b'W' as i32) - on(b'S' as i32),
        right_x: on(b'L' as i32) - on(b'J' as i32),
        right_y: on(b'I' as i32) - on(b'K' as i32),
    }
}

struct Inner {
    lock: bool,
    look: MouseLook,
    anchor: Option<(i32, i32)>,
    last: Option<Instant>,
    toggle_was: bool,
    esc_was: bool,
    hidden: bool,
}

static STATE: Mutex<Inner> = Mutex::new(Inner {
    lock: false,
    look: MouseLook { vx: 0.0, vy: 0.0 },
    anchor: None,
    last: None,
    toggle_was: false,
    esc_was: false,
    hidden: false,
});

static LOCKED: AtomicBool = AtomicBool::new(false);
static WIN_TOGGLE: AtomicBool = AtomicBool::new(false);
/// The Windows key is held. Auto-repeat keydowns set the toggle only once.
static WIN_DOWN: AtomicBool = AtomicBool::new(false);
/// The look was locked when the Buns panel opened, so closing it restores the
/// lock instead of silently leaving the player unlocked.
static PANEL_WAS_LOCKED: AtomicBool = AtomicBool::new(false);

/// Whether mouse-look is locked right now (read by the panel's readout).
pub fn locked() -> bool {
    LOCKED.load(Ordering::Relaxed)
}

fn state() -> std::sync::MutexGuard<'static, Inner> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Swallows the Windows keys so pressing one toggles the lock instead of
/// opening the Start menu. One hook thread for the process, as Hydra installs.
pub fn install() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::thread::Builder::new()
            .name("buns-kbm-hook".to_owned())
            .spawn(|| unsafe {
                let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), std::ptr::null_mut(), 0);
                if hook.is_null() {
                    tracing::warn!("the Windows key hook could not be installed");
                    return;
                }
                let mut message = std::mem::zeroed::<MSG>();
                while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                let _ = UnhookWindowsHookEx(hook);
            })
            .ok();
    });
}

/// Records one Windows-key message. A repeated keydown is one press.
fn note_windows_key(wparam: usize) {
    if wparam == WM_KEYDOWN as usize || wparam == WM_SYSKEYDOWN as usize {
        if !WIN_DOWN.swap(true, Ordering::AcqRel) {
            WIN_TOGGLE.store(true, Ordering::Release);
        }
    } else if wparam == WM_KEYUP as usize || wparam == WM_SYSKEYUP as usize {
        WIN_DOWN.store(false, Ordering::Release);
    }
}

unsafe extern "system" fn keyboard_hook(code: i32, wparam: usize, lparam: isize) -> isize {
    if code >= 0 {
        let vk = unsafe { (*(lparam as *const KbdLlHook)).vk_code };
        // Only the game's own foreground window may swallow Start. The old
        // fork hook did the same; a global swallow would break Alt-Tab.
        if (vk == 0x5B || vk == 0x5C) && foreground_ours() {
            note_windows_key(wparam);
            return 1;
        }
    }
    // SAFETY: the next hook in the chain, as the API asks.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

#[repr(C)]
struct KbdLlHook {
    vk_code: u32,
    scan_code: u32,
    flags: u32,
    time: u32,
    extra: usize,
}

fn set_lock(inner: &mut Inner, locked: bool) {
    if inner.lock == locked {
        return;
    }
    inner.lock = locked;
    LOCKED.store(locked, Ordering::Release);
    inner.look.reset();
    inner.anchor = None;
    inner.last = None;
    if locked {
        if !inner.hidden {
            // SAFETY: shows/hides this process's cursor, balanced by `hidden`.
            unsafe { ShowCursor(0) };
            inner.hidden = true;
        }
    } else if inner.hidden {
        unsafe { ShowCursor(1) };
        inner.hidden = false;
        // SAFETY: releases a clip this module set.
        unsafe { ClipCursor(std::ptr::null()) };
    }
    tracing::info!(locked, "kbm: mouse look lock");
}

fn release(inner: &mut Inner) {
    set_lock(inner, false);
    inner.toggle_was = false;
}

fn client(game: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    // SAFETY: a valid initialized RECT.
    if unsafe { GetClientRect(game, &mut rect) } == 0 {
        return None;
    }
    if rect.right - rect.left < 64 || rect.bottom - rect.top < 64 {
        return None;
    }
    let mut origin = POINT { x: rect.left, y: rect.top };
    if unsafe { windows_sys::Win32::Graphics::Gdi::ClientToScreen(game, &mut origin) } == 0 {
        return None;
    }
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    Some(RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + w,
        bottom: origin.y + h,
    })
}

/// Runs the lock once a frame: backtick/tilde toggle, Esc/P release, cursor
/// clipped to the title's client and recentred while locked. `open` is the
/// Buns panel: the panel owns the cursor, so a locked look is released while
/// it is up and restored when it closes. (F2 used to lock too; it is TEST ALL
/// now.)
pub fn poll(game: Option<HWND>, open: bool) {
    if !enabled() {
        return;
    }
    install();
    let mut inner = state();
    // Recover the latch if a keyup was missed (focus loss, hook restart).
    if !down(0x5B) && !down(0x5C) {
        WIN_DOWN.store(false, Ordering::Relaxed);
    }
    let toggle = down(0xC0) || WIN_TOGGLE.swap(false, Ordering::AcqRel);
    let edge = toggle && !inner.toggle_was;
    inner.toggle_was = toggle;
    if edge && !open && game.is_some() {
        let next = !inner.lock;
        set_lock(&mut inner, next);
    }
    if open {
        if inner.lock && game.is_some() && foreground_ours() {
            PANEL_WAS_LOCKED.store(true, Ordering::Relaxed);
        }
        release(&mut inner);
        return;
    }
    if game.is_none() || !foreground_ours() {
        PANEL_WAS_LOCKED.store(false, Ordering::Relaxed);
        release(&mut inner);
        return;
    }
    let restored = PANEL_WAS_LOCKED.swap(false, Ordering::Relaxed);
    if restored {
        // The panel was opened while the look was locked. Closing it puts the
        // player back in the same state, as Hydra does.
        set_lock(&mut inner, true);
    }
    let Some(game) = game else {
        return;
    };
    // Esc/P unlocks on the press edge. A held Esc that just closed the panel
    // must not immediately unlock the state the panel restored.
    let escape = down(0x1B) || down(b'P' as i32);
    if inner.lock && !restored && escape && !inner.esc_was {
        release(&mut inner);
        inner.esc_was = escape;
        return;
    }
    inner.esc_was = escape;
    if !inner.lock {
        return;
    }
    let Some(clip) = client(game) else {
        release(&mut inner);
        return;
    };
    // SAFETY: a client rectangle of our own window.
    unsafe { ClipCursor(&clip) };
    let cx = clip.left + (clip.right - clip.left) / 2;
    let cy = clip.top + (clip.bottom - clip.top) / 2;
    let mut pos = POINT::default();
    // SAFETY: valid POINT.
    if unsafe { GetCursorPos(&mut pos) } == 0 {
        release(&mut inner);
        return;
    }
    let (dx, dy) = inner
        .anchor
        .map_or((0, 0), |anchor: (i32, i32)| (pos.x - anchor.0, pos.y - anchor.1));
    // SAFETY: recenters inside our own foreground window.
    if unsafe { SetCursorPos(cx, cy) } != 0 {
        let mut settled = POINT::default();
        if unsafe { GetCursorPos(&mut settled) } != 0 {
            inner.anchor = Some((settled.x, settled.y));
        } else {
            inner.anchor = Some((cx, cy));
        }
    }
    let now = Instant::now();
    let dt = inner
        .last
        .replace(now)
        .map_or(Duration::from_millis(8), |prev| now.saturating_duration_since(prev));
    inner
        .look
        .step(dx, dy, dt, mouse_sens(), mouse_invert_y());
}

/// The stand-in reading for pad slot 0, merged by the runtime's `pad()`: the
/// keyboard's buttons and sticks, the mouse's look and its three buttons.
pub fn sample(slot: usize) -> Option<Pad> {
    if slot != 0 || !enabled() {
        return None;
    }
    let mut pad = keyboard_pad(&down);
    {
        let inner = state();
        let (vx, vy) = inner.look.stick();
        // Of the keyboard and the mouse, the one pushed further.
        if vx.abs() > pad.right_x.abs() {
            pad.right_x = vx;
        }
        if vy.abs() > pad.right_y.abs() {
            pad.right_y = vy;
        }
    }
    if down(0x01) {
        pad.right_trigger = 1.0; // LMB: shoot / attack / gas (RT)
    }
    if down(0x02) {
        pad.left_trigger = 1.0; // RMB: aim / brake / reverse (LT)
    }
    if down(0x04) {
        pad.buttons |= RIGHT_SHOULDER; // MMB: action / cover (RB)
    }
    Some(pad)
}

fn foreground_ours() -> bool {
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return true;
    }
    let mut process = 0;
    // SAFETY: plain query.
    unsafe { GetWindowThreadProcessId(window, &mut process) };
    process == std::process::id()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gta_table_maps_hydras_keys_to_buttons_and_sticks() {
        let held = |vk: i32| [0x20, 0x0D, b'W' as i32, b'D' as i32].contains(&vk);
        let pad = keyboard_pad(&held);
        assert_eq!(pad.buttons, A, "Space and Enter are A");
        assert_eq!((pad.left_x, pad.left_y), (1.0, 1.0), "W and D");
        assert_eq!((pad.right_x, pad.right_y), (0.0, 0.0));

        let all = keyboard_pad(&|_| true);
        assert!(all.buttons & MENU != 0 && all.buttons & RIGHT_STICK != 0);
        assert!(all.buttons & LEFT_STICK != 0 && all.buttons & RIGHT_SHOULDER != 0);
    }

    #[test]
    fn holding_windows_sets_the_toggle_once() {
        WIN_DOWN.store(false, Ordering::Relaxed);
        WIN_TOGGLE.store(false, Ordering::Relaxed);
        // The foreground check is deliberately outside this helper; the test
        // exercises the repeat latch directly.
        note_windows_key(WM_KEYDOWN as usize);
        assert!(WIN_TOGGLE.load(Ordering::Relaxed), "the first keydown toggles");
        WIN_TOGGLE.store(false, Ordering::Relaxed);
        note_windows_key(WM_KEYDOWN as usize);
        assert!(
            !WIN_TOGGLE.load(Ordering::Relaxed),
            "auto-repeat must not toggle again"
        );
        note_windows_key(WM_KEYUP as usize);
        note_windows_key(WM_KEYDOWN as usize);
        assert!(WIN_TOGGLE.load(Ordering::Relaxed), "a fresh press toggles");
        WIN_TOGGLE.store(false, Ordering::Relaxed);
        WIN_DOWN.store(false, Ordering::Relaxed);
    }

    #[test]
    fn one_pad_reads_the_further_axis_from_either_source() {
        let keyboard = Pad {
            left_x: -0.4,
            right_y: 0.2,
            ..Default::default()
        };
        let mouse = Pad {
            left_x: 0.1,
            right_y: -0.0,
            right_x: 0.7,
            buttons: A,
            ..Default::default()
        };
        let pad = keyboard.merged(mouse);
        assert_eq!(pad.left_x, -0.4);
        assert_eq!(pad.right_x, 0.7);
        assert_eq!(pad.right_y, 0.2);
        assert_eq!(pad.buttons, A);
    }

    #[test]
    fn mouse_look_smooths_a_flick_and_settles_to_rest() {
        let mut look = MouseLook::default();
        let (vx, vy) = look.step(100, -40, Duration::from_millis(8), 1.0, false);
        assert!(vx > 0.0 && vy > 0.0, "y is inverted by default: {vy}");
        assert!(vx <= 1.0 && vy <= 1.0, "clamped to the stick's range");
        for _ in 0..60 {
            look.step(0, 0, Duration::from_millis(8), 1.0, false);
        }
        assert_eq!(look.stick(), (0.0, 0.0), "the deadzone settles it to rest");

        let mut inverted = MouseLook::default();
        let (_, up) = inverted.step(0, 10, Duration::from_millis(8), 1.0, true);
        let mut normal = MouseLook::default();
        let (_, down) = normal.step(0, 10, Duration::from_millis(8), 1.0, false);
        assert!(up > 0.0 && down < 0.0);
    }
}
