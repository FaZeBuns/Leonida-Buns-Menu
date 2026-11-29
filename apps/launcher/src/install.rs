//! Install the public runtime assets and hand off to the game.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use crate::github::{self, Release};
use crate::paths::{GAME_EXE, Paths};

pub type Progress<'a> = &'a mut dyn FnMut(&'static str, f32);

/// The launch profile Hydra's own `Play-VIctory.cmd` uses. The launcher used
/// to set only the game path and settings file, which left the title's own
/// 30 FPS limiter and the conservative memory defaults in place. These are
/// startup defaults; settings saved in the in-game F1 menu still win.
const HYDRA_PROFILE: &[(&str, &str)] = &[
    ("VICTORY_PORT_CONSTANTS", "0"),
    ("VICTORY_PORT_DESCRIPTORS", "1"),
    ("VICTORY_PORT_CBV", "0"),
    ("VICTORY_PORT_GUARD", "1"),
    ("VICTORY_PORT_JOURNAL", "1"),
    ("VICTORY_UP_QUEUE", "1"),
    ("VICTORY_JOIN_BARRIERS", "1"),
    ("VICTORY_READBACK_POOL", "1"),
    ("VICTORY_TEXBACK_ASYNC", "1"),
    ("VICTORY_LIBRARY_STORE_LATER", "1"),
    ("VICTORY_LIBRARY_SAVE_S", "120"),
    ("VICTORY_AMBIENT", "0.8"),
    ("VICTORY_AMBIENT_AIR", "1.5"),
    ("VICTORY_TEXTURE_NO_WAIT", "1"),
    ("VICTORY_GPU_DETILE", "1"),
    ("VICTORY_CARD_TOUCHED", "1"),
    ("VICTORY_ENHANCED_BARRIERS", "1"),
    ("VICTORY_SCOPED_PIPELINE_SYNC", "1"),
    ("VICTORY_VRS", "2x2"),
    ("VICTORY_CARD_COMPARE_EVERY", "60"),
    ("VICTORY_SHADER_OPT", "4031"),
    ("VICTORY_LDS_ANALYZE", "1"),
    ("VICTORY_LDS_WRITE_ONLY_OK", "1"),
    ("VICTORY_LOW_SHADOWS", "1024"),
    ("VICTORY_LOW_VOLUMETRIC", "1"),
    ("VICTORY_LOD_SCALE", "0.25"),
    ("VICTORY_SMALL_CULL", "3.5"),
    ("VICTORY_VEHICLE_LOD_BIAS", "1.5"),
    ("VICTORY_RELAY", "2"),
    ("VICTORY_WIDE_BACK", "1"),
    ("VICTORY_CARD_REHASH_RUNS", "1"),
    ("VICTORY_JOIN_COPIES", "1"),
    ("VICTORY_INDIRECT_WINDOW", "1"),
    ("VICTORY_RELAY_COPY", "1"),
    ("VICTORY_CARD_STEPS", "2"),
    ("VICTORY_INDIRECT_BATCH", "2"),
    ("VICTORY_CARD_AWAKE", "1"),
    ("VICTORY_SHOW_AFTER", "1"),
    ("VICTORY_THIN", "1"),
    ("VICTORY_THIN_THREADS", "4"),
    ("VICTORY_LAND_THREADS", "3"),
    ("VICTORY_MAP_THREADS", "1"),
    ("VICTORY_WIDE_MERGE", "1"),
    ("VICTORY_UPLOAD_AHEAD", "1"),
    ("VICTORY_LEVELS_ON_DEMAND", "0"),
    ("VICTORY_ASYNC_SUBMIT", "1"),
    ("VICTORY_SUBMIT_FRAMES", "3"),
    ("VICTORY_JOIN_PARTS", "48"),
    ("VICTORY_JOIN_LISTS", "128"),
    ("VICTORY_CARD_BUFFERS_MIN_KB", "128"),
    ("VICTORY_CARD_BUFFERS_MB", "1536"),
    ("VICTORY_CARD_WINDOWS_MB", "1024"),
    ("VICTORY_CARD_RESERVE_BUDGETS", "1"),
    ("VICTORY_SETTLE_ROOM", "1"),
    ("VICTORY_WAIT_RESIDENT", "0"),
    ("VICTORY_POOL_GATE", "1"),
    ("VICTORY_PRELUDE_POOL", "1"),
    ("VICTORY_EARLY_DEPTH", "1"),
    ("VICTORY_WC_NO_BACK", "1"),
    ("VICTORY_ROOT_BIND_CACHE", "1"),
    ("VICTORY_SKIP_RT_TRACE", "1"),
    ("VICTORY_SKIP_RT_SKIN", "1"),
    ("VICTORY_FPS_LINE", "1"),
    // GTA-style keyboard + mouse stand-in pad. A physical XInput pad is
    // still used directly; this keeps keyboard-only players on the same
    // controller layout as the game.
    ("VICTORY_KBM_GTA", "1"),
    ("VICTORY_FRAME_INTERVAL_MS", "0"),
    ("VICTORY_OUTPUT", "3840x2160"),
    ("VICTORY_RENDER_SCALE", "0.667"),
];

/// Downloads the two files the runtime needs. Both are replaced atomically, so
/// an interrupted update never leaves a half-written executable.
pub fn install_release(
    agent: &ureq::Agent,
    release: &Release,
    paths: &Paths,
    progress: Progress<'_>,
) -> Result<()> {
    paths.ensure_runtime_dir()?;
    progress("Runtime", 0.0);
    download_asset(
        agent,
        release,
        github::VICTORY_ASSET,
        &paths.runtime_exe(),
        "Runtime",
        progress,
    )?;
    progress("DirectX 12", 0.0);
    let d3d12 = paths.d3d12_dll();
    if let Some(parent) = d3d12.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    download_asset(
        agent,
        release,
        github::D3D12_ASSET,
        &d3d12,
        "DirectX 12",
        progress,
    )?;
    Ok(())
}

fn download_asset(
    agent: &ureq::Agent,
    release: &Release,
    asset_name: &str,
    destination: &Path,
    stage: &'static str,
    progress: Progress<'_>,
) -> Result<()> {
    let url = github::asset_url(release, asset_name);
    let response = agent
        .get(&url)
        .call()
        .with_context(|| format!("downloading {asset_name}"))?;
    let total = response
        .header("Content-Length")
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value > 0);
    let mut reader = response.into_reader();
    let temporary = temporary_path(destination);
    let mut file =
        File::create(&temporary).with_context(|| format!("creating {}", temporary.display()))?;
    let mut buffer = [0u8; 64 * 1024];
    let mut written = 0u64;
    loop {
        let read = reader
            .read(&mut buffer)
            .with_context(|| format!("reading {asset_name}"))?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])
            .with_context(|| format!("writing {}", temporary.display()))?;
        written += read as u64;
        if let Some(total) = total {
            progress(stage, (written as f32 / total as f32).clamp(0.0, 1.0));
        }
    }
    file.flush().context("flushing the download")?;
    drop(file);

    if written < 2 || !looks_like_pe(&temporary)? {
        let _ = std::fs::remove_file(&temporary);
        bail!("{asset_name} is not a Windows executable; the release is broken");
    }
    // Rename the old file aside first, so a failed replacement can restore it.
    let backup = destination.with_file_name(format!(
        "{}.old",
        destination
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("runtime")
    ));
    let had_old = destination.exists();
    if had_old {
        std::fs::rename(destination, &backup).with_context(|| {
            format!(
                "replacing {} (close the game if it is running)",
                destination.display()
            )
        })?;
    }
    if let Err(error) = std::fs::rename(&temporary, destination) {
        if had_old {
            let _ = std::fs::rename(&backup, destination);
        }
        return Err(error).with_context(|| format!("moving {} into place", destination.display()));
    }
    if had_old {
        // A running image can keep the old file locked; leave it for next time.
        let _ = std::fs::remove_file(&backup);
    }
    progress(stage, 1.0);
    Ok(())
}

