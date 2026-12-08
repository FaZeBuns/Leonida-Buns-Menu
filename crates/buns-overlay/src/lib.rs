//! The Buns Menu panel over a Victory fork that has no panel compositor.
//!
//! `victory-mods` owns the menu — its pages, toggles, choices, actions and key
//! handling — and [`victory_mods::art`] owns the picture: the banner band, the
//! breadcrumb and footer strips, the animated border and the particles. Hydra's
//! GPU host uploads that picture to its back buffer; here the same picture is
//! blitted into a window over the title, with GDI drawing the typeface exactly
//! as Hydra's panel does. There is one panel in every build, not a second,
//! simpler menu beside it.
//!
//! The window is topmost, takes no focus and is shown only while the menu is
//! open (F8; F1 also opens it except in Darner and Larp, where F1 is their own).

#![cfg(windows)]

mod quality;

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BeginPaint,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, ClientToScreen, CreateCompatibleDC, CreateDIBSection,
    CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint,
    GetDC, GetTextExtentPoint32W, HBITMAP, HDC, HGDIOBJ, InvalidateRect, OUT_TT_PRECIS,
    PAINTSTRUCT, ReleaseDC, SelectObject, SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, EnumWindows, GetClassNameW, GetClientRect,
    GetCursorPos, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowThreadProcessId,
    IsWindow, IsWindowVisible, MSG, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
    SetTimer, SetWindowPos, ShowWindow, TranslateMessage, ULW_ALPHA, UpdateLayeredWindow,
    WM_DESTROY, WM_PAINT, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP, WindowFromPoint,
};

use victory_mods::art::{self, Layout};
use victory_mods::keys::Key;
use victory_mods::menu::{self, Kind, Line};

const CLASS_NAME: &str = "BunsMenuOverlay";

/// Set by [`install_darner`]: this process is Darner. It decides the
/// Darner-only behaviours that remain (F8 instead of F1, Darner's own quality
/// tree), authoritatively, so a renamed `darner.exe` or a launcher that forgot
/// `BUNS_MENU_DARNER` is still treated as Darner. The feature ticks themselves
/// no longer depend on it: the overlay is the present-thread host for every
/// build that installs it (see `tick`).
static DARNER_HOST: AtomicBool = AtomicBool::new(false);

/// Whether this overlay is running inside Darner. Darner keeps its own F1
/// settings menu and its own quality tree, so only F8 opens the Buns panel and
/// the Victory quality page is left out.
fn darner_build() -> bool {
    DARNER_HOST.load(Ordering::Relaxed)
        || std::env::var_os("BUNS_MENU_DARNER").is_some()
        || std::env::current_exe().ok().is_some_and(|exe| {
            exe.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.to_ascii_lowercase().contains("darner"))
        })
}

/// The panel's width in the same units Hydra lays out: 378 at a 540-line
/// output and 1x scale, times the menu's own width switch.
const PANEL_UNITS: f32 = 378.0;

/// Serialises every test that touches the shared menu: the menu is
/// process-wide, so the harness and the quality tests must not interleave.
#[cfg(test)]
static TEST_MENU_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// How far the cursor may move and still count as a click, in screen pixels.
const CLICK_SLOP: i32 = 4;

/// A press in progress: where it started on the screen, where the cursor was,
/// where it landed inside the panel, and whether it has moved far enough to be
/// a drag rather than a click.
#[derive(Clone, Copy)]
struct Press {
    origin: (i32, i32),
    last: (i32, i32),
    local: (i32, i32),
    moved: bool,
}

static STARTED: OnceLock<()> = OnceLock::new();
static SHOWN: AtomicBool = AtomicBool::new(false);
static GAME_WINDOW: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static F1_DOWN: Cell<bool> = const { Cell::new(false) };
    static F5_DOWN: Cell<bool> = const { Cell::new(false) };
    static TICKS: Cell<u32> = const { Cell::new(0) };
    static FONT: Cell<*mut c_void> = const { Cell::new(std::ptr::null_mut()) };
    static FONT_HEIGHT: Cell<i32> = const { Cell::new(0) };
    static SURFACE: RefCell<Option<Surface>> = const { RefCell::new(None) };
    static PAINTED: RefCell<String> = const { RefCell::new(String::new()) };
    static PLACED: Cell<(i32, i32, i32, i32)> = const { Cell::new((i32::MIN, i32::MIN, 0, 0)) };
    static POINTER: RefCell<Option<Pointer>> = const { RefCell::new(None) };
    static PAD: RefCell<victory_mods::pad::Pad> = const { RefCell::new(victory_mods::pad::Pad::new()) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn leak(text: &str) -> &'static [u16] {
    Box::leak(wide(text).into_boxed_slice())
}

fn colourref(rgb: [u8; 3]) -> u32 {
    u32::from(rgb[0]) | (u32::from(rgb[1]) << 8) | (u32::from(rgb[2]) << 16)
}

/// [`install`] for the Darner host: marks this process as Darner's, so its
/// F1/quality path behaves like Darner even when the exe or environment does
/// not say so. The feature ticks no longer depend on this marker; they run for
/// every build that installs the overlay. Call this instead of a plain
/// [`install`] from Darner's `run.rs`.
pub fn install_darner(image_base: usize) {
    DARNER_HOST.store(true, Ordering::Release);
    // One input path only. Darner's native keyboard/mouse and the shared
    // keyboard-to-pad sample both owned the same keys, so a key could fire
    // twice. Force Darner's pad-only view and feed it the one shared Hydra
    // pad. The launcher sets these too; this covers a direct darner.exe run.
    // Explicit user choices still win.
    unsafe {
        if std::env::var_os("DARNER_MNK").is_none() {
            std::env::set_var("DARNER_MNK", "1");
        }
        if std::env::var_os("DARNER_CONTROLS").is_none() {
            std::env::set_var("DARNER_CONTROLS", "gamepad");
        }
        if std::env::var_os("DARNER_NATIVE_MOUSE").is_none() {
            std::env::set_var("DARNER_NATIVE_MOUSE", "0");
        }
    }
    install(image_base);
}

/// [`install`] for Larp: marks the host so the Victory quality page is left
/// out (Larp's F10 tree owns quality), while the shared feature pages and the
/// script VM still install.
pub fn install_larp(image_base: usize) {
    victory_mods::set_larp_host();
    install(image_base);
}

/// Whether this overlay is running inside Larp. Larp's own F10 settings tree
/// covers quality and output, so the Buns quality page would be a dead page.
fn larp_build() -> bool {
    victory_mods::larp_host()
        || std::env::var_os("BUNS_MENU_LARP").is_some()
        || std::env::current_exe().ok().is_some_and(|exe| {
            exe.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case("larp.exe"))
        })
}

/// Installs the menu in this process and starts its window thread. Safe to
/// call once, after the title is mapped and before its code runs.
pub fn install(image_base: usize) {
    if STARTED.set(()).is_err() {
        return;
    }
    // Keep the env/exe fallback in step with the explicit install_larp call.
    if larp_build() {
        victory_mods::set_larp_host();
    }
    victory_mods::scan::set_image_base(image_base);
    // The script VM powers every async feature (vehicle/ped/object spawn,
    // weapons, money, weather, wardrobe, emotes): Hydra's run.rs installs it
    // explicitly, and the Victory forks do the same in their patched run.rs.
    // Darner's patch once forgot it, so every spawn only queued a flag that
    // never executed ("script VM hook inactive"). Install it here as well —
    // the call is a verified-prologue no-op on a wrong image and a no-op
    // when the host already installed it — so no build can ship a menu
    // whose buttons queue work nothing drains.
    if let Some(size) = image_size(image_base) {
        victory_mods::scriptvm::install(image_base, size);
    }
    victory_mods::menu::install_default();
    victory_mods::menu::load_saved();
    // Before strip_dead_pages: the Hydra root row is dead only when no page
    // answers to it, and this build's quality page does.
    quality::install();
    strip_dead_pages();
    // Every build shares one `~`/Windows-key lock: Hydra's GTA-style
    // stand-in (ClipCursor/recenter plus the right-stick sample the runtime
    // merges). Darner's native raw-input capture clips too, but on its own
    // the cursor locks while the camera never moves (prologue-gated hook,
    // menu-gated deltas); the shared sample is what moves it, as on Hydra.
    // Larp already has a complete native keyboard/mouse path (Raw Input and
    // `controls.ini`); adding this one would feed the same keys twice.
    if !larp_build() {
        victory_mods::kbm::install();
    }
    if std::env::var_os("BUNS_MENU_START_OPEN").is_some() {
        victory_mods::menu::global().open = true;
    }
    let _ = std::thread::Builder::new()
        .name("buns-overlay".to_owned())
        .spawn(run_window);
    tracing::info!(
        darner = darner_build(),
        larp = larp_build(),
        "buns overlay: menu installed over this runtime"
    );
}

