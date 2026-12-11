# One-click launcher

`BunsMod.exe` is the whole player-facing installer. It has no
scripts, no console window and no account requirement. It draws the banner and
keybinds, detects what is installed, downloads the public runtime when needed,
checks for updates, and hands off to the game.

## What it installs

Everything is under `%LOCALAPPDATA%\LeonidaBuns` (override with
`LEONIDA_BUNS_HOME` for a portable/test install):

```text
%LOCALAPPDATA%\LeonidaBuns\
  launcher.toml                 saved game folder + installed release + hotkeys
  runtime\
    victory.exe                 installed from Victory-Hydra.exe
    victory.toml                generated, contains only the game folder
    D3D12\
      D3D12Core.dll             public release asset (Agility SDK 1.620.2)
```

The launcher never downloads game files. The player selects the folder that
contains `game_scarlett_master.exe`; the path is written to `victory.toml` and
passed to the runtime through `VICTORY_GAME_DIR`. Hydra's settings stay in
`runtime\victory-settings.txt`; the launcher pins `VICTORY_MENU_FILE` to that
file so the F1 menu and the launcher always use the same settings. When
**PLAY** is pressed, the
launcher writes the config, starts:

```text
victory.exe run <game folder>\game_scarlett_master.exe --console series-x --execute
```

with its working directory set to `runtime\`, then closes itself. The runtime
loads the menu and the saved menu settings from `%LOCALAPPDATA%\VIctory\config\menu.cfg`.

The game accepts XInput controllers directly. In the menu, **LB + RB** opens or
closes it, the **D-pad** moves or changes a choice, **A** accepts, and **B**
goes back or closes. The launch profile also sets `VICTORY_KBM_GTA=1`, so a
keyboard and mouse can drive the GTA-style stand-in pad alongside a physical
controller. Press the **backtick / tilde** key or the **Windows key** to lock
mouse look to the right stick; press it again, or **Esc**/**P**, to unlock.
The Windows key is swallowed while the game has focus. Opening the Buns Menu
preserves the current mouse lock state; **F5** switches input between the menu
and the game while it is open. Larp uses its own native mouse and keyboard
path and its own layout: its Classic preset and `controls.ini` name the keys,
and the settings screen shows the same bindings.

## Keybinds

The green **REMAP** button on the launcher's CONTROLS & KEYBINDS card opens the
**Keybind Remapper** window. It changes or switches off every Buns feature
hotkey:

| Feature | Default | What it does |
| :--- | :--- | :--- |
| God mode | F5 | Turn god mode on or off |
| No-clip | F6 | Turn no-clip fly on or off |
| No-clip fly up | Space | Hold to fly up while no-clip is on |
| No-clip fly down | Shift | Hold to fly down while no-clip is on |
| Waypoint teleport | F12 | Teleport to the map waypoint |
| Bring nearest vehicle | F4 | Bring the nearest vehicle to you |
| Vehicle boost | OFF | Shoot the vehicle you are in forward |
| Flip vehicle | OFF | Put the vehicle back on its wheels |
| Heal player | OFF | Refill your health |
| Clear wanted level | OFF | Clear the wanted level |
| FPS overlay | F7 | Show or hide the FPS overlay |

The rows sit under **PLAYER** and **VEHICLE / WORLD**, each with an
**ON/OFF** switch. Click a feature or its key, then press the key you want on
your keyboard: letters, numbers, F-keys, punctuation and navigation keys all
work. Press **Esc** to cancel. An action that starts off gets a free letter key
when you click **ON**. F1 and F8 stay with the Buns Menu. Modifier keys, Esc,
Enter, Backspace and the arrow keys cannot be hotkeys. The key is saved at
once. **RESET DEFAULTS** puts the documented keys back, and two actions cannot
share a key.

The launcher saves the choice in `launcher.toml` and passes it to the runtime
as `VICTORY_KEY_GOD`, `VICTORY_KEY_NOCLIP`, `VICTORY_KEY_NOCLIP_UP`,
`VICTORY_KEY_NOCLIP_DOWN`, `VICTORY_KEY_WAYPOINT`, `VICTORY_KEY_VEHICLE`,
`VICTORY_KEY_BOOST`, `VICTORY_KEY_FLIP`, `VICTORY_KEY_HEAL`,
`VICTORY_KEY_WANTED` and `VICTORY_KEY_FPS`. Each value is a Windows
virtual-key code; `0` means off. A change applies the next time **PLAY** starts
the game. The Buns Menu key stays F8 on Larp and F8/F1 on the other builds,
and Larp's own F-row is not touched. On Larp only god mode, no-clip, the fly
keys and waypoint teleport work; the vehicle, heal and wanted hotkeys stay off.

## One save for every build

Every runtime reads and writes the same profile, so switching between Hydra,
NVIDIA, Drumroll, Darner and Larp continues the same story:

```text
%LOCALAPPDATA%\darner\data\7952987A\
  saves\                        story and settings save containers
  storage\                      local storage the title requires
  settings.ini                  Larp's own settings (only Larp reads it)
