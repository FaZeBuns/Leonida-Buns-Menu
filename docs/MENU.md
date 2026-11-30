# Menu reference

## Opening and closing

- **F1** or **F8** opens and closes the panel.
- **LB + RB** on a controller opens and closes it too.
- The panel takes the mouse and controller while it is open. Click a row to
  select it, click a toggle/choice to change it, or use the keyboard/controller.
- **Esc**, **Backspace** or **Delete** goes back one page; at the root it
  closes the panel. **B** does the same on a controller.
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
| Enter / **A** | Toggle, activate, or open a submenu |
| Esc / Backspace / Delete / **B** | Back one page; close at the root |
| **D-pad** | Move the cursor or change a choice |
| **LB + RB** | Open / close the panel |

With keyboard-to-pad enabled (`VICTORY_KBM_GTA=1`, set by the launcher and
Hydra scripts), the **backtick / tilde** key, **F2**, or the **Windows key**
locks mouse look to the right stick. Press it again, or press **Esc**/**P**, to
unlock. The Windows key will not open Start while the game is focused. Opening
the menu keeps the current mouse-lock state.

## World hotkeys

These world hotkeys work while the menu is **closed** so the panel can use
F5/F6 itself. F5 also becomes the cursor/input toggle while the menu is open:

| Key | Action |
| :--- | :--- |
| F5 (menu open) | Switch input between menu and game; the existing mouse lock state is preserved when the menu opens |
| F5 (menu closed) | God mode on/off |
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
| **Wardrobe** | Naked/strip toggle, outfit presets, model changer and ped spawner |
| **Weapons** | Loadouts, refill, fill clip, infinite clip and remove ammo |
| **Vehicles** | Boost, flip upright, invincible, bulletproof tyres, close doors, remove windows, nearest vehicle, class groups, summon, repair/wash and enter actions |
| **World** | Slow motion (with hold), clear area, explosion ahead, and a link to Weather |
| **Chaos** | Full heal, god mode (30 s), invisible (20 s), super sprint (30 s), air strike, clean sweep, cops forgive you, random weather, teleport to waypoint |
| **Hydra** | Hydra Visual / Output / Input / Performance / Debug settings, linked live, plus Low-end / Mid-tier / High-end PC presets |
| **Player** | Heal, keep health full, clear/never wanted, invisible, fast run, plus the address/position readouts, mark/teleport/lift, hold, fly, no-clip speed, health and god mode |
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

The **Weather** page sets a weather type and reads the resolved hash back, and
sets the clock (06:00 to 00:00) with **Hold clock** re-setting it about once a
second. It never calls `PAUSE_CLOCK`: the project's own bridge records that
native dereferencing a null clock on this build. **Money** adds or subtracts
$1,000 on the player ped's cash and reads it back; the bank/stat route is not
wired in this build.

The **Hydra Presets** page applies three FurrVI-style presets over the live
Hydra knobs: Low-end PC (720p, 0.667 render, low LOD/1280 shadows, VRS 2x2,
60 FPS), Mid-tier PC (1080p, 0.75 render, quality DLSS, 120 FPS) and High-end
PC (1440p, native render, stock LOD/shadows, full ambient, uncapped).
Restart-only values are saved for the next start, exactly like changing them
on the Hydra pages.

The **Wardrobe** page strips clothing, cycles outfit presets, changes the local
player model to a story character or the nearest ped, and spawns a fresh ped on
every press. The **Weapons** page hands over a loadout (the game's own weapon
collection system), refills or fills the current clip, holds infinite clip, and
removes all carried ammo. The vehicle page identifies the nearest model after
**Refresh nearest**,
summons a matching nearby model, creates the selected model (requesting it and
waiting for it to stream), repairs/washes one and puts the player in a driver
seat. Creation uses the title's own `CREATE_VEHICLE` with the model-table index
the factory expects.

### Vehicles

- **Vehicles** opens with **Nearest vehicle: not scanned**. Press **Refresh
  nearest** to run the world lookup; opening the panel or a catalog page itself
  never calls into the world. The shared actions are Bring nearest, Repair &
  wash, Enter nearest and Refresh nearest.
- **Cars**, **Utility & work**, **Two wheels & tracks**, **Air & sea**, and
  **Emergency & service** group the classes. Each class page has a model choice,
  a Summon action and a Spawn action.
- The **Selected** readout shows the model name, the 32-bit name hash used by
  the lookup, and the 64-bit model key when the local model table has it.
- **Summon** searches the nearby loaded vehicles for the chosen model and warps
  the first match to you. If no match is nearby, the result line says so.
- **Spawn selected** requests the chosen model and creates it six metres in
  front of the player once it has streamed. The status line reports when the
  model is loading or could not be created. **F4** still brings the nearest
  vehicle regardless of model.

## Custom banner

The repository ships the custom animated Buns Menu sunset header in
`crates/victory-mods/assets/banner.bin`; the build embeds it and the panel
shows it at the top of every page. The same artwork is the animated
`docs/banner.gif` in the launcher and README. If you replace
that file with your own `banner.bin`, keep the format and size limits in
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
