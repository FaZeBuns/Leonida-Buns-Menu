//! Install the public runtime assets and hand off to the game.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use zip::ZipArchive;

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
    if build == Build::Larp {
        // Larp is a complete runtime folder, not a bare exe: the package has
        // its shader replacements, DLSS/FSR loaders and D3D12 support beside the exe.
        // Extract our packed copy into its own build folder, replacing only
        // package files (cache/ and data/ live alongside and are kept).
        let archive = paths.build_dir(build).join("Victory-Larp.zip");
        if !copy_staged(build.asset(), &archive, "Runtime", progress)? {
            download_asset(agent, release, build.asset(), &archive, "Runtime", progress)?;
        }
        install_larp_package(&archive, paths, build, progress)?;
        let _ = std::fs::remove_file(&archive);
        progress("Runtime", 1.0);
        return Ok(());
    }
    if build == Build::Darner {
        if !copy_staged(build.asset(), &paths.build_exe(build), "Runtime", progress)? {
            // The release carries the renamed copy (`Victory-Darner.exe`) with
            // the Buns menu. Do not fall back to upstream's unmodified Darner:
            // a failed download keeps the installed build and retries later.
            download_asset(
                agent,
                release,
                build.asset(),
                &paths.build_exe(build),
                "Runtime",
                progress,
            )?;
        }
        progress("DirectX 12", 1.0);
        return Ok(());
    }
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

/// A runtime shipped beside the launcher (the release zip carries all five).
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
    if !is_zip(destination) && !looks_like_pe(destination)? {
        bail!(
            "{} is not a Windows executable; the package is broken",
            asset_name
        );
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
    let unavailable = !github::has_asset(release, asset_name) && release.tag != "latest";
    if unavailable {
        bail!(
            "{} is not included in {}; the installed build stays playable",
            asset_name,
            release.tag
        );
    }
    let url = github::asset_url(release, asset_name);
    download_url(agent, &url, asset_name, destination, stage, progress)
}

pub(crate) fn download_public(
    agent: &ureq::Agent,
    url: &str,
    asset_name: &str,
    destination: &Path,
    progress: Progress<'_>,
) -> Result<()> {
    download_url(agent, url, asset_name, destination, "Launcher", progress)
}

fn download_url(
    agent: &ureq::Agent,
    url: &str,
    asset_name: &str,
    destination: &Path,
    stage: &'static str,
    progress: Progress<'_>,
) -> Result<()> {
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

    if written < 2 || (!is_zip(destination) && !looks_like_pe(&temporary)?) {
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

/// Installs a Larp package transactionally: extract beside the live package,
/// validate it, move the live cache/data across, then swap whole directories.
/// A locked exe or a full disk leaves the previous complete install in place.
fn install_larp_package(
    archive: &Path,
    paths: &Paths,
    build: Build,
    progress: Progress<'_>,
) -> Result<()> {
    let root = paths.build_dir(build);
    let staging = root.with_file_name(format!("{}.staging", build.id()));
    let backup = root.with_file_name(format!("{}.previous", build.id()));
    recover_larp_package(&root, &staging, &backup)?;
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).with_context(|| format!("creating {}", staging.display()))?;

    if let Err(error) = extract_zip(archive, &staging, progress) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(error);
    }
    if !crate::paths::larp_package_complete_at(&staging) {
        let _ = std::fs::remove_dir_all(&staging);
        bail!(
            "{} did not contain a complete Larp runtime (bin/larp.exe, shader replacements, DLSS, FSR and D3D12); the installed build was left alone",
            archive.display()
        );
    }

    let had_root = root.exists();
    let mut moved = Vec::new();
    if had_root {
        if backup.exists() {
            let _ = std::fs::remove_dir_all(&backup);
        }
        // Move the live package aside as a whole first. If anything fails after
        // this point, putting it back is enough to recover the old install.
        if let Err(error) = std::fs::rename(&root, &backup) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(error).with_context(|| {
                format!("replacing {} (close Larp if it is running)", root.display())
            });
        }

        // Keep the player's own options and controls, not the package defaults.
        for relative in ["options.ini", "controls.ini", "bin/controls.ini"] {
            let old = backup.join(relative);
            if !old.is_file() {
                continue;
            }
            let new = staging.join(relative);
            if let Some(parent) = new.parent() {
                std::fs::create_dir_all(parent).ok();
            }
            if let Err(error) = std::fs::copy(&old, &new) {
                let _ = std::fs::rename(&backup, &root);
                let _ = std::fs::remove_dir_all(&staging);
                return Err(error).with_context(|| format!("preserving {}", old.display()));
            }
        }

        // Keep the player's shader cache and saves with the new package.
        for name in ["cache", "data"] {
            let from = backup.join(name);
            if !from.exists() {
                continue;
            }
            if let Err(error) = std::fs::rename(&from, staging.join(name)) {
                restore_larp_moves(&staging, &backup, &moved);
                let _ = std::fs::rename(&backup, &root);
                let _ = std::fs::remove_dir_all(&staging);
                return Err(error).with_context(|| format!("preserving {}", from.display()));
            }
            moved.push(name);
        }
    }

    if let Err(error) = std::fs::rename(&staging, &root) {
        if had_root {
            restore_larp_moves(&staging, &backup, &moved);
            let _ = std::fs::rename(&backup, &root);
        }
        let _ = std::fs::remove_dir_all(&staging);
        return Err(error)
            .with_context(|| format!("installing the Larp package into {}", root.display()));
    }
    if had_root {
        let _ = std::fs::remove_dir_all(&backup);
    }
    // Every build now shares one save folder, so a package install no longer
    // holds the player's profile. Adopt a newer copy from an older build (or
    // from this package before the change) without failing the install.
    let _ = paths.adopt_shared_saves();
    progress("Installing", 1.0);
    Ok(())
}

