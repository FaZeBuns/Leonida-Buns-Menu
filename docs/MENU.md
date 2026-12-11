# Menu reference

## Opening and closing

- **F8** opens and closes the panel (**F1** outside Darner/Larp).
- **LB + RB** on a controller opens and closes it too.
- The panel takes the mouse and controller while it is open. Click a row to
  select it, click a toggle/choice to change it, or use the keyboard/controller.
- **Esc**, **Backspace** or **Delete** goes back one page; at the root it
  closes the panel. **B** does the same on a controller.
- **F7** toggles the FPS overlay even while the panel is closed (not on Larp).

Every toggle and choice is written to `%LOCALAPPDATA%\VIctory\config\menu.cfg`
automatically on the presented frame where it changes, so closing the game and
opening it again keeps your settings. The open page and cursor are runtime-only
and are not persisted. A 0.4.8.2 `menu.cfg` beside the profiles is imported once
and written back into the new `config` folder.

The local pack is deliberately X-Force-style and human-readable:

| Folder | What is in it |
| :--- | :--- |
| `VIctory\config` | `menu.cfg`, `export.cfg`, and any dropped `.cfg` configs |
| `VIctory\config\profiles` | `slot1.cfg` through `slot10.cfg`, `export.cfg`, `import.cfg` |
| `VIctory\config\imports` | dropped configs/profiles; the Config picker also scans this folder |
| `VIctory\config\exports` | timestamped exports and `pre-import-*.cfg` backups |
| `VIctory\banners` | dropped header images, `banner.bin`, `export.png/jpg/gif` |