fn temporary_path(destination: &Path) -> std::path::PathBuf {
    let name = destination
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("download");
    destination.with_file_name(format!("{name}.download"))
}

fn looks_like_pe(path: &Path) -> Result<bool> {
    let mut file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic)
        .with_context(|| format!("reading {}", path.display()))?;
    Ok(&magic == b"MZ")
}

/// Writes the runtime config and starts the game. The launcher closes after
/// this returns successfully; the child keeps running.
pub fn launch(paths: &Paths, game_dir: &Path) -> Result<()> {
    // Repair a pre-controller settings file before the runtime reads it; a
    // saved 0 would otherwise override the launch profile's KBM_GTA=1.
    let _ = paths.migrate_keyboard_pad();
    let mut command = runtime_command(paths, game_dir)?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Do not flash a console window over the game.
        command.creation_flags(0x0800_0000);
    }
    command
        .spawn()
        .with_context(|| format!("starting {}", paths.runtime_exe().display()))?;
    Ok(())
}

/// The command the Play button runs. Series X is required for 1440p and 4K:
/// the Series S profile's smaller graphics heap trips the title's startup
/// assertion at those output sizes. `VICTORY_AUTO_A` advances the title's own
/// account picker with a stand-in pad A press.
fn runtime_command(paths: &Paths, game_dir: &Path) -> Result<Command> {
    let game = game_dir.join(GAME_EXE);
    if !game.is_file() {
        bail!("{} was not found", game.display());
    }
    paths.write_victory_toml(game_dir)?;

    let mut command = Command::new(paths.runtime_exe());
    command
        .current_dir(paths.runtime_dir())
        .arg("run")
        .arg(&game)
        .args(["--console", "series-x", "--execute"])
        .env("VICTORY_GAME_DIR", game_dir)
        // Pin Hydra to the settings file beside the runtime. Without this the
        // runtime derives the same path from its executable, but passing it
        // explicitly keeps launcher and F1-menu settings in one place.
        .env("VICTORY_MENU_FILE", paths.hydra_settings_path())
        // The title opens on an account picker that waits for pad A. Enter is
        // pad A on the stand-in pad; pulse it through the boot screens. Real
        // input cancels the pulses, so choosing an account by hand still works.
        .env("VICTORY_AUTO_A", "300")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for (name, value) in HYDRA_PROFILE {
        command.env(name, value);
    }
    // Reuse Hydra's warmed shader and pipeline cache. The two launchers point
    // at the same runtime build, so the cache is valid for both.
    if let Some(base) = std::env::var_os("LOCALAPPDATA") {
        command.env(
            "VICTORY_CACHE_DIR",
            PathBuf::from(base).join("VIctory").join("cache-hydra"),
        );
    }
    Ok(command)
}