/// Puts moved cache/data back before the old package is restored.
fn restore_larp_moves(staging: &Path, target: &Path, moved: &[&str]) {
    for name in moved {
        let _ = std::fs::rename(staging.join(name), target.join(name));
    }
}

/// Repairs the small window where a crash can leave a complete package in
/// `larp.previous` (or `larp.staging`) after the live directory was renamed.
fn recover_larp_package(root: &Path, staging: &Path, backup: &Path) -> Result<()> {
    if !root.exists() && backup.exists() {
        std::fs::rename(backup, root).with_context(|| format!("restoring {}", root.display()))?;
    } else if !root.exists() && staging.exists() && crate::paths::larp_package_complete_at(staging)
    {
        std::fs::rename(staging, root).with_context(|| format!("restoring {}", root.display()))?;
    }
    let Ok(root_ok) = std::fs::metadata(root).map(|meta| meta.is_dir()) else {
        return Ok(());
    };
    if !root_ok {
        return Ok(());
    }
    if !crate::paths::larp_package_complete_at(root)
        && backup.exists()
        && crate::paths::larp_package_complete_at(backup)
    {
        for name in ["cache", "data"] {
            let from = root.join(name);
            if from.exists() && !backup.join(name).exists() {
                let _ = std::fs::rename(from, backup.join(name));
            }
        }
        let _ = std::fs::remove_dir_all(root);
        std::fs::rename(backup, root).with_context(|| format!("restoring {}", root.display()))?;
    }
    if crate::paths::larp_package_complete_at(root) {
        for name in ["cache", "data"] {
            if root.join(name).exists() {
                continue;
            }
            for candidate in [staging, backup] {
                let from = candidate.join(name);
                if from.exists() {
                    let _ = std::fs::rename(from, root.join(name));
                    break;
                }
            }
        }
        let _ = std::fs::remove_dir_all(staging);
        let _ = std::fs::remove_dir_all(backup);
    }
    Ok(())
}

/// Extracts a zip below `destination`, refusing entries that would escape it.
/// Shared with the save library, which extracts downloaded save zips.
pub(crate) fn extract_zip(
    archive: &Path,
    destination: &Path,
    progress: Progress<'_>,
) -> Result<()> {
    let file = File::open(archive).with_context(|| format!("opening {}", archive.display()))?;
    let mut zip = ZipArchive::new(file)
        .with_context(|| format!("reading the zip package {}", archive.display()))?;
    std::fs::create_dir_all(destination)
        .with_context(|| format!("creating {}", destination.display()))?;
    let total = zip.len().max(1);
    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .with_context(|| format!("reading entry {index} of {}", archive.display()))?;
        let Some(relative) = entry.enclosed_name() else {
            bail!("{} contains an unsafe path", archive.display());
        };
        let out = destination.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).with_context(|| format!("creating {}", out.display()))?;
        } else {
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("creating {}", parent.display()))?;
            }
            let mut target =
                File::create(&out).with_context(|| format!("creating {}", out.display()))?;
            std::io::copy(&mut entry, &mut target)
                .with_context(|| format!("writing {}", out.display()))?;
        }
        progress("Extracting", (index + 1) as f32 / total as f32);
    }
    Ok(())
}

fn is_zip(path: &Path) -> bool {
    path.extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
}

fn looks_like_pe(path: &Path) -> Result<bool> {
    let mut file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic)
        .with_context(|| format!("reading {}", path.display()))?;
    Ok(&magic == b"MZ")
}

/// The tag a build reports as installed. Every runtime, Darner included, is
/// shipped by this repository now, so the release tag is the installed marker;
/// that is what lets a later launcher replace the Darner build.
pub fn installed_tag(_build: Build, release_tag: &str) -> String {
    release_tag.to_owned()
}

