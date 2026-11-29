# Porting the menu to another VIctory or Pavl fork

The menu is split from the renderer on purpose. `crates/victory-mods` contains
the state, input edges, hooks, scans and player helpers, and does not depend on
the D3D12 backend. That makes it possible to move the menu into another
VIctory/Pavl fork, or to adapt this runtime to a different dump.

There are three levels of porting. Pick the smallest one that solves your
problem.

---

## A. Use this runtime with your own dump (no code changes)

This is the normal path and the one the setup script automates.

1. Build or download this repository.
2. Point `victory.toml` (git-ignored) at the folder containing your
   `game_scarlett_master.exe`:

   ```toml
   [paths]
   game_dir = 'D:\Games\MyDump'
   ```

3. Run `Run-Leonida-Buns-Menu.cmd`.

Environment variables override the file:

```powershell
$env:VICTORY_GAME_DIR = 'D:\Games\MyDump'
$env:VICTORY_CACHE_DIR = 'D:\Games\MyCache'
$env:VICTORY_DATA_DIR  = 'D:\Games\MyData'
```

Use this route when you simply want the menu on your own PC.

---

## B. Graft the menu into an existing VIctory/Pavl fork

This is for a fork that already runs the title but has no menu, or has a
different overlay you want to keep.

### B1. Add the crate

Copy `crates/victory-mods` into the fork (or add this repository as a path
dependency) and add it to the workspace:

```toml
[dependencies]
victory-mods = { path = "crates/victory-mods" }
```

`victory-mods` depends on `victory-core`, `anyhow`, `tracing` and
`windows-sys`. The menu state itself has no GPU dependency.

### B2. Tick it from the present thread

`crates/victory-gpu/src/mods.rs` is the whole integration on the runtime side:

```rust
/// Called once per presented frame.
pub(crate) fn tick() {
    victory_mods::pedpool::auto();
}
```

Call that once per presented frame, on the same thread that presents. The
menu's `auto()` throttles its own scans and hotkey work; it is safe to call
every frame. Do **not** call it from a spawned worker or a reconstructed
remote thread: the player/ped helpers and money paths expect the title's
present thread.

If your fork already has an overlay tick, add `victory_mods::pedpool::auto()`
there and remove any duplicate F5/F6/F12 handlers from your old overlay.

### B3. Install the default pages once

At startup, before the first frame that draws the panel:

```rust
victory_mods::menu::install_default();
```

The panel's drawing code in `crates/victory-gpu/src/host/modpanel.rs` already
does this lazily, but an explicit call is clearer and avoids a race on the
first frame.

### B4. Feed key edges

If your fork owns the window procedure, translate the keys it already receives
into `victory_mods::keys::Key` and pass them to `victory_mods::menu::key(key)`.
The host's mapping is in `crates/victory-gpu/src/host/modpanel.rs`:

```rust
const KEYS: [(i32, Key); 10] = [
    (0x77, Key::F8),
    (0x70, Key::F8), // F1 also opens the panel
    (0x26, Key::Up),
    (0x28, Key::Down),
    (0x25, Key::Left),
    (0x27, Key::Right),
    (0x0D, Key::Enter),
    (0x1B, Key::Esc),
    (0x08, Key::Delete),
    (0x2E, Key::Delete),
];
```

`victory_mods::keys::poll()` is available if you do not have a window
procedure to hook. It polls the host key state and is safe to call from the
present thread, but do not call both your own edge detection and `poll()` for
the same keys, or a press will be handled twice.

### B5. Draw the panel

The reference drawing lives in:

- `crates/victory-gpu/src/host/modart.rs` — panel art, banner, themes,
  borders, particles.
- `crates/victory-gpu/src/host/modpanel.rs` — layout, text, mouse hit-testing,
  and the FPS overlay.

`victory_mods::menu::lines()` returns the rows to draw, and
`victory_mods::menu::visible()` says whether the panel is open. You can render
those rows with your fork's own overlay instead of copying the whole GPU path.
The menu's public types are re-exported from `victory_mods` (`Menu`, `Page`,
`Entry`, `Kind`, `Line`).

### B6. Optional: external mods

The play presets set `VICTORY_MODS_DIR` to the repository's `mods/` folder when
it exists. Keep that variable name if you want the same drop-in folder.

---

## C. Adapt the game identity, offsets and signatures

This is the part that is specific to the title build. It is only needed when
your dump is not the build this repository targets.