/// `SizeOfImage` from the mapped title's own PE headers, so the script VM
/// gets the bound it checks (`MIN_IMAGE_SIZE`). Read through the shared
/// fault-safe reader; anything unexpected is `None` and the host's explicit
/// install (Hydra, the Victory forks, Darner) still applies.
fn image_size(image_base: usize) -> Option<usize> {
    if image_base < 0x1_0000 {
        return None;
    }
    let mut lfanew = [0u8; 4];
    if !victory_mods::player::read_raw(image_base + 0x3C, &mut lfanew) {
        return None;
    }
    let lfanew = u32::from_le_bytes(lfanew) as usize;
    if lfanew == 0 || lfanew > 0x1000 {
        return None;
    }
    let mut size = [0u8; 4];
    if !victory_mods::player::read_raw(image_base + lfanew + 0x50, &mut size) {
        return None;
    }
    let size = u32::from_le_bytes(size) as usize;
    (size >= 0x0500_0000).then_some(size)
}

/// Hydra's hub page is built by Hydra's own renderer settings, which these
/// runtimes do not have: the root row would open nothing. Take it out rather
/// than leave a dead item in an otherwise ported menu.
fn strip_dead_pages() {
    let mut menu = victory_mods::menu::global();
    if menu.pages.iter().any(|page| page.name == "Hydra") {
        return;
    }
    if let Some(root) = menu.pages.first_mut() {
        root.entries
            .retain(|entry| !matches!(entry, victory_mods::menu::Entry::Submenu("Hydra")));
    }
}

/// Hydra's own box file: both panels share one position, so the fork opens
/// where the person last left the menu in Hydra (and the other way around).
fn box_path() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("VIctory").join("hydra_menu_box.pos")
}

/// What the panel reads from the desktop each frame. The runtime implements it
/// with Win32; the harness scripts it, so the same poll code runs in both.
trait Desktop {
    fn cursor(&self) -> Option<(i32, i32)>;
    fn left(&self) -> bool;
    fn right(&self) -> bool;
    fn over(&self, hwnd: HWND, at: (i32, i32)) -> bool;
    fn foreground(&self) -> bool;
}

/// The live desktop: the same queries Hydra's panel makes from inside the
/// present, which need no window messages and work while the title holds the
/// cursor.
struct Win32Desktop;

impl Desktop for Win32Desktop {
    fn cursor(&self) -> Option<(i32, i32)> {
        let mut cursor = POINT::default();
        (unsafe { GetCursorPos(&mut cursor) } != 0).then_some((cursor.x, cursor.y))
    }

    fn left(&self) -> bool {
        (unsafe { GetAsyncKeyState(0x01) }) < 0
    }

    fn right(&self) -> bool {
        (unsafe { GetAsyncKeyState(0x02) }) < 0
    }

    fn over(&self, hwnd: HWND, at: (i32, i32)) -> bool {
        unsafe { WindowFromPoint(POINT { x: at.0, y: at.1 }) == hwnd }
    }

    fn foreground(&self) -> bool {
        in_foreground()
    }
}

/// The panel's pointer state and the free position Hydra reads: one owner for
/// the press, the pending click, the hover row and the box, so the harness
/// drives exactly the code the window thread runs.
struct Pointer {
    /// Top-left inside the title's client area.
    origin: (i32, i32),
    path: std::path::PathBuf,
    drag: Option<Press>,
    click: Option<(i32, i32)>,
    hover: Option<(i32, i32)>,
    right_down: bool,
}

impl Pointer {
    /// Reads Hydra's box file, so the fork opens where the person left it.
    fn new() -> Pointer {
        let path = box_path();
        let mut origin = (60, 60);
        if let Ok(text) = std::fs::read_to_string(&path) {
            let mut parts = text.split_whitespace();
            if let (Some(x), Some(y)) = (parts.next(), parts.next()) {
                if let (Ok(x), Ok(y)) = (x.parse::<i32>(), y.parse::<i32>()) {
                    origin = (x, y);
                }
            }
        }
        Pointer {
            origin,
            path,
            drag: None,
            click: None,
            hover: None,
            right_down: false,
        }
    }

    /// Forgets a press, a click or a hover when the panel closes, so opening it
    /// again starts clean.
    fn reset(&mut self) {
        self.drag = None;
        self.click = None;
        self.hover = None;
    }

    /// Writes the box in the format Hydra's panel reads it back from.
    fn save(&self) {
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let (x, y) = self.origin;
        let _ = std::fs::write(&self.path, format!("{x} {y}"));
    }

    /// Hydra's pointer controls, over a real window: hover highlights, a click
    /// does what Enter would, holding and moving drags the panel, and the
    /// right button goes back a page or closes at the root. Returns whether the
    /// panel moved.
    fn poll(&mut self, desk: &impl Desktop, hwnd: HWND, plan: &Plan) -> bool {
        let Some(cursor) = desk.cursor() else {
            return false;
        };
        let ours = desk.over(hwnd, cursor);
        let local = (cursor.0 - plan.x, cursor.1 - plan.y);
        let inside = local.0 >= 0 && local.1 >= 0 && local.0 < plan.w && local.1 < plan.h;
        let held = desk.left();
        let mut moved = false;

        if held {
            if self.drag.is_none() {
                // Only a press that begins over the panel touches it.
                if inside && ours && desk.foreground() {
                    self.drag = Some(Press {
                        origin: cursor,
                        last: cursor,
                        local,
                        moved: false,
                    });
                }
            } else if let Some(press) = self.drag.as_mut() {
                if !press.moved
                    && (cursor.0 - press.origin.0).abs() + (cursor.1 - press.origin.1).abs()
                        > CLICK_SLOP
                {
                    press.moved = true;
                    // Dragging is a free placement; a snapped setting would
                    // ignore the move.
                    let mut menu = menu::global();
                    menu.set_choice("menu.pos.x", "free");
                    menu.set_choice("menu.pos.y", "free");
                }
                if press.moved {
                    let highest_x = plan.origin.x + (plan.cw - plan.w).max(0);
                    let highest_y = plan.origin.y + (plan.ch - plan.h).max(0);
                    let x = (plan.x + cursor.0 - press.last.0).clamp(plan.origin.x, highest_x);
                    let y = (plan.y + cursor.1 - press.last.1).clamp(plan.origin.y, highest_y);
                    self.origin = (x - plan.origin.x, y - plan.origin.y);
                    moved = true;
                }
                press.last = cursor;
            }
        } else if let Some(press) = self.drag.take() {
            if !press.moved {
                self.click = Some(press.local);
            }
            self.save();
            // Dragging sets `menu.pos.x/y` to free; write that choice now,
            // not on the next 60-tick pass or after the next toast.
            menu::autosave();
        }

        if let Some(at) = self.click.take() {
            if let Some(entry) = entry_at(plan, at.1) {
                menu::click(entry);
                menu::autosave();
                tracing::debug!(entry, "buns overlay: click");
            }
        }

        // The row under a resting cursor is highlighted once, so the arrow keys
        // keep control while the mouse sits still.
        if inside && ours && desk.foreground() && !held {
            if self.hover != Some(local) {
                self.hover = Some(local);
                if let Some(entry) = entry_at(plan, local.1) {
                    menu::point_at(entry);
                }
            }
        } else {
            self.hover = None;
        }

        // Right button: back a page, or close at the root.
        let right = desk.right();
        let was = self.right_down;
        self.right_down = right;
        if right && !was && desk.foreground() {
            menu::key(Key::Esc);
            menu::autosave();
            tracing::debug!("buns overlay: right click");
        }

        moved
    }
}

/// The one pointer, built on first use so the box file is read once.
fn with_pointer<T>(f: impl FnOnce(&mut Pointer) -> T) -> T {
    POINTER.with(|slot| {
        let mut slot = slot.borrow_mut();
        f(slot.get_or_insert_with(Pointer::new))
    })
}

/// Whether the foreground window belongs to this process — the title, since the
/// overlay lives inside it. Keeps clicks on another app from driving the menu.
fn in_foreground() -> bool {
    let window = unsafe { GetForegroundWindow() };
    // No foreground window (a fullscreen transition): the panel is in the title
    // and the cursor is over it, so treat it as ours rather than going deaf.
    if window.is_null() {
        return true;
    }
    let mut process = 0u32;
    unsafe { GetWindowThreadProcessId(window, &mut process) };
    process == std::process::id()
}

