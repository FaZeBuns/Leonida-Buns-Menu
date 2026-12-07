//! The save library.
//!
//! The shared save is the one every build reads. This module copies it into a
//! shareable zip, imports zips downloaded from Discord, and loads any folder
//! or zip back into the shared save. Loading merges the selected profile and
//! keeps the previous one as a `7952987A.before-load-<time>` folder.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::install;
use crate::paths::{self, Paths, SAVE_TITLE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveKind {
    Folder,
    Zip,
}

impl SaveKind {
    pub fn label(self) -> &'static str {
        match self {
            SaveKind::Folder => "folder",
            SaveKind::Zip => "zip",
        }
    }
}

/// One save the player can load.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveEntry {
    pub name: String,
    pub path: PathBuf,
    pub kind: SaveKind,
    /// "Story v12 / Player v240", or the reason it cannot be loaded.
    pub summary: String,
    pub usable: bool,
}

#[derive(Debug, Default)]
pub struct SaveLibrary {
    pub entries: Vec<SaveEntry>,
    pub status: Option<String>,
    pub status_error: bool,
    /// The entry waiting for the player to confirm the load, by path so an
    /// import or refresh cannot retarget the confirmation at another save.
    pub pending: Option<PathBuf>,
}

impl SaveLibrary {
    /// Records a one-line message for the window.
    pub fn report(&mut self, message: impl Into<String>) {
        self.status = Some(message.into());
        self.status_error = false;
    }

    /// Records a failure for the window, in red.
    pub fn report_error(&mut self, message: impl std::fmt::Display) {
        self.status = Some(message.to_string());
        self.status_error = true;
    }

    /// Re-reads the library folder. Broken entries stay visible with the
    /// reason, so a bad download is not silently ignored.
    pub fn refresh(&mut self, paths: &Paths) {
        self.entries.clear();
        let dir = paths.library_dir();
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        let Ok(read) = fs::read_dir(&dir) else {
            return;
        };
        for entry in read.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let Some(file_type) = entry.file_type().ok() else {
                continue;
            };
            if file_type.is_dir() {
                let profiles = profile_candidates(&path);
                let profile = profiles.first().cloned().unwrap_or_else(|| path.clone());
                let uncommitted = (profiles.len() == 1)
                    .then(|| paths::uncommitted_container(&profile))
                    .flatten();
                let usable = profiles.len() == 1
                    && paths::complete_profile(&profile)
                    && uncommitted.is_none();
                let summary = if usable {
                    paths::save_progress_summary(&profile).unwrap_or_else(|| "save".to_owned())
                } else if profiles.len() > 1 {
                    format!(
                        "contains {} saves; keep one save per folder",
                        profiles.len()
                    )
                } else if let Some(container) = uncommitted {
                    format!("{container} was not finished saving")
                } else {
                    "no story save and storage in this folder".to_owned()
                };
                self.entries.push(SaveEntry {
                    name,
                    path,
                    kind: SaveKind::Folder,
                    summary,
                    usable,
                });
            } else if file_type.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
            {
                let (summary, usable) = zip_summary(&path);
                self.entries.push(SaveEntry {
                    name,
                    path,
                    kind: SaveKind::Zip,
                    summary,
                    usable,
                });
            }
        }
        self.entries
            .sort_by_key(|entry| entry.name.to_ascii_lowercase());
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| !self.entries.iter().any(|entry| &entry.path == pending))
        {
            self.pending = None;
        }
    }

    /// Zips the shared save into the library so it can be shared.
    pub fn export(&mut self, paths: &Paths) -> Result<PathBuf> {
        let profile = paths.save_root();
        if !paths::complete_profile(&profile) {
            bail!(
                "the shared save is not complete right now; close the game and try again \
                 (no save has been changed)"
            );
        }

        let dir = paths.library_dir();
        fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        let destination = unique_path(&dir.join(format!("Buns-Save-{}.zip", stamp())));
        if let Err(error) = write_zip(&profile, &destination) {
            // Do not leave a half-written zip in the library.
            let _ = fs::remove_file(&destination);
            return Err(error);
        }
        self.refresh(paths);
        self.report(format!("Exported {}", destination.display()));
        Ok(destination)
    }

    /// Copies a zip the player picked into the library so it shows in the
    /// list. The zip is validated before it is kept.
    pub fn import(&mut self, paths: &Paths, zip: &Path) -> Result<String> {
        with_zip_profile(zip, |_| Ok(()))?;
        let dir = paths.library_dir();
        fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        let stem = zip
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("save");
        let destination = unique_path(&dir.join(format!("{}.zip", sanitize(stem))));
        fs::copy(zip, &destination).with_context(|| {
            format!(
                "copying {} into the save library at {}",
                zip.display(),
                destination.display()
            )
        })?;
        self.refresh(paths);
        let name = destination
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("save")
            .to_owned();
        self.report(format!("Imported {name}. Press Load to use it."));
        Ok(name)
    }

    /// Merges the library save at `target` into the shared save. The previous
    /// shared save is kept as a backup folder.
    pub fn load(&mut self, paths: &Paths, target: &Path) -> Result<String> {
        let Some(entry) = self
            .entries
            .iter()
            .find(|entry| entry.path == target)
            .cloned()
        else {
            bail!("that save is no longer in the library; press Refresh");
        };
        self.load_entry(paths, entry)
    }

    fn load_entry(&mut self, paths: &Paths, entry: SaveEntry) -> Result<String> {
        if !entry.usable {
            bail!("{} cannot be loaded: {}", entry.name, entry.summary);
        }
        let (name, backup) = match entry.kind {
            SaveKind::Folder => {
                let profile = profile_dir(&entry.path);
                require_committed(&profile)?;
                (entry.name.clone(), paths.merge_into_shared(&profile, "load")?)
            }
            SaveKind::Zip => with_zip_profile(&entry.path, |profile| {
                require_committed(profile)?;
                Ok((entry.name.clone(), paths.merge_into_shared(profile, "load")?))
            })?,
        };
        let message = match backup {
            Some(backup) => format!(
                "Loaded {name}. The previous save is kept at {}.",
                backup.display()
            ),
            None => format!("Loaded {name}."),
        };
        paths.note_library_load();
        paths.note_shared_saves(&format!("{message}\n"));
        self.refresh(paths);
        self.report(message.clone());
        Ok(message)
    }
}