Settings, Profiles and Banner Art all have an **Open ... folder** action, so the
folder opens in Explorer without leaving the panel. **Config** and **Banner
Art** also have a **Refresh ... folder** action. It rescans the folder and
rebuilds the file picker, so dropped files appear without restarting the game.
Use **Left/Right** on the **Config file** or **Banner image** row to scroll
through any number of files, then choose **Import selected config** or
**Import selected image**.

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
Hydra scripts), the **backtick / tilde** key or the **Windows key** locks mouse
look to the right stick. Press it again, or press **Esc**/**P**, to unlock.
(F2 is TEST ALL now.) The Windows key will not open Start while the game is focused. Opening
the menu keeps the current mouse-lock state, including on Larp, whose native
mouse path uses the same default key table and `controls.ini` overrides.

## World hotkeys

F5 changes meaning while the menu is open: it becomes the cursor/input
toggle. F6, F12 and the rest of the world hotkeys work whether the panel is
open or closed:

| Key | Action |
| :--- | :--- |
| F5 (menu open) | Switch input between menu and game; the existing mouse lock state is preserved when the menu opens |
| F5 (menu closed) | God mode on/off |
| F6 | No-clip on/off (WASD to fly, Space/Shift up/down) |
| Space / Shift | Fly up / down while no-clip is on |
| F12 | Teleport to the map waypoint |
| F4 | Bring a nearby vehicle to you |
| F7 | FPS overlay on/off |
| OFF (set in REMAP) | Vehicle boost, flip vehicle, heal player, clear wanted level |
| F9 | One memory scan pass |
| F10 | Health probe |
| F8 (F1 outside Darner/Larp) | Open the panel |

Every feature key in the table can be changed or switched off in the launcher's
**REMAP** window. The vehicle boost, flip, heal and clear-wanted keys start
**OFF**. The keys in the table are the defaults. A changed key applies the next
time the launcher starts the game; the panel key itself stays F8 (F1 outside
Darner/Larp).

On **Larp**, **F5** (god, panel closed), **F6** (no-clip), the no-clip fly keys
and **F12** (waypoint teleport) work like the other builds. The vehicle, heal
and wanted hotkeys stay off on Larp. The rest of the F-row
(F1-F4, F7, F9-F11) stays with Larp's built-in keyboard input and its own F10
settings tree. F8 and LB + RB open the Buns panel (F1 stays Larp's), and F5
hands input back while the panel is open. No-clip is also on
**Self → No-clip**, and god mode is on **Self → God mode**, the same
switch as **F5**.

## Pages

| Page | What is there |
| :--- | :--- |
| **Home** | Entry point to every category, plus the Discord invite and Close Panel |
| **Self** | First Person, player and scan submenus |
| **Wardrobe** | Naked/strip toggle, outfit presets, model changer and ped spawner |
| **Weapons** | Loadouts, refill, fill clip, infinite clip and remove ammo |
| **Vehicles** | Boost, flip upright, invincible, bulletproof tyres, rainbow paint, close doors, remove windows, nearest vehicle, class groups, summon, repair/wash and enter actions |
| **World** | Slow motion (with hold), clear area, explosion ahead, and a link to Weather |
| **Hydra** | Hydra Visual / Output / Input / Performance / Debug settings, linked live, plus Low-end / Mid-tier / High-end PC presets |
| **Player** | Heal, keep health full, clear/never wanted, invisible, fast run, plus the address/position readouts, mark/teleport/lift, hold, fly, no-clip speed, health and god mode |
| **Scan** | Scan status and a manual scan step |
| **Overlay** | FPS box, frame time, corner, size, toast scale/duration and the panel's render scale |
| **Settings** | Deep X-Force-style settings tree |
| **Appearance** | Theme, Banner Art and Effects |
| **Theme / Banner Art / Effects** | Palette, banner picker/refresh/import/export and border/particles |
| **Layout** | Position, Size and Rows submenus |
| **Text** | Font and Scale submenus |
| **Colors** | Selection, Border, Chrome and Text colour submenus |
| **Profiles** | Ten local slots, save/load/export/import/open folder |
| **Config** | Pick a config with Left/Right, import/export, refresh/open the folder, reset all settings |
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

The **Hydra Presets** page applies three FurrVI-style presets: Low-end PC
(720p, 0.667 render, low LOD/1280 shadows, VRS 2x2, 60 FPS), Mid-tier PC
(1080p, 0.75 render, quality DLSS, 120 FPS) and High-end PC (1440p, native
render, stock LOD/shadows, full ambient, uncapped). Selecting one saves the
whole preset first and then restarts the title, so resolution, shadows and
LOD are all applied at startup instead of being pushed live into a running
renderer. The game closing during that restart is expected.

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
- **Rainbow paint** keeps respraying the car you are driving: on every hold
  tick it writes the next hue into the car's primary paint material, so a full
  colour loop takes about 14 seconds. Turn the switch off and the last colour
  stays. This writes the game's colour record directly because the build has no
  colour setter.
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
`docs/banner.gif` in the launcher and README. The build-time `banner.bin` format
and size limits are documented in
[`crates/victory-mods/assets/README.md`](../crates/victory-mods/assets/README.md).

For a local header, open **Settings -> Appearance -> Banner Art**. Drop any of
these into `%LOCALAPPDATA%\VIctory\banners` and choose **Import newest image**:

- PNG (including APNG's first frame)
- JPG / JPEG
- GIF, including every animated frame
- BMP, TIFF and WebP

The importer scales the image to the panel header, writes a normalised
`banner.bin`, and reloads it immediately; no restart is needed. Animated GIFs
keep their own per-frame delays, so they play at the speed they were authored
at rather than at a fixed slow tick count. **Export banner**
writes `export.png`, `export.jpg` and an animated `export.gif` beside it. **Reset
banner** removes the custom file and returns to the baked artwork. A malformed
custom file falls back to the baked banner rather than showing a broken header.

You can hide the header entirely in **Banner Art -> Banner** or **Visual ->
Panel -> Banner**.

## Troubleshooting the panel

- **No panel:** focus the game window and press F8 (or F1 outside Darner/Larp). If the game is running
  full-screen exclusive, try borderless/windowed.
- **Panel draws but keys do not move:** click the game window first so it owns
  the keyboard focus.
- **Mouse stuck in the panel:** press Esc to close it; the game gets the mouse
  back.
- **Settings do not persist:** check that
  `%LOCALAPPDATA%\VIctory\config` is writable.
- **An import did nothing:** the file must be named `import.cfg` in
  `VIctory\config`/`VIctory\config\imports`, or be the newest `.cfg` in
  `imports`. Every import is backed up first in `config\exports`.
