# Menu banner (optional)

`banner.bin` is **not** part of this repository. The original header was made
offline from a video frame sequence, and redistributing that would ship
game-derived art.

The build works without it: `crates/victory-mods/build.rs` writes a generated
placeholder into Cargo's `OUT_DIR` whenever this folder has no `banner.bin`.

## Use your own banner

Drop a file named `banner.bin` in this folder. It is git-ignored, so it stays
local. The layout is little-endian:

```text
u32 frame_count
u32 width
u32 height
frame_count * width * height * 4 bytes of RGBA, row by row
```

Keep `frame_count >= 2`, `width >= 480`, `height >= 120`, and
`height * 5 >= width * 2` (the menu tests check those bounds). Frames are
looped, so the header costs `width * height * 4 * frame_count` bytes in the
executable.

The menu can hide the header entirely with **F1/F8 → Menu → Banner**.
