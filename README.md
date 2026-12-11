<p align="center">
  <img src="docs/banner.gif" alt="Leonida Buns Menu — animated neon banner" width="100%">
</p>

<h1 align="center">Leonida Buns Menu</h1>

<p align="center">
  <i>An open-source GTA V Enhanced mod menu and Direct3D 12 PC runtime.</i>
</p>

<p align="center">
  Windows 10/11 x64 &middot; Rust (MSVC) &middot; Direct3D 12 &middot; GPL-3.0-or-later
</p>

<p align="center">
  <a href="https://github.com/FaZeBuns/Leonida-Buns-Menu/releases/latest/download/BunsMod.exe">
    <img src="https://img.shields.io/badge/%E2%AC%87%20DOWNLOAD-BunsMod.exe-2ea44f?style=for-the-badge&logo=windows&logoColor=white" alt="Download BunsMod.exe" width="690">
  </a>
  &nbsp;&nbsp;
  <a href="https://discord.gg/dqtpCdsC9z">
    <img src="https://img.shields.io/badge/DISCORD-JOIN%20THE%20SERVER-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Join the Discord" width="722">
  </a>
</p>

<p align="center">
  <a href="#requirements">Requirements</a>
  &nbsp;&middot;&nbsp;
  <a href="#keybinds">Keybinds</a>
  &nbsp;&middot;&nbsp;
  <a href="#one-click-launcher">How to install</a>
  &nbsp;&middot;&nbsp;
  <a href="https://discord.gg/dqtpCdsC9z">Discord</a>
</p>

> **The launcher is one EXE.** It installs the runtime and DirectX 12 Agility SDK
> for you, checks GitHub for updates, and starts the game with the menu loaded.
> You do **not** need a GitHub account, Rust, Visual Studio, Git or PowerShell
> scripts to play.

### What to download from GitHub

| Release asset | What it is | Do I need it? |
| :--- | :--- | :--- |
| **`BunsMod.exe`** | The one-click launcher | **Download this first.** It installs the runtime and DirectX 12 DLL for you. |
| `Victory-Hydra.exe` | The public runtime (stored locally as `runtime\victory.exe`) | The launcher downloads it automatically. Download it separately only for a manual/portable setup. |
| `D3D12Core.dll` | DirectX 12 Agility SDK 1.620.2 | The launcher downloads it automatically; manual setups need it beside the runtime. |
| `D3D12-LICENSE.txt` | Agility SDK licence | Reference only. |

**For a normal install, download only `BunsMod.exe`.** The launcher fetches
`Victory-Hydra.exe` and `D3D12Core.dll` from the same public release.

---

## Requirements

### To play with the launcher

| Component | Needed for |
| :--- | :--- |
| Windows 10 (`19041+`) or Windows 11, x64 | Running the launcher and runtime |
| A Direct3D 12 GPU with Shader Model 6.6 and mesh shaders | Rendering |
| A legal game dump containing files | Running the title |
| Internet for the first install and updates | Downloading the public runtime and Agility SDK |
| About 200 MB of free space in `%LOCALAPPDATA%` | Runtime, DirectX 12 DLL and caches |

The launcher downloads the public runtime and **DirectX 12 Agility SDK 1.620.2**
from GitHub and stores them in `%LOCALAPPDATA%\LeonidaBuns`. It never downloads
game files, save data or anything from your dump. The launcher is unsigned, so
Windows SmartScreen may ask you to choose **More info → Run anyway**.

### To build from source

| Component | Needed for |
| :--- | :--- |
| Rust `1.98.1` (the pinned toolchain) | Building the runtime and launcher |
| Visual Studio 2022 C++ Build Tools + Windows SDK | Linking on Windows |
| DirectX 12 Agility SDK `1.620.2` (x64) | Required at runtime; setup downloads it |

---

## Keybinds

The launcher's **REMAP** window changes or switches off every Buns feature
hotkey: **God mode**, **No-clip**, **No-clip fly up/down**, **Waypoint
teleport**, **Bring nearest vehicle**, **Vehicle boost**, **Flip vehicle**,
**Heal player**, **Clear wanted level** and the **FPS overlay**. The table
shows the default keys; the vehicle boost, flip, heal and clear-wanted keys
start **OFF** and can be switched on in REMAP. A remapped key applies the next
time you press **Play**.

| Key | Action |
| :--- | :--- |
| **F8** (or **F1** outside Darner/Larp) | Open / close the menu |
| **Arrow keys** | Move the cursor / change a choice |
| **Enter** | Toggle, activate, or open a submenu |
| **Esc**, **Backspace** | Back one page; close at the root |
| **F5** | God mode (menu closed); switch input (Buns Menu open) |
| **F6** | No-clip |
| **Space** / **Shift** | Fly up / down while no-clip is on |
| **F7** | FPS overlay |
| **OFF** (set in REMAP) | Vehicle boost, flip vehicle, heal player, clear wanted level |
| **F9** | One memory scan pass |
| **F10** | Health probe |
| **F12** | Teleport to the map waypoint |
| **F2** | TEST ALL: money, spawn, weapons + infinite clip, repair, invincibility, weather, wardrobe, emote, heal at once (Home page button too) |
| **F4** | Bring a nearby vehicle to you |
| **LB + RB** (controller) | Open / close the menu |
| **D-pad** (controller) | Move the cursor or change a choice |
| **A / B** (controller) | Accept / back or close |
| **Backtick / Tilde**, **Windows** | Lock / unlock mouse look (keyboard-to-pad) |