/// The title's own window: a top-level window of this process, larger than the
/// overlay. The overlay must not exist before it, or the runtime can take the
/// overlay for the window it draws the game in.
unsafe extern "system" fn find_game_window(hwnd: HWND, _: LPARAM) -> i32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid != std::process::id() {
        return 1;
    }
    if unsafe { IsWindowVisible(hwnd) } == 0 {
        return 1;
    }
    let mut class = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    if len > 0 {
        let name = String::from_utf16_lossy(&class[..len as usize]);
        if name == "ConsoleWindowClass" || name == CLASS_NAME {
            return 1;
        }
    }
    let mut client = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut client) } == 0 {
        return 1;
    }
    if client.right - client.left < 640 || client.bottom - client.top < 360 {
        return 1;
    }
    GAME_WINDOW.store(hwnd as usize, Ordering::Relaxed);
    0
}

fn game_window_present() -> bool {
    unsafe { EnumWindows(Some(find_game_window), 0) == 0 }
}

fn game_window() -> HWND {
    let raw = GAME_WINDOW.load(Ordering::Relaxed) as HWND;
    if raw.is_null() || unsafe { IsWindow(raw) } == 0 {
        return std::ptr::null_mut();
    }
    raw
}

fn wait_for_game_window() {
    let deadline = Instant::now() + Duration::from_secs(120);
    while !game_window_present() {
        if Instant::now() > deadline {
            tracing::warn!("buns overlay: no game window after 120 s; creating the panel anyway");
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    tracing::info!("buns overlay: game window up; creating the panel");
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetThreadDpiAwarenessContext(value: isize) -> isize;
}

fn run_window() {
    // The title stays DPI-unaware and Windows scales its 1024x576 client to
    // the 1280x720 window. This thread places the panel, so make it
    // per-monitor aware: it then sees the physical client and draws at the
    // same pixel density as Hydra's frame, instead of being scaled 1.25x.
    unsafe {
        // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
        SetThreadDpiAwarenessContext(-4isize);
    }
    wait_for_game_window();
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let class_name = leak(CLASS_NAME);
        let window_name = leak("Buns Menu");
        let class = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        if RegisterClassW(&class) == 0 {
            tracing::warn!("buns overlay: RegisterClassW failed");
            return;
        }

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            class_name.as_ptr(),
            window_name.as_ptr(),
            WS_POPUP,
            0,
            0,
            64,
            64,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            tracing::warn!("buns overlay: CreateWindowExW failed");
            return;
        }
        tracing::info!(hwnd = ?hwnd, "buns overlay: panel window created");

        SetTimer(hwnd, 1, 16, None);
        if std::env::var_os("BUNS_MENU_START_OPEN").is_some() {
            // Only after the game window exists; opening sooner lets the title
            // mistake this window for its own.
            std::thread::sleep(Duration::from_secs(3));
            victory_mods::menu::global().open = true;
        }
        let mut message = std::mem::zeroed::<MSG>();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            // A layered window shows what `Surface::present` handed it, so the
            // paint only has to validate the update region.
            let mut paint = unsafe { std::mem::zeroed::<PAINTSTRUCT>() };
            unsafe { BeginPaint(hwnd, &mut paint) };
            unsafe { EndPaint(hwnd, &paint) };
            0
        }
        WM_TIMER => {
            unsafe { tick(hwnd) };
            0
        }
        WM_DESTROY => {
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

unsafe fn tick(hwnd: HWND) {
    // Hydra starts these in `victory-gpu/src/mods.rs`; this panel thread is
    // the fork's per-frame host, so start the mod hotkeys here: F5 god,
    // F6 no-clip and F12 waypoint teleport.
    // This timer is the present-thread host for every build that installs
    // the overlay. Hydra never does: its `victory-gpu/src/mods.rs` runs the
    // same set from its own present. The Victory forks have no such file and
    // Darner has no such host, so without these ticks their Action flags are
    // never consumed and every script-thread feature (spawn, money, weapons,
    // repair, weather, wardrobe) queues forever. One shared list in
    // `victory_mods::tick_all` keeps the two hosts from drifting apart.
    victory_mods::tick_all();
    quality::tick();
    let larp = larp_build();
    let mut key = None;
    let panel_open = victory_mods::menu::global().open;
    for pressed in victory_mods::keys::poll() {
        key = Some(pressed);
        // Larp reads the same keyboard. Only the panel toggle and its own
        // navigation reach the menu; F5/F6/F12 are world hotkeys read by
        // pedpool, and the rest of the F-row stays Larp's.
        if larp && !larp_menu_key(pressed, panel_open) {
            continue;
        }
        // F7 is the mod hotkey while the panel is closed; sending it to
        // the menu as well would toggle the FPS box twice.
        if pressed != Key::F7 || panel_open {
            if menu::global().key(pressed) {
                // Write on the same frame as the key, not only on the next
                // 60-tick pass: a toast must not delay a changed setting.
                menu::autosave();
            }
        }
    }

    // F1 is the old habit; the menu itself only knows F8. In Darner F1 belongs
    // to Darner's own settings menu and in Larp it belongs to Larp, so those
    // two builds keep the Buns panel on F8 only.
    if !darner_build() && !larp_build() {
        let f1 = unsafe { GetAsyncKeyState(0x70) as u16 & 0x8000 != 0 };
        let was = F1_DOWN.with(Cell::get);
        if f1 && !was {
            menu::global().key(Key::F8);
            menu::autosave();
        }
        F1_DOWN.with(|slot| slot.set(f1));
    }
    let _ = key;

    // The pad opens the panel with LB+RB even while it is closed; while open
    // its presses drive the same keys the keyboard does. The runtime's input
    // layer yields nothing while `captures_input()` is true, so this does not
    // also move the player.
    PAD.with(|pad| {
        pad.borrow_mut().poll(&victory_mods::pad::XInput);
    });

    // F5 hands input back to the title while the panel stays up, as Hydra's
    // panel does.
    if victory_mods::menu::visible() {
        let f5 = unsafe { GetAsyncKeyState(0x74) as u16 & 0x8000 != 0 };
        let was = F5_DOWN.with(Cell::get);
        if f5 && !was {
            let next = !victory_mods::menu::releases_input();
            victory_mods::menu::set_releases_input(next);
            tracing::info!(released = next, "buns overlay: F5 input release");
        }
        F5_DOWN.with(|slot| slot.set(f5));
    } else {
        victory_mods::menu::set_releases_input(false);
    }

    victory_mods::menu::refresh_readouts();

    let open = menu::global().open;
    // Mouse-look lock and the keyboard/mouse stand-in: the same service in
    // every runtime, run once a frame where the desktop is already read.
    // Darner included: its native capture clips alongside (same rect), while
    // the shared sample drives the right stick the native hook starves. This
    // runs before the notification's early return: a toast must not freeze
    // the camera for its whole lifetime or leave the cursor clipped.
    if !larp_build() {
        let game = game_window();
        victory_mods::kbm::poll((!game.is_null()).then_some(game), open);
    }

    // The periodic save runs before the toast's early return: a notification
    // can stay up for seconds, and the settings it covered must still reach
    // the disk while it does.
    TICKS.with(|ticks| {
        let next = ticks.get().wrapping_add(1);
        ticks.set(next);
        if next % 60 == 0 {
            victory_mods::menu::autosave();
        }
    });

    // Hydra's notification box: the mod hotkeys and script thread raise
    // it, and it is drawn over the panel or the FPS box.
    if let Some(text) = victory_mods::pedpool::toast() {
        unsafe { toast_frame(hwnd, &text) };
        return;
    }

    if !open {
        with_pointer(|pointer| pointer.reset());
        if fps_box_wanted(open) {
            unsafe { fps_frame(hwnd) };
        } else if SHOWN.swap(false, Ordering::Relaxed) {
            unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
        return;
    }

    let Some(mut plan) = plan() else {
        return;
    };
    if with_pointer(|pointer| pointer.poll(&Win32Desktop, hwnd, &plan)) {
        if let Some(moved) = self::plan() {
            plan = moved;
        }
    }
    victory_mods::menu::set_readout("frame", format!("{}x{}", plan.cw, plan.ch));
    unsafe { place(hwnd, &plan) };

    let frame = banner_frame();
    let mut key = String::with_capacity(256);
    for line in &plan.lines {
        key.push_str(&line.text);
        key.push('\u{1}');
        key.push_str(&line.right);
        key.push('\u{2}');
    }
    key.push_str(&format!("{}x{}/{frame}", plan.w, plan.h));
    let stale = PAINTED.with(|painted| *painted.borrow() != key);
    // The border's gradient and the particles move with the clock, so the
    // picture is rebuilt a few times a second even when no row changed.
    let animate = TICKS.with(Cell::get) % 2 == 0;
    let resized = SURFACE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let keep = slot
            .as_ref()
            .is_some_and(|surface| surface.w == plan.w && surface.h == plan.h);
        if !keep {
            *slot = Surface::new(plan.w, plan.h);
        }
        slot.is_none()
    });
    if resized {
        return;
    }
    if stale || animate {
        let mut picture =
            art::rasterise_chrome(plan.w as u32, plan.h as u32, &plan.lines, plan.unit);
        art::draw_header(
            &mut picture,
            plan.w as usize,
            plan.h as usize,
            frame,
            plan.layout.header_h.max(0) as usize,
        );
        art::draw_particles(
            &mut picture,
            plan.w as usize,
            plan.h as usize,
            plan.layout.header_h.max(0) as usize,
        );
        art::draw_border_scaled(&mut picture, plan.w as usize, plan.h as usize, plan.factor);
        SURFACE.with(|slot| {
            if let Some(surface) = slot.borrow().as_ref() {
                surface.write(&picture);
                unsafe { surface.text(&plan.lines, &plan.layout) };
                surface.opaque();
                surface.present(hwnd);
            }
        });
    }
    if stale {
        PAINTED.with(|painted| *painted.borrow_mut() = key);
    }
    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
}

/// Whether the FPS box replaces the hidden panel this frame: Hydra's
/// `Overlay` page toggle, and only while the menu itself is closed.
fn fps_box_wanted(open: bool) -> bool {
    !open && victory_mods::menu::toggle("overlay.fps")
}

/// The title's output size: what the console reports to the title, the same
/// size Hydra draws its panel into before the window scales it. The runtime
/// reads `VICTORY_DISPLAY_MODE` the same way (default: a Series X's 4K).
fn output_size() -> (i32, i32) {
    let asked = std::env::var("VICTORY_DISPLAY_MODE")
        .ok()
        .and_then(|value| {
            let (w, h) = value.trim().split_once(['x', 'X'])?;
            let w = w.trim().parse::<i32>().ok()?;
            let h = h.trim().parse::<i32>().ok()?;
            Some((w, h))
        });
    match asked {
        Some((w, h)) if (640..=7680).contains(&w) && (360..=4320).contains(&h) => (w, h),
        _ => (3840, 2160),
    }
}

/// How many screen pixels one pixel of Hydra's output becomes in this window.
/// Hydra lays the panel and HUD out at the output size and the title scales
/// the frame into the window; the overlay draws in the window, so its fixed
/// pixel measures (the HUD scale, its 18 px margin, the border width) take
/// this factor.
fn screen_factor_height(height: i32) -> f32 {
    (height.max(1) as f32 / output_size().1.max(1) as f32).clamp(0.05, 4.0)
}

fn screen_factor(client: RECT) -> f32 {
    screen_factor_height(client.bottom - client.top)
}

/// The FPS box's scale: Hydra's four sizes, as the dot scale its HUD lays out
/// with (`overlay.size` picks 2, 3, 4 or 6), reduced to the window's share of
/// the title's output so the box is the same size on screen.
fn hud_scale(factor: f32) -> usize {
    let base = match victory_mods::menu::choice("overlay.size") {
        Some("small") => 2,
        Some("large") => 4,
        Some("extra large") => 6,
        _ => 3,
    };
    ((base as f32 * factor).round() as usize).max(1)
}

/// Hydra's HUD lines: the whole frame rate, the frame length, and the ten
/// second summary, in the same words and the same row kinds.
fn hud_lines(fps: f32, ms: f32, average: f32, lowest: f32, highest: f32) -> Vec<Line> {
    vec![
        Line {
            text: format!("{fps:.0} FPS"),
            right: String::new(),
            kind: Kind::Title,
        },
        Line {
            text: format!("FRAME {ms:.1} MS"),
            right: String::new(),
            kind: Kind::Note,
        },
        Line {
            text: format!("AVG {average:.0}  MIN {lowest:.0}  MAX {highest:.0}"),
            right: String::new(),
            kind: Kind::Note,
        },
    ]
}

/// Hydra's HUD sits 18 px in from the corner of the title's client area, in
/// the corner `overlay.corner` names.
fn hud_at(client: RECT, corner: &str, w: i32, h: i32, factor: f32) -> (i32, i32) {
    let margin = (18.0 * factor).round() as i32;
    let (x, y) = match corner {
        "top right" => (client.right - w - margin, client.top + margin),
        "bottom left" => (client.left + margin, client.bottom - h - margin),
        "bottom right" => (client.right - w - margin, client.bottom - h - margin),
        _ => (client.left + margin, client.top + margin),
    };
    (x.max(client.left), y.max(client.top))
}

/// Hydra's ten seconds of frame-rate history: a sample every 200 ms, fifty of
/// them, and the last one is the rate on the box.
struct HudState {
    frames: u64,
    since: Instant,
    history: Vec<f32>,
    seq: u64,
}

struct HudSample {
    fps: f32,
    ms: f32,
    average: f32,
    lowest: f32,
    highest: f32,
    history: Vec<f32>,
    seq: u64,
}

fn hud_sample(state: &mut HudState, now: Instant, presented: u64) -> Option<HudSample> {
    let elapsed = now.duration_since(state.since);
    if elapsed >= Duration::from_millis(200) {
        let counted = presented.saturating_sub(state.frames);
        state.frames = presented;
        state.since = now;
        // Hydra only samples on a frame it draws, so a stalled title adds
        // nothing to the trace.
        if counted > 0 {
            let fps = counted as f32 / elapsed.as_secs_f32().max(0.001);
            state.history.push(fps);
            if state.history.len() > 50 {
                state.history.remove(0);
            }
            state.seq += 1;
        }
    }
    let fps = *state.history.last()?;
    if fps <= 0.0 {
        return None;
    }
    let lowest = state.history.iter().copied().fold(f32::MAX, f32::min);
    let highest = state.history.iter().copied().fold(0.0f32, f32::max);
    let average = state.history.iter().sum::<f32>() / state.history.len().max(1) as f32;
    Some(HudSample {
        fps,
        ms: 1000.0 / fps,
        average,
        lowest,
        highest,
        history: state.history.clone(),
        seq: state.seq,
    })
}

thread_local! {
    /// The box's own history, kept across frames like Hydra's `HudPanel`.
    static HUD: RefCell<HudState> = RefCell::new(HudState {
        frames: 0,
        since: Instant::now(),
        history: Vec::new(),
        seq: 0,
    });
}

/// The title's client area in screen coordinates, or the whole screen when
/// there is no title window yet.
fn client_of(game: HWND) -> RECT {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: unsafe { GetSystemMetrics(0) },
        bottom: unsafe { GetSystemMetrics(1) },
    };
    if game.is_null() {
        return rect;
    }
    let mut client = RECT::default();
    if unsafe { GetClientRect(game, &mut client) } == 0 {
        return rect;
    }
    let mut origin = POINT {
        x: client.left,
        y: client.top,
    };
    if unsafe { ClientToScreen(game, &mut origin) } == 0 {
        return rect;
    }
    let (w, h) = (client.right - client.left, client.bottom - client.top);
    if w < 320 || h < 240 {
        return rect;
    }
    rect = RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + w,
        bottom: origin.y + h,
    };
    rect
}

