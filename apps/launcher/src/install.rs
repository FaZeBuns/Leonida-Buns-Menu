//! Install the public runtime assets and hand off to the game.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use crate::builds::Build;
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
    build: Build,
    progress: Progress<'_>,
) -> Result<()> {
    paths.ensure_build_dir(build)?;
    progress("Runtime", 0.0);
    if !copy_staged(build.asset(), &paths.build_exe(build), "Runtime", progress)? {
        download_asset(
            agent,
            release,
            build.asset(),
            &paths.build_exe(build),
            "Runtime",
            progress,
        )?;
    }
    progress("DirectX 12", 0.0);
    let d3d12 = paths.build_d3d12(build);
    if let Some(parent) = d3d12.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    if !copy_staged(github::D3D12_ASSET, &d3d12, "DirectX 12", progress)? {
        download_asset(
            agent,
            release,
            github::D3D12_ASSET,
            &d3d12,
            "DirectX 12",
            progress,
        )?;
    }
    Ok(())
}

/// A runtime shipped beside the launcher (the release zip carries all four).
/// Copying it keeps a package install offline; without one the asset comes
/// from the GitHub release as before.
fn copy_staged(
    asset_name: &str,
    destination: &Path,
    stage: &'static str,
    progress: Progress<'_>,
) -> Result<bool> {
    let Some(folder) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    else {
        return Ok(false);
    };
    copy_staged_from(&folder, asset_name, destination, stage, progress)
}

fn copy_staged_from(
    folder: &Path,
    asset_name: &str,
    destination: &Path,
    stage: &'static str,
    progress: Progress<'_>,
) -> Result<bool> {
    let source = folder.join(asset_name);
    if !source.is_file() {
        return Ok(false);
    }
    progress(stage, 0.0);
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::copy(&source, destination).with_context(|| {
        format!(
            "copying the packaged {} over {} (close the game if it is running)",
            source.display(),
            destination.display()
        )
    })?;
    if !looks_like_pe(destination)? {
        bail!("{} is not a Windows executable; the package is broken", asset_name);
    }
    progress(stage, 1.0);
    Ok(true)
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
pub fn launch(paths: &Paths, game_dir: &Path, build: Build) -> Result<()> {
    if build == Build::Hydra {
        // Repair a pre-controller settings file before the runtime reads it; a
        // saved 0 would otherwise override the launch profile's KBM_GTA=1.
        let _ = paths.migrate_keyboard_pad();
    }
    let mut command = runtime_command(paths, game_dir, build)?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Do not flash a console window over the game.
        command.creation_flags(0x0800_0000);
    }
    command
        .spawn()
        .with_context(|| format!("starting {}", paths.build_exe(build).display()))?;
    Ok(())
}

/// The command the Play button runs. Series X is required for 1440p and 4K:
/// the Series S profile's smaller graphics heap trips the title's startup
/// assertion at those output sizes. `VICTORY_AUTO_A` advances the title's own
/// account picker with a stand-in pad A press.
fn runtime_command(paths: &Paths, game_dir: &Path, build: Build) -> Result<Command> {
    let game = game_dir.join(GAME_EXE);
    if !game.is_file() {
        bail!("{} was not found", game.display());
    }
    paths.write_victory_toml(game_dir)?;

    let mut command = Command::new(paths.build_exe(build));
    command
        .current_dir(paths.build_dir(build))
        .arg("run")
        .arg(&game)
        .args(["--console", "series-x", "--execute"])
        .env("VICTORY_GAME_DIR", game_dir)
        // The title opens on an account picker that waits for pad A. Enter is
        // pad A on the stand-in pad; pulse it through the boot screens. Real
        // input cancels the pulses, so choosing an account by hand still works.
        .env("VICTORY_AUTO_A", "300")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if build == Build::Hydra {
        // Pin Hydra to the settings file beside the runtime. Without this the
        // runtime derives the same path from its executable, but passing it
        // explicitly keeps launcher and F1-menu settings in one place.
        command.env("VICTORY_MENU_FILE", paths.hydra_settings_path());
        for (name, value) in HYDRA_PROFILE {
            command.env(name, value);
        }
    }
    // A shader cache per build: the forks translate shaders differently from
    // Hydra, and a shared cache would be rebuilt on every switch.
    if let Some(base) = std::env::var_os("LOCALAPPDATA") {
        command.env(
            "VICTORY_CACHE_DIR",
            PathBuf::from(base)
                .join("VIctory")
                .join(format!("cache-{}", build.id())),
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
    fn a_staged_runtime_is_copied_beside_the_install() {
        let dir = tempfile::tempdir().unwrap();
        let staged = dir.path().join("Victory-Foxhound.exe");
        std::fs::write(&staged, b"MZ").unwrap();
        let destination = dir.path().join("runtime/builds/foxhound/victory.exe");
        let mut progress = |_: &'static str, _: f32| {};
        assert!(
            copy_staged_from(dir.path(), "Victory-Foxhound.exe", &destination, "Runtime", &mut progress)
                .unwrap()
        );
        assert_eq!(std::fs::read(&destination).unwrap(), b"MZ");
        assert!(!copy_staged_from(dir.path(), "missing.exe", &destination, "Runtime", &mut progress).unwrap());
    }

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
        let command = runtime_command(&paths, dir.path(), Build::Hydra).unwrap();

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