On **Larp**, **F5** god mode (with the panel closed), **F6** no-clip,
**F12** waypoint teleport and the no-clip fly keys work like every other
build. The vehicle, heal and wanted hotkeys stay off on Larp. The rest of the
F-row (F1-F4, F7, F9-F11) stays with Larp's native keyboard controls,
including its **F10** settings tree. The Buns panel opens with **F8** or **LB + RB** (not
F1, which stays Larp's); **F5** hands input back while the panel is open.
No-clip is also on **Self → No-clip**, and god mode is on
**Self → God mode**, the same switch as **F5**. Larp's `controls.ini` still
overrides any default row.

The menu's own pages are **Home**, **Self / Player**, **Vehicles**, **Hydra**,
**Scan**, **Overlay**, **Visual / Panel**, **Render**, **Mods / Hooks**,
**Session**, **Keys**, **Diagnostics**, **System**, and **About**. The menu
works with a physical XInput controller as well as keyboard and mouse; the
launcher also enables the GTA-style keyboard/mouse stand-in pad. The Hydra
pages mirror Hydra's own visual, output, input, performance and debug settings
and write them back to `victory-settings.txt`. Toggles and choices are written to
`%LOCALAPPDATA%\VIctory\config\menu.cfg` automatically and reload on the next
launch. The config, profiles, imports, exports and banners all live in that
local `VIctory` folder, X-Force style.

### Keyboard → controller

The launcher and the Hydra scripts set `VICTORY_KBM_GTA=1`. With it, the
keyboard and mouse drive the same XInput pad as a physical controller:

| Keyboard / mouse | Controller |
| :--- | :--- |
| `W A S D` | Left stick |
| Mouse, `I J K L` | Right stick (mouse look) |
| Arrow keys | D-pad |
| `Space`, `Enter` | A |
| `Backspace`, `X` | B |
| `R` | X |
| `F` | Y |
| `Tab`, `Q` | LB |
| `E` | RB |
| `Shift` | L3 |
| `Ctrl`, `C` | R3 |
| Left / middle / right mouse | RT / RB / LT |

This is the stand-in table for Hydra, NVIDIA, Drumroll and Darner. Larp keeps
its own native layout instead: its Classic preset and `controls.ini` map
Space to sprint and the handbrake (A), B to jump (X), Shift to crouch (L3),
Ctrl to reload (B), Q to cover (RB), E to enter vehicles (Y), Tab to the
weapon wheel (LB), and Z / X to the triggers. The Buns menu's own keys and the
panel chord are the same on every build.

Mouse look is locked with the **backtick / tilde** key or the
**Windows key**; press the same key again to unlock. **Esc** or **P** also unlocks. (**F2**
used to lock mouse look; it now runs TEST ALL.) These binds are the same on
Hydra, Darner, NVIDIA and Drumroll. Larp keeps its own native mouse and
keyboard path and its own documented layout; a `controls.ini` in the package
root or `bin` overrides any row, and its Classic preset still writes the same
keys Larp's settings screen shows. The
Windows key is swallowed while the game is focused, so it will not open Start.
Opening the Buns Menu preserves the current mouse lock state: if it was locked,
it stays locked; if it was unlocked, it stays unlocked. While the menu is open,
**F5** switches input between the menu and the game.
This is the GTA-style gameplay map, not a binding for every keyboard key; the
menu has its own keyboard and controller navigation.

---

## One-click launcher

1. **[Download `BunsMod.exe`](https://github.com/FaZeBuns/Leonida-Buns-Menu/releases/latest/download/BunsMod.exe)**
   and put it anywhere you like, such as your Desktop.
2. Run it. The launcher shows the animated Buns Menu banner, keybinds and the
   current install state, including the Hydra settings status.
3. Press **SETUP** once, then select the folder. The launcher downloads the runtime and Agility SDK
   and marks each row **READY**.
4. Press **PLAY**. The launcher closes and the game starts with the menu loaded.
   Press **F8** (or **F1** outside Darner/Larp) in game.

On later launches the launcher:

- detects the installed runtime, game folder and DirectX 12 DLL;
- asks for the game folder only if it is missing or has moved;
- checks the public GitHub release feed and installs a newer runtime automatically;
- still offers **PLAY** if the update check is offline or rate-limited.

Everything the launcher installs is public: no GitHub login, token or account is
used. A failed update never deletes a working install; close the game before
updating if the launcher reports that the runtime file is busy.

For how the launcher works and how releases are published, see
**[docs/LAUNCHER.md](docs/LAUNCHER.md)**.

---

## What's new in 0.5.6.4

- **A smaller, easier Keybind Remapper.** The big on-screen keyboard is gone.
  Click a feature, then press the key you want. **Esc** cancels. Every feature
  still has its own **ON/OFF** switch.
- **The window fits.** The remapper is now a compact two-column window, so the
  close button stays visible and nothing hangs below the launcher window. The
  launcher also opens a little larger by default.
- **Version 0.5.6.4** in the panel and launcher footer.

## What's new in 0.5.6.3

- **Remap every feature, not just three.** The Keybind Remapper now lists all
  eleven feature hotkeys: **God mode**, **No-clip**, **No-clip fly up**,
  **No-clip fly down**, **Waypoint teleport**, **Bring nearest vehicle**,
  **Vehicle boost**, **Flip vehicle**, **Heal player**, **Clear wanted
  level** and the **FPS overlay**. Each row has its own **ON/OFF** switch.
- **Off by default, easy to switch on.** Vehicle boost, flip, heal and clear
  wanted start **OFF** so they never take a game key. Click **ON** and the
  remapper gives the feature a free letter key; click a key on the keyboard
  below to choose your own.
- **The launcher card shows every feature key** in two compact columns, with
  **OFF** for anything switched off.
- **Version 0.5.6.3** in the panel and launcher footer.

## What's new in 0.5.6.2

- **The REMAP button is now easy to find.** It is bigger, green and gently
  flashing, with a small red **NEW** tag.
- **A full keyboard remapper.** The Keybind Remapper window shows **God mode**,
  **No-clip** and **Waypoint teleport** with **ON/OFF** switches at the top.
  Click an action, then click any key on the full keyboard below. Letters,
  numbers, F-keys, punctuation and navigation keys all work. F1 and F8 stay
  with the Buns Menu, and modifier keys, Esc, Enter, Backspace and the arrow
  keys are shown but cannot be hotkeys. The key is saved at once and applies
  the next time you press **Play**.
- **Version 0.5.6.2** in the panel and launcher footer.

## What's new in 0.5.6.1

- **Keybind remapper in the launcher.** Press **REMAP** on the CONTROLS &
  KEYBINDS card to open the Keybinds window. It changes or switches off
  **God mode** (default F5), **No-clip** (default F6) and **Waypoint
  teleport** (default F12). Click a key and press the new one, or press
  **OFF** to free it. For example, switch No-clip off to give F6 back to
  another mod menu. **RESET DEFAULTS** restores the documented keys, and two
  actions cannot share one key. The choice is saved in `launcher.toml` and
  applies the next time you press **Play**.
- **Version 0.5.6.1** in the panel and launcher footer.

## What's new in 0.5.6

- **LARP moves to LarpCity v1.3.0 and its new home.** LarpCity now publishes
  all code and releases at `git.larpcity.xyz`; its old GitHub repository is no
  longer updated. The Buns LARP build is rebuilt from the v1.3.0 stable source
  (`f2d29fea`) and packaged with the official `larp-v1.3.0-windows-FULL.zip`,
  so the exe and its replacement shaders match. The launcher shows the new
  home and installs this package.
- **What v1.3.0 brings:** the scoped shader cache (an update re-translates
  only the shaders it changes), a fix for the crash after about 30 minutes in
  a descriptor table, archives read about 4x faster, the frame-generation
  flicker fix on a driven car's bumper and wheels, keyboard/mouse and
  controller fixes, F10 options that apply at once, and a clearer `play.log`
  with the version, CPU, RAM, GPU and driver at the top.
- **The Buns panel is ported to v1.3.0's input code.** Opening F8 still shows
  the cursor and clears the clip, closing it restores the look lock, and the
  title's mouse messages cannot take the lock back while the panel is up.
  The rest of the menu and the shared save are unchanged.
- **One slow first start.** v1.3.0 changed its shader cache key, so the first
  launch translates every shader again and builds the pipelines once.
  LarpCity reports 10–30 minutes, longer on older CPUs. Later starts reuse
  the cache.
- **Version 0.5.6** in the panel and launcher footer.

## What's new in 0.5.5.16

- **Real on-foot momentum when exiting no-clip.** Standing ped locomotion
  overrides `SET_ENTITY_VELOCITY`, which made on-foot exits stop horizontally
  and drop straight down. Exiting no-clip on foot while moving now carries your
  horizontal and upward momentum in a smooth ballistic arc with air drag and
  gravity until you land (`IS_ENTITY_IN_AIR`).
- **Faster high-speed car exits.** Calls `SET_ENTITY_MAX_SPEED` before
  `SET_ENTITY_VELOCITY` on exit so the engine's built-in per-entity speed cap
  does not immediately throttle high-speed car launches.
- **Version 0.5.5.16** in the panel and launcher footer.

## What's new in 0.5.5.15

- **Fixed on-foot 3-second mid-air freeze on no-clip exit.** Re-calling
  `SET_ENTITY_COLLISION` every tick for 3 seconds after exiting no-clip kept
  resetting the player ped's physics so you hung motionless in mid-air before
  falling. No-clip now releases collision, gravity and freeze once on exit and
  hands off momentum cleanly over the unfreeze wake-up ticks.
- **Full-speed no-clip exits in cars.** Raised the exit velocity limit from
  300 m/s to 10000 m/s so toggling off no-clip at very high speeds no longer
  cuts your speed down artificially.
- **Version 0.5.5.15** in the panel and launcher footer.

## What's new in 0.5.5.14

- **No-clip keeps your momentum on exit.** Turning off no-clip (F6 or **Self →
  No-clip**) while moving now hands your current glide velocity straight to the
  game's physics (clamped at 300 m/s for physics safety) instead of zeroing it.
- **No more 3-second mid-air hang.** The 3-second post-release unfreeze loop
  used to re-zero velocity on every tick, which held you frozen in mid-air for
  3 seconds before letting you fall. It now only keeps collision, gravity and
  unfreeze active without touching velocity.
- **Version 0.5.5.14** in the panel and launcher footer.

## What's new in 0.5.5.13

- **Slower, softer no-clip ramps.** No-clip now takes about a second to build
  up to speed and about a second to glide to a stop. At very high speeds the
  ramp stretches further (about 1.5x at 1000 m/s, 2x at 10000 m/s), so the
  fastest settings start and stop gently too.
- **Faster no-clip speeds.** **Self → No-clip speed** now goes 5, 10, 20, 35,
  50, 100, 250, 500, 1000, 2500, 5000, 7500 and 10000 m/s.
- **Smoother at high speed.** No-clip used to move only every 40 ms above
  150 m/s and capped each step at 10 m, so fast settings stuttered and topped
  out around 250 m/s. It now moves every tick at every speed, the chosen speed
  is the real speed, and a frame hitch is clamped to 50 ms of travel instead of
  a big jump. Note: at thousands of m/s the world may not load in fast enough
  to keep up with you.
- **Version 0.5.5.13** in the panel and launcher footer.

## What's new in 0.5.5.12

- **Smooth no-clip.** No-clip now glides instead of snapping. Holding a key
  starts slow and smoothly builds up to your chosen **No-clip speed** (about
  half a second), and letting go eases you down to a soft stop instead of
  halting dead. Turning the camera mid-flight curves the path smoothly too.
  The same 10 m per-step cap and map bounds still keep high speeds safe for
  world streaming.
- **Version 0.5.5.12** in the panel and launcher footer.

## What's new in 0.5.5.11

- **Rainbow paint now changes the car.** **Vehicles → Rainbow paint** writes the
  car's primary paint colour directly into the same colour record the game
  paints from. It moves through a full hue circle — red, orange, yellow, green,
  cyan, blue, violet and magenta — on every hold tick, about 14 seconds for the
  full loop. The switch stays on when you close the menu and keeps going until
  you turn it off; the last colour stays on the car.
- **Fixed from 0.5.5.10:** the first version added fixed paint recipe tokens,
  but those tokens are car-specific, so the menu changed while the car did not.
  The new path writes the colour record directly and checks every pointer and
  the old colour before it writes; on a layout it does not know, it changes
  nothing and says so.
- **Version 0.5.5.11** in the panel and launcher footer.

## What's new in 0.5.5.9

- **Long pages scroll with the cursor.** When a page has more rows than the
  panel can show, moving onto a row near the bottom scrolls the list down and
  moving back up scrolls it up, so the selected option is never cut off at the
  panel edge. The breadcrumb, footer and hint stay in place.
- **Version 0.5.5.9** in the panel and launcher footer.

## What's new in 0.5.5.8

- **The build menu shows how old each build is.** Every row now ends with the
  age of that release asset in whole days, and the menu opens with a
  **Build Name / Days Old** header. The age comes from GitHub's `updated_at`
  timestamp for the asset, not a hard-coded list, so it changes as releases are
  published. An offline check shows a dash instead of guessing.
- **Version 0.5.5.8** in the panel and launcher footer.

## What's new in 0.5.5.7

- **God mode works from the menu.** Turning **God mode** on under **Self**
  now arms the same invincibility the **F5** key does, instead of only
  flipping a row that nothing read. **F5** and the menu row share one switch,
  so the panel shows the real state whichever one was used, and a switch
  flipped on before the player body exists takes effect as soon as it does.
- **Version 0.5.5.7** in the panel and launcher footer.

## What's new in 0.5.5.6

- **LARP is rebuilt on LarpCity v1.2.5.** The pinned source is `cb5d7f63` (the
  v1.2.5 release) and the runtime package is `larp-v1.2.5-windows-FULL.zip`,
  so the exe and its compiled replacement shaders match. v1.2.5 carries the
  reviewed fixes on top of v1.2.4: GPU stability (readback ordering, sparse
  unmaps, barrier scopes, oversized rectangle draws, the `ResourceDesc1` ABI
  and allocator realloc), frame-generation reprojection and history resets,
  DLSS preset fallback, presenter-window and Raw Input handling on capture,
  vehicle headlights on Xbox X, trimming of `LARP_CACHE_DIR`/`LARP_DATA_DIR`/
  `LARP_GAME_DIR`, Opus and XMA decode fixes, the watchdog-before-image-unload
  fix, and faster present and command-list paths.
- **The panel follows v1.2.5's rewired mouse path.** Upstream now hands pointer
  capture between the title and presenter windows and tracks the hidden cursor
  per thread. The Buns overlay's pointer handling is ported onto that code:
  opening F8 shows the cursor and clears the clip, closing the panel restores
  the look lock, and the title's mouse messages cannot take the lock back
  while the panel is up. Losing focus with the panel open releases the capture
  cleanly. The rest of the menu and the shared save are unchanged.
- **No shader-cache rebuild from 0.5.5.5.** v1.2.5 reuses the v1.2.4 shader and
  pipeline cache, so an install that already has that cache only re-checks the
  pipelines: about a minute on the maintainers' RTX 3070 Ti. A fresh install,
  or one coming from 0.5.5.4 or earlier, has no v1.2.4 cache and still pays
  the one-time rebuild (about 7.5 minutes on an RTX 3070 Ti, and potentially
  30–60 minutes on slower CPUs).
- **Larp now logs the shader heap at start.** v1.2.5 writes the NVIDIA shader
  heap size to `play.log`, so the driver's **512 MiB** default is visible in
  Larp's own log as well as in **LARP FIX**. That heap is the almost-always
  cause of the mid-game `DXGI_ERROR_DEVICE_REMOVED` (`0x887A0005`) closes.
  **LARP FIX** still reads `larp.exe nv-profile`, shows the last
  `crashes.log` entry and offers the elevated one-click **FIX: SET SHADER HEAP
  TO 2048 MiB**, and the launcher still sets `LARP_D3D12_DRED=1` so a future
  device removal records crash breadcrumbs.
- **LARP's keyboard is Larp's own again.** 0.5.5.3 shared Hydra's name table
  with Larp, but Larp writes its Classic preset as binding names, and those
  names mean different buttons in Hydra's table: the preset scrambled, with
  Space sprinting, B on D-pad Up and X on B. LARP now uses Larp's own table,
  both with no `controls.ini` and for every file, including its Classic preset
  and settings screen.
  The Buns menu keys and the panel chord are unchanged.
- **Version 0.5.5.6** in the panel and launcher footer.

## What's new in 0.5.5.5

- **LARP is rebuilt on LarpCity v1.2.4.** The upstream project moved to
  `larpcity/larp`; the pinned source is `00af3db` (the v1.2.4 release) and the
  runtime package is `larp-v1.2.4-windows-FULL.zip`, so the exe and its
  compiled replacement shaders match. v1.2.4 carries 47 reviewed fixes on top
  of v1.2.3, including the progressive host-memory leak fix, the 30-second
  stall/watchdog work, the drawn-pipeline OOM guard, the hook/abort crash log,
  the first-frame atom-table hang fix and the save-migration fix. The Buns
  menu, its F8 panel and the shared keyboard table are unchanged.
- **The first start after 0.5.5.5 is slow, once.** LarpCity v1.2.4 changed its
  shader cache, so LARP rebuilds the whole cache on the first launch. The
  maintainers measured about 7.5 minutes on an RTX 3070 Ti and warn it can
  take 30–60 minutes on slower CPUs; the game looks busy until it finishes.
  Later starts are normal.
- **Why LARP was closing mid-game.** Larp's own `crashes.log` recorded
  `DXGI_ERROR_DEVICE_REMOVED` (`0x887A0005`), and `larp.exe nv-profile` reported
  the NVIDIA shader heap still at the driver's **512 MiB** default. Larp's
  troubleshooting guide names that as the almost-always cause of device
  removals a few minutes into play; it fills once the ray-tracing and compute
  pipelines load. It is a driver setting, not a save or menu bug.
- **LARP FIX in the launcher.** Selecting **LARP** now shows a **LARP FIX**
  button in the dock. It reads the shader heap and the last `crashes.log`
  entry, then offers the one-click **FIX: SET SHADER HEAP TO 2048 MiB** — Larp's
  own `nv-profile` command, run elevated after the normal Windows UAC prompt.
  Restart LARP afterwards; the driver applies the new heap at process start.
  The panel also opens the crash log and the Larp folder, so a future close is
  visible instead of silent.
- **Crash breadcrumbs are on for LARP.** The launcher sets
  `LARP_D3D12_DRED=1`, so a device removal now records the command and faulting
  address in `crashes.log` instead of `no breadcrumbs`. It does not change
  rendering.
- **Version 0.5.5.5** in the panel and launcher footer.

## What's new in 0.5.5.4

- **Every build shares one save.** Hydra, NVIDIA, Drumroll, Darner and Larp now
  read and write `%LOCALAPPDATA%\darner\data\7952987A`, so switching builds in
  the launcher continues the same story instead of starting a new game. Darner
  already used that folder; the launcher passes it to Hydra, NVIDIA and
  Drumroll as `VICTORY_DATA_DIR` and to Larp as `LARP_DATA_DIR`.
- **Existing progress moves over on the first launch.** The newest complete
  profile from the old Larp package folder and from
  `%LOCALAPPDATA%\victory` is merged into the shared save once, save
  containers move as whole units, and the replaced profile is kept beside it as
  `7952987A.before-merge-<time>`. An older copy never overwrites a newer shared
  save, a save that was already adopted is not resurrected after you delete it,
  and a half-written version (no `manifest` yet) is ignored.
- **The SAVES button opens a save library.** **EXPORT ZIP** writes the current
  save to `%LOCALAPPDATA%\LeonidaBuns\saves` as a zip you can share in Discord;
  **IMPORT ZIP...** copies a downloaded zip into the library, and you can also
  drop zips or save folders into that folder and press **Refresh**. Each entry
  shows its `Story vN / Player vN` versions, read from the zip without
  extracting it, and a broken download (or one holding several saves) stays
  listed with the reason instead of disappearing. A container the game was
  still writing is left out of an export rather than shared half-finished.
- **Loading a save merges it into your own.** **LOAD** asks once, then replaces
  the containers the selected save holds and keeps everything else, so a save
  from someone else adds their story without wiping your settings or extra
  containers. Your previous save is kept as
  `7952987A.before-load-<time>` beside the shared folder. The load also wins
  over the one-time legacy merge, so an older Larp or Victory profile cannot
  replace the save you picked on the next launch; the game must be closed while
  a save is loaded.
- **Version 0.5.5.4** in the panel and launcher footer.

## What's new in 0.5.5.3

- **The Windows key locks and unlocks mouse look on NVIDIA and Drumroll.**
  Those two forks installed their own low-level Windows-key hook, which
  swallowed the key before the shared keyboard/mouse service could see it;
  the hook changed only the pointer visibility, so `~` worked but Windows did
  not. The forks now leave the key, the cursor clip and Esc/P to the one
  shared service, and their window procedure only keeps the pointer hidden
  while that service reports the look locked. Windows now toggles exactly as
  it does on Hydra.
- **Larp's keyboard uses Hydra's key table.** With no custom `controls.ini`,
  Larp's native mouse and keyboard path now presses the same controls as
  Hydra: Esc/`,` menu, Enter/Space A, Backspace/X B, R X, F Y, Tab/Q LB, E RB,
  Shift L3, Ctrl/C R3, V/M View, Z/B/N/T D-pad and the arrow keys. The mouse,
  raw input and `controls.ini` override path are unchanged. Larp's map moved
  to **Insert** so `M` can be View, and the old `1`-`4` D-pad extras were
  dropped.
- **Opening the Larp panel no longer releases the mouse.** F8 now leaves
  Larp's native capture exactly as it was: locked stays locked, unlocked
  stays unlocked. The panel also stops reporting a controller disconnect
  when it opens, because the input host no longer invents four connected pad
  slots that disappear again when the panel closes.
- **Menu settings reach the disk on the frame they change.** Autosave now
  runs after every key and before a notification's early return, and a failed
  write stays dirty so the next tick retries instead of losing the change.
  `%LOCALAPPDATA%\VIctory\config\menu.cfg` remains the one file every build
  reads, so a choice made in Hydra, NVIDIA, Drumroll, Darner or Larp comes
  back on the next launch.
- **Foxhound is gone from the launcher and releases.** Its upstream source has
  been unavailable since December 2026; the build selector, release assets,
  workflows and build scripts now carry Hydra, NVIDIA, Drumroll, Darner and
  Larp only. An old `build = "foxhound"` config opens on Hydra instead of
  failing to load.
- **Version 0.5.5.3** in the panel and launcher footer.

## What's new in 0.5.5.2

- **F5, F6 and F12 work on Larp again.** The Larp build shares those three
  world hotkeys with its native keyboard: **F5** toggles god mode while the
  panel is closed (in the panel it still hands input back), **F6** toggles
  no-clip, and **F12** teleports to the map waypoint. The rest of the F-row
  (F1-F4, F7, F9-F11) stays Larp's, including its F10 settings tree; F8 still
  opens the Buns panel.
- **Your Darner/VIctory save comes with you to Larp.** Larp keeps its profile
  inside its own package, so a fresh Larp install started at a new game even
  when Darner and Hydra had saves. On the first Larp install or launch,
  0.5.5.2 copies `saves` and `storage` from
  `%LOCALAPPDATA%\darner\data\7952987A` (or the older
  `%LOCALAPPDATA%\victory\data\7952987A`) into
  `runtime\builds\larp\data\7952987A`. It only does this once, never replaces
  a Larp profile that already has both a story save and storage, and keeps a
  fresh Larp profile beside the imported files as
  `7952987A.before-import-<time>`. Larp's own `settings.ini` is preserved. The
  result is written to `%LOCALAPPDATA%\LeonidaBuns\larp-saves.txt`, so a
  failed copy is not silent.
- **Version 0.5.5.2** in the panel and launcher footer.

## What's new in 0.5.5.1

- **Larp keeps its built-in keyboard input.** The launcher no longer forces
  `LARP_CONTROLS=mnk`; Larp's own `auto` mode uses the keyboard until a gamepad
  is used, then switches to the pad. This is the path a Steam Deck controller
  would use, though the Windows build itself has not been run on a Steam Deck.
- **No Buns world hotkeys on Larp (superseded by 0.5.5.2).** F2-F12 were
  left to Larp's keys in this release: its own F10 settings tree, account
  picker and keyboard prompts handle them. The Buns panel still opens with F8
  or LB + RB, and F5 only hands input back while the panel is open. The shared
  keyboard-to-pad stand-in is not installed on Larp. F6 and the other
  Buns-only hotkey actions were therefore unbound on this build. No-clip was
  still reachable from **Self → No-clip**; the menu pages kept the actions they
  expose. **0.5.5.2 restores F5, F6 and F12.**
- **Version 0.5.5.1** in the panel and launcher footer.

## What's new in 0.5.5

- **Larp joins the launcher.** The launcher now installs
  `larpcity/larp` with the same Buns menu as the other runtimes. Larp
  needs its complete runtime folder, so the release carries
  `Victory-Larp.zip` (the official shader replacements, DLSS, FSR and D3D12
  support with our patched `bin\larp.exe`). It installs under
  `runtime\builds\larp`, keeps its cache and saves inside that folder, and
  starts through `bin\larp.exe run ... --console series-x --execute`, reads
  Larp's `options.ini` frame-rate and stream-budget settings, and keeps the
  player's `options.ini`, `controls.ini`, cache and saves across updates.
  **F8** opens the Buns panel; Larp's own **F10** settings tree stays
  unchanged. Larp is GPL-3.0-or-later; its corresponding source is the public
  `larpcity/larp` repository, and the exact commit is recorded in
  `scripts/build-larp.ps1`.
- **Darner no longer double-fires keys.** Darner was reading its native
  keyboard/mouse and the shared Hydra keyboard-to-pad sample at the same time,
  so some keys pressed twice and mouse buttons overlapped synthetic triggers.
  The Buns Darner build now runs Darner as a pad-only title and gives the one
  shared Hydra pad sole ownership of the keyboard and mouse. The keybind table
  is the same one Hydra uses. NVIDIA and Drumroll use the same one-owner path.
- **Version 0.5.5** in the panel and launcher footer.

## What's new in 0.5.4

- **The feature buttons work on every build.** Money, weapons, ammo, vehicle
  repair and vehicle invincibility all drain through the game's script thread.
  The Buns overlay is the per-frame host for Darner, VIctory-NVIDIA and
  VIctory-Drumroll, but it only ran those feature ticks when it believed it was
  Darner, and the forks have no Hydra-style per-frame host at all — so their
  buttons queued work nothing executed. The overlay now runs the full feature
  tick set on every build that installs it (Hydra keeps its own), and the menu
  reports when the script-VM bridge is inactive instead of silently doing
  nothing. Darner's host also marks itself (`install_darner`) for its
  F1/quality path.
- **TEST ALL covers the reported features and both weapon routes.** One F2
  press (or the Home button) now also holds infinite clip on, repairs your car
  or the nearest one, applies vehicle invincibility, and sequences repair →
  invincibility → Lucia so the single vehicle queue and the shared spawn slot
  never overwrite each other. After the loadout scan it runs the item route,
  so the reliable grant path is exercised too. The run ends by logging each
  feature's latest Result (the item route reports on its own) and releases the
  infinite-clip hold and the test's one-shot vehicle invincibility; a saved ON
  switch is left as it was.
- **A weapon route that reliably grants.** The Weapons page has **Give all
  (item route)**, which hands every weapon over through the game's async item
  native — the route that granted weapons in testing — alongside the existing
  loadout collections.
- **Infinite clip holds from launch and says what it is doing.** The saved
  switch is read on every tick instead of only while the Weapons page is open,
  so it applies from the first script tick, and the Result line reports on/off.
- **Vehicle invincibility and bulletproof tyres turn off again.** Toggling
  them off (or changing cars) now clears the last car instead of leaving it
  permanently invincible. Repair & wash repairs the car you are sitting in
  first, falling back to the nearest car only when you are on foot.
- **The panel shows the real release number** (v0.5.4) instead of the old
  0.4.8.x label.
- **Darner updates show in the launcher.** The status badge no longer reports
  a Darner runtime as current just because it is Darner; a newer release shows
  UPDATE like every other build, and the automatic install already covered it.
- **No new Foxhound build (removed in 0.5.5.3).** Its upstream source is
  still unavailable; that release kept the installed Foxhound build and
  retried later.

## What's new in 0.5.3

- **Fixed mouse look doing nothing on Darner.** Pressing backtick/tilde or the
  Windows key locked the cursor but the camera never moved: Darner drove the
  camera only through its native raw-input hook, which stays starved while the
  cursor clips. Darner now runs the same shared keyboard/mouse lock as Hydra,
  launches as the keyboard/mouse build, and merges the shared right-stick
  sample into its pad — so locking the mouse turns the camera, on every
  runtime.
- **F2 is now TEST ALL.** One press (or the Home page button) queues a safe
  check in every script-thread feature at once — $1,000, a Super Emerus
  spawn, the full weapon loadout, a thunderstorm, the Take the L emote and a
  heal, with the Lucia outfit sequenced after the vehicle resolves — each
  reporting to its own status readout. Backtick/tilde and the Windows key
  remain the mouse-look lock.
- **No new Foxhound build this time (removed in 0.5.5.3).** Its upstream
  source was unavailable, so this release carried no new Foxhound exe; its
  launcher kept the installed build and retried the update later.

## What's new in 0.5.2

- **Fixed spawn car / money / weapons doing nothing on Darner.** Those buttons
  only queue work; the game's own script thread drains the queue through the
  script-VM hook. Hydra and the Victory forks installed that hook in `run.rs`,
  but Darner's patch never did, so every spawn, money change, weapon give,
  weather and wardrobe action queued forever and the status sat at "script VM
  hook inactive" or "queued — waiting". Darner's patch now installs the hook
  like the forks, and the shared overlay installs it as well, so no build can
  ship a menu whose buttons queue work nothing drains.
- **Same fix as a safety net in every build.** The overlay now installs the
  verified script-VM hook itself (a no-op on a wrong image, and a no-op when
  the host already installed it), covering Darner and any future runtime that
  forgets the explicit call.

## What's new in 0.5.1

- **Fixed the world-load crash in Darner and VIctory-NVIDIA.** The shared menu
  asks the title's own bone function for a ped's matrix while it works out
  which pool entry is the local player. That function writes a full 4x4 matrix
  (64 bytes); Darner and NVIDIA passed it a 48-byte stack buffer, so every call
  overwrote sixteen bytes of the surrounding stack frame and the title died
  about half a minute in, as the world finished loading. The buffer is now the
  size the title writes, in every build.
- **The bone matrix is read from the right row.** The translation lives in the
  fourth row of that matrix, not the third, so the player's ped is matched at
  its real position instead of a rotation row.

## What's new in 0.5.0

- **The launcher updates itself too.** When a release carries a newer
  `BunsMod.exe`, the running launcher downloads it beside itself, hands the
  file swap to a small helper that waits for the launcher to exit, replaces the
  old exe and starts the new one. A failed download or a locked file leaves the
  current launcher running, and the next check tries again. No more stale exe
  with a new runtime badge: the footer and the runtime update together.
- **Darner has the Buns menu and the same features as the other builds.** The
  Darner row is now built from Darner's source with `victory-mods` and the Buns
  overlay, instead of shipping an unmodified binary. **F8** opens the Buns
  panel; Darner's own **F1** quality and details menu stays where it is. The
  panel captures the pad and keyboard while it is open, so the title does not
  move or fire behind it (F5 hands input back), and the usual F5/F6/F7/F9/F10/F12
  hotkeys, toasts, cursor lock and per-build settings are there.
- **The auto account picker is a 10-second boot window everywhere.** Hydra and
  every fork now default to ten seconds even when started directly, and the
  cap is hard: no `VICTORY_AUTO_A` value can keep A tapping past the first ten
  seconds. Darner gained the same picker in its own input path. After ten
  seconds the picker stops and the keys are the player's.
- **`Victory-Darner.exe` carries the menu build** and stays the Darner row's
  asset, so Setup/Play installs exactly what this release tested.

## What's new in 0.4.8.9

- **`Victory-Darner.exe` is a release asset like the other builds.** The
  launcher installs it as `runtime\builds\darner\darner.exe` (Darner expects
  that name beside the title) and still falls back to tyr0nsur's pinned
  download if the asset is missing. The binary is Darner v2026.12.03.02,
  unmodified.
- **The Darner row is in the selector:** if your `BunsMod.exe` footer says
  0.4.8.6 or older, that launcher predates Darner and cannot update itself.
  Download `BunsMod.exe` from this release, replace the old file and open it;
  the dropdown then lists Victory-Hydra, Foxhound, VIctory-NVIDIA,
  VIctory-Drumroll and **Darner**.

## What's new in 0.4.8.8

- **Darner in the build selector:** the fifth runtime is tyr0nsur's Darner
  (`v2026.12.03.02`), installed into `runtime\builds\darner` and copied next to
  `game_scarlett_master.exe` when you press Play, which is where Darner looks
  for the title. It needs no `D3D12Core.dll`, keeps its own
  `%LOCALAPPDATA%\darner` settings, saves and shader cache, and uses its own
  F1 menu for quality and details.
- **A settings page in every build:** the forks' Buns menu now has a **Hydra**
  page with a quality readout, four presets (Series X 4K, High-end, Mid-tier,
  Low-end) and the detail rows — output, render scale, shadows, volumetrics,
  LOD, VRS, ambient light, texture no-wait and early depth. It uses Hydra's own
  labels and values and saves into that build's own `victory-settings.txt`;
  **save and restart** applies the file at startup, so switching builds never
  inherits another build's quality choices.
- **Per-build settings everywhere:** the launcher passes the launch profile to
  every Victory build (not just Hydra) and gives each one its own settings file
  and shader cache, so a preset in Hydra, Foxhound, NVIDIA, Drumroll or Darner
  stays in that build.

## What's new in 0.4.8.7

- **The auto account picker stops after 10 seconds:** the launcher and the Play
  scripts now limit the stand-in A presses to the first ten seconds of the game.
  If you do not touch anything, the picker no longer keeps advancing.
- **Self > First Person:** one press puts you in the nearest car (or creates one
  when none is close), waits 3 seconds, opens the phone with B, waits 5 seconds,
  then presses Backspace + M together for the first-person glitch. The panel
  closes first so the game receives the keys.

## What's new in 0.4.8.6

- **Choose the runtime in the launcher:** the installation card now has a build
  selector for **Victory-Hydra**, **Foxhound**, **VIctory-NVIDIA** and
  **VIctory-Drumroll** (the shared-memory fork). Each build installs into its
  own folder, so switching never overwrites another build.
- **Buns menu in every build:** the three forks are rebuilt with
  `victory-mods` and the Buns overlay replacing their own in-game panels. The
  overlay panel can no longer be mistaken for the game's window.
- **Hotkeys, toasts and cursor lock match Hydra:** in all three forks, F5/F6/F12
  and their notification toasts work, and `~` or the Windows key locks and
  restores the cursor exactly as Hydra does.
- **Release zip carries every runtime:** installs from the zip work without
  a second download, and the launcher still fetches individual release assets
  when one is missing.

## What's new in 0.4.8.5

- **GIF banners keep their own speed:** imported GIFs now carry their frame
  delays into `banner.bin`, and the panel advances by elapsed time instead of a
  fixed 12-render tick count. The baked Buns banner runs at its intended 10 FPS,
  and imported GIFs no longer crawl at roughly half speed.
- **Preset relaunch is headless:** selecting a Hydra preset still saves and
  restarts the title, but the relaunch no longer opens a console window.
- **Discord row on Home:** **Discord** now sits below Settings and above Close
  Panel, and opens `https://discord.gg/dqtpCdsC9z` in the default browser.

## What's new in 0.4.8.4

- **Refresh folder in Config and Banner Art:** the new **Refresh config
  folder** and **Refresh banner folder** actions rescan the local folders and
  rebuild the picker, so newly dropped files appear without restarting.
- **Horizontal file pickers:** the Config page now has a **Config file** row and
  Banner Art has a **Banner image** row. Use **Left/Right** (or the D-pad) to
  scroll through as many configs or banners as are in the folder, then choose
  **Import selected config** or **Import selected image**.
- **Config picker sources:** `.cfg` files in `%LOCALAPPDATA%\VIctory\config` and
  `config\imports` are listed together. `menu.cfg` and the generated
  `export.cfg` stay out of the list. Imports still keep a backup and upgrade old
  files to the current format.
- **Banner picker sources:** PNG, JPG/JPEG, GIF, BMP, TIFF and WebP files in
  `%LOCALAPPDATA%\VIctory\banners` are listed newest first. **Import selected
  image** decodes the chosen file and reloads it live.
- **Hydra presets are safe now:** selecting Low-end, Mid-tier or High-end saves
  the complete preset and restarts the title once. The previous path live-applied
  a batch of renderer settings and could crash; the restart applies resolution,
  shadows, LOD and every restart-only value together. The game closing during
  that restart is expected.

## What's new in 0.4.8.3

- **Settings is now a deep X-Force-style tree:** Appearance (Theme, Banner Art,
  Effects), Layout (Position, Size, Rows), Text (Font, Scale), Colors
  (Selection, Border, Chrome, Text), Profiles and Config. Everything from
  0.4.8.2 is still there, split into the page it belongs on instead of one
  long list.
- **A real local config pack:** `%LOCALAPPDATA%\VIctory\config` holds
  `menu.cfg`, `profiles\`, `imports\` and `exports\`. Settings, Config,
  Profiles and Banner Art have **Open ... folder** actions that open the
  matching folder in Explorer.
- **Universal import/export:** configs carry `format=buns-menu-config` and a
  `version=` header. **Export config** writes `config\export.cfg` plus a
  timestamped copy under `exports\`. **Import config** reads
  `config\import.cfg` or the newest file in `config\imports`, keeps a backup of
  the current file, skips unknown keys, and writes the imported settings back
  in the current format. An old profile/config therefore works and then
  upgrades itself. A malformed or unrelated file does not replace defaults.
- **Ten profiles:** save, load, export, import or open the local profile
  folder. Profile imports use the same version-tolerant reader as configs.
- **Banner Art:** drop PNG, JPG/JPEG, GIF (animated or still), BMP, TIFF or
  WebP into `%LOCALAPPDATA%\VIctory\banners` and choose **Import newest image**;
  the header reloads without restarting. **Export banner** writes `export.png`,
  `export.jpg` and `export.gif`; **Reset banner** returns to the baked art.
- **Effects, Position, Size, Rows, Font, Scale and four colour pages** expose
  every panel setting instead of hiding them on one long page.
- **Website:** BunsBot syncs this page tree into the preview automatically.

## What's new in 0.4.8.2

- **Settings** is the bottom page of the root menu: theme, highlight and border
  colours, font, text size, menu width, banner/border/particles and opacity.
- **Custom colours:** set Theme to `custom`, then pick named colours on the
  Colors page for the selected-row gradient (Highlight A/B), the animated border
  (Border A/B), the backdrop and the text.
- **Profiles:** five local slots. In 0.4.8.2, Save profile / Load profile wrote
  plain text to `%LOCALAPPDATA%\VIctory\profiles\slotN.cfg`, next to `menu.cfg`;
  0.4.8.3 moves these under `config\profiles` and migrates the old files. The
  files are hand-editable and survive a new build.
- **Custom animated banner:** drop a `banner.bin` (`u32 frames`, `u32 width`,
  `u32 height`, then RGBA frames, row by row) at
  `%LOCALAPPDATA%\VIctory\banner.bin`. 0.4.8.3 moves this to `banners\banner.bin`
  and migrates it once. A missing or malformed file falls back to the baked
  banner.
- **Self** now carries only Hold position, Fly (hover), No-clip speed and God
  mode; the probe rows (position, address, candidates, spot, lift, health and
  the flight steps) are gone.

## What's new in 0.4.8.1

- **The panel keeps its size:** the description line under the build number no
  longer makes the whole menu shrink. A long hint wraps in its own two-row band
  instead of stepping the scale down, so the panel stays put as the cursor
  moves.
- **Overlay page is back on Home:** FPS overlay, frame time, box size and
  corner, notification size and time, and the panel's own render scale
  (0.25x to 3x) in one place.
- Cargo only takes three version numbers, so the packages stay `0.4.8` while
  the panel and launcher show `0.4.8.1`.

## What's new in 0.4.8

- **Home, cleaned up:** the root no longer appends a second World tab or the
  Chaos tab after Close panel. World keeps its original slot; Chaos stays out of
  the root menu.

## What's new in 0.4.7

- **Fixed the launch crash:** forcing the render scale to 1.0 at 4K made the
  title hit a breakpoint at `title+0x2219650` a few seconds in. The scale is
  back to what the environment asks for (launcher profile 0.667); 0.75 works as
  a middle ground via `VICTORY_RENDER_SCALE=0.75`.

## What's new in 0.4.6

- **Old launchers can't pin 2/3 any more:** launchers before 0.4.5 send
  `VICTORY_RENDER_SCALE=0.667` on every launch; the runtime now treats that
  exact value as the legacy default and renders at full output (1.0), so
  `hydra-patch.log` shows the 1.0 render-scale patch instead of `0.6668`.

## What's new in 0.4.5

- **Strip back to the pass that worked:** the bulk garment-table sweep made the
  game re-dress the ped, so Strip looked like it did nothing; removing the worn
  items (plus the re-strip watch) is what took the trousers off again.
- **Full-output 4K by default:** `VICTORY_RENDER_SCALE` now defaults to 1.0, so
  the title renders 3840x2160 instead of 2560x1440 upscaled. Lower it to 0.75
  or 0.667 if the frame rate matters more.

## What's new in 0.4.4

- **Strip uses FurrVI's garment table:** the 7,084 item hashes FurrVI's
  `clothing_data` classifies as garments are now the strip list, removed a
  batch per tick after the slot pass, so items the slot reader missed (the
  crop top) are taken off too.
- **No crash when Strip is turned off:** the strip watch stops before the game
  rebuilds the outfit, and only the ped's own saved outfit is re-applied.
- **Hair is opt-in again:** `VICTORY_HAIR=1` renders strand hair, which some
  programs translate imperfectly (see-through hair); without it peds are bald
  but never transparent.

## What's new in 0.4.3

- **Strip keeps itself stripped:** a stripped ped is checked every tick and
  garments the game puts back on (the crop top coming back after a ped rebuild)
  are removed again, logged, and reported by hash.
- **Sharper output:** `VICTORY_RENDER_SCALE=1.0` (F1 menu → Render scale)
  renders at full 4K instead of the 2/3 upscale, which is what made 4K look
  soft and aliased.

## What's new in 0.4.2

- **4K by default:** with no `VICTORY_OUTPUT`, the runtime now asks the title
  for 3840x2160 instead of leaving it on its own saved size, so a fresh install
  no longer comes up in 1080p. Set `VICTORY_OUTPUT` (or the F1 menu's Output
  row) to override.
- **Strip says what it could not take off:** after its two passes it reads the
  ped again and names any item the game kept (`the game kept 1 item(s): 0x…`)
  instead of reporting a clean strip.

## What's new in 0.4.1

- **Hair renders by default:** the strand-hair shaders now run unless
  `VICTORY_NO_HAIR=1` is set, so a fresh install no longer shows every ped bald.
- **Strip takes the top off:** upper/lower body *garment* categories are no
  longer protected, so Strip leaves only the head, skin and hair.
- **Switch to nearest ped uses the real switch:** it goes through
  `CHANGE_PLAYER_PED` and reports when the game refuses, instead of the old
  model-swap route that never moved the camera.

## What's new in 0.4.0

- **Money works both ways:** add, take, set and undo on the live wallet through
  the game's inventory item requests, each confirmed by reading the balance
  back.
- **Weapon grants are real:** the script-VM item task FurrVI uses, proven by the
  owned weapon count going up, plus drop, hide and keep-on-death.
- **Character switching works:** the game's own `CHANGE_PLAYER_PED` takes the
  camera and controls, with the player ped read back and the old ped parked.
- **Emotes page:** twelve base-game clips with dictionary streaming and playback
  read-back, plus the ported Take the L / Billy Bounce / Twerk rows.
- **Object spawner:** pick one of the nearest eight prop models, create it with
  `OBJECT_CREATE_AT`, verify it in the pool, and delete spawned props again.
- **Hair renders:** strand hair needs `VICTORY_HAIR=1`; without it the GPU layer
  skips the hair shaders and every ped looks bald.
- Menu root is now Self, Wardrobe, Weapons, Vehicles, Spawners, Money, Weather,
  World, Emotes and Hydra.

## What you get

- **In-game menu** (`F8`; `F1` outside Darner/Larp) with mouse and keyboard navigation.
- **Player tools:** god mode, no-clip, waypoint teleport, bring nearby vehicle,
  position readouts, health probe and player scans.
- **Wardrobe & characters:** naked/strip toggle, outfit presets, a ped spawner
  that creates a fresh copy on every press, and **real character switching** —
  the game's own `CHANGE_PLAYER_PED` moves the camera, controls and wanted level
  onto the target ped (the old player is parked, not deleted). The switch is
  confirmed by reading the player ped back, and the menu says so when the game
  refuses.
- **Weapons:** loadout giver (full, melee, fists or knife, default) through the
  same script-VM item task FurrVI uses — the grant is proven by the owned count
  going up — plus refill, fill clip, infinite clip, drop, hide, keep on death
  and remove all ammo.
- **Vehicles:** a 313-model catalog split by class, a manual nearest-vehicle
  scan, model-key readouts, summon a matching nearby loaded model, spawn the
  selected model (the runtime requests and waits for it to stream), repair/wash
  and enter the nearest vehicle.
- **Custom Buns Menu artwork:** the animated banner in the launcher, README and
  in-game header, plus the launcher and runtime icons.
- **Money:** add, take, set and undo on the ped's live wallet through the
  game's inventory (`currency_cash` add/remove requests), each one followed by
  a read-back of the new balance. Chapter 1 caps Jason's cash at $20,000; that
  is the game, not the mod.
- **Emotes:** twelve base-game clips (club dances, cheer, push-ups, sit-ups,
  yoga, stretch, selfie, smoke) played through `PLAY_ENTITY_SCRIPTED_ANIM`,
  with the dictionary streamed first and playback confirmed by read-back. The
  ported Take the L, Billy Bounce and Twerk rows are listed too; they show the
  real dance only with the asset-port `anim.rpf` package.
- **Object spawner:** pick one of the eight nearest prop models (props must
  already be in memory) and create it with `OBJECT_CREATE_AT`, verified in the
  object pool; **Delete spawned props** removes everything the menu created and
  confirms the pointers left the pool.
- **Hydra settings:** render scale, shadows, LOD/cull, ambient light, DLSS /
  FSR frame generation, overlays and debug switches, linked live to Hydra's
  `victory-settings.txt` and grouped under **Hydra** in the menu. Strand hair
  runs with `VICTORY_HAIR=1` (otherwise the GPU layer skips the hair shaders
  and every ped looks bald).
- **Menu settings:** themes, particles, border and the animated Buns banner.
- **Mod surface:** hooks, signature scanning, dump/snapshot support, and a
  `mods/` folder for additional DLLs.
- **The whole D3D12 runtime:** the menu is built on the VIctory-Hydra runtime,
  so the same source also builds the PC executable that runs the title from
  your own files.
- **GPL-3.0-or-later source:** fork it, change it, publish your changes.

### Current status

The menu and runtime are usable, but this is still an experimental port.
Verified in-game in this build: the wallet add/take route, the weapon item
grants (owned count goes up), character switching via `CHANGE_PLAYER_PED`, the
base-game emotes (playback read-back), the object spawner and its delete
(pool read-back), and the vehicle catalog, summon, spawn, repair and enter
actions. Every menu action reports what actually happened instead of failing
silently.

Known limits: switching to a *model* still needs a live ped of that model to
take over; the ported emotes need the asset-pack `anim.rpf`; props can only be
created from a model already in memory; money is capped by the game's chapter
limits.

For the exact build/test status, including the wider GPU suite's pre-existing
failures, see [docs/STATUS.md](docs/STATUS.md).

---

## Manual setup from source

Use this when you want to build or modify the runtime yourself.

1. **Get this repository.** Clone it, or use **Code → Download ZIP** and extract
   it somewhere outside your game folder.
2. **Double-click `Setup-Leonida-Buns-Menu.cmd`.**
   - It asks for the folder that contains **your own** files.
   - It writes the git-ignored `victory.toml` with that path.
   - It checks Rust / Visual Studio C++ Build Tools (and can install them with
     `winget` if you say yes).
   - It downloads the required DirectX 12 Agility SDK, builds the runtime, and
     runs the GPU probe.
3. **Launch it.** The setup offers to start the game; after that, double-click
   **`Run-Leonida-Buns-Menu.cmd`**. In game, press **F8** (or **F1** outside Darner/Larp) for the menu.

This repository **does not contain or download game files**. You must own a
legal copy of the game and point the setup at your own dump. The setup only
stores that folder path in the git-ignored `victory.toml`.

### Build the launcher

```powershell
cargo build --release --locked -p leonida-launcher
# target\release\leonida-launcher.exe
```

### Setup switches

```text
Setup-Leonida-Buns-Menu.cmd -GameDir "D:\Games\MyDump"
Setup-Leonida-Buns-Menu.cmd -InstallBuildTools
Setup-Leonida-Buns-Menu.cmd -SkipNvidia -SkipAmd
Setup-Leonida-Buns-Menu.cmd -NoLaunch
Run-Leonida-Buns-Menu.cmd -FourGB
```

Use `-FourGB` on a 4 GB GPU (it calls the low-VRAM play preset). Use
`-SkipNvidia` / `-SkipAmd` to skip the optional upscaler downloads.

### Manual runtime build

```powershell
git clone https://github.com/FaZeBuns/Leonida-Buns-Menu.git
cd Leonida-Buns-Menu

# Required: DirectX 12 Agility SDK 1.620.2 (x64)
.\Get-Agility-SDK.cmd

# Optional: DLSS / FSR frame generation
.\Get-NVIDIA-DLSS.cmd
.\Get-AMD-FidelityFX.cmd

# Build the release runtime
cargo build --release --locked -p victory

# Verify the GPU / D3D12 device
.\target\release\victory.exe probe
```

Then create `victory.toml` (it is git-ignored) or set `VICTORY_GAME_DIR`:

```toml
[paths]
game_dir = 'D:\Games\MyDump'
```

```powershell
$env:VICTORY_GAME_DIR = 'D:\Games\MyDump'
.\Run-Leonida-Buns-Menu.cmd
```

The folder you select must contain files. The title data
(`.rpf` files) lives in the same folder or its expected subfolders.

---

## Where are my game files?

This project does **not** ship, host or link game data. You supply your own
legal dump. The folder normally contains:

```text
files
*.rpf
...the rest of your own dump...
```

Point the launcher or setup at that folder, not at its parent. If the launcher
says `files` was not found, you selected the wrong level.

---

## Troubleshooting

| Symptom | Fix |
| :--- | :--- |
| SmartScreen blocks `BunsMod.exe` | Choose **More info → Run anyway**. The launcher is unsigned. |
| Launcher cannot check GitHub | Check your connection; if the runtime is installed, **PLAY** still works. Otherwise **SETUP** tries the direct release download. |
| Launcher says the runtime file is busy | Close the game, then press **RETRY**/restart the launcher. |
| `files` not found | Select the folder that directly contains the exe, not its parent. |
| `cargo` or `link.exe` not found | Run `Setup-Leonida-Buns-Menu.cmd -InstallBuildTools`. |
| `0x887E0003` at startup | The Agility SDK is missing or the wrong version. Press **SETUP** again or run `.\Get-Agility-SDK.cmd` for a source build. |
| Menu does not open | Click the game window to focus it, then press **F8** (or **F1** outside Darner/Larp). |
| Stutter while moving | Run `.\Warm-Shaders.cmd` after the first launch or a driver update. |
| Low VRAM | Use `Run-Leonida-Buns-Menu.cmd -FourGB`. |
| Build/test details | See **[docs/QUICKSTART.md](docs/QUICKSTART.md)**. |

The detailed runtime, performance and rendering notes from VIctory-Hydra are
preserved in **[docs/VIctory-Hydra.md](docs/VIctory-Hydra.md)**.

---

## Porting to another VIctory fork

The menu is deliberately split from the renderer so it can be moved:

- `crates/victory-mods` is the menu state, input, hooks, scans and player
  helpers. It has no renderer dependency.
- `crates/victory-gpu/src/host/modpanel.rs` and `modart.rs` draw the panel.
- `crates/victory-gpu/src/mods.rs` calls `victory_mods::pedpool::auto()` once
  per presented frame and flushes menu settings.

A fork that already has a present-thread tick can add the menu with one call
and a small overlay. The full checklist, including how to adapt the game
identity and RVAs for a different dump, is in
**[docs/PORTING.md](docs/PORTING.md)**.

---

## Repository layout

| Path | Purpose |
| :--- | :--- |
| `apps/launcher` | One-click launcher, installer and updater |
| `apps/victory` | Command-line front end (`probe`, `run`, `config`, ...) |
| `crates/victory-mods` | Menu state, keys, hooks, scans, player/ped helpers |
| `crates/victory-gpu` | D3D12 renderer and the menu's drawing |
| `crates/victory-game` | Title-specific formats, identities and patches |
| `crates/victory-loader`, `victory-hle` | Runs the title image and its console API surface |
| `scripts` | Setup, play and SDK download helpers |
| `docs` | Quick start, launcher, porting, controls and deep runtime notes |
| `mods` | Drop-in folder for additional mod DLLs |

---

## Open source and modifying it

This project is licensed under **GPL-3.0-or-later**. You can:

- download and build it for your own use;
- change the menu, runtime or docs;
- share your changes under the same license.

Please do not commit game files, save data, screenshots, logs containing
personal paths, or other people's personal information. The repository's
`xtask policy` check and `.githooks/pre-commit` enforce the asset policy.

Useful commands:

```powershell
cargo test -p victory-mods --locked
cargo test -p leonida-launcher --locked
cargo build --release --locked -p victory
cargo build --release --locked -p leonida-launcher
cargo xtask policy
```

---

## Credits and legal

Leonida Buns Menu is a menu-focused distribution built on **VIctory-Hydra**,
which in turn builds on **VIctory** by Marvisak and many community forks
(fxceless, DexNom, Belobug, myokex, and others). The full credit list and the
runtime engineering notes are in [docs/VIctory-Hydra.md](docs/VIctory-Hydra.md).

This repository contains **zero** copyrighted game code, binaries, textures,
shaders, audio, screenshots or save data. Every runtime file comes from the
user's own legal dump. The repository ships the custom animated Buns Menu
sunset banner and icons as original fork artwork; no game-derived banner is
distributed. See
[docs/asset-policy.md](docs/asset-policy.md).
