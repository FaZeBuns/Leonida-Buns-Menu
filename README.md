<p align="center">
  <b>LEONIDA BUNS MENU</b><br>
  <i>An open-source GTA V Enhanced mod menu and Direct3D 12 PC runtime.</i>
</p>

<h1 align="center">Leonida Buns Menu</h1>

<p align="center">
  Windows 10/11 x64 &middot; Rust (MSVC) &middot; Direct3D 12 &middot; GPL-3.0-or-later
</p>

> **Private preview.** This repository is private while the menu is finished.
> The source is complete and buildable; when it goes public, anyone can
> download it, build it, modify it, and share their changes under the GPL.

---

## Quick start: download, point at your files, play

1. **Get this repository.** Clone it, or use **Code -> Download ZIP** and
   extract it somewhere outside your game folder.
2. **Double-click `Setup-Leonida-Buns-Menu.cmd`.**
   - It asks for the folder that contains **your own** `game_scarlett_master.exe`.
   - It writes the git-ignored `victory.toml` with that path.
   - It checks Rust / Visual Studio C++ Build Tools (and can install them with
     `winget` if you say yes).
   - It downloads the required DirectX 12 Agility SDK, builds the runtime, and
     runs the GPU probe.
3. **Launch it.** The setup offers to start the game; after that, double-click
   **`Run-Leonida-Buns-Menu.cmd`**. In game, press **F1** or **F8** for the menu.

This repository **does not contain or download game files**. You must own a
legal copy of the game and point the setup at your own dump. The setup only
stores that folder path in the git-ignored `victory.toml`.

---

## What you get

- **In-game menu** (`F1` / `F8`) with mouse and keyboard navigation.
- **Player tools:** god mode, no-clip, waypoint teleport, bring nearby vehicle,
  position readouts, health probe and player scans.
- **Live runtime settings:** render scale, shadows, LOD/cull, ambient light,
  DLSS / FSR frame generation, overlays, and menu themes.
- **Mod surface:** hooks, signature scanning, dump/snapshot support, and a
  `mods/` folder for additional DLLs.
- **The whole D3D12 runtime:** the menu is built on the VIctory-Hydra runtime,
  so the same source also builds the PC executable that runs the title from
  your own files.
- **GPL-3.0-or-later source:** fork it, change it, publish your changes.

### Current status

The menu and runtime are usable, but this is still an experimental port. The
money tools in this snapshot are a **work in progress**: the source contains
scan/write experiments, and the drawn HUD cash value is still being connected
to the live wallet. Do not expect a finished money hack yet. Weapons, ammo, vehicle spawning and clothing tools are not part of this snapshot; the mod
surface is being prepared for them.

For the exact build/test status, including the wider GPU suite's pre-existing
failures, see [docs/STATUS.md](docs/STATUS.md).

---

## Controls

| Key | Action |
| :--- | :--- |
| **F1** or **F8** | Open / close the menu |
| **Arrow keys** | Move the cursor / change a choice |
| **Enter** | Toggle, activate, or open a submenu |
| **Esc**, **Backspace** | Back one page; close at the root |
| **F5** | God mode (while the menu is closed) |
| **F6** | No-clip (while the menu is closed) |
| **F12** | Teleport to the map waypoint |
| **F4** | Bring a nearby vehicle to you |
| **F7** | FPS overlay |
| **F9** | One memory scan pass |
| **F10** | Health probe |

The menu's own pages are **Home**, **Self / Player**, **Scan**, **Overlay**,
**Visual / Panel**, **Render**, **Mods / Hooks**, **Session**, **Keys**,
**Diagnostics**, **System**, and **About**. The panel position, theme and
toggles are saved to `%LOCALAPPDATA%\VIctory\menu.cfg`.

---

## Requirements

