//! Keyboard edges for the menu.
//!
//! Most builds read the pad, not the keyboard, so nothing else in the runtime
//! looks at these keys. Larp reads its own keyboard too; its overlay filters
//! this list so only the panel's keys reach it. Edges are taken from the host's
//! own key state, which the window procedure already receives; polling it keeps
//! the menu independent of which thread owns the window's message loop.

/// The keys the menu uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Previous item, or previous option off a choice.
    Up,
    /// Next item.
    Down,
    /// Previous option, or back one page.
    Left,
    /// Next option, or into a submenu.
    Right,
    /// Flip the toggle under the cursor.
    Enter,
    /// Back one page, or close at the root.
    Esc,
    /// Back one page, or close at the root: the same as Escape. Also sent by
    /// Backspace and the keypad's Del, which boards label differently.
    Delete,
    /// Marks where the player stands now.
    F5,
    /// Puts the player back on the marked spot.
    F6,
    /// Show or hide the FPS box.
    F7,
    /// Show or hide the panel.
    F8,
    /// One press of the memory scan.
    F9,
    /// One press of the health probe.
    F10,
}

/// The keys polled, in this order. Delete arrives as one of three virtual keys:
/// the one above the arrows, Backspace, or the keypad's Del.
const KEYS: [(Key, i32); 15] = [
    (Key::Up, 0x26),
    (Key::Down, 0x28),
    (Key::Left, 0x25),
    (Key::Right, 0x27),
    (Key::Enter, 0x0D),
    (Key::Esc, 0x1B),
    (Key::Delete, 0x2E),
    (Key::Delete, 0x08),
    (Key::Delete, 0x6E),
    (Key::F5, 0x74),
    (Key::F6, 0x75),
    (Key::F7, 0x76),
    (Key::F8, 0x77),
    (Key::F9, 0x78),
    (Key::F10, 0x79),
];

/// How many keys are polled.
const COUNT: usize = KEYS.len();

/// Which of them were down at the last poll.
static DOWN: std::sync::Mutex<[bool; COUNT]> = std::sync::Mutex::new([false; COUNT]);

/// The keys that went down since the last call.
///
/// Safe to call from any thread; cheap (one `GetAsyncKeyState` read per key).
pub fn poll() -> Vec<Key> {
    let mut down = DOWN.lock().unwrap_or_else(|e| e.into_inner());
    let mut pressed = Vec::new();
    for (slot, (key, code)) in KEYS.iter().enumerate() {
        // SAFETY: a plain query of the host's key state.
        let now = unsafe {
            windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(*code) as u16
                & 0x8000
                != 0
        };
        if now && !down[slot] {
            pressed.push(*key);
        }
        down[slot] = now;
    }
    pressed
}

/// Whether `key` is held down right now, for a feature that wants a sticky
/// control rather than an edge.
pub fn held(key: Key) -> bool {
    let code = KEYS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, c)| *c)
        .unwrap_or(0);
    // SAFETY: a plain query of the host's key state.
    unsafe {
        windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(code) as u16 & 0x8000 != 0
    }
}
