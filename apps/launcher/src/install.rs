//! Install the public runtime assets and hand off to the game.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use crate::github::{self, Release};
use crate::paths::{GAME_EXE, Paths};

pub type Progress<'a> = &'a mut dyn FnMut(&'static str, f32);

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
    let mut file = File::create(&temporary)
        .with_context(|| format!("creating {}", temporary.display()))?;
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
        std::fs::rename(destination, &backup)
            .with_context(|| format!("replacing {} (close the game if it is running)", destination.display()))?;
    }
    if let Err(error) = std::fs::rename(&temporary, destination) {
        if had_old {
            let _ = std::fs::rename(&backup, destination);
        }
        return Err(error)
            .with_context(|| format!("moving {} into place", destination.display()));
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
        .args(["--console", "series-s", "--execute"])
        .env("VICTORY_GAME_DIR", game_dir)
        // Pin Hydra to the settings file beside the runtime. Without this the
        // runtime derives the same path from its executable, but passing it
        // explicitly keeps launcher and F1-menu settings in one place.
        .env("VICTORY_MENU_FILE", paths.hydra_settings_path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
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
}