/// Paints Hydra's FPS HUD into the panel window and puts it in its corner.
/// The picture, typeface, colours, scale and alpha are Hydra's own: the same
/// shared art pass and the same GDI type as its panel.
unsafe fn fps_frame(hwnd: HWND) {
    let Some(sample) = HUD.with(|state| {
        // The runtime's frame count, not `victory_mods::perf`: the NVIDIA
        // fork's title never advances the mod's counter, so its FPS box
        // stayed hidden while the other forks showed theirs.
        hud_sample(
            &mut state.borrow_mut(),
            Instant::now(),
            victory_gpu::frames_begun(),
        )
    }) else {
        if SHOWN.swap(false, Ordering::Relaxed) {
            unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
        return;
    };
    let client = client_of(game_window());
    let factor = screen_factor(client);
    let scale = hud_scale(factor);
    let lines = hud_lines(
        sample.fps,
        sample.ms,
        sample.average,
        sample.lowest,
        sample.highest,
    );
    let layout = art::hud_layout(&lines, scale);
    let (w, h) = (layout.panel_w.max(1), layout.panel_h.max(1));
    let resized = SURFACE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let keep = slot
            .as_ref()
            .is_some_and(|surface| surface.w == w && surface.h == h);
        if !keep {
            *slot = Surface::new(w, h);
        }
        slot.is_none()
    });
    if resized {
        // No picture for the new size yet: hide rather than show the panel's
        // old pixels at the HUD's size for a frame.
        if SHOWN.swap(false, Ordering::Relaxed) {
            unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
        return;
    }
    let corner = victory_mods::menu::choice("overlay.corner").unwrap_or("top left");
    let (x, y) = hud_at(client, corner, w, h, factor);
    let wanted = (x, y, w, h);
    let moved = PLACED.with(Cell::get) != wanted;
    if moved {
        PLACED.with(|slot| slot.set(wanted));
        unsafe {
            SetWindowPos(
                hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE,
            );
        }
    }
    let key = format!("hud/{scale}/{}/{w}x{h}", sample.seq);
    let stale = PAINTED.with(|painted| *painted.borrow() != key);
    if stale || moved {
        let picture = art::rasterise_hud(w as u32, h as u32, &sample.history, lines.len(), scale);
        SURFACE.with(|slot| {
            if let Some(surface) = slot.borrow().as_ref() {
                surface.hud(&picture, &lines, &layout);
                surface.present(hwnd);
            }
        });
        PAINTED.with(|painted| *painted.borrow_mut() = key);
    }
    if !SHOWN.swap(true, Ordering::Relaxed) {
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
    }
}