/// Writes the runtime config and starts the game. The launcher closes after
/// this returns successfully; the child keeps running.
pub fn launch(paths: &Paths, game_dir: &Path, build: Build) -> Result<()> {
    if build == Build::Hydra {
        // Repair a pre-controller settings file before the runtime reads it; a
        // saved 0 would otherwise override the launch profile's KBM_GTA=1.
        let _ = paths.migrate_keyboard_pad();
    }
    if build.is_victory() {
        paths.seed_build_settings(build, HYDRA_PROFILE)?;
    }
    if build == Build::Darner {
        // Darner finds the title next to itself, so its exe travels with the
        // dump. The master copy stays in the build folder for the next launch.
        let master = paths.build_exe(build);
        if !master.is_file() {
            bail!("Darner is not installed yet; press Setup to download it");
        }
        let in_game = paths.darner_in_game(game_dir);
        let stale = match (std::fs::metadata(&master), std::fs::metadata(&in_game)) {
            (Ok(a), Ok(b)) => a.len() != b.len(),
            (Ok(_), Err(_)) => true,
            (Err(_), _) => false,
        };
        if stale {
            std::fs::copy(&master, &in_game).with_context(|| {
                format!(
                    "copying {} next to the game at {} (close Darner if it is running)",
                    master.display(),
                    in_game.display()
                )
            })?;
        }
    }
    // One save for every build: merge a newer profile from an older per-build
    // folder before the runtime reads the shared save. A failure is written to
    // saves.txt and must not stop the launch. Never move the profile under a
    // game that is already running and holding it open.
    if !runtime_running() {
        let _ = paths.adopt_shared_saves();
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

/// `options.ini` in the Larp package, as its own `launch.ps1` reads it:
/// `frame_rate` is 30, 40 or 60 and `stream_budget` is `default` or MB.
fn larp_options(dir: &Path) -> (u16, Option<u64>) {
    let mut frame_rate = 60u16;
    let mut stream_budget = None;
    let Ok(text) = std::fs::read_to_string(dir.join("options.ini")) else {
        return (frame_rate, stream_budget);
    };
    for line in text.lines() {
        let line = line.split([';', '#']).next().unwrap_or_default().trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "frame_rate" if matches!(value, "30" | "40" | "60") => {
                frame_rate = value.parse().unwrap_or(60);
            }
            "stream_budget" if value != "default" => {
                stream_budget = value.parse::<u64>().ok().filter(|budget| *budget > 0);
            }
            _ => {}
        }
    }
    (frame_rate, stream_budget)
}

/// NVIDIA's shader heap for `larp.exe`, as Larp's own read-only
/// `nv-profile` command reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShaderHeap {
    /// NVIDIA driver present, still at the driver's 512 MiB default. Larp's
    /// documented cause of `0x887A0005` device removals after a few minutes.
    Default,
    /// Set to this many MiB.
    Set(u32),
    /// No NVIDIA profile could be read (another GPU, or Larp is missing).
    Unknown(String),
}

/// The last entry in the shared profile's `crashes.log`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LarpCrash {
    pub unix: u64,
    pub reason: String,
    pub device_removed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LarpHealth {
    pub heap: Option<ShaderHeap>,
    pub crash: Option<LarpCrash>,
}

/// Reads the two things that explain a Larp that closes mid-game: the NVIDIA
/// shader heap (512 MiB is the known cause) and its last recorded crash.
pub fn larp_health(paths: &Paths) -> LarpHealth {
    LarpHealth {
        heap: Some(larp_shader_heap(paths)),
        crash: last_larp_crash(paths),
    }
}

pub fn larp_shader_heap(paths: &Paths) -> ShaderHeap {
    let exe = paths.build_exe(Build::Larp);
    if !exe.is_file() {
        return ShaderHeap::Unknown("Larp is not installed".to_owned());
    }
    let mut command = Command::new(&exe);
    command.arg("nv-profile").stdin(Stdio::null());
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    match command.output() {
        Ok(output) => parse_shader_heap(
            &String::from_utf8_lossy(&output.stdout),
            &String::from_utf8_lossy(&output.stderr),
            output.status.success(),
        ),
        Err(error) => ShaderHeap::Unknown(format!("could not run nv-profile: {error}")),
    }
}

/// `larp.exe nv-profile` prints either
/// `... in no profile, shader heap not set (the driver's 512 MiB)` or
/// `... profile "Larp (shader heap)", shader heap 2048 MiB (0x80000000)`.
fn parse_shader_heap(stdout: &str, stderr: &str, success: bool) -> ShaderHeap {
    let text = format!("{stdout}\n{stderr}");
    if text.contains("shader heap not set") || text.contains("in no profile") {
        return ShaderHeap::Default;
    }
    if let Some(rest) = text.split("shader heap ").nth(1) {
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(mb) = digits.parse::<u32>()
            && mb > 0
        {
            return ShaderHeap::Set(mb);
        }
    }
    let detail = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("no output")
        .chars()
        .take(180)
        .collect::<String>();
    ShaderHeap::Unknown(if success {
        format!("no shader heap reported ({detail})")
    } else {
        detail
    })
}

fn last_larp_crash(paths: &Paths) -> Option<LarpCrash> {
    let shared = paths.save_root().join("crashes.log");
    let old_package = paths
        .build_dir(Build::Larp)
        .join("data/7952987A/crashes.log");
    let text = std::fs::read_to_string(shared)
        .or_else(|_| std::fs::read_to_string(old_package))
        .ok()?;
    parse_last_crash(&text)
}

fn parse_last_crash(text: &str) -> Option<LarpCrash> {
    let mut last = None;
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let Some(stamp) = line.trim().strip_prefix("unix time ") else {
            continue;
        };
        let Some(unix) = stamp
            .split(',')
            .next()
            .and_then(|value| value.trim().parse::<u64>().ok())
        else {
            continue;
        };
        let reason = loop {
            match lines.next() {
                Some(line) if line.trim().is_empty() => continue,
                Some(line) => break line.trim().to_owned(),
                None => break String::new(),
            }
        };
        if reason.is_empty() {
            continue;
        }
        let device_removed =
            reason.contains("0x887A0005") || reason.to_ascii_lowercase().contains("device removed");
        last = Some(LarpCrash {
            unix,
            reason,
            device_removed,
        });
    }
    last
}

