//! Replaces this launcher with the release's `BunsMod.exe`.
//!
//! The launcher is one exe with no installer, so a stale copy used to stay
//! stale even when the release badge said the runtime was current. When the
//! release tag is newer than [`crate::VERSION`], the new exe is downloaded
//! beside the old one and a small command script waits for this process to
//! exit, moves the new file into place and starts it again.

use std::path::Path;

use anyhow::{Context, Result};

use crate::github::{self, Release};

/// Whether this release carries a launcher newer than the one running.
pub fn available(release: &Release) -> bool {
    release.assets.contains_key("BunsMod.exe")
        && github::is_newer(&release.tag, Some(crate::VERSION))
}

/// Downloads the release launcher and hands the swap to a helper script, then
/// exits. On any error the launcher keeps running with the old exe.
pub fn install(release: &Release) -> Result<()> {
    let asset = release
        .assets
        .get("BunsMod.exe")
        .context("the release has no BunsMod.exe asset")?;
    let exe = std::env::current_exe().context("locating the running launcher")?;
    let directory = exe
        .parent()
        .context("the launcher has no folder to update in")?;
    let update = directory.join("BunsMod.update.exe");
    let agent = github::agent();
    crate::install::download_public(
        &agent,
        asset,
        "BunsMod.exe",
        &update,
        &mut |_, _| {},
    )?;
    let script = directory.join("BunsMod-self-update.cmd");
    std::fs::write(&script, helper(&exe, &update, std::process::id()))
        .with_context(|| format!("writing {}", script.display()))?;
    std::process::Command::new("cmd.exe")
        .arg("/c")
        .arg(&script)
        .spawn()
        .context("starting the launcher update helper")?;
    // The helper waits for this process to exit before replacing the file.
    std::process::exit(0);
}

/// The helper waits on this PID, moves the downloaded exe over the old one and
/// starts it. If the move is still refused, the old exe is started so the next
/// check can try again.
fn helper(exe: &Path, update: &Path, pid: u32) -> String {
    let exe = exe.display();
    let update = update.display();
    format!(
        "@echo off\r\n\
         setlocal\r\n\
         set \"TARGET={exe}\"\r\n\
         set \"UPDATE={update}\"\r\n\
         ping 127.0.0.1 -n 3 >nul\r\n\
         :wait\r\n\
         tasklist /FI \"PID eq {pid}\" 2>nul | find \"{pid}\" >nul\r\n\
         if not errorlevel 1 (\r\n\
           ping 127.0.0.1 -n 2 >nul\r\n\
           goto wait\r\n\
         )\r\n\
         move /Y \"%UPDATE%\" \"%TARGET%\" >nul 2>&1\r\n\
         if errorlevel 1 (\r\n\
           ping 127.0.0.1 -n 3 >nul\r\n\
           move /Y \"%UPDATE%\" \"%TARGET%\" >nul 2>&1\r\n\
         )\r\n\
         if exist \"%UPDATE%\" (\r\n\
           echo The launcher update could not replace \"%TARGET%\".> \"%TARGET%.update-failed.txt\"\r\n\
         )\r\n\
         start \"\" \"%TARGET%\"\r\n\
         del \"%~f0\"\r\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn release(tag: &str, with_asset: bool) -> Release {
        let mut assets = BTreeMap::new();
        if with_asset {
            assets.insert(
                "BunsMod.exe".to_owned(),
                "https://example.invalid/BunsMod.exe".to_owned(),
            );
        }
        Release {
            tag: tag.to_owned(),
            assets,
            asset_updated: BTreeMap::new(),
        }
    }

    #[test]
    fn a_newer_release_with_the_asset_updates_the_launcher() {
        assert!(available(&release("v99.0.0", true)));
        assert!(!available(&release("v99.0.0", false)));
        assert!(!available(&release("v0.0.0", true)));
    }

    #[test]
    fn the_helper_waits_for_this_process_and_restarts_the_target() {
        let script = helper(
            Path::new(r"C:\Users\me\Desktop\BunsMod.exe"),
            Path::new(r"C:\Users\me\Desktop\BunsMod.update.exe"),
            4242,
        );
        assert!(script.contains("PID eq 4242"));
        assert!(script.contains(r"move /Y"));
        assert!(script.contains("start \"\""));
        assert!(script.contains("BunsMod.exe"));
        assert!(script.contains("BunsMod.update.exe"));
    }
}