/// Hydra's notification box, drawn over the panel or the FPS box: one line
/// centred at the top for the moment `pedpool::toast()` reports.
unsafe fn toast_frame(hwnd: HWND, text: &str) {
    let scale = match victory_mods::menu::choice("overlay.toast.scale") {
        Some("small") => 2,
        Some("large") => 4,
        _ => 3,
    };
    let lines = vec![Line {
        text: text.to_owned(),
        right: String::new(),
        kind: Kind::Title,
    }];
    let layout = art::toast_layout(&lines, scale);
    let (w, h) = (layout.panel_w.max(1), layout.panel_h.max(1));
    let resized = SURFACE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let keep = slot
            .as_ref()
            .is_some_and(|surface| surface.w == w && surface.h == h);
        if !keep {
            *slot = Surface::new(w, h);
        }
        slot.is_none()
    });
    if resized {
        if SHOWN.swap(false, Ordering::Relaxed) {
            unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
        return;
    }
    let client = client_of(game_window());
    let factor = screen_factor(client);
    let margin = (18.0 * factor).round() as i32;
    let x = client.left + (client.right - client.left - w) / 2;
    let y = client.top + margin;
    let wanted = (x, y, w, h);
    let moved = PLACED.with(Cell::get) != wanted;
    if moved {
        PLACED.with(|slot| slot.set(wanted));
        unsafe {
            SetWindowPos(
                hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE,
            );
        }
    }
    let key = format!("toast/{scale}/{text}/{w}x{h}");
    let stale = PAINTED.with(|painted| *painted.borrow() != key);
    if stale || moved {
        let picture = art::rasterise_toast(w as u32, h as u32, scale);
        SURFACE.with(|slot| {
            if let Some(surface) = slot.borrow().as_ref() {
                surface.hud(&picture, &lines, &layout);
                surface.present(hwnd);
            }
        });
        PAINTED.with(|painted| *painted.borrow_mut() = key);
    }
    if !SHOWN.swap(true, Ordering::Relaxed) {
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
    }
}

/// The panel's place and size on this frame, laid out the way Hydra does it.
struct Plan {
    /// The panel's top-left on the screen.
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    /// The title's client area, which the panel is placed and clamped inside.
    origin: POINT,
    cw: i32,
    ch: i32,
    unit: f32,
    /// The window's share of the title's output: fixed pixel measures (the
    /// border) are drawn this much thinner.
    factor: f32,
    layout: Layout,
    lines: Vec<Line>,
    /// The first page entry in the window and how many entries it holds.
    first: usize,
    count: usize,
}

fn plan() -> Option<Plan> {
    let game = game_window();
    let mut cw = unsafe { GetSystemMetrics(0) };
    let mut ch = unsafe { GetSystemMetrics(1) };
    if !game.is_null() {
        let mut client = RECT::default();
        if unsafe { GetClientRect(game, &mut client) } != 0 {
            let (w, h) = (client.right - client.left, client.bottom - client.top);
            if w >= 320 && h >= 240 {
                cw = w;
                ch = h;
            }
        }
    }
    // 378 units wide at a 540-line output: 756 px and 34 px rows at 1080p and
    // 1x, the same base Hydra's panel uses.
    let factor = screen_factor_height(ch);
    // The same integer base Hydra's host panel uses at this height: 720/540
    // is one row-unit, and 1 * the 0.75x render scale is the 0.75 unit its
    // menu is actually drawn at.
    let base = (ch / 540).max(1) as f32;
    let unit = base * scale_factor();
    let width_factor = victory_mods::menu::width_factor().clamp(0.5, 2.0);
    let w = ((PANEL_UNITS * unit * width_factor).round().max(64.0) as i32).min(cw.max(64));
    let (lines, first, count) = art::fitted_lines(w as u32, ch as u32, unit);
    if lines.is_empty() {
        return None;
    }
    let layout = art::layout(w as u32, ch as u32, &lines, unit);
    let h = layout.panel_h.max(1).min((ch - 24).max(1));
    let (saved_x, saved_y) = with_pointer(|pointer| pointer.origin);
    let at_x = match menu::choice("menu.pos.x") {
        Some("left") => 16,
        Some("center") => ((cw - w) / 2).max(0),
        Some("right") => (cw - w - 16).max(0),
        _ => saved_x,
    };
    let at_y = match menu::choice("menu.pos.y") {
        Some("top") => 16,
        Some("middle") => ((ch - h) / 2).max(0),
        Some("bottom") => (ch - h - 16).max(0),
        _ => saved_y,
    };
    let mut origin = POINT::default();
    if !game.is_null() {
        unsafe { ClientToScreen(game, &mut origin) };
    }
    Some(Plan {
        x: origin.x + at_x.clamp(0, (cw - w).max(0)),
        y: origin.y + at_y.clamp(0, (ch - h).max(0)),
        w,
        h,
        origin,
        cw,
        ch,
        unit,
        factor,
        layout,
        lines,
        first,
        count,
    })
}

/// The menu's own "Menu scale" switch, as Hydra reads it.
fn scale_factor() -> f32 {
    match menu::choice("render.scale") {
        Some("0.25x") => 0.25,
        Some("0.5x") => 0.5,
        Some("0.75x") => 0.75,
        Some("1.5x") => 1.5,
        Some("2x") => 2.0,
        Some("2.5x") => 2.5,
        Some("3x") => 3.0,
        _ => 1.0,
    }
}

/// The row under a panel-local `y`, as the index of the page's entry; line 0 is
/// the breadcrumb, so the entry is one less than the row.
fn entry_at(plan: &Plan, y: i32) -> Option<usize> {
    let lay = &plan.layout;
    if y < lay.text_top {
        return None;
    }
    let rows = art::wrap(&plan.lines, lay.columns);
    let row = ((y - lay.text_top) / lay.line_h.max(1)) as usize;
    let local = rows.get(row)?.line.checked_sub(1)?;
    (local < plan.count).then_some(plan.first + local)
}

/// The banner's GIF frame for now, the way the GPU panel picks it.
fn banner_frame() -> usize {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    victory_mods::banner::frame_at(start.elapsed().as_millis())
}

unsafe fn place(hwnd: HWND, plan: &Plan) {
    let wanted = (plan.x, plan.y, plan.w, plan.h);
    let last = PLACED.with(Cell::get);
    if last != wanted || !SHOWN.load(Ordering::Relaxed) {
        PLACED.with(|slot| slot.set(wanted));
        unsafe {
            SetWindowPos(
                hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::HWND_TOPMOST,
                plan.x,
                plan.y,
                plan.w,
                plan.h,
                SWP_NOACTIVATE,
            );
        }
    }
    if !SHOWN.swap(true, Ordering::Relaxed) {
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        // Proof from the running title that the panel is the window under the
        // cursor: the pointer poll is gated on this hit test.
        let centre = POINT {
            x: plan.x + plan.w / 2,
            y: plan.y + plan.h / 2,
        };
        let under = unsafe { WindowFromPoint(centre) } == hwnd;
        tracing::info!(hit_test = under, "buns overlay: panel shown");
    }
}

/// A DIB of the panel's size, painted by the art pass and then typed by GDI.
struct Surface {
    mem: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    w: i32,
    h: i32,
}