### C1. Where the title-specific code lives

| File | What it owns |
| :--- | :--- |
| `crates/victory-game/src/lib.rs` | Title identity, build constants, patches |
| `crates/victory-game/src/sgd5.rs` | Title container/build helpers |
| `crates/victory-mods/src/scan.rs` | Pattern scans and image-base helpers |
| `crates/victory-mods/src/pedpool.rs` | Pool, player-list and local-index RVAs |
| `crates/victory-mods/src/player.rs` | Wallet and player field reads/writes |
| `crates/victory-mods/src/hooks.rs` | Pattern-scanned hooks and trampolines |

Read the comments before changing constants. Many of them record how the value
was reversed and what a wrong value did (for example, reading `PLAYERLIST_RVA`
as a pointer instead of an array produced heap noise).

### C2. Re-derive the image base

Do not hardcode a process base. The image base changes on every launch, and
the runtime has to read the live PE header. Use `victory_mods::scan::image_base()`
or the existing `victory.exe` commands rather than copying an address from a
log.

### C3. Check the resolved build first

```powershell
.\target\release\victory.exe config
.\target\release\victory.exe probe
.\target\release\victory.exe inspect <path-to-game_scarlett_master.exe>
.\target\release\victory.exe census <path-to-game_scarlett_master.exe>
```

`config` prints the configured game/cache/data directories. `probe` checks the
host D3D12 device. `inspect` and `census` read the image without running it.
Use the logs to confirm which title build you actually have.

### C4. Update the signatures and RVAs

- Prefer a **pattern scan** over a hardcoded RVA when the function is stable
  across builds. `hooks::Pattern` and the scan helpers exist for that.
- If an RVA is still needed, keep it named, commented, and verified against a
  byte signature. The constants in `pedpool.rs` use the `0x...._....` style;
  keep Clippy happy by grouping hex digits in equal nibbles (`0x014D_9D20`).
- The money paths depend on the save-field lookup and stat-set native
  (`SAVE_FIELD_LOOKUP_RVA`, `STAT_SET_INT_RVA`). A wrong RVA can crash the
  title; test on a throwaway save and keep a restore point.
- The ped pool and player list are read-only until a write is explicitly
  requested. Keep that separation when porting.

### C5. Validate on your own save

1. Launch with the new build and reach the world.
2. Press **F1/F8** and check that the menu draws and navigates.
3. Use the Player readouts; they should resolve a live ped.
4. Try F5/F6/F12 on a throwaway save, not a main save.
5. Check the runtime log and crash reporter for `module+rva` names if something
   faults.

### C6. Do not ship proprietary files

Porting does not change the asset policy: no game executables, `.rpf` data,
saves, textures, shaders, audio, screenshots or logs with personal paths belong
in a commit. Use `cargo xtask policy` before opening a pull request.

---

## D. Porting checklist

- [ ] `victory-mods` is in the workspace and builds on its own.
- [ ] `pedpool::auto()` is called once per presented frame, on the present
      thread.
- [ ] `menu::install_default()` runs once at startup.
- [ ] Key edges reach `menu::key()` exactly once.
- [ ] The panel draws `menu::lines()` and respects `menu::visible()`.
- [ ] Your old overlay no longer handles the same F5/F6/F12 keys.
- [ ] `victory.exe config` / `probe` pass against your dump.
- [ ] Game identity and RVAs are verified for your build.
- [ ] `cargo test --workspace --locked` passes.
- [ ] `cargo xtask policy` passes.
- [ ] No game files, saves, screenshots or personal paths in the commit.
- [ ] GPL-3.0-or-later and upstream credits are preserved.

## E. Notes for Pavl-style forks

Pavl-style overlays often own their own hotkey thread and a per-frame overlay
tick. When merging:

1. Keep one per-frame tick. Call `pedpool::auto()` from it.
2. Remove duplicate F5/F6/F12 handling from the old overlay, or the menu and
   the overlay will both act on one press.
3. If the old overlay draws its own panel, either replace it with
   `menu::lines()` or keep both but do not let both capture the mouse.
4. Keep the fork's existing config keys; `VICTORY_GAME_DIR`, `VICTORY_CACHE_DIR`
   and `VICTORY_DATA_DIR` are the common ones.
5. Do not copy another person's game files or save data to test a port. Ask
   them to run the build against their own dump.

If you get stuck, open an issue with the exact build identity, the command you
ran, and the log line that failed. Do not attach a game dump or a save.