```

Darner chooses that folder itself. The launcher passes it to Hydra, NVIDIA and
Drumroll as `VICTORY_DATA_DIR` and to Larp as `LARP_DATA_DIR`, so every build
opens the same profile. The **SAVES** button in the dock opens the save
library.

Earlier releases kept Larp's profile inside `runtime\builds\larp\data` and
could leave a separate `%LOCALAPPDATA%\victory` folder. On every launch the
launcher merges the newest complete profile from those folders into the shared
one: save containers move as whole units, the replaced profile is kept beside
it as `7952987A.before-merge-<time>`, and a copy that is older than the shared
save is skipped. The result is written to
`%LOCALAPPDATA%\LeonidaBuns\saves.txt`.

### LARP stability

Larp closes mid-game when NVIDIA's shader heap for `bin\larp.exe` is left at
the driver's **512 MiB** default: its ray-tracing and compute pipelines fill it
a few minutes into play and DXGI removes the device (`0x887A0005`). This is a
driver setting, not a save or Buns-menu fault. Larp's `crashes.log` in the
shared profile records it.

With **LARP** selected, the dock's **LARP FIX** button opens a small panel that
shows the current shader heap and the last crash. **FIX: SET SHADER HEAP TO
2048 MiB** runs Larp's own `larp.exe nv-profile --mb 2048`; Windows shows one
UAC prompt, and LARP must be restarted for the driver to apply it. **REFRESH**
re-reads the state, **OPEN CRASH LOG** selects `crashes.log`, and **OPEN LARP
FOLDER** opens the installed package. The launcher also starts LARP with
`LARP_D3D12_DRED=1`, so the next device removal records the command and faulting
address instead of `no breadcrumbs`.

LARP itself is rebuilt from `git.larpcity.xyz/larpcity/larp` at `f2d29fea`
(the `v1.3.0` stable release) and packaged with the official `v1.3.0` Windows
NVIDIA runtime (`larp-v1.3.0-windows-FULL.zip`). LarpCity moved its code and
releases off GitHub; the old GitHub copy is no longer updated. An older
package is replaced automatically when 0.5.6 or a later build is installed.
The player's `options.ini`, `controls.ini`, `cache` and `data` are kept.
v1.3.0 changed the shader cache key, so coming from v1.2.x the first start
translates every shader again and builds the pipelines once: LarpCity reports
10–30 minutes, longer on older CPUs. Later starts reuse the cache, and later
Larp updates re-translate only the shaders they change. v1.3.0 also prints the
version, commit, CPU, RAM, GPU and driver at the top of `play.log`, so the
512 MiB shader heap default is visible in Larp's own log as well as in
**LARP FIX**.

### Save library

The **SAVES** window shows the shared save's `Story vN / Player vN` versions
and its folder, and keeps a list of saves you can load:

- **EXPORT ZIP** writes the current save to
  `%LOCALAPPDATA%\LeonidaBuns\saves\Buns-Save-<date>-<time>.zip` and selects it
  in Explorer. The zip holds `saves`, `storage` and Larp's `settings.ini`;
  `temp` and crash logs are left out. Share that file in Discord.
- **IMPORT ZIP...** copies a zip you downloaded into the library. You can also
  drop zips or save folders into the library yourself and press **Refresh**.
- Each entry lists its kind and version (read from a zip without extracting
  it). **LOAD** asks once, then merges that save into the shared one: the
  selected save's containers replace the shared copies, anything it does not
  hold is kept, and the previous shared profile is kept beside it as
  `7952987A.before-load-<time>`. Close the game before loading.
- An entry that is missing a story save, `storage` or a completed `manifest`
  stays in the list with the reason, so a bad download is visible instead of
  silently failing. A zip or folder that holds more than one save is refused:
  keep one save per file. A container the game was still writing is left out
  of an export.
- A load is remembered in `%LOCALAPPDATA%\LeonidaBuns\save-load.txt` and wins
  over the one-time legacy merge, so an older Larp or `victory` copy cannot
  replace the save you picked on the next launch. If that build is played
  again afterwards, its newer copy is merged as usual. The game must be
  closed while a save is loaded.

## Detection and updates

On startup the launcher reads `launcher.toml` and checks four things:

1. Is the game folder still valid (contains `game_scarlett_master.exe`)?
2. Is `runtime\victory.exe` present?
3. Is `runtime\D3D12\D3D12Core.dll` present?
4. Is the latest public GitHub release newer than the installed tag?

The single button changes with the state:

| State | Button | Action |
| :--- | :--- | :--- |
| Runtime or DirectX DLL missing | **SETUP** | Ask for the game folder if needed, then install the release |
| Game folder missing | **LOCATE GAME** | Open the native folder picker |
| Everything ready and current | **PLAY** | Start the game and close the launcher |
| Runtime installed, update available | **INSTALLING...** | Download the new runtime automatically |
| Update/install failed | **RETRY** / **PLAY** | Retry the check, or play the installed version |

Downloads use the public GitHub release API and its public
`releases/latest/download/...` URLs. No token, personal access token or GitHub
login is used. If the API is rate-limited or offline, the launcher keeps a
working install playable and uses the direct download route for **SETUP**.

Assets are downloaded to a temporary file in the same directory, checked for
the Windows `MZ` header, then renamed into place. An interrupted download does
not leave a half-written `victory.exe`. If the game is running, the old
executable cannot be replaced; the launcher reports that the file is busy and
keeps the old install usable.

## Public release assets

The release workflow uploads exactly these names, which the launcher looks up:

- `Victory-Hydra.exe`
- `D3D12Core.dll`
- `BunsMod.exe`
- `D3D12-LICENSE.txt`

The launcher downloads `Victory-Hydra.exe` and stores it locally as
`runtime\victory.exe`. The public launcher itself is attached as `BunsMod.exe`
so a fresh download always contains the newest UI and installer logic.

## Build

```powershell
cargo build --release --locked -p leonida-launcher
# target\release\leonida-launcher.exe
```

The animated Buns Menu banner is embedded with `include_bytes!` and decoded on
startup; the custom `.ico` is compiled into the executable by `embed-resource`.
There is no sidecar image to ship. The launcher is a normal Windows GUI
executable (no console), so
`--diagnose` writes a short report to
`%TEMP%\leonida-buns-launcher-diagnostics.txt` instead of stdout.

## Publishing a release

1. Bump `version` in `Cargo.toml` and `apps/launcher/Cargo.toml` (and tag it
   with the same `vX.Y.Z`).
2. Commit and push `main`.
3. Create and push the tag:

```powershell
git tag vX.Y.Z
git push origin vX.Y.Z
```

The `Release` workflow builds `victory.exe` and the launcher, downloads the
Agility SDK from NuGet, builds the pinned forks and Larp, stages them as
`Victory-Hydra.exe`, `BunsMod.exe` and `Victory-Larp.zip`, and creates or
updates the GitHub release. Darner is built in the same run with
`scripts/build-darner.ps1` and included in the release and the universal
`Buns-Menu-vX.Y.Z.zip`, so the published zip has all five runtimes. The Larp package step downloads larp's official
Windows NVIDIA full package and replaces its `bin\larp.exe` with the Buns
build; the source stays public at `larpcity/larp`. It needs only the workflow's normal `GITHUB_TOKEN` with
`contents: write`; players do not need any token.

The repository is public so the release assets and source are reachable
without authentication. The GPL requires the corresponding source to be
available with distributed binaries; keeping the repository public satisfies
that directly.
