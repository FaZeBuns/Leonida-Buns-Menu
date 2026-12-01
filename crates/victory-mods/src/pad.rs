//! The panel's controller.
//!
//! `LB + RB` opens and closes the panel; while it is open the D-pad and A/B
//! drive the same keys as the keyboard. The poll lives here, in the shared
//! crate, so Hydra's panel and the fork overlay run one implementation.
//!
//! [`Pads`] is the seam: the runtime reads XInput, a harness scripts button
//! states through the same poll.

use crate::keys::Key;
use crate::menu;

/// XInput button bits, as the pad reports them.
pub const DPAD_UP: u16 = 0x0001;
pub const DPAD_DOWN: u16 = 0x0002;
pub const DPAD_LEFT: u16 = 0x0004;
pub const DPAD_RIGHT: u16 = 0x0008;
pub const LEFT_SHOULDER: u16 = 0x0100;
pub const RIGHT_SHOULDER: u16 = 0x0200;
pub const A: u16 = 0x1000;
pub const B: u16 = 0x2000;

/// `LB + RB` opens and closes the panel.
pub const CHORD: u16 = LEFT_SHOULDER | RIGHT_SHOULDER;

/// The pad's buttons, mapped to the menu's keyboard actions.
pub const KEYS: [(u16, Key); 6] = [
    (DPAD_UP, Key::Up),
    (DPAD_DOWN, Key::Down),
    (DPAD_LEFT, Key::Left),
    (DPAD_RIGHT, Key::Right),
    (A, Key::Enter),
    (B, Key::Esc),
];

/// Where pad state comes from.
pub trait Pads {
    /// The buttons held on the first connected pad, or `None` if there is no
    /// pad at all (which resets the edge detector).
    fn buttons(&self) -> Option<u16>;
}

/// The host's XInput pads: slot 0 is the normal player slot, the rest are
/// checked because some setups enumerate there.
pub struct XInput;

impl Pads for XInput {
    fn buttons(&self) -> Option<u16> {
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
            for slot in 0..4u32 {
                let mut state = XINPUT_STATE::default();
                // SAFETY: room for one state; an empty slot just fails.
                if unsafe { XInputGetState(slot, &mut state) } == 0 {
                    return Some(state.Gamepad.wButtons);
                }
            }
        }
        None
    }
}

/// The panel's pad state across polls: which buttons were down, and whether the
/// open/close chord was held.
#[derive(Debug, Default, Clone, Copy)]
pub struct Pad {
    previous: u16,
    chord: bool,
}

impl Pad {
    /// A pad with nothing held.
    pub const fn new() -> Pad {
        Pad {
            previous: 0,
            chord: false,
        }
    }

    /// Applies one poll to the menu and returns whether the panel is open.
    ///
    /// Only presses are acted on (edges), so holding a direction moves the
    /// cursor once, and a pad that is not there resets the detector.
    pub fn poll(&mut self, pads: &impl Pads) -> bool {
        let Some(buttons) = pads.buttons() else {
            *self = Pad::default();
            return menu::visible();
        };
        let chord = buttons & CHORD == CHORD;
        // F5 hands input back to the title, the same as it does for the
        // keyboard: the panel stays up but the game gets the pad.
        if !menu::releases_input() {
            if chord && !self.chord {
                menu::key(Key::F8);
                menu::autosave();
            }
            if menu::visible() {
                for (bit, key) in KEYS {
                    if buttons & bit != 0 && self.previous & bit == 0 {
                        menu::key(key);
                        menu::autosave();
                    }
                }
            }
        }
        self.previous = buttons;
        self.chord = chord;
        menu::visible()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pad whose buttons the test sets.
    struct Scripted(Option<u16>);

    impl Pads for Scripted {
        fn buttons(&self) -> Option<u16> {
            self.0
        }
    }

    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn fresh(open: bool) -> std::sync::MutexGuard<'static, ()> {
        let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::menu::install_default();
        let mut menu = crate::menu::global();
        menu.open = open;
        menu.stack = vec![0];
        menu.cursor = 0;
        menu.set_choice("menu.pos.x", "free");
        crate::menu::set_releases_input(false);
        guard
    }

    #[test]
    fn the_chord_opens_and_closes_the_panel_once_per_press() {
        let _guard = fresh(false);
        let mut pad = Pad::new();
        assert!(pad.poll(&Scripted(Some(CHORD))), "chord opens");
        assert!(
            pad.poll(&Scripted(Some(CHORD))),
            "a held chord does not toggle again"
        );
        assert!(pad.poll(&Scripted(Some(0))), "the panel stays open");
        assert!(!pad.poll(&Scripted(Some(CHORD))), "chord closes");
    }

    /// The flag each fork's victory-hle reads: the title is muted while the
    /// panel is up, and F5 hands input back without closing it.
    #[test]
    fn captures_input_mutes_the_title_while_the_panel_is_up() {
        let _guard = fresh(false);
        let mut pad = Pad::new();
        assert!(!crate::menu::captures_input(), "closed: the title plays");
        pad.poll(&Scripted(Some(CHORD)));
        assert!(crate::menu::captures_input(), "open: the title is muted");
        crate::menu::set_releases_input(true);
        assert!(!crate::menu::captures_input(), "F5 hands input back");
        crate::menu::set_releases_input(false);
        assert!(crate::menu::captures_input());
    }

    #[test]
    fn the_dpad_and_a_b_drive_the_menu() {
        let _guard = fresh(true);
        let mut pad = Pad::new();
        pad.poll(&Scripted(Some(0)));
        pad.poll(&Scripted(Some(DPAD_DOWN)));
        assert_eq!(crate::menu::global().cursor, 1, "down moves the cursor");
        pad.poll(&Scripted(Some(DPAD_DOWN)));
        assert_eq!(crate::menu::global().cursor, 1, "held down does not repeat");
        pad.poll(&Scripted(Some(0)));
        pad.poll(&Scripted(Some(A)));
        assert_eq!(crate::menu::global().depth(), 2, "A opens the page");
        pad.poll(&Scripted(Some(0)));
        pad.poll(&Scripted(Some(B)));
        assert_eq!(crate::menu::global().depth(), 1, "B goes back");
    }

    #[test]
    fn f5_hands_the_pad_back() {
        let _guard = fresh(true);
        let mut pad = Pad::new();
        crate::menu::set_releases_input(true);
        pad.poll(&Scripted(Some(DPAD_DOWN)));
        assert_eq!(crate::menu::global().cursor, 0, "released pad is not read");
    }

    #[test]
    fn a_missing_pad_resets_the_edges() {
        let _guard = fresh(true);
        let mut pad = Pad::new();
        pad.poll(&Scripted(Some(DPAD_DOWN)));
        assert_eq!(crate::menu::global().cursor, 1);
        pad.poll(&Scripted(None));
        pad.poll(&Scripted(Some(DPAD_DOWN)));
        assert_eq!(crate::menu::global().cursor, 2, "reconnected pad starts clean");
    }
}