/// The profile root inside a library folder: the folder itself, its
/// `7952987A` child, or one wrapper folder around either (the shapes exported
/// zips and Discord re-zips use).
fn profile_dir(root: &Path) -> PathBuf {
    profile_candidates(root)
        .into_iter()
        .next()
        .unwrap_or_else(|| root.to_path_buf())
}

/// Every profile-shaped folder at the top of a library entry (the folder
/// itself, its `7952987A` child, or one wrapper folder around either). More
/// than one means the zip holds several saves and must not be loaded blindly.
fn profile_candidates(root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut push = |candidate: PathBuf| {
        // A `saves` folder inside `storage` is data, not a second profile.
        if candidate
            .components()
            .any(|part| part.as_os_str() == "storage")
        {
            return;
        }
        if candidate.join("saves").is_dir() && !found.contains(&candidate) {
            found.push(candidate);
        }
    };
    push(root.to_path_buf());
    push(root.join(SAVE_TITLE));
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            push(path.clone());
            push(path.join(SAVE_TITLE));
        }
    }
    found
}

/// Refuses a profile that has a container the game never finished writing: a
/// load would silently drop that container instead of merging it.
fn require_committed(profile: &Path) -> Result<()> {
    if let Some(container) = paths::uncommitted_container(profile) {
        bail!(
            "the {container} save inside this library entry was not finished. Ask for a fresh \
             export, or close the game and load again"
        );
    }
    Ok(())
}

