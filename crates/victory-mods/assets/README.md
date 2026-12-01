# Menu banner

`banner.bin` in this folder is the **custom Buns Menu header**, generated from
the project owner's neon logo. It is an original asset for this fork; it is
not a frame from the title. The same animation is in `docs/banner.gif` and the
launcher.

The build embeds this file. If it is removed, `crates/victory-mods/build.rs`
writes a generated placeholder into Cargo's `OUT_DIR` so a clean clone still
builds.

## Format

Little-endian:

```text
u32 frame_count
u32 width
u32 height
frame_count * width * height * 4 bytes of RGBA, row by row
Optional: frame_count * u32 milliseconds per frame
```

When the timing table is present, the panel plays each frame for its own
duration. Without it (including the committed bake), frames use 100 ms each.
Keep `frame_count >= 2`, `width >= 480`, `height >= 120`, and
`height * 5 >= width * 2` (the menu tests check those bounds). Frames are
looped, so the header costs `width * height * 4 * frame_count` bytes in the
executable.

The menu can hide the header entirely with **F1/F8 → Visual → Panel → Banner**.

## Replacing it without a rebuild

Open **Settings → Appearance → Banner Art → Open banner folder**, drop a PNG,
JPG/JPEG, GIF, BMP, TIFF or WebP in `%LOCALAPPDATA%\VIctory\banners`, then press
**Import newest image**. The menu scales it to this format and reloads it live;
**Export banner** writes `export.png`, `export.jpg` and `export.gif`, and **Reset
banner** goes back to the baked file.