impl Surface {
    fn new(w: i32, h: i32) -> Option<Surface> {
        if w <= 0 || h <= 0 {
            return None;
        }
        unsafe {
            let mem = CreateCompatibleDC(std::ptr::null_mut());
            if mem.is_null() {
                return None;
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            // Negative: top-down, so row 0 is the panel's top.
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                mem,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            if bitmap.is_null() || bits.is_null() {
                let _ = DeleteDC(mem);
                return None;
            }
            let previous = SelectObject(mem, bitmap);
            tracing::info!(w, h, "buns overlay: panel surface ready");
            Some(Surface {
                mem,
                bitmap,
                previous,
                bits: bits as *mut u8,
                w,
                h,
            })
        }
    }

    /// Copies the RGBA picture into the DIB. BitBlt ignores the alpha channel,
    /// as Hydra's texture copy does, so the panel lands exactly as it does
    /// there.
    fn write(&self, picture: &[u8]) {
        let count = (self.w * self.h) as usize;
        if picture.len() < count * 4 {
            return;
        }
        let target = unsafe { std::slice::from_raw_parts_mut(self.bits, count * 4) };
        for i in 0..count {
            let from = i * 4;
            target[from] = picture[from + 2];
            target[from + 1] = picture[from + 1];
            target[from + 2] = picture[from];
            target[from + 3] = 255;
        }
    }

    /// Bahnschrift SemiBold over the picture: the left column and the
    /// right-aligned values, in each row kind's colour.
    unsafe fn text(&self, lines: &[Line], layout: &Layout) {
        let rows = art::wrap(lines, layout.columns);
        let height = (layout.line_h * 3 / 4).max(6);
        let font = font(height);
        if font.is_null() {
            return;
        }
        unsafe {
            let old = SelectObject(self.mem, font);
            SetBkMode(self.mem, TRANSPARENT as i32);
            let right_x = self.w - layout.pad;
            for (i, row) in rows.iter().enumerate() {
                let y = layout.text_top + i as i32 * layout.line_h;
                if !row.text.is_empty() {
                    let text: Vec<u16> = row.text.encode_utf16().collect();
                    SetTextColor(self.mem, colourref(art::left_colour(row.kind)));
                    let _ = TextOutW(self.mem, layout.left, y, text.as_ptr(), text.len() as i32);
                }
                if !row.right.is_empty() {
                    let text: Vec<u16> = row.right.encode_utf16().collect();
                    let mut extent = SIZE::default();
                    let _ = GetTextExtentPoint32W(
                        self.mem,
                        text.as_ptr(),
                        text.len() as i32,
                        &mut extent,
                    );
                    SetTextColor(self.mem, colourref(art::right_colour(row.kind)));
                    let _ = TextOutW(
                        self.mem,
                        right_x - extent.cx,
                        y,
                        text.as_ptr(),
                        text.len() as i32,
                    );
                }
            }
            SelectObject(self.mem, old);
        }
    }

    /// The panel is opaque: every pixel lands as it does in Hydra's texture.
    fn opaque(&self) {
        let count = (self.w * self.h) as usize;
        let target = unsafe { std::slice::from_raw_parts_mut(self.bits, count * 4) };
        for i in (0..count).map(|i| i * 4 + 3) {
            target[i] = 255;
        }
    }

    /// Copies the art pass's premultiplied RGBA into the DIB, alpha included:
    /// the HUD's ink is 72% over the game, as Hydra's compositor blends it.
    fn write_alpha(&self, picture: &[u8]) {
        let count = (self.w * self.h) as usize;
        if picture.len() < count * 4 {
            return;
        }
        let target = unsafe { std::slice::from_raw_parts_mut(self.bits, count * 4) };
        for i in 0..count {
            let from = i * 4;
            target[from] = picture[from + 2];
            target[from + 1] = picture[from + 1];
            target[from + 2] = picture[from];
            target[from + 3] = picture[from + 3];
        }
    }

    /// GDI leaves its own alpha in the pixels it touched; Hydra keeps the art
    /// pass's alpha under the type, so put it back.
    fn restore_alpha(&self, picture: &[u8]) {
        let count = (self.w * self.h) as usize;
        if picture.len() < count * 4 {
            return;
        }
        let target = unsafe { std::slice::from_raw_parts_mut(self.bits, count * 4) };
        for i in 0..count {
            target[i * 4 + 3] = picture[i * 4 + 3];
        }
    }

    /// Hydra's HUD: the art pass, its typeface, and the art pass's alpha.
    fn hud(&self, picture: &[u8], lines: &[Line], layout: &Layout) {
        self.write_alpha(picture);
        // Hydra types over an opaque copy and keeps the art pass's alpha, so
        // GDI sees exactly the pixels it sees there.
        self.opaque();
        unsafe { self.text(lines, layout) };
        self.restore_alpha(picture);
    }

    /// Shows the DIB with per-pixel alpha, the way Hydra's HUD is composited.
    fn present(&self, hwnd: HWND) {
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            if screen.is_null() {
                return;
            }
            let size = SIZE {
                cx: self.w,
                cy: self.h,
            };
            let origin = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                hwnd,
                screen,
                std::ptr::null(),
                &size,
                self.mem,
                &origin,
                0,
                &blend,
                ULW_ALPHA,
            );
            ReleaseDC(std::ptr::null_mut(), screen);
        }
    }

    /// The DIB back as RGBA, for the offline panel dump.
    #[cfg(test)]
    fn read(&self) -> Vec<u8> {
        let count = (self.w * self.h) as usize;
        let source = unsafe { std::slice::from_raw_parts(self.bits, count * 4) };
        let mut out = vec![0u8; count * 4];
        for i in 0..count {
            let from = i * 4;
            out[from] = source[from + 2];
            out[from + 1] = source[from + 1];
            out[from + 2] = source[from];
            out[from + 3] = 255;
        }
        out
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.mem, self.previous);
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteDC(self.mem);
        }
    }
}

/// The panel's typeface, kept for as long as its height stays the same.
fn font(height: i32) -> *mut c_void {
    FONT.with(|slot| {
        let mut handle = slot.get();
        if !handle.is_null() && FONT_HEIGHT.with(Cell::get) == height {
            return handle;
        }
        if !handle.is_null() {
            unsafe { DeleteObject(handle) };
        }
        let family: Vec<u16> = format!("{}\0", victory_mods::menu::font_face())
            .encode_utf16()
            .collect();
        handle = unsafe {
            CreateFontW(
                -height,
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_TT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                DEFAULT_PITCH as u32,
                family.as_ptr(),
            )
        };
        slot.set(handle);
        FONT_HEIGHT.with(|h| h.set(height));
        handle
    })
}

#[cfg(test)]
mod dump {
    use super::art;

    /// Renders the whole panel — chrome, banner, border, particles and the GDI
    /// typeface — to raw RGBA, without launching the title:
    /// `BUNS_PANEL_DUMP=1 cargo test -p buns-overlay dump_panel`
    #[test]
    fn dump_panel() {
        if std::env::var_os("BUNS_PANEL_DUMP").is_none() {
            return;
        }
        victory_mods::menu::install_default();
        super::strip_dead_pages();
        let lines = victory_mods::menu::lines();
        let (w, unit) = (756u32, 2.0f32);
        let lay = art::layout(w, 1080, &lines, unit);
        let h = lay.panel_h as u32;
        let mut picture = art::rasterise_chrome(w, h, &lines, unit);
        art::draw_header(
            &mut picture,
            w as usize,
            h as usize,
            0,
            lay.header_h.max(0) as usize,
        );
        art::draw_particles(
            &mut picture,
            w as usize,
            h as usize,
            lay.header_h.max(0) as usize,
        );
        art::draw_border(&mut picture, w as usize, h as usize);
        let surface = super::Surface::new(w as i32, h as i32).expect("panel surface");
        surface.write(&picture);
        unsafe { surface.text(&lines, &lay) };
        let picture = surface.read();
        let dir = std::env::temp_dir();
        std::fs::write(dir.join("buns-panel.rgba"), &picture).unwrap();
        std::fs::write(dir.join("buns-panel.size"), format!("{w} {h}")).unwrap();
    }

    /// Renders the FPS HUD exactly as Hydra's `dump_hud` does, for a pixel
    /// comparison: `BUNS_HUD_DUMP=1 cargo test -p buns-overlay dump_hud`
    #[test]
    fn dump_hud() {
        if std::env::var_os("BUNS_HUD_DUMP").is_none() {
            return;
        }
        // No menu install: %TEMP%/modhud.rgba is rendered by Hydra's own
        // dump without one, so both see the same default palette.
        let scale = 3;
        let lines = super::hud_lines(59.0, 16.9, 58.0, 41.0, 62.0);
        let lay = art::hud_layout(&lines, scale);
        let (w, h) = (lay.panel_w as u32, lay.panel_h as u32);
        let history: Vec<f32> = (0..40)
            .map(|i| 52.0 + (i as f32 * 0.7).sin() * 8.0)
            .collect();
        let picture = art::rasterise_hud(w, h, &history, lines.len(), scale);
        let surface = super::Surface::new(w as i32, h as i32).expect("hud surface");
        surface.hud(&picture, &lines, &lay);
        let picture = surface.read();
        let dir = std::env::temp_dir();
        std::fs::write(dir.join("buns-hud.rgba"), &picture).unwrap();
        std::fs::write(dir.join("buns-hud.size"), format!("{w} {h}")).unwrap();
    }
}