/// Extracts a save zip into a temporary folder and runs `f` on the profile
/// inside it. The temporary folder is always removed.
fn with_zip_profile<T>(zip: &Path, f: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
    // A fresh folder per call: two loads in the same second (or two copies of
    // the launcher) must not extract over each other.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let temp = std::env::temp_dir().join(format!(
        "buns-save-{}-{}-{}",
        std::process::id(),
        paths::unix_seconds(),
        serial
    ));
    // A save zip is small. Refuse one that would expand without limit before
    // anything is written to the temp folder.
    const MAX_ENTRIES: usize = 100_000;
    const MAX_UNPACKED: u64 = 4 * 1024 * 1024 * 1024;
    {
        let file = File::open(zip).with_context(|| format!("opening {}", zip.display()))?;
        let mut archive = ZipArchive::new(file)
            .with_context(|| format!("reading the zip {}", zip.display()))?;
        if archive.len() > MAX_ENTRIES {
            bail!(
                "this zip holds {} files; that is too many for a save",
                archive.len()
            );
        }
        let mut unpacked = 0u64;
        for index in 0..archive.len() {
            let entry = archive
                .by_index_raw(index)
                .with_context(|| format!("reading entry {index} of {}", zip.display()))?;
            unpacked = unpacked.saturating_add(entry.size());
        }
        if unpacked > MAX_UNPACKED {
            bail!(
                "this zip expands to {} GB; that is too large for a save",
                unpacked / (1024 * 1024 * 1024)
            );
        }
    }
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp).with_context(|| format!("creating {}", temp.display()))?;
    let result = (|| {
        install::extract_zip(zip, &temp, &mut |_, _| {})?;
        let profiles = profile_candidates(&temp);
        if profiles.len() > 1 {
            bail!(
                "this zip holds {} saves; keep one save per zip and import it again",
                profiles.len()
            );
        }
        let profile = profiles.into_iter().next().unwrap_or(temp.clone());
        if !paths::complete_profile(&profile) {
            bail!("this zip has no complete GTA VI save (story save and storage)");
        }
        f(&profile)
    })();
    let _ = fs::remove_dir_all(&temp);
    result
}

/// Reads a save zip's version folders without extracting it.
fn zip_summary(path: &Path) -> (String, bool) {
    let Ok(file) = File::open(path) else {
        return ("unreadable zip".to_owned(), false);
    };
    let Ok(mut archive) = ZipArchive::new(file) else {
        return ("not a zip".to_owned(), false);
    };
    // container folder -> (newest version, that version has a manifest)
    let mut containers: std::collections::BTreeMap<String, (u64, bool)> =
        std::collections::BTreeMap::new();
    let mut has_storage = false;
    let mut profiles = std::collections::BTreeSet::new();
    for index in 0..archive.len() {
        let Ok(entry) = archive.by_index(index) else {
            continue;
        };
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let name = name.to_string_lossy().replace('\\', "/");
        let parts: Vec<&str> = name.split('/').collect();
        if parts.contains(&"storage") {
            has_storage = true;
        }
        if let Some(at) = parts.iter().position(|part| *part == "saves") {
            let mut profile = parts[..at].to_vec();
            // `storage/saves` is data, not a second profile.
            if profile.iter().any(|part| *part == "storage") {
                profile.clear();
            } else {
                if profile.last() == Some(&SAVE_TITLE) {
                    profile.pop();
                }
                profiles.insert(profile.join("/"));
            }
        }
        let Some(at) = parts.iter().rposition(|part| {
            part.strip_prefix('v')
                .is_some_and(|v| !v.is_empty() && v.bytes().all(|byte| byte.is_ascii_digit()))
        }) else {
            continue;
        };
        let container = parts[..at].join("/");
        if container.is_empty() {
            continue;
        }
        let Ok(version) = parts[at][1..].parse::<u64>() else {
            continue;
        };
        let committed = parts.len() > at + 1 && parts[at + 1] == "manifest";
        let slot = containers.entry(container).or_insert((0, false));
        if version > slot.0 {
            *slot = (version, committed);
        } else if version == slot.0 && committed {
            slot.1 = true;
        }
    }
    // A story save only counts when its newest version was committed (the
    // runtime writes `manifest` last).
    let mut story: Option<(u64, bool)> = None;
    let mut player = 0;
    let mut other = 0;
    for (container, (version, committed)) in &containers {
        let name = container.rsplit('/').next().unwrap_or(container);
        if name.starts_with("SARC0000~") || name.starts_with("SARC0001~") {
            let entry = story.get_or_insert((0, false));
            if *version > entry.0 {
                *entry = (*version, *committed);
            } else if *version == entry.0 && *committed {
                entry.1 = true;
            }
        } else if name.starts_with("Player") {
            player = player.max(*version);
        } else {
            other = other.max(*version);
        }
    }
    let mut parts = Vec::new();
    if let Some((version, _)) = story {
        parts.push(format!("Story v{version}"));
    }
    if player > 0 {
        parts.push(format!("Player v{player}"));
    }
    if parts.is_empty() && other > 0 {
        parts.push(format!("Data v{other}"));
    }
    let summary = if parts.is_empty() {
        "no save versions in this zip".to_owned()
    } else {
        parts.join("  /  ")
    };
    if profiles.len() > 1 {
        return (
            format!(
                "contains {} saves; keep one save per zip",
                profiles.len()
            ),
            false,
        );
    }
    if story.is_some_and(|(_, committed)| committed) && has_storage {
        (summary, true)
    } else {
        let mut missing = Vec::new();
        match story {
            None => missing.push("no story save"),
            Some((_, false)) => missing.push("story save not finished"),
            Some((_, true)) => {}
        }
        if !has_storage {
            missing.push("no storage");
        }
        (format!("{summary} ({})", missing.join(", ")), false)
    }
}

