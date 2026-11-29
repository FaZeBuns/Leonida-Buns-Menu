# Drop-in mods

The play presets set `VICTORY_MODS_DIR` to this folder when it exists, so DLLs
placed here are available to the runtime's mod loader.

- Keep only your own DLLs here.
- Do not commit DLLs, game files, saves or logs; they are git-ignored.
- A mod must be built for the same architecture (Windows x64) and must not
  assume a fixed image base. Use the runtime's scan/hook helpers or resolve
  addresses dynamically.
- The menu source itself lives in `crates/victory-mods`; this folder is for
  external additions, not a replacement for the in-tree menu.
- Mods are loaded into the game process. Only run code you trust.

See `docs/PORTING.md` for the in-tree integration points.
