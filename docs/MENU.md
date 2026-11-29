# Menu reference

## Opening and closing

- **F1** or **F8** opens and closes the panel.
- The panel takes the mouse while it is open. Click a row to select it, click a
  toggle/choice to change it, or use the keyboard.
- **Esc**, **Backspace** or **Delete** goes back one page; at the root it
  closes the panel.
- **F7** toggles the FPS overlay even while the panel is closed.

Every toggle and choice is written to `%LOCALAPPDATA%\VIctory\menu.cfg`
automatically on the presented frame where it changes, so closing the game and
opening it again keeps your settings. The open page and cursor are runtime-only
and are not persisted.

## Navigation

| Key | Action |
| :--- | :--- |
| Up / Down | Move the cursor |
| Left / Right | Change a choice, or go back / into a submenu |
| Enter | Toggle, activate, or open a submenu |
| Esc / Backspace / Delete | Back one page; close at the root |

## World hotkeys

These work while the menu is **closed** so the panel can use F5/F6 itself:

| Key | Action |
| :--- | :--- |
| F5 | God mode on/off |
| F6 | No-clip on/off (WASD to fly, Space/Shift up/down) |
| F12 | Teleport to the map waypoint |
| F4 | Bring a nearby vehicle to you |
| F7 | FPS overlay on/off |
| F9 | One memory scan pass |
| F10 | Health probe |
| F1 / F8 | Open the panel |

## Pages

| Page | What is there |
| :--- | :--- |
| **Home** | Entry point to every category |
| **Self** | Player and scan submenus |
| **Player** | Player address/position readouts, mark/teleport/lift, hold, fly, no-clip speed, health, god mode |
| **Scan** | Scan status and a manual scan step |
| **Overlay** | FPS box, corner, size, toast scale/duration, frame time |
| **Visual** | Panel theme and the Panel submenu |
| **Panel** | Banner, border, particles, opacity |
| **Render** | Render stats and render scale |
| **Mods** | Hook readouts and the experimental aim/hash tools |
| **Hooks** | Installed hooks and their status |
| **Session** | FPS, frame time, uptime, hook count |
| **Keys** | The key map the menu is using |
| **Diagnostics** | Render stats, player/scan/hook readouts |
| **System** | Runtime/system information |
| **About** | Build and project information |
| **Menu** | Panel appearance and close action |

## Status of the game-feature pages

The menu framework and the runtime are stable enough to use. The **money**
tools are still a work in progress: the source contains scan/write experiments,
and the drawn HUD cash text is not yet reliably rebuilt after a wallet write.
Treat them as developer tools, not a finished money hack.

Weapons, ammo, vehicle spawning, model changing and clothing pages are **not**
in this snapshot yet. The mod surface, hook helpers and menu pages are being
prepared so those features can be added without rewriting the panel.

## Custom banner

A clean clone builds with a generated placeholder header. To use your own
header, put a `banner.bin` in `crates/victory-mods/assets/` (it is
git-ignored). The format and size limits are in
[`crates/victory-mods/assets/README.md`](../crates/victory-mods/assets/README.md).

You can hide the header entirely in **Visual -> Panel -> Banner**.

## Troubleshooting the panel

- **No panel:** focus the game window and press F1/F8. If the game is running
  full-screen exclusive, try borderless/windowed.
- **Panel draws but keys do not move:** click the game window first so it owns
  the keyboard focus.
- **Mouse stuck in the panel:** press Esc to close it; the game gets the mouse
  back.
- **Settings do not persist:** check that `%LOCALAPPDATA%\VIctory` is writable.