/// Starts Larp's own `nv-profile --mb <mb>` as Administrator. Windows shows
/// the UAC prompt; the driver applies it the next time Larp starts.
pub fn apply_larp_shader_heap(paths: &Paths, mb: u32) -> Result<()> {
    let exe = paths.build_exe(Build::Larp);
    if !exe.is_file() {
        bail!("Larp is not installed yet");
    }
    use std::os::windows::ffi::OsStrExt;
    let wide = |text: &std::ffi::OsStr| -> Vec<u16> {
        text.encode_wide().chain(std::iter::once(0)).collect()
    };
    let verb: Vec<u16> = "runas".encode_utf16().chain(std::iter::once(0)).collect();
    let file = wide(exe.as_os_str());
    let params: Vec<u16> = format!("nv-profile --mb {mb}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let workdir = wide(paths.build_dir(Build::Larp).as_os_str());
    // SAFETY: zero-terminated strings that live through the call, and a
    // process this launcher installed.
    let result = unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            workdir.as_ptr(),
            0,
        )
    };
    let code = result as isize;
    if code <= 32 {
        bail!("Windows did not start the Administrator fix (ShellExecute returned {code})");
    }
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
    if build == Build::Larp {
        let dir = paths.build_dir(build);
        let exe = paths.build_exe(build);
        if !exe.is_file() {
            bail!(
                "Larp is not installed yet; press Setup to download {}",
                build.asset()
            );
        }
        let shaders = dir.join("bin").join("shader-replace");
        if !crate::paths::larp_package_complete_at(&dir) {
            bail!(
                "the Larp package is incomplete (missing shader replacements, DLSS, FSR or D3D12); press Setup to reinstall it"
            );
        }
        let (frame_rate, stream_budget) = larp_options(&dir);
        let mut command = Command::new(&exe);
        command
            .current_dir(&dir)
            .arg("run")
            .arg(&game)
            .args(["--console", "series-x"]);
        if let Some(budget) = stream_budget {
            command.arg("--stream-budget").arg(budget.to_string());
        }
        command
            .arg("--execute")
            .arg("--")
            .arg("-skipToIIS")
            .env("LARP_GAME_DIR", game_dir)
            // Keep Larp's shader cache inside its package, as its launch.ps1
            // does, so switching builds never mixes shader caches. Saves are
            // the one shared folder every build reads.
            .env("LARP_CACHE_DIR", dir.join("cache"))
            .env("LARP_DATA_DIR", paths.save_data_root())
            .env("LARP_SHADER_REPLACE", shaders)
            .env("LARP_DLSS_PATH", dir.join("bin").join("dlss"))
            .env("LARP_FSR_PATH", dir.join("bin").join("fsr"))
            // Larp owns its keyboard and mouse path (Raw Input and optional
            // controls.ini). Leave controls on its default `auto`: keyboard
            // until a gamepad is used, so the same install works on a Steam
            // Deck controller without forcing PC mode.
            .env("LARP_FRAME_RATE", frame_rate.to_string())
            .env("LARP_PROMPTS", "auto")
            .env("LARP_DS_TRIGGERS", "1")
            .env("LARP_TRAINER", "0")
            // Name the command and faulting address when a GPU device is
            // removed, instead of Larp's "no breadcrumbs" line. It does not
            // change rendering; it makes the next crash diagnosable.
            .env("LARP_D3D12_DRED", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        apply_hotkeys(&mut command, paths);
        return Ok(command);
    }
    if build == Build::Darner {
        let mut command = Command::new(paths.darner_in_game(game_dir));
        command
            .current_dir(game_dir)
            // Darner keeps its settings, saves, logs and shader cache in
            // %LOCALAPPDATA%\darner and reads them from there.
            .env("BUNS_MENU_DARNER", "1")
            // One input path only. Darner's native keyboard plus the shared
            // keyboard-to-pad sample made keys fire twice (and native mouse
            // buttons plus synthetic triggers fire twice). The Buns build runs
            // Darner as a pad-only title and feeds the one shared Hydra pad;
            // native keyboard/mouse stay off so every key has one owner.
            .env("DARNER_MNK", "1")
            .env("DARNER_CONTROLS", "gamepad")
            .env("DARNER_NATIVE_MOUSE", "0")
            // The account picker only, for the first ten seconds.
            .env("VICTORY_AUTO_A", "10")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        apply_hotkeys(&mut command, paths);
        return Ok(command);
    }
    paths.write_victory_toml(game_dir)?;

    let mut command = Command::new(paths.build_exe(build));
    command
        .current_dir(paths.build_dir(build))
        .arg("run")
        .arg(&game)
        .args(["--console", "series-x", "--execute"])
        .env("VICTORY_GAME_DIR", game_dir)
        // One save folder for every build, Darner included. The `victory`
        // junction usually points here already; passing it explicitly keeps
        // Hydra, NVIDIA and Drumroll on it even without the junction.
        .env("VICTORY_DATA_DIR", paths.save_data_root())
        // The shared Hydra keyboard/mouse table is the only keyboard owner on
        // the forks. NVIDIA also switches to its gamepad mode so the already
        // installed build takes that one path; the new builds check the owner
        // marker directly.
        .env("VICTORY_INPUT_OWNER", "kbm")
        .env(
            "VICTORY_CONTROLS",
            if build == Build::Nvidia {
                "gamepad"
            } else {
                "auto"
            },
        )
        // The title opens on an account picker that waits for pad A. Enter is
        // pad A on the stand-in pad; pulse it through the boot screens. Real
        // input cancels the pulses, so choosing an account by hand still works.
        .env("VICTORY_AUTO_A", "10")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Every Victory build gets the quality profile and its own settings file.
    // Hydra writes the file through its own F1 pages; the forks' Buns menu
    // reads and writes the same file, so each build keeps its own quality and
    // detail choices instead of one shared set.
    command.env("VICTORY_MENU_FILE", paths.build_settings_path(build));
    command.env("VICTORY_BUILD_SETTINGS", paths.build_settings_path(build));
    command.env("VICTORY_BUILD", build.id());
    for (name, value) in HYDRA_PROFILE {
        command.env(name, value);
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
    apply_hotkeys(&mut command, paths);
    Ok(command)
}

/// Hands the saved keybinds to the mod. A `0` value switches that world hotkey
/// off, which is how a player frees F6 for another mod menu.
fn apply_hotkeys(command: &mut Command, paths: &Paths) {
    for (name, value) in paths.hotkeys().env_pairs() {
        command.env(name, value);
    }
}

pub fn open_folder(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path).ok();
    Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .with_context(|| format!("opening {}", path.display()))?;
    Ok(())
}