#[cfg(test)]
mod harness {
    //! Drives the overlay's real input path with scripted desktop and pad
    //! state: the same `Pointer::poll` and `pad::Pad::poll` the window thread
    //! runs, with the Win32 source swapped for a script. This is the harness
    //! for a build whose title cannot be driven directly.

    use super::*;
    use victory_mods::keys::Key;
    use victory_mods::pad;

    /// Desktop state the test sets.
    struct Scripted {
        cursor: (i32, i32),
        left: bool,
        right: bool,
        over: bool,
        foreground: bool,
    }

    impl Default for Scripted {
        fn default() -> Scripted {
            Scripted {
                cursor: (0, 0),
                left: false,
                right: false,
                over: true,
                foreground: true,
            }
        }
    }

    impl Desktop for Scripted {
        fn cursor(&self) -> Option<(i32, i32)> {
            Some(self.cursor)
        }

        fn left(&self) -> bool {
            self.left
        }

        fn right(&self) -> bool {
            self.right
        }

        fn over(&self, _: HWND, _: (i32, i32)) -> bool {
            self.over
        }

        fn foreground(&self) -> bool {
            self.foreground
        }
    }

    struct ScriptedPad(u16);

    impl pad::Pads for ScriptedPad {
        fn buttons(&self) -> Option<u16> {
            Some(self.0)
        }
    }