/// Zips the parts of a profile the game needs: `saves`, `storage` and Larp's
/// `settings.ini`. `temp` and crash logs stay out.
fn write_zip(profile: &Path, destination: &Path) -> Result<()> {
    let file =
        File::create(destination).with_context(|| format!("creating {}", destination.display()))?;
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for name in ["saves", "storage"] {
        add_tree(&mut writer, &profile.join(name), name, options)?;
    }
    let settings = profile.join("settings.ini");
    if settings.is_file() {
        writer.start_file("settings.ini", options)?;
        let mut file =
            File::open(&settings).with_context(|| format!("reading {}", settings.display()))?;
        std::io::copy(&mut file, &mut writer)
            .with_context(|| format!("adding {}", settings.display()))?;
    }
    writer.finish().context("finishing the save zip")?;
    Ok(())
}

fn add_tree(
    writer: &mut ZipWriter<File>,
    from: &Path,
    prefix: &str,
    options: SimpleFileOptions,
) -> Result<()> {
    if !from.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(from).with_context(|| format!("reading {}", from.display()))? {
        let entry = entry?;
        let path = entry.path();
        let name = format!("{prefix}/{}", entry.file_name().to_string_lossy());
        if path.is_dir() {
            // Never share a container the game was still writing: the other
            // side would have to refuse the whole save.
            if !paths::container_complete(&path) {
                continue;
            }
            add_tree(writer, &path, &name, options)?;
        } else if path.is_file() {
            writer.start_file(name, options)?;
            let mut file =
                File::open(&path).with_context(|| format!("reading {}", path.display()))?;
            std::io::copy(&mut file, writer)
                .with_context(|| format!("adding {}", path.display()))?;
        }
    }
    Ok(())
}

