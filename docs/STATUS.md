# Development status

This repository is the public source of the Leonida Buns Menu distribution.
The menu and the runtime are usable, but the port is still experimental.

## Verified from a clean clone

| Check | Result |
| :--- | :--- |
| `cargo test -p victory-mods --locked` | **52 passed, 0 failed** |
| `cargo test -p leonida-launcher --locked` | **11 passed, 0 failed** |
| `cargo build --release --locked -p victory` | Builds the release runtime from a clean tree |
| `cargo build --release --locked -p leonida-launcher` | Builds the one-click launcher from a clean tree |
| Menu banner | The custom animated Buns Menu header is committed and embedded; a headless panel render shows it over the Home page, and `victory-mods/build.rs` still generates a fallback if `banner.bin` is removed |
| Menu setup scripts | PowerShell parse check passes |
| Vehicle catalog | 313 supplied models in 23 classes; 32-bit hashes and matched 64-bit keys are covered by tests |
| Asset policy | No game files, saves, screenshots, credentials or personal paths are committed |

## Known failures in the wider runtime suite

These are **pre-existing** in the base snapshot and are not caused by the menu
documentation or by the clean-clone banner fix. They reproduce on the original
commit.

1. `victory-gpu` `draw::shared_table_tests::stages_share_a_snapshot_under_descriptor_pressure`
   fails at `draw.rs:6206` (`state.dynamic.len()` is `0`, expected `1`) on the
   D3D12 descriptor heap exposed by this machine. It is a GPU/driver-dependent
   regression test, not a menu test. Reproduced on the base commit `f56403d`.
2. `victory-gpu` `watch::stage5_shard_tests::mapping_shards_cover_ranges_and_non_overlapping_reads_proceed`
   passes when run alone but can fail when the whole `victory-gpu` suite runs in
   parallel, because the tests share process-wide watch state.
3. `victory-gpu` `host::modsettings::tests::pages_build` passes when run alone
   but can fail in the serialized full suite, because earlier tests leave the
   process-wide menu state populated.

The full workspace also carries pre-existing Clippy warnings in the GPU crate.
They do not stop `cargo build --release -p victory` or the menu tests. CI
deliberately gates the menu tests, launcher tests, both release binaries and the
asset policy; the full workspace Clippy run is a local check for now and is not
green yet.

## What this means for users

- The menu and launcher tests and both release builds are the checks that
  matter for downloading and running the menu.
- The wider GPU suite has device-dependent tests that need a clean fix before
  the project can claim a fully green CI on every machine.
- Do not treat a red `victory-gpu` test as a menu installation failure; read the
  failing test name and the troubleshooting guide first.
