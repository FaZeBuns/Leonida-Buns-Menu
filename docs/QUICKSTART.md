# Quick start

> **Just want to play?** Download
> [`BunsMod.exe`](https://github.com/FaZeBuns/Leonida-Buns-Menu/releases/latest/download/BunsMod.exe)
> and use the one-click launcher. It installs the runtime and Agility SDK for
> you and needs no GitHub account, Rust or build tools. This page is the
> source-build path.

This page is the shortest path from a downloaded repository to a running game
with the menu. It assumes Windows x64 and your own legal game files.

## 1. Get the repository

```powershell
git clone https://github.com/FaZeBuns/Leonida-Buns-Menu.git
cd Leonida-Buns-Menu
```

You can also use **Code -> Download ZIP** on GitHub and extract the archive.
Keep the folder somewhere with a few GB free for the Rust build and shader
cache.

**Do not put your game files inside the repository.** The setup writes their
location to `victory.toml`, which is git-ignored.

## 2. Know which folder to select

You need the folder that directly contains:

```text
game_scarlett_master.exe
```

Example layout:

```text
D:\Games\MyDump\
  game_scarlett_master.exe
  ...the rest of your own dump...
```

If you select `D:\Games` instead of `D:\Games\MyDump`, setup will report that
the executable was not found.

## 3. Run setup

Double-click **`Setup-Leonida-Buns-Menu.cmd`**.

It will:

1. Ask for the folder above and verify `game_scarlett_master.exe`.
2. Write `victory.toml` (git-ignored) with that path.
3. Check for Rust, Cargo, and the Visual Studio C++ build tools. If they are
   missing, it offers to install them with `winget`.
4. Download the DirectX 12 Agility SDK `1.620.2` and the optional DLSS / FSR
   SDKs.
5. Build `target\release\victory.exe`.
6. Run the GPU probe.
7. Offer to launch the game.

If you prefer to answer everything from the command line:

```powershell
.\Setup-Leonida-Buns-Menu.cmd -GameDir "D:\Games\MyDump"
```

On a 4 GB GPU, launch with the low-VRAM preset afterwards:

```powershell
.\Run-Leonida-Buns-Menu.cmd -FourGB
```

## 4. Play

After the first setup, double-click **`Run-Leonida-Buns-Menu.cmd`**.

- **F1** or **F8** opens the menu.
- **Arrow keys** move; **Enter** activates; **Esc** or **Backspace** goes back.
- **F5** god mode (also **Self → God mode** in the menu), **F6** no-clip,
  **F12** waypoint teleport, **F4** bring nearby vehicle, **F7** FPS overlay,
  **F9** scan, **F10** health probe.

More detail: [MENU.md](MENU.md).

## 5. Build manually (optional)

```powershell
.\Get-Agility-SDK.cmd
cargo build --release --locked -p victory
.\target\release\victory.exe probe
.\Run-Leonida-Buns-Menu.cmd
```

If you do not want the setup to launch the game, pass `-NoLaunch`.

## Requirements

| Item | Notes |
| :--- | :--- |
| Windows 10 `19041+` / Windows 11, x64 | The runtime is Windows-only. |
| Direct3D 12 GPU with SM 6.6 + mesh shaders | RTX 20/30/40/50, RX 6000/7000/9000, or equivalent. |
| 8 GB+ VRAM | 4 GB preset exists, but the full world is heavy. |
| 32 GB RAM | Recommended by the upstream runtime. |
| Rust `1.98.1` | Pinned in `rust-toolchain.toml`; `rustup` installs it. |
| VS 2022 C++ Build Tools + Windows SDK | Needed to link. The setup can install them. |
| Your own game dump | Not included, not downloaded, not linked. |

## Updating

```powershell
git pull
.\Setup-Leonida-Buns-Menu.cmd -SkipBuild
cargo build --release --locked -p victory
```

`victory.toml` survives updates because it is git-ignored. If your game files
move, run setup again or edit `victory.toml`:

```toml
[paths]
game_dir = 'D:\Games\MyDump'
```

Environment variables override the file: `VICTORY_GAME_DIR`,
`VICTORY_CACHE_DIR`, `VICTORY_DATA_DIR`.

## Troubleshooting

| Problem | What to do |
| :--- | :--- |
| `game_scarlett_master.exe was not found` | Choose the folder that directly contains the exe. |
| `cargo` is not recognized | Install Rust from <https://rustup.rs>, or run `Setup-Leonida-Buns-Menu.cmd -InstallBuildTools`. |
| `link.exe` / MSVC missing | Run setup with `-InstallBuildTools`, or install VS 2022 Build Tools with the "Desktop development with C++" workload. |
| `0x887E0003` when the game starts | The Agility SDK is missing or wrong. Run `.\Get-Agility-SDK.cmd`; it must be `1.620.2` x64. |
| Menu does not appear | Focus the game window and press **F1** or **F8**. Check the log under `%LOCALAPPDATA%\VIctory`. |
| Heavy stutter after a driver update | Run `.\Warm-Shaders.cmd` and let it finish, or let the cache rebuild during play. |
| Out of VRAM | Use `Run-Leonida-Buns-Menu.cmd -FourGB`. |
| Build fails with missing `banner.bin` | Do not create it manually; the crate's `build.rs` generates a placeholder. If you replaced the build script, restore it from this repo. |

## Logs and data

- Shader/pipeline cache: `%LOCALAPPDATA%\VIctory\cache-pareto` by default.
- Persistent game data: `%LOCALAPPDATA%\victory\data`.
- Menu settings: `%LOCALAPPDATA%\VIctory\menu.cfg`.
- The repository's `victory.toml` holds only the path to your own files and is
  never committed.

## Legal

This project does not provide game files. Use your own legally obtained copy.
Do not upload dumps, saves, extracted assets or screenshots of other people's
sessions to the repository or to issues.