pub fn open_folder(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path).ok();
    Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .with_context(|| format!("opening {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pe_check_rejects_text() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("not-an-exe");
        std::fs::write(&file, b"hello").unwrap();
        assert!(!looks_like_pe(&file).unwrap());
        std::fs::write(&file, b"MZ").unwrap();
        assert!(looks_like_pe(&file).unwrap());
    }

    #[test]
    fn temporary_files_stay_next_to_the_target() {
        let target = Path::new(r"C:\Users\me\AppData\Local\LeonidaBuns\runtime\victory.exe");
        let temp = temporary_path(target);
        assert_eq!(temp.parent(), target.parent());
        assert_eq!(temp.file_name().unwrap(), "victory.exe.download");
    }

    #[cfg(windows)]
    #[test]
    fn play_uses_series_x_and_the_auto_account_picker() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(GAME_EXE), b"fixture").unwrap();
        let paths = Paths::at(dir.path());
        let command = runtime_command(&paths, dir.path()).unwrap();

        let args: Vec<_> = command.get_args().collect();
        assert!(args.contains(&std::ffi::OsStr::new("series-x")));
        assert!(!args.contains(&std::ffi::OsStr::new("series-s")));

        let auto_a = command
            .get_envs()
            .find(|(name, _)| *name == "VICTORY_AUTO_A")
            .and_then(|(_, value)| value);
        assert_eq!(auto_a, Some(std::ffi::OsStr::new("300")));

        let frame = command
            .get_envs()
            .find(|(name, _)| *name == "VICTORY_FRAME_INTERVAL_MS")
            .and_then(|(_, value)| value);
        assert_eq!(frame, Some(std::ffi::OsStr::new("0")));

        let kbm = command
            .get_envs()
            .find(|(name, _)| *name == "VICTORY_KBM_GTA")
            .and_then(|(_, value)| value);
        assert_eq!(kbm, Some(std::ffi::OsStr::new("1")));

        let output = command
            .get_envs()
            .find(|(name, _)| *name == "VICTORY_OUTPUT")
            .and_then(|(_, value)| value);
        assert_eq!(output, Some(std::ffi::OsStr::new("3840x2160")));
    }
}