    /// A clean menu at the root, open or closed, with the settings the tests
    /// assume. One test at a time: the menu is process-wide.
    fn fresh(open: bool) -> std::sync::MutexGuard<'static, ()> {
        let guard = TEST_MENU_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        victory_mods::menu::install_default();
        strip_dead_pages();
        let mut menu = victory_mods::menu::global();
        menu.open = open;
        menu.stack = vec![0];
        menu.cursor = 0;
        menu.set_choice("menu.pos.x", "free");
        menu.set_choice("menu.pos.y", "free");
        victory_mods::menu::set_releases_input(false);
        guard
    }

    fn pointer_at(path: &std::path::Path) -> Pointer {
        Pointer {
            origin: (0, 0),
            path: path.to_path_buf(),
            drag: None,
            click: None,
            hover: None,
            right_down: false,
        }
    }

    /// The layout the window thread would compute for this origin, at 1080p.
    fn plan_for(pointer: &Pointer) -> Plan {
        let lines = victory_mods::menu::lines();
        let unit = 2.0;
        let w = 756;
        let layout = art::layout(w as u32, 1080, &lines, unit);
        let h = layout.panel_h;
        let count = victory_mods::menu::global()
            .current()
            .map_or(0, |page| page.entries.len());
        let origin = POINT { x: 60, y: 60 };
        Plan {
            x: origin.x + pointer.origin.0,
            y: origin.y + pointer.origin.1,
            w,
            h,
            origin,
            cw: 1920,
            ch: 1080,
            unit,
            factor: 1.0,
            layout,
            lines,
            first: 0,
            count,
        }
    }

    /// The screen y of the middle of wrapped row `row`.
    fn row_y(plan: &Plan, row: i32) -> i32 {
        plan.y + plan.layout.text_top + row * plan.layout.line_h + plan.layout.line_h / 2
    }

    /// A click on the row under the cursor does what Enter does there.
    #[test]
    fn a_click_selects_the_hovered_row_and_acts_like_enter() {
        let _guard = fresh(true);
        let path = std::env::temp_dir().join("buns-harness-click.pos");
        let mut pointer = pointer_at(&path);
        let mut desk = Scripted::default();
        let plan = plan_for(&pointer);
        // Row 1 is entry 0 ("TEST ALL"); row 2 is entry 1 ("Self"). Use "Self".
        desk.cursor = (plan.x + 60, row_y(&plan, 2));
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        assert_eq!(
            victory_mods::menu::global().cursor,
            1,
            "hover selects the row"
        );

        desk.left = true;
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        desk.left = false;
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        let clicked = victory_mods::menu::global().current().unwrap().name;

        // Enter on the same row, from the same state.
        {
            let mut menu = victory_mods::menu::global();
            menu.stack = vec![0];
            menu.cursor = 1;
        }
        victory_mods::menu::key(Key::Enter);
        let entered = victory_mods::menu::global().current().unwrap().name;
        assert_eq!(clicked, entered);
        assert_eq!(victory_mods::menu::global().depth(), 2);
        let _ = std::fs::remove_file(&path);
    }

    /// Hover follows movement only, and only while the panel is under the
    /// cursor: a resting mouse leaves the arrow keys in charge.
    #[test]
    fn hover_follows_only_real_cursor_movement() {
        let _guard = fresh(true);
        let path = std::env::temp_dir().join("buns-harness-hover.pos");
        let mut pointer = pointer_at(&path);
        let mut desk = Scripted::default();
        let plan = plan_for(&pointer);
        desk.cursor = (plan.x + 60, row_y(&plan, 1));
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        assert_eq!(victory_mods::menu::global().cursor, 0);

        victory_mods::menu::key(Key::Down);
        assert_eq!(victory_mods::menu::global().cursor, 1);
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        assert_eq!(
            victory_mods::menu::global().cursor,
            1,
            "a resting cursor does not steal the selection"
        );

        desk.cursor = (plan.x + 60, row_y(&plan, 4));
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        assert_eq!(
            victory_mods::menu::global().cursor,
            3,
            "a move points at its row"
        );

        desk.over = false;
        desk.cursor = (plan.x + 60, row_y(&plan, 6));
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        assert_eq!(
            victory_mods::menu::global().cursor,
            3,
            "a cursor over another window is not the panel's"
        );

        // A press that starts over another window is not the panel's click.
        desk.left = true;
        desk.cursor = (plan.x + 60, row_y(&plan, 8));
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        desk.left = false;
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        assert_eq!(
            victory_mods::menu::global().cursor,
            3,
            "a press that starts elsewhere does not click"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// A drag moves the panel by the cursor's own delta, only past 4 px, stays
    /// inside the window, and writes the box file Hydra reads.
    #[test]
    fn a_drag_moves_the_panel_and_writes_hydras_box_file() {
        let _guard = fresh(true);
        let path = std::env::temp_dir().join("buns-harness-drag.pos");
        let _ = std::fs::remove_file(&path);
        let mut pointer = pointer_at(&path);
        let mut desk = Scripted::default();
        let mut plan = plan_for(&pointer);
        // The root page is tall enough at 1080p that a legitimate extra status
        // row can fill the screen and leave no vertical drag range. This test
        // is about the drag arithmetic, not the screen edge, so give it room;
        // the clamp is covered below against the same height.
        plan.ch = plan.h + 500;
        let screen_h = plan.ch;

        // A 3 px nudge is a click, not a drag; the header row does nothing.
        desk.cursor = (plan.x + 100, plan.y + 4);
        desk.left = true;
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        desk.cursor = (plan.x + 103, plan.y + 4);
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        assert_eq!(pointer.origin, (0, 0), "under the 4 px threshold");
        desk.left = false;
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        assert_eq!(pointer.origin, (0, 0));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "0 0");

        // 30 right and 10 down.
        desk.cursor = (plan.x + 100, plan.y + 4);
        desk.left = true;
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        desk.cursor = (plan.x + 130, plan.y + 14);
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        assert_eq!(pointer.origin, (30, 10));
        let mut moved = plan_for(&pointer);
        moved.ch = screen_h;
        assert_eq!((moved.x, moved.y), (90, 70), "the window follows the box");

        // Past the bottom-right corner: clamped to the title's client area.
        desk.cursor = (5000, 5000);
        pointer.poll(&desk, std::ptr::null_mut(), &moved);
        assert_eq!(pointer.origin, (1920 - 756, screen_h - moved.h));
        desk.left = false;
        pointer.poll(&desk, std::ptr::null_mut(), &moved);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("{} {}", 1920 - 756, screen_h - moved.h),
            "the box file holds Hydra's format"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_full_height_panel_has_no_vertical_drag_range() {
        let _guard = fresh(true);
        let path = std::env::temp_dir().join("buns-harness-full-height.pos");
        let mut pointer = pointer_at(&path);
        let mut desk = Scripted::default();
        let mut plan = plan_for(&pointer);
        plan.ch = plan.h;

        desk.cursor = (plan.x + 100, plan.y + 4);
        desk.left = true;
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        desk.cursor = (plan.x + 130, plan.y + 14);
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        assert_eq!(pointer.origin, (30, 0), "the screen edge holds y while x moves");
        desk.left = false;
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        let _ = std::fs::remove_file(&path);
    }

    /// Right-click backs out one page and closes at the root.
    #[test]
    fn right_click_goes_back_one_page_and_closes_at_the_root() {
        let _guard = fresh(true);
        let path = std::env::temp_dir().join("buns-harness-right.pos");
        let mut pointer = pointer_at(&path);
        let mut desk = Scripted::default();
        // Past "TEST ALL" to the first submenu.
        victory_mods::menu::key(Key::Down);
        victory_mods::menu::key(Key::Enter);
        assert_eq!(victory_mods::menu::global().depth(), 2);
        let plan = plan_for(&pointer);

        desk.right = true;
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        desk.right = false;
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        assert_eq!(victory_mods::menu::global().depth(), 1, "back one page");

        desk.right = true;
        pointer.poll(&desk, std::ptr::null_mut(), &plan);
        assert!(!victory_mods::menu::global().open, "closed at the root");
        let _ = std::fs::remove_file(&path);
    }

    /// LB+RB opens and closes the panel; the D-pad and A/B drive the menu.
    #[test]
    fn the_pad_opens_navigates_and_closes_the_panel() {
        let _guard = fresh(false);
        let mut pad = pad::Pad::new();
        assert!(pad.poll(&ScriptedPad(pad::CHORD)), "LB+RB opens");
        pad.poll(&ScriptedPad(0));
        pad.poll(&ScriptedPad(pad::DPAD_DOWN));
        assert_eq!(victory_mods::menu::global().cursor, 1, "D-pad down");
        pad.poll(&ScriptedPad(0));
        pad.poll(&ScriptedPad(pad::A));
        assert_eq!(victory_mods::menu::global().depth(), 2, "A opens the page");
        pad.poll(&ScriptedPad(0));
        pad.poll(&ScriptedPad(pad::B));
        assert_eq!(victory_mods::menu::global().depth(), 1, "B goes back");
        pad.poll(&ScriptedPad(0));
        assert!(!pad.poll(&ScriptedPad(pad::CHORD)), "LB+RB closes");
    }

    /// Hydra's FPS box: the `Overlay` toggle shows it only while the panel is
    /// closed; three lines, four scales, four corners at Hydra's 18 px margin.
    #[test]
    fn the_fps_box_is_hydras_hud() {
        let _guard = fresh(false);
        assert!(fps_box_wanted(false), "shown over the game");
        assert!(!fps_box_wanted(true), "the panel replaces it while open");
        victory_mods::menu::global().set_toggle("overlay.fps", false);
        assert!(!fps_box_wanted(false), "its toggle turns it off");
        victory_mods::menu::global().set_toggle("overlay.fps", true);

        let lines = hud_lines(59.6, 16.7, 60.2, 58.0, 62.0);
        assert_eq!(lines.len(), 3, "the frame rate, frame time and summary");
        assert_eq!(lines[0].text, "60 FPS");
        assert_eq!(lines[1].text, "FRAME 16.7 MS");
        assert_eq!(lines[2].text, "AVG 60  MIN 58  MAX 62");

        let normal = art::hud_layout(&lines, 3);
        let small = art::hud_layout(&lines, 2);
        let large = art::hud_layout(&lines, 4);
        let extra = art::hud_layout(&lines, 6);
        assert!(small.panel_w < normal.panel_w);
        assert!(normal.panel_w < large.panel_w && large.panel_w < extra.panel_w);
        assert!(small.panel_h < normal.panel_h);
        assert!(normal.panel_h < large.panel_h && large.panel_h < extra.panel_h);

        victory_mods::menu::global().set_choice("overlay.size", "large");
        assert_eq!(hud_scale(1.0), 4);
        victory_mods::menu::global().set_choice("overlay.size", "extra large");
        assert_eq!(hud_scale(1.0), 6);
        victory_mods::menu::global().set_choice("overlay.size", "small");
        assert_eq!(hud_scale(1.0), 2);
        victory_mods::menu::global().set_choice("overlay.size", "normal");
        assert_eq!(hud_scale(1.0), 3);

        let client = RECT {
            left: 100,
            top: 50,
            right: 2020,
            bottom: 1130,
        };
        assert_eq!(hud_at(client, "top left", 400, 200, 1.0), (118, 68));
        assert_eq!(hud_at(client, "top right", 400, 200, 1.0), (1602, 68));
        assert_eq!(hud_at(client, "bottom left", 400, 200, 1.0), (118, 912));
        assert_eq!(hud_at(client, "bottom right", 400, 200, 1.0), (1602, 912));

        // A 720p window shows the title's 4K output at a third: Hydra's box
        // and its margin land at a third of their output-size pixels.
        assert_eq!(hud_scale(1.0 / 3.0), 1);
        let small_client = RECT {
            left: 0,
            top: 0,
            right: 1280,
            bottom: 720,
        };
        assert_eq!(hud_at(small_client, "top left", 177, 88, 1.0 / 3.0), (6, 6));

        // Hydra's sampler: one rate every 200 ms, ten seconds kept, newest last.
        let mut hud = HudState {
            frames: 0,
            since: Instant::now(),
            history: Vec::new(),
            seq: 0,
        };
        let start = hud.since;
        assert!(
            hud_sample(&mut hud, start + Duration::from_millis(199), 11).is_none(),
            "no box before the first sample"
        );
        let first = hud_sample(&mut hud, start + Duration::from_millis(200), 12).expect("a sample");
        assert!(
            (first.fps - 60.0).abs() < 0.5,
            "twelve presented frames in 200 ms"
        );
        assert_eq!(first.history.len(), 1);
        for step in 1..=60u64 {
            let frames = 12 * (step + 1);
            hud_sample(&mut hud, start + Duration::from_millis(200 * step), frames);
        }
        let last = hud_sample(&mut hud, start + Duration::from_millis(200 * 61), 12 * 62)
            .expect("a sample");
        assert_eq!(last.history.len(), 50, "ten seconds at five a second");
        assert!((last.fps - 60.0).abs() < 0.5);
        // A title that presented nothing since the last sample adds none, as
        // Hydra's HUD does when the game is not drawing.
        let stalled = hud_sample(&mut hud, start + Duration::from_millis(200 * 62), 12 * 62)
            .expect("the last good sample");
        assert_eq!(stalled.history.len(), 50);
    }
}

/// The keys the shared panel takes on Larp, whose title reads the same
/// keyboard. F8 toggles the panel; while it is open the arrows and Enter /
/// Escape navigate it. F5's hand-back gesture is read by the overlay itself,
/// and F5/F6/F12 are world hotkeys read by `pedpool`'s thread, so none of
/// them need to reach the menu. Larp keeps the rest of its F-row, including
/// its F10 settings tree.
fn larp_menu_key(key: Key, panel_open: bool) -> bool {
    if key == Key::F8 {
        return true;
    }
    panel_open
        && matches!(
            key,
            Key::Up | Key::Down | Key::Left | Key::Right | Key::Enter | Key::Esc | Key::Delete
        )
}

#[cfg(test)]
mod larp_key_tests {
    use super::larp_menu_key;
    use crate::Key;

    #[test]
    fn larp_panel_takes_only_its_own_keys() {
        for key in [
            Key::F5,
            Key::F6,
            Key::F7,
            Key::F9,
            Key::F10,
            Key::Up,
            Key::Enter,
        ] {
            assert!(
                !larp_menu_key(key, false),
                "closed panel must not take {key:?}"
            );
        }
        assert!(larp_menu_key(Key::F8, false));
        assert!(larp_menu_key(Key::F8, true));
        assert!(larp_menu_key(Key::Up, true));
        assert!(larp_menu_key(Key::Enter, true));
        for key in [Key::F5, Key::F6, Key::F7, Key::F9, Key::F10] {
            assert!(
                !larp_menu_key(key, true),
                "world and native keys are not the panel's: {key:?}"
            );
        }
    }
}

#[cfg(test)]
mod image_size_tests {
    use super::image_size;

    /// A fake mapped image: `lfanew` at `+0x3C`, `SizeOfImage` 0x50 past it.
    fn fake_image(size: u32) -> Vec<u8> {
        let mut image = vec![0u8; 0x200];
        image[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        image[0x80 + 0x50..0x80 + 0x54].copy_from_slice(&size.to_le_bytes());
        image
    }

    #[test]
    fn parses_size_of_image_from_pe_headers() {
        let image = fake_image(0x0B06_D000);
        let base = image.as_ptr() as usize;
        assert!(base >= 0x1_0000, "the heap is a valid image base");
        assert_eq!(image_size(base), Some(0x0B06_D000));
    }

    #[test]
    fn rejects_headers_that_cannot_be_the_title() {
        let tiny = fake_image(0x0100_0000);
        assert_eq!(image_size(tiny.as_ptr() as usize), None);
        let zeroed = vec![0u8; 0x200];
        assert_eq!(image_size(zeroed.as_ptr() as usize), None);
        assert_eq!(image_size(0), None);
    }
}