| Component | Needed for |
| :--- | :--- |
| Windows 10 (`19041+`) or Windows 11, x64 | Running the runtime |
| A Direct3D 12 GPU with Shader Model 6.6 and mesh shaders | Rendering |
| A legal game dump containing `game_scarlett_master.exe` | Running the title |
| Rust `1.98.1` (the pinned toolchain) | Building from source |
| Visual Studio 2022 C++ Build Tools + Windows SDK | Linking on Windows |
| DirectX 12 Agility SDK `1.620.2` (x64) | Required at runtime |
| NVIDIA Streamline / AMD FidelityFX SDKs | Optional DLSS / FSR frame generation |

The setup script downloads the Agility SDK and the optional upscaler SDKs, and
builds the release runtime. If the machine has no Rust or MSVC, it offers to
install them with `winget`.

---

## Manual build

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

The folder you select must contain `game_scarlett_master.exe`. The title data
(`.rpf` files) lives in the same folder or its expected subfolders.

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

---

## Where are my game files?

This project does **not** ship, host or link game data. You supply your own
legal dump. The folder normally contains:

```text
game_scarlett_master.exe
*.rpf
...the rest of your own dump...
```

Point the setup at that folder, not at its parent. If the setup says
`game_scarlett_master.exe was not found`, you selected the wrong level.

---

## Porting to another VIctory or Pavl fork

The menu is deliberately split from the renderer so it can be moved:

- `crates/victory-mods` is the menu state, input, hooks, scans and player
  helpers. It has no renderer dependency.
- `crates/victory-gpu/src/host/modpanel.rs` and `modart.rs` draw the panel.
- `crates/victory-gpu/src/mods.rs` calls `victory_mods::pedpool::auto()` once
  per presented frame.

A fork that already has a present-thread tick can add the menu with one call
and a small overlay. The full checklist, including how to adapt the game
identity and RVAs for a different dump, is in
**[docs/PORTING.md](docs/PORTING.md)**.

---

## Troubleshooting

| Symptom | Fix |
| :--- | :--- |
| `game_scarlett_master.exe` not found | Select the folder that directly contains the exe, not its parent. |
| `cargo` or `link.exe` not found | Run `Setup-Leonida-Buns-Menu.cmd -InstallBuildTools`. |
| `0x887E0003` at startup | The Agility SDK is missing or the wrong version. Run `.\Get-Agility-SDK.cmd`. |
| Menu does not open | Click the game window to focus it, then press **F1** or **F8**. |
| Stutter while moving | Run `.\Warm-Shaders.cmd` after the first launch or a driver update. |
| Low VRAM | Use `Run-Leonida-Buns-Menu.cmd -FourGB`. |
| Build/test details | See **[docs/QUICKSTART.md](docs/QUICKSTART.md)**. |

The detailed runtime, performance and rendering notes from VIctory-Hydra are
preserved in **[docs/VIctory-Hydra.md](docs/VIctory-Hydra.md)**.

---

## Repository layout

| Path | Purpose |
| :--- | :--- |
| `crates/victory-mods` | Menu state, keys, hooks, scans, player/ped helpers |
| `crates/victory-gpu` | D3D12 renderer and the menu's drawing |
| `crates/victory-game` | Title-specific formats, identities and patches |
| `crates/victory-loader`, `victory-hle` | Runs the title image and its console API surface |
| `apps/victory` | Command-line front end (`probe`, `run`, `config`, ...) |
| `scripts` | Setup, play and SDK download helpers |
| `docs` | Quick start, porting, controls and deep runtime notes |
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
cargo test --workspace --locked
cargo xtask policy
```

---

## Credits and legal

Leonida Buns Menu is a menu-focused distribution built on **VIctory-Hydra**,
which in turn builds on **VIctory** by Marvisak and many community forks
(fxceless, DexNom, Belobug, myokex, and others). The full credit list and the
runtime engineering notes are in
[docs/VIctory-Hydra.md](docs/VIctory-Hydra.md).

This repository contains **zero** copyrighted game code, binaries, textures,
shaders, audio, screenshots or save data. Every runtime file comes from the
user's own legal dump. The menu banner in a clean clone is a generated
placeholder; the original game-derived banner is not distributed. See
[docs/asset-policy.md](docs/asset-policy.md).