fn unique_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("save");
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("zip");
    for number in 2..1000 {
        let candidate = path.with_file_name(format!("{stem}-{number}.{extension}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    path.with_file_name(format!("{stem}-{}.{extension}", paths::unix_seconds()))
}

/// Keeps a downloaded file name safe for the library folder.
fn sanitize(name: &str) -> String {
    let mut safe: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, ' ' | '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect();
    safe = safe.trim().trim_matches('.').to_owned();
    if safe.is_empty() {
        safe = "save".to_owned();
    }
    let safe: String = safe.chars().take(48).collect();
    let reserved = matches!(
        safe.to_ascii_uppercase().as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "COM4" | "LPT1" | "LPT2" | "LPT3"
    );
    if reserved {
        format!("{safe}_")
    } else {
        safe
    }
}

/// `YYYYMMDD-HHMMSS` in UTC for an exported file name.
fn stamp() -> String {
    let seconds = paths::unix_seconds();
    let days = (seconds / 86_400) as i64;
    let remainder = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        remainder / 3600,
        (remainder % 3600) / 60,
        remainder % 60
    )
}

/// Howard Hinnant's days-to-civil conversion, for a readable UTC file name.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_part + 2) / 5 + 1) as u32;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    } as u32;
    if month <= 2 {
        year += 1;
    }
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_file(root: &Path, relative: &str, body: &[u8]) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    fn write_save(profile: &Path, container: &str, version: u32, body: &[u8]) {
        let dir = profile.join(format!("saves/acct/{container}"));
        write_file(&dir, &format!("v{version}/0"), body);
        write_file(&dir, &format!("v{version}/manifest"), b"manifest");
    }

    fn complete_save(profile: &Path) {
        write_save(profile, "SARC0000~x", 12, b"story");
        write_file(profile, "storage/settings/settings.xml", b"<settings/>");
    }

    fn load_first(library: &mut SaveLibrary, paths: &Paths) {
        let path = library.entries[0].path.clone();
        library.load(paths, &path).unwrap();
    }

    #[test]
    fn export_and_load_round_trip_the_shared_save() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        let current = paths.save_root();
        complete_save(&current);
        write_file(&current, "temp/telemetrycache.dat", b"junk");
        write_file(&current, "crashes.log", b"junk");

        let mut library = SaveLibrary::default();
        let zip = library.export(&paths).unwrap();
        assert!(zip.is_file());
        assert_eq!(library.entries.len(), 1);
        assert!(library.entries[0].usable);
        assert!(library.entries[0].summary.contains("Story v12"));

        fs::remove_dir_all(&current).unwrap();
        load_first(&mut library, &paths);
        assert_eq!(
            fs::read(current.join("saves/acct/SARC0000~x/v12/0")).unwrap(),
            b"story"
        );
        assert!(current.join("storage/settings/settings.xml").is_file());
        assert!(!current.join("temp").exists(), "temp is not exported");
        assert!(!current.join("crashes.log").exists());
    }

    #[test]
    fn a_zip_dropped_into_the_library_is_listed_and_loads() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        let source = dir.path().join("friend");
        write_save(&source, "SARC0000~y", 40, b"friend story");
        write_save(&source, "Player~q", 5, b"friend player");
        write_file(&source, "storage/save/x", b"data");
        fs::create_dir_all(paths.library_dir()).unwrap();
        let zip = paths.library_dir().join("Friends-Save.zip");
        write_zip(&source, &zip).unwrap();

        let mut library = SaveLibrary::default();
        library.refresh(&paths);
        assert_eq!(library.entries.len(), 1);
        assert!(library.entries[0].usable);
        assert!(library.entries[0].summary.contains("Story v40"));
        load_first(&mut library, &paths);
        assert_eq!(
            fs::read(paths.save_root().join("saves/acct/SARC0000~y/v40/0")).unwrap(),
            b"friend story"
        );
        assert_eq!(
            fs::read(paths.save_root().join("saves/acct/Player~q/v5/0")).unwrap(),
            b"friend player"
        );
    }

    #[test]
    fn loading_a_save_keeps_the_previous_one_as_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        let current = paths.save_root();
        write_save(&current, "SARC0000~x", 3, b"my story");
        write_file(&current, "storage/settings/settings.xml", b"<mine/>");

        let source = dir.path().join("friend");
        write_save(&source, "SARC0000~x", 40, b"friend story");
        write_file(&source, "storage/settings/settings.xml", b"<friend/>");

        let mut library = SaveLibrary::default();
        library.status = None;
        fs::create_dir_all(paths.library_dir()).unwrap();
        let zip = paths.library_dir().join("Friend.zip");
        write_zip(&source, &zip).unwrap();
        library.refresh(&paths);
        load_first(&mut library, &paths);

        // The backup sits next to the shared profile, so the game data folder
        // holds the save that was replaced.
        let backup = fs::read_dir(paths.save_root().parent().unwrap())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .find(|entry| entry.file_name().to_string_lossy().contains("before-load"))
            .expect("the previous save is kept");
        assert!(
            backup
                .path()
                .join("saves/acct/SARC0000~x/v3/0")
                .is_file()
        );
        assert_eq!(
            fs::read(current.join("saves/acct/SARC0000~x/v40/0")).unwrap(),
            b"friend story"
        );
    }

    #[test]
    fn a_zip_without_storage_is_not_usable() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        let source = dir.path().join("partial");
        write_save(&source, "SARC0000~x", 8, b"story");
        fs::create_dir_all(paths.library_dir()).unwrap();
        let zip = paths.library_dir().join("Partial.zip");
        write_zip(&source, &zip).unwrap();

        let mut library = SaveLibrary::default();
        library.refresh(&paths);
        assert_eq!(library.entries.len(), 1);
        assert!(!library.entries[0].usable);
        assert!(library.entries[0].summary.contains("no storage"));
        let path = library.entries[0].path.clone();
        assert!(library.load(&paths, &path).is_err());
    }

    #[test]
    fn importing_a_zip_copies_it_into_the_library() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        let source = dir.path().join("download/Friends Save!.zip");
        let profile = dir.path().join("download/profile");
        complete_save(&profile);
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        write_zip(&profile, &source).unwrap();

        let mut library = SaveLibrary::default();
        library.import(&paths, &source).unwrap();
        assert_eq!(library.entries.len(), 1);
        assert_eq!(library.entries[0].name, "Friends Save_.zip");
        assert!(paths.library_dir().join("Friends Save_.zip").is_file());
    }

    #[test]
    fn a_broken_zip_is_rejected_before_it_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        let broken = dir.path().join("broken.zip");
        fs::write(&broken, b"not a zip").unwrap();
        let mut library = SaveLibrary::default();
        assert!(library.import(&paths, &broken).is_err());
        assert!(!paths.library_dir().join("broken.zip").exists());
    }

    #[test]
    fn loading_an_older_save_rolls_back_and_keeps_the_newer_one() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        let current = paths.save_root();
        write_save(&current, "SARC0000~x", 40, b"current story");
        write_file(&current, "storage/settings/settings.xml", b"<mine/>");

        let old = dir.path().join("old");
        write_save(&old, "SARC0000~x", 3, b"old story");
        write_file(&old, "storage/settings/settings.xml", b"<old/>");
        fs::create_dir_all(paths.library_dir()).unwrap();
        write_zip(&old, &paths.library_dir().join("Old.zip")).unwrap();

        let mut library = SaveLibrary::default();
        library.refresh(&paths);
        load_first(&mut library, &paths);
        assert_eq!(
            fs::read(current.join("saves/acct/SARC0000~x/v3/0")).unwrap(),
            b"old story"
        );
        assert!(!current.join("saves/acct/SARC0000~x/v40").exists());
        let backup = fs::read_dir(paths.save_root().parent().unwrap())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .find(|entry| entry.file_name().to_string_lossy().contains("before-load"))
            .expect("the newer save is kept");
        assert!(
            backup
                .path()
                .join("saves/acct/SARC0000~x/v40/0")
                .is_file()
        );
    }

    #[test]
    fn a_library_save_with_an_unfinished_container_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        let current = paths.save_root();
        complete_save(&current);

        let broken = paths.library_dir().join("Broken");
        write_save(&broken, "SARC0000~x", 12, b"story");
        write_file(&broken, "saves/acct/Player~q/v7/0", b"half written");
        write_file(&broken, "storage/settings/settings.xml", b"<settings/>");

        let mut library = SaveLibrary::default();
        library.refresh(&paths);
        assert!(library
            .entries
            .iter()
            .any(|entry| !entry.usable && entry.summary.contains("Player~q")));
        assert!(library.load(&paths, &broken).is_err());
        assert_eq!(
            fs::read(current.join("saves/acct/SARC0000~x/v12/0")).unwrap(),
            b"story"
        );
    }

    #[test]
    fn a_zip_with_a_wrapper_folder_loads() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        let zip = paths.library_dir().join("Wrapped.zip");
        fs::create_dir_all(paths.library_dir()).unwrap();
        {
            use std::io::Write;
            let file = File::create(&zip).unwrap();
            let mut writer = ZipWriter::new(file);
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            for (name, body) in [
                (
                    "My Save/7952987A/saves/acct/SARC0000~x/v6/0",
                    b"wrapped".as_slice(),
                ),
                (
                    "My Save/7952987A/saves/acct/SARC0000~x/v6/manifest",
                    b"manifest".as_slice(),
                ),
                (
                    "My Save/7952987A/storage/settings/settings.xml",
                    b"<settings/>".as_slice(),
                ),
            ] {
                writer.start_file(name, options).unwrap();
                writer.write_all(body).unwrap();
            }
            writer.finish().unwrap();
        }

        let mut library = SaveLibrary::default();
        library.refresh(&paths);
        assert!(library.entries[0].usable);
        load_first(&mut library, &paths);
        assert_eq!(
            fs::read(paths.save_root().join("saves/acct/SARC0000~x/v6/0")).unwrap(),
            b"wrapped"
        );
    }

    #[test]
    fn a_confirm_keeps_its_save_when_the_library_changes() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        fs::create_dir_all(paths.library_dir()).unwrap();
        let a = dir.path().join("a");
        write_save(&a, "SARC0000~x", 5, b"from A");
        write_file(&a, "storage/s/a", b"a");
        write_zip(&a, &paths.library_dir().join("A.zip")).unwrap();

        let mut library = SaveLibrary::default();
        library.refresh(&paths);
        let pending = library.entries[0].path.clone();
        library.pending = Some(pending.clone());

        // An import refreshes the list while the confirmation is open.
        let b = dir.path().join("b");
        write_save(&b, "SARC0000~x", 9, b"from B");
        write_file(&b, "storage/s/b", b"b");
        let imported = dir.path().join("B.zip");
        write_zip(&b, &imported).unwrap();
        library.import(&paths, &imported).unwrap();
        assert_eq!(library.pending.as_ref(), Some(&pending));

        library.load(&paths, &pending).unwrap();
        assert_eq!(
            fs::read(paths.save_root().join("saves/acct/SARC0000~x/v5/0")).unwrap(),
            b"from A"
        );
    }

    #[test]
    fn export_skips_an_unfinished_container() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        let current = paths.save_root();
        complete_save(&current);
        // A crash left Player v7 without its manifest; the game moved on.
        write_file(&current, "saves/acct/Player~q/v7/0", b"half written");

        let mut library = SaveLibrary::default();
        let zip = library.export(&paths).unwrap();
        assert_eq!(library.entries.len(), 1);
        assert!(library.entries[0].usable);
        assert!(library.entries[0].summary.contains("Story v12"));

        let file = File::open(&zip).unwrap();
        let mut archive = ZipArchive::new(file).unwrap();
        let names: Vec<String> = (0..archive.len())
            .filter_map(|index| {
                archive
                    .by_index(index)
                    .ok()
                    .map(|entry| entry.name().to_owned())
            })
            .collect();
        assert!(
            !names.iter().any(|name| name.contains("Player~q")),
            "the unfinished container is not shared: {names:?}"
        );
    }

    #[test]
    fn a_folder_with_two_saves_is_not_usable() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        let bundle = paths.library_dir().join("Bundle");
        complete_save(&bundle.join("Save A"));
        complete_save(&bundle.join("Save B"));

        let mut library = SaveLibrary::default();
        library.refresh(&paths);
        assert_eq!(library.entries.len(), 1);
        assert!(!library.entries[0].usable);
        assert!(library.entries[0].summary.contains("contains 2 saves"));
        let path = library.entries[0].path.clone();
        assert!(library.load(&paths, &path).is_err());
    }

    #[test]
    fn a_zip_with_two_saves_is_not_usable() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        let bundle = dir.path().join("bundle");
        complete_save(&bundle.join("Save A"));
        complete_save(&bundle.join("Save B"));
        fs::create_dir_all(paths.library_dir()).unwrap();
        let zip = paths.library_dir().join("Bundle.zip");
        {
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            let mut writer = ZipWriter::new(File::create(&zip).unwrap());
            add_test_tree(&mut writer, &bundle.join("Save A"), "Save A", options);
            add_test_tree(&mut writer, &bundle.join("Save B"), "Save B", options);
            writer.finish().unwrap();
        }

        let mut library = SaveLibrary::default();
        library.refresh(&paths);
        assert_eq!(library.entries.len(), 1);
        assert!(!library.entries[0].usable);
        assert!(library.entries[0].summary.contains("contains 2 saves"));
        let path = library.entries[0].path.clone();
        assert!(library.load(&paths, &path).is_err());
    }

    fn add_test_tree(
        writer: &mut ZipWriter<File>,
        from: &Path,
        prefix: &str,
        options: SimpleFileOptions,
    ) {
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let name = format!("{prefix}/{}", entry.file_name().to_string_lossy());
            if path.is_dir() {
                add_test_tree(writer, &path, &name, options);
            } else {
                use std::io::Write;
                writer.start_file(name, options).unwrap();
                writer.write_all(&fs::read(&path).unwrap()).unwrap();
            }
        }
    }

    #[test]
    fn stamp_is_a_readable_utc_date() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_000), (2024, 10, 4));
    }
}