/// Whether a game runtime is running. Loading a save while the game holds the
/// profile open would leave the game writing into the backup folder.
pub fn runtime_running() -> bool {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    use std::os::windows::process::CommandExt;
    let Ok(output) = Command::new("tasklist")
        .args(["/NH", "/FO", "CSV"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return false;
    };
    let listing = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
    ["victory.exe", "larp.exe", "darner.exe"]
        .iter()
        .any(|name| listing.contains(&format!("\"{name}\"")))
}

/// Opens Explorer with `path` selected, for a file the launcher just made.
pub fn reveal(path: &Path) -> Result<()> {
    Command::new("explorer.exe")
        .arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .with_context(|| format!("showing {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_staged_runtime_is_copied_beside_the_install() {
        let dir = tempfile::tempdir().unwrap();
        let staged = dir.path().join("Victory-Hydra.exe");
        std::fs::write(&staged, b"MZ").unwrap();
        let destination = dir.path().join("runtime/builds/hydra/victory.exe");
        let mut progress = |_: &'static str, _: f32| {};
        assert!(
            copy_staged_from(
                dir.path(),
                "Victory-Hydra.exe",
                &destination,
                "Runtime",
                &mut progress
            )
            .unwrap()
        );
        assert_eq!(std::fs::read(&destination).unwrap(), b"MZ");
        assert!(
            !copy_staged_from(
                dir.path(),
                "missing.exe",
                &destination,
                "Runtime",
                &mut progress
            )
            .unwrap()
        );
    }

    #[test]
    fn a_downloaded_larp_package_is_not_rejected_as_an_exe() {
        use std::io::{Cursor, Write as _};
        use std::net::TcpListener;
        use zip::write::SimpleFileOptions;

        let mut bytes = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut bytes);
            writer
                .start_file("bin/larp.exe", SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"MZ").unwrap();
            for (name, body) in [
                ("bin/shader-replace/test.dxil", b"shader".as_slice()),
                ("options.ini", b"frame_rate = 60\n".as_slice()),
                ("bin/D3D12/D3D12Core.dll", b"dll".as_slice()),
                ("bin/dlss/nvngx_dlss.dll", b"dll".as_slice()),
                ("bin/fsr/ffx.dll", b"dll".as_slice()),
            ] {
                writer
                    .start_file(name, SimpleFileOptions::default())
                    .unwrap();
                writer.write_all(body).unwrap();
            }
            writer.finish().unwrap();
        }
        let body = bytes.into_inner();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 1024];
            let _ = std::io::Read::read(&mut stream, &mut request);
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(&body).unwrap();
        });

        let dir = tempfile::tempdir().unwrap();
        // A Darner profile the new package should pick up on install, not on
        // the first Larp launch. Sources are data roots, not profile folders.
        let save_source = dir.path().join("darner/data");
        let save = save_source.join("7952987A/saves/0009000000000001/acct/SARC0000~x/v1/0");
        std::fs::create_dir_all(save.parent().unwrap()).unwrap();
        std::fs::write(&save, b"story").unwrap();
        // The runtime commits a save version by writing its manifest last.
        std::fs::write(save.parent().unwrap().join("manifest"), b"manifest").unwrap();
        let storage = save_source.join("7952987A/storage/settings/settings.xml");
        std::fs::create_dir_all(storage.parent().unwrap()).unwrap();
        std::fs::write(&storage, b"<settings/>").unwrap();
        let paths = Paths::at_with_saves(
            dir.path().join("home"),
            [("Darner".to_owned(), save_source)],
        );
        let release = Release {
            tag: "v0.5.5.1".to_owned(),
            assets: [(
                "Victory-Larp.zip".to_owned(),
                format!("http://{address}/Victory-Larp.zip"),
            )]
            .into_iter()
            .collect(),
            asset_updated: std::collections::BTreeMap::new(),
        };
        let mut progress = |_: &'static str, _: f32| {};
        install_release(
            &github::agent(),
            &release,
            &paths,
            Build::Larp,
            &mut progress,
        )
        .expect("the packed Larp runtime downloads and extracts");
        assert!(paths.build_ready(Build::Larp));
        assert_eq!(std::fs::read(paths.build_exe(Build::Larp)).unwrap(), b"MZ");
        assert_eq!(
            std::fs::read(
                paths
                    .save_root()
                    .join("saves/0009000000000001/acct/SARC0000~x/v1/0")
            )
            .unwrap(),
            b"story",
            "the package install adopts the Darner profile into the shared save"
        );
        assert!(
            paths
                .save_root()
                .join("storage/settings/settings.xml")
                .is_file()
        );
    }

    #[test]
    fn a_larp_package_extracts_under_the_build_folder() {
        use std::io::Write as _;
        use zip::write::SimpleFileOptions;

        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("Victory-Larp.zip");
        let file = File::create(&archive).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        writer
            .start_file("bin/larp.exe", SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"MZ").unwrap();
        writer
            .start_file("bin/shader-replace/test.dxil", SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"shader").unwrap();
        writer.finish().unwrap();

        let destination = dir.path().join("runtime/builds/larp");
        extract_zip(&archive, &destination, &mut |_, _| {}).unwrap();
        assert_eq!(
            std::fs::read(destination.join("bin/larp.exe")).unwrap(),
            b"MZ"
        );
        assert!(destination.join("bin/shader-replace/test.dxil").is_file());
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
    fn darner_runs_from_the_game_folder_with_no_arguments() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(GAME_EXE), b"fixture").unwrap();
        let paths = Paths::at(dir.path().join("home"));
        let command = runtime_command(&paths, dir.path(), Build::Darner).unwrap();
        assert_eq!(
            command.get_program(),
            dir.path().join("darner.exe").as_os_str()
        );
        assert_eq!(command.get_current_dir(), Some(dir.path()));
        assert_eq!(command.get_args().count(), 0);
        let env: std::collections::BTreeMap<_, _> = command.get_envs().collect();
        assert_eq!(
            env.get(std::ffi::OsStr::new("DARNER_MNK")).and_then(|v| *v),
            Some(std::ffi::OsStr::new("1")),
            "the Buns Darner build keeps mouse and keyboard support on"
        );
        assert_eq!(
            env.get(std::ffi::OsStr::new("DARNER_CONTROLS"))
                .and_then(|v| *v),
            Some(std::ffi::OsStr::new("gamepad")),
            "native Darner keyboard must not double the shared pad"
        );
        assert_eq!(
            env.get(std::ffi::OsStr::new("DARNER_NATIVE_MOUSE"))
                .and_then(|v| *v),
            Some(std::ffi::OsStr::new("0")),
            "native Darner mouse must not double the shared sample"
        );
    }

    #[cfg(windows)]
    #[test]
    fn larp_runs_from_its_extracted_package() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(GAME_EXE), b"fixture").unwrap();
        let paths = Paths::at(dir.path().join("home"));
        let exe = paths.build_exe(Build::Larp);
        std::fs::create_dir_all(exe.parent().unwrap().join("shader-replace")).unwrap();
        for path in [
            exe.parent().unwrap().join("D3D12/D3D12Core.dll"),
            exe.parent().unwrap().join("dlss/nvngx_dlss.dll"),
            exe.parent().unwrap().join("fsr/ffx.dll"),
        ] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"dll").unwrap();
        }
        std::fs::write(&exe, b"MZ").unwrap();
        std::fs::write(
            paths.build_dir(Build::Larp).join("options.ini"),
            b"frame_rate = 40\nstream_budget = 2000\n",
        )
        .unwrap();
        let command = runtime_command(&paths, dir.path(), Build::Larp).unwrap();
        assert_eq!(command.get_program(), exe.as_os_str());
        assert_eq!(
            command.get_current_dir(),
            Some(paths.build_dir(Build::Larp).as_path())
        );
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args.first().copied(), Some(std::ffi::OsStr::new("run")));
        assert!(args.contains(&std::ffi::OsStr::new("series-x")));
        assert!(args.contains(&std::ffi::OsStr::new("-skipToIIS")));
        let budget = args
            .iter()
            .position(|arg| *arg == std::ffi::OsStr::new("--stream-budget"))
            .and_then(|index| args.get(index + 1))
            .copied();
        assert_eq!(budget, Some(std::ffi::OsStr::new("2000")));
        let env: std::collections::BTreeMap<_, _> = command.get_envs().collect();
        assert_eq!(
            env.get(std::ffi::OsStr::new("LARP_DATA_DIR"))
                .and_then(|value| *value),
            Some(paths.save_data_root().as_os_str()),
            "Larp reads the one save folder every build uses"
        );
        assert!(
            !env.contains_key(std::ffi::OsStr::new("LARP_CONTROLS")),
            "Larp picks its native auto keyboard/gamepad mode"
        );
        assert!(
            env.contains_key(std::ffi::OsStr::new("LARP_SHADER_REPLACE")),
            "the extracted shader replacements are handed to Larp"
        );
        assert_eq!(
            env.get(std::ffi::OsStr::new("LARP_FRAME_RATE"))
                .and_then(|value| *value),
            Some(std::ffi::OsStr::new("40")),
            "options.ini frame_rate is honored"
        );
        assert!(
            !env.contains_key(std::ffi::OsStr::new("VICTORY_KBM_GTA")),
            "the shared keyboard sample is not added to Larp"
        );
    }

    #[test]
    fn darner_reports_its_own_tag() {
        assert_eq!(installed_tag(Build::Darner, "v0.4.8.8"), "v0.4.8.8");
        assert_eq!(installed_tag(Build::Hydra, "v0.4.8.8"), "v0.4.8.8");
    }

    #[cfg(windows)]
    #[test]
    fn a_larp_update_keeps_user_options_cache_and_controls() {
        use std::io::{Cursor, Write as _};
        use zip::write::SimpleFileOptions;

        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path().join("home"));
        let root = paths.build_dir(Build::Larp);
        for (name, body) in [
            ("bin/larp.exe", b"MZ".as_slice()),
            ("options.ini", b"frame_rate = 40\n".as_slice()),
            ("controls.ini", b"native = 1\n".as_slice()),
            ("bin/D3D12/D3D12Core.dll", b"dll".as_slice()),
            ("bin/dlss/nvngx_dlss.dll", b"dll".as_slice()),
            ("bin/fsr/ffx.dll", b"dll".as_slice()),
        ] {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
        std::fs::create_dir_all(root.join("bin/shader-replace")).unwrap();
        std::fs::create_dir_all(root.join("cache")).unwrap();
        std::fs::write(root.join("cache/old.bin"), b"cache").unwrap();

        let archive = dir.path().join("Victory-Larp.zip");
        let mut bytes = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut bytes);
            for (name, body) in [
                ("bin/larp.exe", b"MZ".as_slice()),
                ("options.ini", b"frame_rate = 60\n".as_slice()),
                ("controls.ini", b"native = 0\n".as_slice()),
                ("bin/shader-replace/test.dxil", b"shader".as_slice()),
                ("bin/D3D12/D3D12Core.dll", b"dll".as_slice()),
                ("bin/dlss/nvngx_dlss.dll", b"dll".as_slice()),
                ("bin/fsr/ffx.dll", b"dll".as_slice()),
            ] {
                writer
                    .start_file(name, SimpleFileOptions::default())
                    .unwrap();
                writer.write_all(body).unwrap();
            }
            writer.finish().unwrap();
        }
        std::fs::write(&archive, bytes.into_inner()).unwrap();

        install_larp_package(&archive, &paths, Build::Larp, &mut |_, _| {}).unwrap();

        assert!(paths.build_ready(Build::Larp));
        assert_eq!(
            std::fs::read_to_string(root.join("options.ini")).unwrap(),
            "frame_rate = 40\n",
            "the player's options are not replaced by package defaults"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("controls.ini")).unwrap(),
            "native = 1\n",
            "the player's controls are not replaced by package defaults"
        );
        assert_eq!(std::fs::read(root.join("cache/old.bin")).unwrap(), b"cache");
        assert!(!root.with_file_name("larp.staging").exists());
        assert!(!root.with_file_name("larp.previous").exists());
    }

    #[cfg(windows)]
    #[test]
    fn an_incomplete_larp_package_leaves_the_old_install_alone() {
        use std::io::{Cursor, Write as _};
        use zip::write::SimpleFileOptions;

        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path().join("home"));
        let root = paths.build_dir(Build::Larp);
        std::fs::create_dir_all(root.join("bin/shader-replace")).unwrap();
        std::fs::create_dir_all(root.join("bin/D3D12")).unwrap();
        std::fs::create_dir_all(root.join("bin/dlss")).unwrap();
        std::fs::create_dir_all(root.join("bin/fsr")).unwrap();
        std::fs::write(root.join("bin/larp.exe"), b"MZ").unwrap();
        std::fs::write(root.join("options.ini"), b"frame_rate = 40\n").unwrap();
        std::fs::write(root.join("bin/D3D12/D3D12Core.dll"), b"dll").unwrap();
        std::fs::write(root.join("bin/dlss/nvngx_dlss.dll"), b"dll").unwrap();
        std::fs::write(root.join("bin/fsr/ffx.dll"), b"dll").unwrap();

        let archive = dir.path().join("Victory-Larp.zip");
        let mut bytes = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut bytes);
            writer
                .start_file("bin/larp.exe", SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"MZ").unwrap();
            writer.finish().unwrap();
        }
        std::fs::write(&archive, bytes.into_inner()).unwrap();

        assert!(install_larp_package(&archive, &paths, Build::Larp, &mut |_, _| {}).is_err());
        assert_eq!(
            std::fs::read_to_string(root.join("options.ini")).unwrap(),
            "frame_rate = 40\n"
        );
        assert!(paths.build_ready(Build::Larp));
    }

    #[cfg(windows)]
    #[test]
    fn forks_get_one_keyboard_owner() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(GAME_EXE), b"fixture").unwrap();
        let paths = Paths::at(dir.path());
        let nvidia = runtime_command(&paths, dir.path(), Build::Nvidia).unwrap();
        let env: std::collections::BTreeMap<_, _> = nvidia.get_envs().collect();
        assert_eq!(
            env.get(std::ffi::OsStr::new("VICTORY_INPUT_OWNER"))
                .and_then(|value| *value),
            Some(std::ffi::OsStr::new("kbm"))
        );
        assert_eq!(
            env.get(std::ffi::OsStr::new("VICTORY_CONTROLS"))
                .and_then(|value| *value),
            Some(std::ffi::OsStr::new("gamepad"))
        );
        assert_eq!(
            env.get(std::ffi::OsStr::new("VICTORY_DATA_DIR"))
                .and_then(|value| *value),
            Some(paths.save_data_root().as_os_str())
        );
        let drumroll = runtime_command(&paths, dir.path(), Build::Drumroll).unwrap();
        let env: std::collections::BTreeMap<_, _> = drumroll.get_envs().collect();
        assert_eq!(
            env.get(std::ffi::OsStr::new("VICTORY_INPUT_OWNER"))
                .and_then(|value| *value),
            Some(std::ffi::OsStr::new("kbm"))
        );
        assert_eq!(
            env.get(std::ffi::OsStr::new("VICTORY_DATA_DIR"))
                .and_then(|value| *value),
            Some(paths.save_data_root().as_os_str())
        );
    }

    #[test]
    fn saved_hotkeys_reach_the_runtime() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(GAME_EXE), b"fixture").unwrap();
        let paths = Paths::at(dir.path());
        paths
            .save_hotkeys(&crate::paths::Hotkeys {
                god: "F5".to_owned(),
                noclip: String::new(),
                waypoint: "F12".to_owned(),
                ..crate::paths::Hotkeys::default()
            })
            .unwrap();
        let command = runtime_command(&paths, dir.path(), Build::Hydra).unwrap();
        let env: std::collections::BTreeMap<_, _> = command.get_envs().collect();
        assert_eq!(
            env.get(std::ffi::OsStr::new("VICTORY_KEY_GOD"))
                .and_then(|value| *value),
            Some(std::ffi::OsStr::new("116"))
        );
        assert_eq!(
            env.get(std::ffi::OsStr::new("VICTORY_KEY_NOCLIP"))
                .and_then(|value| *value),
            Some(std::ffi::OsStr::new("0")),
            "OFF must reach the mod as 0"
        );
        assert_eq!(
            env.get(std::ffi::OsStr::new("VICTORY_KEY_WAYPOINT"))
                .and_then(|value| *value),
            Some(std::ffi::OsStr::new("123"))
        );
        assert_eq!(
            env.get(std::ffi::OsStr::new("VICTORY_KEY_NOCLIP_UP"))
                .and_then(|value| *value),
            Some(std::ffi::OsStr::new("32")),
            "the no-clip fly-up key reaches the mod"
        );
        assert_eq!(
            env.get(std::ffi::OsStr::new("VICTORY_KEY_BOOST"))
                .and_then(|value| *value),
            Some(std::ffi::OsStr::new("0")),
            "an action that starts off reaches the mod as 0"
        );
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
        assert_eq!(auto_a, Some(std::ffi::OsStr::new("10")));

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

        let data = command
            .get_envs()
            .find(|(name, _)| *name == "VICTORY_DATA_DIR")
            .and_then(|(_, value)| value);
        assert_eq!(
            data,
            Some(paths.save_data_root().as_os_str()),
            "Hydra reads the one save folder every build uses"
        );
    }

    #[test]
    fn nv_profile_output_names_the_driver_default_and_a_set_heap() {
        assert_eq!(
            parse_shader_heap(
                "larp.exe: in no profile, shader heap not set (the driver's 512 MiB)\n",
                "",
                true
            ),
            ShaderHeap::Default
        );
        assert_eq!(
            parse_shader_heap(
                "larp.exe: profile \"Larp (shader heap)\", shader heap 2048 MiB (0x80000000)\n",
                "",
                true
            ),
            ShaderHeap::Set(2048)
        );
        assert!(matches!(
            parse_shader_heap("", "no NVIDIA driver found", false),
            ShaderHeap::Unknown(message) if message.contains("no NVIDIA")
        ));
    }

    #[test]
    fn the_last_crash_entry_is_the_one_reported() {
        let text = "unix time 100, process 1\nold failure\n\nunix time 200, process 2\nlarp: host GPU failure: host GPU device removed (0x887A0005); suspended\n\n";
        let crash = parse_last_crash(text).expect("an entry");
        assert_eq!(crash.unix, 200);
        assert!(crash.device_removed);
        assert!(crash.reason.contains("0x887A0005"));
        assert_eq!(parse_last_crash("nothing here"), None);
    }
}
