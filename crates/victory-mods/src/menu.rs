//! The in-game menu: state, navigation and the lines a renderer draws.
//!
//! The menu is shared process-wide ([`global`]) so code anywhere can register a
//! page or set a readout, and the present thread can draw the result without
//! knowing who wrote it.
//!
//! Pages nest the way the GTA menus do: one list at a time, a breadcrumb strip
//! above it and a description bar below, and submenus that open onto submenus.
//! The root page is the list of categories.
//!
//! Every item is addressed by name, so a feature can read its own switch
//! ([`bool_of`], [`choice_of`]) without holding a cursor or knowing the layout.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::hooks;
use crate::keys::Key;

/// The build number a person reads. Cargo needs three numbers, so the package
/// stays `0.4.8`; the panel and the launcher show the release number instead.
pub const VERSION: &str = "0.5.5.13";

/// The header written into every config and profile. Old files without it
/// still load: every unknown or missing setting is left at its current value.
const CONFIG_FORMAT: &str = "buns-menu-config";

/// What an imported file actually changed. Used to report a version upgrade.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ApplyReport {
    pub applied: usize,
    pub skipped: usize,
    pub version: Option<String>,
}

/// What an item is, for navigation and for the renderer's colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// A switch: Enter flips it.
    Toggle(&'static str),
    /// One of a short list: Left and Right move through it.
    Choice(&'static str),
    /// A value someone else sets; the cursor skips it.
    Readout(&'static str),
    /// A line of explanation; the cursor skips it.
    Note(&'static str),
    /// Something done once: Enter runs it.
    Action(&'static str),
    /// Another page, opened by name: Enter goes into it.
    Submenu(&'static str),
}

impl Entry {
    /// The name the entry is about, if it has one.
    fn name(&self) -> Option<&'static str> {
        match self {
            Entry::Toggle(name)
            | Entry::Choice(name)
            | Entry::Readout(name)
            | Entry::Action(name)
            | Entry::Submenu(name) => Some(name),
            Entry::Note(_) => None,
        }
    }
}

/// One page: a name and the items on it, top to bottom.
#[derive(Debug)]
pub struct Page {
    /// Shown in the breadcrumb and used by [`Entry::Submenu`].
    pub name: &'static str,
    /// Items in display order.
    pub entries: Vec<Entry>,
}

impl Page {
    /// A page with no items.
    pub fn new(name: &'static str) -> Self {
        Page {
            name,
            entries: Vec::new(),
        }
    }

    /// Adds an item and returns the page, for chaining.
    #[must_use]
    pub fn with(mut self, entry: Entry) -> Self {
        self.entries.push(entry);
        self
    }

    /// Whether the cursor can rest on an item.
    fn selectable(entry: &Entry) -> bool {
        matches!(
            entry,
            Entry::Toggle(_) | Entry::Choice(_) | Entry::Action(_) | Entry::Submenu(_)
        )
    }
}

/// How a drawn line should look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The menu's own title.
    Title,
    /// The breadcrumb strip above the list.
    Header,
    /// An unselected item.
    Item,
    /// The item under the cursor.
    Selected,
    /// A readout's name and value.
    Readout,
    /// Explanation text.
    Note,
    /// The strip below the items, with the build and the frame rate.
    Footer,
}

/// One line for the renderer: text and how to colour it.
///
/// `right` is the value column, drawn against the panel's right edge: a switch's
/// state, a choice's current option, a readout's value, or the chevron that
/// says a row opens another page.
#[derive(Debug, Clone)]
pub struct Line {
    /// The characters to draw, already laid out.
    pub text: String,
    /// The value drawn against the right edge, or empty.
    pub right: String,
    /// How to colour it.
    pub kind: Kind,
}

impl Line {
    fn left(text: impl Into<String>, kind: Kind) -> Line {
        Line {
            text: text.into(),
            right: String::new(),
            kind,
        }
    }

    fn both(text: impl Into<String>, right: impl Into<String>, kind: Kind) -> Line {
        Line {
            text: text.into(),
            right: right.into(),
            kind,
        }
    }
}

/// A file picker: the files found in a folder, as labels and full paths.
#[derive(Debug)]
struct FileChoice {
    labels: Vec<String>,
    paths: Vec<std::path::PathBuf>,
    index: usize,
}

/// The menu itself.
#[derive(Debug)]
pub struct Menu {
    /// Drawn at the top of the panel.
    pub title: &'static str,
    /// Every page, root first.
    pub pages: Vec<Page>,
    /// The pages open now: the first is always the root.
    pub stack: Vec<usize>,
    /// Index of the item under the cursor, over the current page's entries.
    pub cursor: usize,
    /// First entry drawn when the page is taller than the panel. The renderer
    /// moves this just enough to keep the cursor in view.
    pub scroll: usize,
    /// Whether the panel is drawn and the keys are taken.
    pub open: bool,
    toggles: BTreeMap<&'static str, bool>,
    choices: BTreeMap<&'static str, (&'static [&'static str], usize)>,
    /// Pickers of files in a local folder. They are deliberately not written
    /// to menu.cfg: a path is only valid on the machine it was found on.
    file_choices: BTreeMap<&'static str, FileChoice>,
    readouts: BTreeMap<&'static str, String>,
    actions: BTreeMap<&'static str, bool>,
    /// Set by anything a player changed, cleared by a write.
    dirty: bool,
}

/// The menu every part of the runtime shares.
static MENU: OnceLock<Mutex<Menu>> = OnceLock::new();

/// The shared menu, built on first use.
pub fn global() -> MutexGuard<'static, Menu> {
    let menu = MENU.get_or_init(|| Mutex::new(Menu::new()));
    menu.lock().unwrap_or_else(|e| e.into_inner())
}

impl Menu {
    /// An empty menu titled `victory`.
    pub fn new() -> Self {
        Menu {
            title: "VICTORY",
            pages: Vec::new(),
            stack: vec![0],
            cursor: 0,
            scroll: 0,
            open: false,
            toggles: BTreeMap::new(),
            choices: BTreeMap::new(),
            file_choices: BTreeMap::new(),
            readouts: BTreeMap::new(),
            actions: BTreeMap::new(),
            dirty: false,
        }
    }

    /// Adds a page. The first one added is the root.
    pub fn add_page(&mut self, page: Page) {
        self.pages.push(page);
    }

    /// Registers a choice's options, for pages built outside this module.
    pub fn set_options(&mut self, name: &'static str, options: &'static [&'static str]) {
        self.choices.entry(name).or_insert((options, 0));
    }

    /// Points a choice at the option with this label.
    pub fn set_choice(&mut self, name: &'static str, label: &str) {
        if let Some((options, index)) = self.choices.get_mut(name) {
            if let Some(at) = options.iter().position(|option| *option == label) {
                if *index != at {
                    *index = at;
                    self.dirty = true;
                }
            }
        }
    }

    /// Replaces a folder picker's files. If the selected file is still there,
    /// the cursor stays on it; otherwise it starts at the first file.
    pub fn set_file_options(
        &mut self,
        name: &'static str,
        files: Vec<(String, std::path::PathBuf)>,
    ) {
        let previous = self
            .file_choices
            .get(name)
            .and_then(|choice| choice.paths.get(choice.index))
            .cloned();
        let mut labels = Vec::with_capacity(files.len());
        let mut paths = Vec::with_capacity(files.len());
        let mut index = 0;
        for (label, path) in files {
            if previous.as_ref().is_some_and(|current| current == &path) {
                index = labels.len();
            }
            labels.push(label);
            paths.push(path);
        }
        self.file_choices.insert(
            name,
            FileChoice {
                labels,
                paths,
                index,
            },
        );
    }

    /// The file selected in a folder picker.
    pub fn selected_file(&self, name: &str) -> Option<std::path::PathBuf> {
        let choice = self.file_choices.get(name)?;
        choice.paths.get(choice.index).cloned()
    }

    /// How many files a folder picker found.
    pub fn file_count(&self, name: &str) -> usize {
        self.file_choices
            .get(name)
            .map_or(0, |choice| choice.labels.len())
    }

    /// Whether this name is a folder picker rather than a fixed choice list.
    pub fn is_file_picker(&self, name: &str) -> bool {
        self.file_choices.contains_key(name)
    }

    /// Adds an entry to the root page.
    pub fn add_root(&mut self, entry: Entry) {
        if let Some(page) = self.pages.first_mut() {
            page.entries.push(entry);
        }
    }

    /// Adds a page and returns its index, for callers that build a tree.
    pub fn push_page(&mut self, page: Page) -> usize {
        self.pages.push(page);
        self.pages.len() - 1
    }

    /// The page being shown, if the menu has any.
    pub fn current(&self) -> Option<&Page> {
        self.pages.get(*self.stack.last()?)
    }

    /// How deep the open page is; the root is 1.
    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    /// The breadcrumb: every open page's name.
    pub fn path(&self) -> String {
        self.stack
            .iter()
            .filter_map(|i| self.pages.get(*i))
            .map(|p| p.name)
            .collect::<Vec<_>>()
            .join(" > ")
    }

    /// Whether the cursor can rest on the entry at `index`.
    fn selectable_at(&self, index: usize) -> bool {
        self.current()
            .and_then(|p| p.entries.get(index))
            .is_some_and(Page::selectable)
    }

    /// Moves the cursor onto the first selectable item of the page.
    fn settle(&mut self) {
        self.cursor = 0;
        if !self.selectable_at(0) {
            self.move_cursor(1);
        }
    }

    /// Moves the cursor by `step`, staying on selectable items and wrapping.
    pub fn move_cursor(&mut self, step: isize) {
        let Some(page) = self.current() else { return };
        let count = page.entries.len();
        if count == 0 {
            return;
        }
        let mut index = self.cursor;
        for _ in 0..count {
            index = (index as isize + step).rem_euclid(count as isize) as usize;
            if self.selectable_at(index) {
                self.cursor = index;
                return;
            }
        }
    }

    /// Opens the submenu under the cursor, if it is one.
    pub fn enter(&mut self) {
        let Some(Entry::Submenu(name)) = self
            .current()
            .and_then(|p| p.entries.get(self.cursor))
            .copied()
        else {
            return;
        };
        let Some(index) = self.pages.iter().position(|p| p.name == name) else {
            tracing::warn!(page = name, "menu submenu has no page");
            return;
        };
        self.stack.push(index);
        self.settle();
    }

    /// Closes the open submenu; at the root it does nothing.
    pub fn back(&mut self) {
        if self.stack.len() > 1 {
            self.stack.pop();
            self.settle();
        }
    }

    /// Puts the cursor on `index`, if that item can take it.
    pub fn point_at(&mut self, index: usize) -> bool {
        if !self.selectable_at(index) {
            return false;
        }
        self.cursor = index;
        true
    }

    /// A click on the item at `index`: selects it, then opens the page, flips
    /// the switch, runs the action or steps the choice.
    pub fn click(&mut self, index: usize) -> bool {
        if !self.point_at(index) {
            return false;
        }
        if matches!(
            self.current().and_then(|p| p.entries.get(index)),
            Some(Entry::Choice(_))
        ) {
            self.turn(1);
        } else {
            self.activate();
        }
        true
    }

    /// Flips the toggle at the cursor, runs the action there, or opens the
    /// submenu there.
    pub fn activate(&mut self) {
        let Some(entry) = self
            .current()
            .and_then(|p| p.entries.get(self.cursor))
            .copied()
        else {
            return;
        };
        match entry {
            Entry::Toggle(name) => {
                let value = self.toggles.entry(name).or_insert(false);
                *value = !*value;
                self.dirty = true;
                tracing::info!(feature = name, on = *value, "menu toggle");
            }
            Entry::Action(name) => {
                match name {
                    "menu.close" => {
                        self.open = false;
                        return;
                    }
                    "menu.discord" => {
                        let line = Self::open_url("https://discord.gg/dqtpCdsC9z");
                        tracing::info!(result = %line, "discord invite");
                    }
                    "menu.profile.save" => {
                        let line = self.save_profile();
                        self.set_readout("menu.profile.status", line);
                    }
                    "menu.profile.load" => {
                        let line = self.load_profile();
                        self.set_readout("menu.profile.status", line);
                    }
                    "menu.profile.export" => {
                        let line = self.export_profile();
                        self.set_readout("menu.profile.status", line);
                    }
                    "menu.profile.import" => {
                        let line = self.import_profile();
                        self.set_readout("menu.profile.status", line);
                    }
                    "menu.profile.open" => {
                        let line = self.open_profiles_folder();
                        self.set_readout("menu.profile.status", line);
                    }
                    "menu.config.export" => {
                        let line = self.export_config();
                        self.set_readout("menu.config.status", line);
                    }
                    "menu.config.import" => {
                        let line = self.import_config();
                        self.set_readout("menu.config.status", line);
                    }
                    "menu.config.open" => {
                        let line = self.open_config_folder();
                        self.set_readout("menu.config.status", line);
                    }
                    "menu.config.refresh" => {
                        let count = self.refresh_config_files();
                        let line = if count == 0 {
                            format!(
                                "no .cfg files in {} or {}",
                                Self::config_dir().display(),
                                Self::imports_dir().display()
                            )
                        } else {
                            format!("found {count} config(s); Left/Right chooses")
                        };
                        self.set_readout("menu.config.status", line);
                    }
                    "menu.config.reset" => {
                        self.reset_theme();
                        self.set_readout(
                            "menu.config.status",
                            "all panel settings reset to defaults",
                        );
                    }
                    "menu.banner.import" => {
                        let line = match self.selected_file("menu.banner.file") {
                            Some(path) => crate::banner::import_path(&path),
                            None => crate::banner::import_newest(),
                        };
                        let line = match line {
                            Ok(line) => line,
                            Err(error) => format!("banner import: {error}"),
                        };
                        self.set_readout("menu.banner.status", line);
                    }
                    "menu.banner.export" => {
                        let line = match crate::banner::export_all() {
                            Ok(line) => line,
                            Err(error) => format!("banner export: {error}"),
                        };
                        self.set_readout("menu.banner.status", line);
                    }
                    "menu.banner.open" => {
                        let line = self.open_banner_folder();
                        self.set_readout("menu.banner.status", line);
                    }
                    "menu.banner.refresh" => {
                        let count = self.refresh_banner_files();
                        let line = if count == 0 {
                            format!(
                                "no images in {} (PNG/JPG/GIF/BMP/TIFF/WebP)",
                                crate::banner::dir().display()
                            )
                        } else {
                            format!("found {count} banner(s); Left/Right chooses")
                        };
                        self.set_readout("menu.banner.status", line);
                    }
                    "menu.banner.reset" => {
                        let line = match crate::banner::reset() {
                            Ok(line) => line,
                            Err(error) => format!("banner reset: {error}"),
                        };
                        self.set_readout("menu.banner.status", line);
                    }
                    "menu.theme.reset" => {
                        self.reset_theme();
                        self.set_readout("menu.profile.status", "theme reset to sunset");
                        self.set_readout("menu.config.status", "theme reset to sunset");
                    }
                    _ => {}
                }
                self.actions.insert(name, true);
                tracing::info!(action = name, "menu action");
            }
            Entry::Submenu(_) => self.enter(),
            _ => {}
        }
    }

    /// The local X-Force-style pack. Everything lives outside the build, so a
    /// new exe opens with the same settings and folders.
    pub fn root_dir() -> std::path::PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        base.join("VIctory")
    }

    pub fn config_dir() -> std::path::PathBuf {
        Self::root_dir().join("config")
    }

    pub fn profiles_dir() -> std::path::PathBuf {
        Self::config_dir().join("profiles")
    }

    pub fn imports_dir() -> std::path::PathBuf {
        Self::config_dir().join("imports")
    }

    pub fn exports_dir() -> std::path::PathBuf {
        Self::config_dir().join("exports")
    }

    fn settings_path() -> std::path::PathBuf {
        Self::config_dir().join("menu.cfg")
    }

    fn legacy_settings_path() -> std::path::PathBuf {
        Self::root_dir().join("menu.cfg")
    }

    fn legacy_profile_path(&self) -> std::path::PathBuf {
        let slot = self.choice("menu.profile").unwrap_or("1");
        Self::root_dir()
            .join("profiles")
            .join(format!("slot{slot}.cfg"))
    }

    /// The profile files: one plain-text copy of the settings per slot, kept
    /// beside `menu.cfg` so they survive a new build. Editing one by hand is
    /// the same as changing the row in the panel.
    fn profile_path(&self) -> std::path::PathBuf {
        let slot = self.choice("menu.profile").unwrap_or("1");
        Self::profiles_dir().join(format!("slot{slot}.cfg"))
    }

    fn ensure_config_dirs() {
        let dirs = [
            Self::config_dir(),
            Self::profiles_dir(),
            Self::imports_dir(),
            Self::exports_dir(),
            crate::banner::dir(),
        ];
        for dir in dirs {
            let _ = std::fs::create_dir_all(dir);
        }
    }

    /// Every `.cfg` a person put in the config folder or its imports folder.
    /// `menu.cfg` and `export.cfg` are this build's own files, so they stay out.
    fn config_files() -> Vec<std::path::PathBuf> {
        let mut files = Vec::new();
        for dir in [Self::config_dir(), Self::imports_dir()] {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let is_cfg = path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("cfg"));
                if !is_cfg
                    || path == Self::settings_path()
                    || path == Self::config_dir().join("export.cfg")
                {
                    continue;
                }
                files.push(path);
            }
        }
        files.sort_by(|a, b| {
            let modified = |path: &std::path::Path| path.metadata().and_then(|m| m.modified()).ok();
            modified(b)
                .cmp(&modified(a))
                .then_with(|| a.file_name().cmp(&b.file_name()))
        });
        files.dedup();
        files
    }

    /// The name a folder picker shows: relative to the config folder when it is
    /// inside it, so `imports\\foo.cfg` is clear beside `foo.cfg`.
    fn file_label(path: &std::path::Path, root: &std::path::Path) -> String {
        path.strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    fn refresh_config_files(&mut self) -> usize {
        Self::ensure_config_dirs();
        let files = Self::config_files();
        let count = files.len();
        let files = files
            .into_iter()
            .map(|path| {
                let label = Self::file_label(&path, &Self::config_dir());
                (label, path)
            })
            .collect();
        self.set_file_options("menu.config.file", files);
        count
    }

    fn refresh_banner_files(&mut self) -> usize {
        let files = crate::banner::images();
        let count = files.len();
        let files = files
            .into_iter()
            .map(|path| {
                let label = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("image")
                    .to_owned();
                (label, path)
            })
            .collect();
        self.set_file_options("menu.banner.file", files);
        count
    }

    fn stamp() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn open_url(url: &str) -> String {
        #[cfg(windows)]
        {
            match std::process::Command::new("explorer.exe").arg(url).spawn() {
                Ok(_) => format!("opened {url}"),
                Err(e) => format!("open failed: {e}"),
            }
        }
        #[cfg(not(windows))]
        {
            format!("url: {url}")
        }
    }

    fn open_folder(path: &std::path::Path) -> String {
        let _ = std::fs::create_dir_all(path);
        #[cfg(windows)]
        {
            match std::process::Command::new("explorer.exe").arg(path).spawn() {
                Ok(_) => format!("opened {}", path.display()),
                Err(e) => format!("open failed: {e}"),
            }
        }
        #[cfg(not(windows))]
        {
            format!("folder: {}", path.display())
        }
    }

    fn newest_cfg(dir: &std::path::Path, prefix: Option<&str>) -> Option<std::path::PathBuf> {
        std::fs::read_dir(dir)
            .ok()?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("cfg"))
                    && prefix.is_none_or(|prefix| {
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.starts_with(prefix))
                    })
            })
            .max_by_key(|path| path.metadata().and_then(|m| m.modified()).ok())
    }

    fn save_profile(&mut self) -> String {
        Self::ensure_config_dirs();
        let path = self.profile_path();
        let text = self.settings_text();
        match std::fs::write(&path, text) {
            Ok(()) => format!("saved {}", path.display()),
            Err(e) => format!("save failed: {e}"),
        }
    }

    fn load_profile(&mut self) -> String {
        Self::ensure_config_dirs();
        let path = self.profile_path();
        let path = if path.is_file() {
            path
        } else {
            self.legacy_profile_path()
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let report = self.apply_settings(&text);
                self.dirty = true;
                // An old profile is imported as-is, then written back in the
                // current format so the next save has the new schema.
                self.autosave();
                format!(
                    "loaded {} ({} keys, {} skipped{})",
                    path.display(),
                    report.applied,
                    report.skipped,
                    report
                        .version
                        .as_deref()
                        .map(|v| format!(", v{v}"))
                        .unwrap_or_default()
                )
            }
            Err(e) => format!("no profile at {} ({e})", path.display()),
        }
    }

    fn export_profile(&mut self) -> String {
        Self::ensure_config_dirs();
        let slot = self.choice("menu.profile").unwrap_or("1");
        let source = self.profile_path();
        let text = std::fs::read_to_string(&source).unwrap_or_else(|_| self.settings_text());
        let plain = Self::profiles_dir().join("export.cfg");
        let archive = Self::exports_dir().join(format!(
            "profile-slot{slot}-{}-{}.cfg",
            VERSION,
            Self::stamp()
        ));
        let mut errors = Vec::new();
        for path in [&plain, &archive] {
            if let Err(e) = std::fs::write(path, &text) {
                errors.push(format!("{}: {e}", path.display()));
            }
        }
        if errors.is_empty() {
            format!("exported {} and {}", plain.display(), archive.display())
        } else {
            format!("export failed: {}", errors.join("; "))
        }
    }

    fn import_profile(&mut self) -> String {
        Self::ensure_config_dirs();
        let source = [
            Self::profiles_dir().join("import.cfg"),
            Self::imports_dir().join("profile.cfg"),
        ]
        .into_iter()
        .find(|path| path.is_file())
        .or_else(|| Self::newest_cfg(&Self::imports_dir(), Some("profile")));
        let Some(source) = source else {
            return format!(
                "put a profile at {} or {}",
                Self::profiles_dir().join("import.cfg").display(),
                Self::imports_dir().join("profile.cfg").display()
            );
        };
        match std::fs::read_to_string(&source) {
            Ok(text) => {
                if !Self::looks_like_config(&text) {
                    return format!("{} is not a Buns menu profile", source.display());
                }
                let report = self.apply_settings(&text);
                self.dirty = true;
                let saved = self.save_profile();
                self.autosave();
                format!(
                    "imported {} ({} keys, {} skipped); {saved}",
                    source.display(),
                    report.applied,
                    report.skipped
                )
            }
            Err(e) => format!("read {}: {e}", source.display()),
        }
    }

    fn export_config(&mut self) -> String {
        Self::ensure_config_dirs();
        let text = self.settings_text();
        let plain = Self::config_dir().join("export.cfg");
        let archive =
            Self::exports_dir().join(format!("buns-menu-{}-{}.cfg", VERSION, Self::stamp()));
        let mut errors = Vec::new();
        for path in [&plain, &archive] {
            if let Err(e) = std::fs::write(path, &text) {
                errors.push(format!("{}: {e}", path.display()));
            }
        }
        if errors.is_empty() {
            format!("exported {} and {}", plain.display(), archive.display())
        } else {
            format!("export failed: {}", errors.join("; "))
        }
    }

    fn import_config(&mut self) -> String {
        Self::ensure_config_dirs();
        let source = self.selected_file("menu.config.file").or_else(|| {
            [
                Self::config_dir().join("import.cfg"),
                Self::imports_dir().join("import.cfg"),
            ]
            .into_iter()
            .find(|path| path.is_file())
            .or_else(|| Self::newest_cfg(&Self::imports_dir(), None))
        });
        let Some(source) = source else {
            return format!(
                "put a .cfg at {} or {}",
                Self::config_dir().join("import.cfg").display(),
                Self::imports_dir().join("import.cfg").display()
            );
        };
        let text = match std::fs::read_to_string(&source) {
            Ok(text) => text,
            Err(e) => return format!("read {}: {e}", source.display()),
        };
        if !Self::looks_like_config(&text) {
            return format!("{} is not a Buns menu config", source.display());
        }
        // Keep a copy of the current file before applying the import.
        if let Ok(current) = std::fs::read_to_string(Self::settings_path()) {
            let backup = Self::exports_dir().join(format!("pre-import-{}.cfg", Self::stamp()));
            let _ = std::fs::write(backup, current);
        }
        let report = self.apply_settings(&text);
        self.dirty = true;
        // This is the upgrade step: the imported old file is applied first,
        // then the current build writes its own complete config back out.
        self.autosave();
        format!(
            "imported {} ({} keys, {} skipped{}) -> upgraded to v{}",
            source.display(),
            report.applied,
            report.skipped,
            report
                .version
                .as_deref()
                .map(|v| format!(", from v{v}"))
                .unwrap_or_default(),
            VERSION
        )
    }

    fn open_config_folder(&self) -> String {
        Self::open_folder(&Self::config_dir())
    }

    fn open_profiles_folder(&self) -> String {
        Self::open_folder(&Self::profiles_dir())
    }

    fn open_banner_folder(&self) -> String {
        Self::open_folder(&crate::banner::dir())
    }

    /// A header from this project, or the headerless `toggle`/`choice` lines
    /// written by 0.4.8.2 and earlier. This is deliberately permissive for old
    /// files, but refuses an unrelated `.cfg` before it can overwrite settings.
    fn looks_like_config(text: &str) -> bool {
        let mut settings = false;
        for line in text.lines() {
            let line = line.trim();
            if let Some(format) = line.strip_prefix("format=") {
                return format.trim() == CONFIG_FORMAT;
            }
            if line.starts_with("toggle ") || line.starts_with("choice ") {
                settings = true;
            }
        }
        settings
    }

    fn reset_theme(&mut self) {
        for (name, value) in [
            ("menu.theme", "sunset"),
            ("menu.color.sel.a", "orange"),
            ("menu.color.sel.b", "gold"),
            ("menu.color.edge.a", "pink"),
            ("menu.color.edge.b", "orange"),
            ("menu.color.ink", "ink"),
            ("menu.color.text", "white"),
            ("menu.color.strip", "ink"),
            ("menu.color.title", "white"),
            ("menu.color.header", "orange"),
            ("menu.color.selected", "ink"),
            ("menu.color.value", "gold"),
            ("menu.color.readout", "cyan"),
            ("menu.color.note", "white"),
            ("menu.color.footer", "gold"),
            ("menu.font", "bahnschrift"),
            ("menu.text", "normal"),
            ("menu.width", "normal"),
            ("menu.opacity", "glass"),
            ("menu.pos.x", "free"),
            ("menu.pos.y", "free"),
            ("menu.header", "normal"),
            ("menu.spacing", "normal"),
            ("menu.banner.tint", "none"),
            ("menu.border.width", "normal"),
            ("menu.border.speed", "normal"),
            ("menu.particles.amount", "normal"),
            ("menu.particles.speed", "normal"),
        ] {
            self.set_choice(name, value);
        }
        for (name, on) in [
            ("menu.banner", true),
            ("menu.border", true),
            ("menu.particles", true),
            ("menu.hints", true),
            ("menu.footer", true),
        ] {
            self.set_toggle(name, on);
        }
        self.dirty = true;
    }

    /// Every toggle and choice as text, one per line. The header lets a later
    /// build recognise the file and upgrade it after an import.
    pub fn settings_text(&self) -> String {
        let mut out = String::from("# Buns Menu settings\n");
        out.push_str(&format!(
            "format={CONFIG_FORMAT}\nversion={VERSION}\nschema=1\n"
        ));
        for (name, value) in &self.toggles {
            out.push_str(&format!("toggle {name}={}\n", u8::from(*value)));
        }
        for (name, (options, index)) in &self.choices {
            if let Some(label) = options.get(*index) {
                out.push_str(&format!("choice {name}={label}\n"));
            }
        }
        out
    }

    /// Applies text written by `settings_text` or dropped into the import
    /// folder. Names this build does not know are skipped, so a file from an
    /// older or newer version does no harm. The caller gets the version it
    /// came from and counts for the status line.
    pub fn apply_settings(&mut self, text: &str) -> ApplyReport {
        let mut report = ApplyReport::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                match key.trim() {
                    "version" => {
                        report.version = Some(value.trim().to_owned());
                        continue;
                    }
                    "format" | "schema" => continue,
                    _ => {}
                }
            }
            let Some((kind, rest)) = line.split_once(' ') else {
                report.skipped += 1;
                continue;
            };
            let Some((name, value)) = rest.split_once('=') else {
                report.skipped += 1;
                continue;
            };
            match kind {
                "toggle" => {
                    if let Some(slot) = self.toggles.get_mut(name) {
                        *slot = value == "1";
                        report.applied += 1;
                    } else {
                        report.skipped += 1;
                    }
                }
                "choice" => {
                    if let Some((options, index)) = self.choices.get_mut(name) {
                        if let Some(at) = options.iter().position(|option| *option == value) {
                            *index = at;
                            report.applied += 1;
                        } else {
                            report.skipped += 1;
                        }
                    } else {
                        report.skipped += 1;
                    }
                }
                _ => report.skipped += 1,
            }
        }
        report
    }

    /// Reads the saved settings, if there are any.
    fn load(&mut self) {
        Self::ensure_config_dirs();
        if let Ok(text) = std::fs::read_to_string(Self::settings_path()) {
            let report = self.apply_settings(&text);
            if report.applied + report.skipped > 0 {
                self.set_readout(
                    "menu.config.status",
                    format!(
                        "loaded v{}{}",
                        report.version.as_deref().unwrap_or(VERSION),
                        if report.skipped > 0 {
                            format!(", {} newer keys skipped", report.skipped)
                        } else {
                            String::new()
                        }
                    ),
                );
            }
            return;
        }
        // 0.4.8.2 and earlier wrote menu.cfg beside the profiles. Import it
        // once, then save the current format in the config folder.
        if let Ok(text) = std::fs::read_to_string(Self::legacy_settings_path()) {
            let report = self.apply_settings(&text);
            self.dirty = true;
            self.autosave();
            self.set_readout(
                "menu.config.status",
                format!(
                    "migrated old menu.cfg ({} keys) to v{}",
                    report.applied, VERSION
                ),
            );
        }
    }

    /// Writes the settings if anything changed since the last write.
    ///
    /// `dirty` is cleared only after a successful write. If the disk is busy
    /// or the folder is briefly unavailable, the next call tries again instead
    /// of losing the change until the player makes another edit.
    pub fn autosave(&mut self) {
        if !self.dirty {
            return;
        }
        let path = Self::settings_path();
        Self::ensure_config_dirs();
        let text = self.settings_text();
        match std::fs::write(&path, text) {
            Ok(()) => {
                self.dirty = false;
                tracing::debug!(path = %path.display(), "menu settings saved");
            }
            Err(e) => {
                tracing::warn!(error = %e, path = %path.display(), "menu settings not saved; will retry")
            }
        }
    }

    /// Takes a pending action, so it runs exactly once.
    pub fn take_action(&mut self, name: &str) -> bool {
        self.actions.remove_entry(name).is_some_and(|(_, ran)| ran)
    }

    /// Moves the choice at the cursor, wrapping; does nothing elsewhere.
    pub fn turn(&mut self, step: isize) {
        let Some(Entry::Choice(name)) = self
            .current()
            .and_then(|p| p.entries.get(self.cursor))
            .copied()
        else {
            return;
        };
        if let Some((options, index)) = self.choices.get_mut(name) {
            let count = options.len();
            if count > 0 {
                *index = (*index as isize + step).rem_euclid(count as isize) as usize;
                self.dirty = true;
                tracing::info!(feature = name, option = options[*index], "menu choice");
            }
            return;
        }
        if let Some(choice) = self.file_choices.get_mut(name) {
            let count = choice.labels.len();
            if count > 0 {
                choice.index = (choice.index as isize + step).rem_euclid(count as isize) as usize;
                let label = choice.labels[choice.index].clone();
                tracing::info!(feature = name, option = label, "menu file picker");
            }
        }
    }

    /// Whether the toggle `name` is on (off until something turns it on).
    pub fn toggle(&self, name: &str) -> bool {
        self.toggles.get(name).copied().unwrap_or(false)
    }

    /// Sets a toggle from code.
    ///
    /// A real change marks the settings dirty so the next `autosave` writes it;
    /// setting the value it already has does not need a disk write.
    pub fn set_toggle(&mut self, name: &'static str, value: bool) {
        if self.toggles.insert(name, value) != Some(value) {
            self.dirty = true;
        }
    }

    /// The selected option of a choice, or its first one.
    pub fn choice(&self, name: &str) -> Option<&'static str> {
        let (options, index) = self.choices.get(name)?;
        options.get(*index).copied()
    }

    /// A readout's current text, or empty.
    pub fn readout(&self, name: &str) -> &str {
        self.readouts.get(name).map(String::as_str).unwrap_or("")
    }

    /// Sets a readout from code; `""` clears it.
    pub fn set_readout(&mut self, name: &'static str, value: impl Into<String>) {
        self.readouts.insert(name, value.into());
    }

    /// Takes one key, returning whether the menu used it. F8 always toggles the
    /// panel; while it is open, the arrows and Enter are consumed.
    pub fn key(&mut self, key: Key) -> bool {
        if key == Key::F7 {
            let on = !self.toggle("overlay.fps");
            self.set_toggle("overlay.fps", on);
            self.dirty = true;
            tracing::info!(feature = "overlay.fps", on, "key");
            return true;
        }
        if key == Key::F8 {
            self.open = !self.open;
            return true;
        }
        if !self.open {
            return false;
        }
        match key {
            // Handled by the overlay, not the panel: they act on the player
            // whether the panel is open or not.
            Key::F5 | Key::F6 => {}
            Key::Up => self.move_cursor(-1),
            Key::Down => self.move_cursor(1),
            Key::Left => {
                if self.on_choice() {
                    self.turn(-1);
                } else {
                    self.back();
                }
            }
            Key::Right => {
                if self.on_choice() {
                    self.turn(1);
                } else {
                    self.enter();
                }
            }
            Key::Enter => self.activate(),
            Key::Esc | Key::Delete => {
                if self.depth() > 1 {
                    self.back();
                } else {
                    self.open = false;
                }
            }
            Key::F7 | Key::F8 => unreachable!("handled above"),
            // The scans are the overlay's; they never reach the menu.
            Key::F9 | Key::F10 => return false,
        }
        true
    }

    /// Whether the cursor is on a choice.
    fn on_choice(&self) -> bool {
        matches!(
            self.current().and_then(|p| p.entries.get(self.cursor)),
            Some(Entry::Choice(_))
        )
    }

    /// The panel, line by line, as the renderer draws it.
    ///
    /// The shape follows X-Force: a breadcrumb strip with the count, the list of
    /// rows with the chevron or the value against the right edge, a footer with
    /// the build and the frame rate, and one line about the item under the
    /// cursor.
    pub fn lines(&self) -> Vec<Line> {
        let total = self.current().map_or(0, |p| p.entries.len());
        self.lines_window(0, total)
    }

    /// The first entry and how many entries to draw, keeping the cursor in a
    /// window of at most `max_entries` rows. The window only moves when the
    /// cursor leaves it, so walking down a long page advances one row at a
    /// time and walking back up does not re-centre the list.
    fn window(&mut self, max_entries: usize) -> (usize, usize) {
        let total = self.current().map_or(0, |p| p.entries.len());
        if total == 0 {
            self.scroll = 0;
            return (0, 0);
        }
        let max = max_entries.max(1).min(total);
        if self.cursor < self.scroll {
            self.scroll = self.cursor;
        } else if self.cursor >= self.scroll.saturating_add(max) {
            self.scroll = self.cursor + 1 - max;
        }
        self.scroll = self.scroll.min(total - max);
        (self.scroll, max)
    }

    /// The panel lines for one window of the current page: the breadcrumb, the
    /// visible entries, the footer, and the hint for the item under the cursor.
    fn lines_window(&self, first: usize, count: usize) -> Vec<Line> {
        let mut out = Vec::new();
        let page = self.current();
        let total = page.map_or(0, |p| p.entries.len());
        let count_text = if total == 0 {
            "0/0".to_owned()
        } else {
            format!("{}/{}", (self.cursor + 1).min(total), total)
        };
        out.push(Line::both(self.path(), count_text, Kind::Header));
        if let Some(page) = page {
            for (i, entry) in page.entries.iter().enumerate().skip(first).take(count) {
                let selected = i == self.cursor;
                let kind = if selected { Kind::Selected } else { Kind::Item };
                let line = match entry {
                    Entry::Toggle(name) => Line::both(
                        label(entry),
                        if self.toggle(name) { "ON" } else { "OFF" },
                        kind,
                    ),
                    Entry::Choice(name) => {
                        let option = self
                            .choices
                            .get(name)
                            .and_then(|(options, index)| options.get(*index).copied())
                            .or_else(|| {
                                self.file_choices.get(name).and_then(|choice| {
                                    choice.labels.get(choice.index).map(String::as_str)
                                })
                            })
                            .unwrap_or("?");
                        Line::both(label(entry), format!("< {} >", fit(option, 28)), kind)
                    }
                    Entry::Readout(name) => {
                        Line::both(label(entry), fit(self.readout(name), 24), Kind::Readout)
                    }
                    Entry::Note(text) => Line::left(*text, Kind::Note),
                    Entry::Action(_) | Entry::Submenu(_) => Line::both(label(entry), ">", kind),
                };
                out.push(line);
            }
        }
        if self.toggles.get("menu.footer").copied().unwrap_or(true) {
            let fps = fit(self.readout("fps"), 18);
            out.push(Line::both(format!("v{VERSION}"), fps, Kind::Footer));
        }
        let hint = page
            .and_then(|p| p.entries.get(self.cursor))
            .map_or("", hint);
        if self.toggles.get("menu.hints").copied().unwrap_or(true) {
            out.push(Line::left(hint, Kind::Note));
        }
        out
    }
}

impl Default for Menu {
    fn default() -> Self {
        Menu::new()
    }
}

/// A feature's name as a person reads it.
fn label(entry: &Entry) -> String {
    let Some(name) = entry.name() else {
        return String::new();
    };
    match name {
        // A submenu is shown as its own page name, which is already a title.
        _ if matches!(entry, Entry::Submenu(_)) => name.to_owned(),
        _ if name.starts_with("vehicle.class.") => "Model".to_owned(),
        _ if name.starts_with("vehicle.summon.") => "Summon selected".to_owned(),
        "test.all" => "TEST ALL FEATURES (F2)".to_owned(),
        "vehicle.spawn" => "Spawn selected".to_owned(),
        "vehicle.spawn.enter" => "Spawn into driver seat".to_owned(),
        "vehicle.spawn.copy" => "Spawn copy of nearest".to_owned(),
        "vehicle.nearest" => "Nearest vehicle".to_owned(),
        "vehicle.status" => "Result".to_owned(),
        "vehicle.picked" => "Selected".to_owned(),
        "vehicle.bring" => "Bring nearest".to_owned(),
        "vehicle.repair" => "Repair & wash".to_owned(),
        "vehicle.enter" => "Enter nearest".to_owned(),
        "vehicle.refresh" => "Refresh nearest".to_owned(),
        "spawner.status" => "Result".to_owned(),
        "spawner.clone_player" => "Clone player ped".to_owned(),
        "spawner.copy_ped" => "Spawn copy of nearest ped".to_owned(),
        "spawner.copy_vehicle" => "Spawn copy of nearest car".to_owned(),
        "spawner.copy_object" => "Spawn prop (nearest model)".to_owned(),
        "spawner.prop_choice" => "Prop to spawn".to_owned(),
        "spawner.spawn_prop" => "Spawn chosen prop".to_owned(),
        "spawner.list_props" => "List nearby prop models".to_owned(),
        "spawner.delete_props" => "Delete spawned props".to_owned(),
        "wardrobe.status" => "Result".to_owned(),
        "wardrobe.outfit" => "Outfit".to_owned(),
        "wardrobe.worn" => "Worn items".to_owned(),
        "wardrobe.strip" => "Naked / strip clothes".to_owned(),
        "wardrobe.outfit.next" => "Next outfit".to_owned(),
        "wardrobe.outfit.prev" => "Previous outfit".to_owned(),
        "wardrobe.outfit.reset" => "Reset default outfit".to_owned(),
        "wardrobe.item.remove" => "Remove next clothing item".to_owned(),
        "wardrobe.props.drop" => "Drop hats & props".to_owned(),
        "wardrobe.clean" => "Clean blood & dirt".to_owned(),
        "wardrobe.scan" => "Scan wardrobe".to_owned(),
        "wardrobe.character" => "Character".to_owned(),
        "wardrobe.model.swap" => "Become selected character".to_owned(),
        "wardrobe.model.nearest" => "Become nearest ped".to_owned(),
        "wardrobe.model.restore" => "Restore original model".to_owned(),
        "wardrobe.ped.spawn" => "Spawn selected character".to_owned(),
        "weather.status" => "Result".to_owned(),
        "weather.type" => "Weather".to_owned(),
        "weather.set" => "Set weather".to_owned(),
        "weather.random" => "Random weather".to_owned(),
        "weather.clear" => "Clear weather override".to_owned(),
        "weather.freeze" => "Freeze weather".to_owned(),
        "weather.time" => "Time of day".to_owned(),
        "weather.time.set" => "Set time".to_owned(),
        "weather.time.hold" => "Hold clock".to_owned(),
        "weather.time.status" => "Clock".to_owned(),
        "money.status" => "Result".to_owned(),
        "money.amount" => "Amount".to_owned(),
        "money.add" => "Add cash".to_owned(),
        "money.take" => "Take cash".to_owned(),
        "money.set" => "Set exact cash".to_owned(),
        "money.undo" => "Undo last change".to_owned(),
        "hydra.preset.status" => "Preset".to_owned(),
        "hydra.preset.low" => "Low-end PC preset".to_owned(),
        "hydra.preset.mid" => "Mid-tier PC preset".to_owned(),
        "hydra.preset.high" => "High-end PC preset".to_owned(),
        "weapons.status" => "Result".to_owned(),
        "weapons.collection" => "Loadout".to_owned(),
        "weapons.give.collection" => "Give selected loadout".to_owned(),
        "weapons.give.full" => "Give full loadout".to_owned(),
        "weapons.give.items" => "Give all (item route)".to_owned(),
        "weapons.infinite.clip" => "Infinite clip".to_owned(),
        "weapons.refill" => "Refill current weapon".to_owned(),
        "weapons.fillclip" => "Fill current clip".to_owned(),
        "weapons.removeammo" => "Remove all ammo".to_owned(),
        "render.stats" => "Frame stats".to_owned(),
        "render.scale" => "Menu scale".to_owned(),
        "frame" => "Output".to_owned(),
        "overlay.fps" => "FPS overlay".to_owned(),
        "overlay.corner" => "Corner".to_owned(),
        "overlay.size" => "Size".to_owned(),
        "overlay.toast.scale" => "Notification size".to_owned(),
        "overlay.toast.seconds" => "Notification time".to_owned(),
        "overlay.frame" => "Frame time".to_owned(),
        "menu.banner" => "Banner".to_owned(),
        "menu.border" => "Border".to_owned(),
        "menu.particles" => "Particles".to_owned(),
        "menu.theme" => "Theme".to_owned(),
        "menu.opacity" => "Opacity".to_owned(),
        "menu.color.sel.a" => "Highlight A".to_owned(),
        "menu.color.sel.b" => "Highlight B".to_owned(),
        "menu.color.edge.a" => "Border A".to_owned(),
        "menu.color.edge.b" => "Border B".to_owned(),
        "menu.color.ink" => "Background".to_owned(),
        "menu.color.text" => "Text".to_owned(),
        "menu.font" => "Font".to_owned(),
        "menu.text" => "Text size".to_owned(),
        "menu.width" => "Menu width".to_owned(),
        "menu.profile" => "Profile slot".to_owned(),
        "menu.profile.save" => "Save profile".to_owned(),
        "menu.profile.load" => "Load profile".to_owned(),
        "menu.profile.export" => "Export profile".to_owned(),
        "menu.profile.import" => "Import profile".to_owned(),
        "menu.profile.open" => "Open profiles folder".to_owned(),
        "menu.profile.status" => "Profile".to_owned(),
        "menu.config.file" => "Config file".to_owned(),
        "menu.config.export" => "Export config".to_owned(),
        "menu.config.import" => "Import selected config".to_owned(),
        "menu.config.refresh" => "Refresh config folder".to_owned(),
        "menu.config.open" => "Open config folder".to_owned(),
        "menu.config.reset" => "Reset all settings".to_owned(),
        "menu.config.status" => "Config".to_owned(),
        "menu.banner.file" => "Banner image".to_owned(),
        "menu.banner.import" => "Import selected image".to_owned(),
        "menu.banner.refresh" => "Refresh banner folder".to_owned(),
        "menu.banner.export" => "Export banner".to_owned(),
        "menu.banner.open" => "Open banner folder".to_owned(),
        "menu.banner.reset" => "Reset banner".to_owned(),
        "menu.banner.status" => "Banner".to_owned(),
        "menu.theme.reset" => "Reset theme".to_owned(),
        "menu.pos.x" => "Position X".to_owned(),
        "menu.pos.y" => "Position Y".to_owned(),
        "menu.header" => "Header height".to_owned(),
        "menu.spacing" => "Row spacing".to_owned(),
        "menu.banner.tint" => "Banner tint".to_owned(),
        "menu.border.width" => "Border width".to_owned(),
        "menu.border.speed" => "Border speed".to_owned(),
        "menu.particles.amount" => "Particles".to_owned(),
        "menu.particles.speed" => "Particle speed".to_owned(),
        "menu.hints" => "Hints".to_owned(),
        "menu.footer" => "Footer".to_owned(),
        "menu.color.title" => "Bright title".to_owned(),
        "menu.color.header" => "Breadcrumb".to_owned(),
        "menu.color.strip" => "Header strip".to_owned(),
        "menu.color.selected" => "Selected text".to_owned(),
        "menu.color.value" => "Values".to_owned(),
        "menu.color.readout" => "Readouts".to_owned(),
        "menu.color.note" => "Hints".to_owned(),
        "menu.color.footer" => "Footer text".to_owned(),
        "menu.close" => "Close panel".to_owned(),
        "menu.discord" => "Discord".to_owned(),
        "box.reset" => "Reset position".to_owned(),
        "aim" => "Model table".to_owned(),
        "aim.swap.hash" => "Player id -> monalisa".to_owned(),
        "aim.restore.hash" => "Restore player id".to_owned(),
        "aim.swap.mona" => "Player model -> monalisa".to_owned(),
        "aim.swap.restore" => "Restore player model".to_owned(),
        "scan.step" => "Take a scan step".to_owned(),
        "player.spot" => "Spot".to_owned(),
        "player.mark" => "Mark spot".to_owned(),
        "player.teleport" => "Teleport to spot".to_owned(),
        "player.lift" => "Lift 5 m".to_owned(),
        "player.hold" => "Hold position".to_owned(),
        "player.fly" => "Fly (hover)".to_owned(),
        "player.noclip" => "No-clip".to_owned(),
        "player.noclip.speed" => "No-clip speed".to_owned(),
        "player.fly.up" => "Fly: up 2 m".to_owned(),
        "player.fly.down" => "Fly: down 2 m".to_owned(),
        "player.health" => "Health".to_owned(),
        "player.health.scan" => "Health scan".to_owned(),
        "player.god" => "God mode".to_owned(),
        "fps" => "Frame rate".to_owned(),
        "frame" => "Frame time".to_owned(),
        "player" => "Position".to_owned(),
        "player.address" => "Address".to_owned(),
        "player.next" => "Next candidate".to_owned(),
        "player.probe" => "Test all candidates".to_owned(),
        "player.check" => "Teleport check".to_owned(),
        "player.holdup" => "Hold 20 m up (test)".to_owned(),
        "player.pin" => "Pin all copies 20 m up".to_owned(),
        "scan" => "Status".to_owned(),
        "hooks" => "Installed".to_owned(),
        "build" => "Build".to_owned(),
        "uptime" => "Uptime".to_owned(),
        "extras.status" => "Result".to_owned(),
        "self.first_person" => "First Person".to_owned(),
        "extras.heal" => "Heal".to_owned(),
        "extras.autoheal" => "Keep health full".to_owned(),
        "extras.wanted.clear" => "Clear wanted level".to_owned(),
        "extras.wanted.never" => "Never wanted".to_owned(),
        "extras.invisible" => "Invisible".to_owned(),
        "extras.moverate" => "Fast-run speed".to_owned(),
        "extras.fastrun" => "Fast run".to_owned(),
        "extras.vehicle.status" => "Result".to_owned(),
        "extras.vehicle.boost" => "Boost".to_owned(),
        "extras.vehicle.flip" => "Flip upright".to_owned(),
        "extras.vehicle.invincible" => "Invincible vehicle".to_owned(),
        "extras.vehicle.tyres" => "Bulletproof tyres".to_owned(),
        "extras.vehicle.rainbow" => "Rainbow paint".to_owned(),
        "extras.vehicle.doors" => "Close all doors".to_owned(),
        "extras.vehicle.windows" => "Remove windows".to_owned(),
        "extras.world.status" => "Result".to_owned(),
        "extras.timescale" => "Slow motion".to_owned(),
        "extras.timescale.apply" => "Set game speed".to_owned(),
        "extras.timescale.hold" => "Hold game speed".to_owned(),
        "extras.radius" => "Radius".to_owned(),
        "extras.area.clear" => "Clear area".to_owned(),
        "extras.explode.ahead" => "Explosion ahead".to_owned(),
        "extras.chaos.status" => "Result".to_owned(),
        "extras.chaos.heal" => "Full heal".to_owned(),
        "extras.chaos.god" => "God mode (30 s)".to_owned(),
        "extras.chaos.invisible" => "Invisible (20 s)".to_owned(),
        "extras.chaos.sprint" => "Super sprint (30 s)".to_owned(),
        "extras.chaos.strike" => "Air strike".to_owned(),
        "extras.chaos.sweep" => "Clean sweep".to_owned(),
        "extras.chaos.wanted" => "Cops forgive you".to_owned(),
        "extras.chaos.weather" => "Random weather".to_owned(),
        "extras.chaos.teleport" => "Teleport to waypoint".to_owned(),
        _ => {
            let mut out = String::new();
            for (i, word) in name.split(['.', '-', '_']).enumerate() {
                if word.is_empty() {
                    continue;
                }
                if i > 0 {
                    out.push(' ');
                }
                let mut chars = word.chars();
                if let Some(first) = chars.next() {
                    out.extend(first.to_uppercase());
                    out.push_str(chars.as_str());
                }
            }
            out
        }
    }
}

/// One line about what the entry under the cursor does.
fn hint(entry: &Entry) -> &'static str {
    match entry {
        Entry::Submenu("Self") => "The player, and where the title keeps them",
        Entry::Submenu("Vehicles") => "Spawn vehicles, summon, repair and enter",
        Entry::Submenu("Spawners") => "Clone player, spawn nearby peds, cars and props",
        Entry::Submenu("Wardrobe") => {
            "Outfits, naked/strip clothes toggle, model changer & ped spawner"
        }
        Entry::Submenu("Weather") => "Weather type, time of day and the held clock",
        Entry::Submenu("Money") => "Cash on the player ped, with a read-back",
        Entry::Submenu("Weapons") => "Loadouts, ammunition and infinite clip",
        Entry::Readout("weapons.status") => "What the last weapon action did",
        Entry::Choice("weapons.collection") => "Loadout the game hands over; left/right changes it",
        Entry::Action("weapons.give.collection") => {
            "Gives the selected loadout (replaces carried weapons)"
        }
        Entry::Action("weapons.give.full") => "Gives the largest loadout the scripts register",
        Entry::Action("weapons.give.items") => {
            "Hands every weapon over through the game's item native — the route that grants reliably"
        }
        Entry::Toggle("weapons.infinite.clip") => "Holds infinite ammunition in the current clip",
        Entry::Action("weapons.refill") => "Refills ammunition for the weapon in hand",
        Entry::Action("weapons.fillclip") => "Fills the best carried weapon's clip to its maximum",
        Entry::Action("weapons.removeammo") => "Removes all carried ammunition",
        Entry::Readout("wardrobe.status") => "What the last wardrobe or model action did",
        Entry::Readout("wardrobe.outfit") => "Current outfit preset from the live outfit table",
        Entry::Readout("wardrobe.worn") => "Number of removable clothing items currently worn",
        Entry::Toggle("wardrobe.strip") => {
            "Strips all worn clothing items & props; OFF restores outfit"
        }
        Entry::Action("wardrobe.outfit.next") => {
            "Applies the next outfit preset for your current ped"
        }
        Entry::Action("wardrobe.outfit.prev") => {
            "Applies the previous outfit preset for your current ped"
        }
        Entry::Action("wardrobe.outfit.reset") => "Restores your ped's default outfit and clothing",
        Entry::Action("wardrobe.item.remove") => "Removes one worn clothing item at a time",
        Entry::Action("wardrobe.props.drop") => "Knocks off hats, glasses and headwear props",
        Entry::Action("wardrobe.clean") => "Clears blood, dirt and wetness from your ped",
        Entry::Action("wardrobe.scan") => "Scans the live outfit table and worn clothing slots",
        Entry::Choice("wardrobe.character") => {
            "Story character to become or spawn; left/right changes it"
        }
        Entry::Action("wardrobe.model.swap") => {
            "Changes your local player model to the selected character"
        }
        Entry::Action("wardrobe.model.nearest") => {
            "Changes your local player model to the nearest NPC ped"
        }
        Entry::Action("wardrobe.model.restore") => "Restores your original player model",
        Entry::Action("wardrobe.ped.spawn") => {
            "Spawns the selected story character in front of you"
        }
        Entry::Readout("weather.status") => "What the last weather action did",
        Entry::Choice("weather.type") => "Weather type to request; left/right changes it",
        Entry::Action("weather.set") => {
            "Requests the selected weather and reads the resolved hash back"
        }
        Entry::Action("weather.random") => "Lets the title pick the next weather",
        Entry::Action("weather.clear") => "Removes the scripted weather override",
        Entry::Toggle("weather.freeze") => "Holds the current weather in place",
        Entry::Choice("weather.time") => "Hour to set; left/right changes it",
        Entry::Action("weather.time.set") => "Sets the clock and reads the hour/minute back",
        Entry::Toggle("weather.time.hold") => "Re-sets the clock once a second; no PAUSE_CLOCK",
        Entry::Readout("weather.time.status") => "The clock the title reports after the last set",
        Entry::Readout("money.status") => "What the last cash action did",
        Entry::Choice("money.amount") => "Amount added, taken or set; left/right changes it",
        Entry::Action("money.add") => "Adds the chosen amount to the player ped's cash",
        Entry::Action("money.take") => "Takes the chosen amount from the player ped's cash",
        Entry::Action("money.set") => "Sets the player ped's cash to the chosen amount",
        Entry::Action("money.undo") => "Puts the cash back to what it was before the last change",
        Entry::Submenu("Hydra Presets") => {
            "Low/mid/high presets; each saves every Hydra knob and restarts once"
        }
        Entry::Readout("hydra.preset.status") => {
            "The preset saved; restarting applies every value together"
        }
        Entry::Action("hydra.preset.low") => {
            "Fast preset: low LOD/shadows/volumetrics, VRS, 720p, 60 FPS; saves and restarts"
        }
        Entry::Action("hydra.preset.mid") => {
            "Balanced: 1080p, 0.75 render, quality DLSS, 120 FPS; saves and restarts"
        }
        Entry::Action("hydra.preset.high") => {
            "Visuals first: stock LOD/shadows, full ambient, native render, uncapped; saves and restarts"
        }
        Entry::Choice(name) if name.starts_with("vehicle.class.") => {
            "Model to spawn or summon; left and right change it"
        }
        Entry::Action(name) if name.starts_with("vehicle.summon.") => {
            "Finds a loaded copy of that model and brings it to you"
        }
        Entry::Action("vehicle.spawn") => {
            "Spawns the selected model ahead of you via async script VM"
        }
        Entry::Toggle("vehicle.spawn.enter") => {
            "Automatically warp into the driver seat when a car spawns"
        }
        Entry::Action("vehicle.spawn.copy") => {
            "Spawns a fresh copy of the nearest loaded vehicle in front of you"
        }
        Entry::Readout("vehicle.nearest") => "The nearest vehicle, its class and distance",
        Entry::Readout("vehicle.status") => "What the last vehicle action did",
        Entry::Readout("vehicle.picked") => "Selected model and whether its 64-bit key is ready",
        Entry::Readout("spawner.status") => "What the last ped/prop spawn action did",
        Entry::Action("spawner.clone_player") => {
            "Spawns a ped with your player's model in front of you"
        }
        Entry::Action("spawner.copy_ped") => "Spawns a copy of the nearest NPC ped in front of you",
        Entry::Action("spawner.copy_vehicle") => "Spawns a fresh copy of the nearest vehicle",
        Entry::Action("spawner.copy_object") => {
            "Creates a prop of the nearest prop's model in front of you (OBJECT_CREATE_AT)"
        }
        Entry::Choice("spawner.prop_choice") => {
            "Which of the nearby prop models to create (1 = nearest)"
        }
        Entry::Action("spawner.spawn_prop") => {
            "Creates the chosen prop model at the same spot, and proves it in the pool"
        }
        Entry::Action("spawner.list_props") => "Shows the model keys the slots point at",
        Entry::Action("spawner.delete_props") => {
            "Removes the props this menu created and confirms they left the pool"
        }
        Entry::Action("vehicle.bring") => "Brings the nearest vehicle to your feet",
        Entry::Action("vehicle.repair") => "Repairs and cleans the nearest vehicle",
        Entry::Action("vehicle.enter") => "Puts you in the nearest vehicle's driver seat",
        Entry::Action("vehicle.refresh") => "Looks again for the nearest vehicle right now",
        Entry::Submenu("Overlay") => "The FPS box, notifications and the panel's size",
        Entry::Submenu("Settings") => {
            "X-Force-style appearance, layout, colours, text and profiles"
        }
        Entry::Submenu("Appearance") => "Theme, banner art, effects and backdrop opacity",
        Entry::Submenu("Theme") => "The palette; custom unlocks the colour pages",
        Entry::Submenu("Banner Art") => "Pick, import, refresh, export or reset the looping header",
        Entry::Submenu("Effects") => "Border, particles and the hint band",
        Entry::Submenu("Layout") => "Position, size and row spacing",
        Entry::Submenu("Position") => "Free placement and the three snap rows",
        Entry::Submenu("Size") => "Panel width, opacity and header height",
        Entry::Submenu("Rows") => "Row spacing, hints and footer",
        Entry::Submenu("Text") => "Typeface and glyph size",
        Entry::Submenu("Font") => "The GDI face the panel draws with",
        Entry::Submenu("Scale") => "Row height and font size",
        Entry::Submenu("Profiles") => "Ten local slots for the whole look",
        Entry::Submenu("Config") => {
            "Pick, import, export, refresh, open and reset the config folder"
        }
        Entry::Submenu("Colors") => "Selection, border, chrome and text colour pages",
        Entry::Submenu("Selection Colors") => "Highlighted rows and their gradients",
        Entry::Submenu("Border Colors") => "The animated edge palette",
        Entry::Submenu("Chrome Colors") => "Backdrop, strip, title and header band",
        Entry::Submenu("Text Colors") => "Labels, values, readouts, notes and footer",
        Entry::Choice("menu.pos.x") => "Free keeps the dragged box; left, center or right snaps it",
        Entry::Choice("menu.pos.y") => "Free keeps the dragged box; top, middle or bottom snaps it",
        Entry::Choice("menu.header") => "How much of the panel the banner band takes",
        Entry::Choice("menu.spacing") => "Air between two rows",
        Entry::Choice("menu.banner.tint") => "Darkens the banner art behind the panel colours",
        Entry::Choice("menu.border.width") => "Thickness of the animated edge",
        Entry::Choice("menu.border.speed") => "How fast the border gradient travels",
        Entry::Choice("menu.particles.amount") => "How many particles drift over the banner",
        Entry::Choice("menu.particles.speed") => "How fast the particles drift",
        Entry::Toggle("menu.hints") => "The one-line description under the list",
        Entry::Toggle("menu.footer") => "The build and frame-rate line under the list",
        Entry::Choice("menu.theme") => "A whole palette: sunset, vice, mono or custom",
        Entry::Choice("menu.color.sel.a") => "Left end of the selected row's gradient",
        Entry::Choice("menu.color.sel.b") => "Right end of the selected row's gradient",
        Entry::Choice("menu.color.edge.a") => "Start of the animated border",
        Entry::Choice("menu.color.edge.b") => "End of the animated border",
        Entry::Choice("menu.color.ink") => "The panel's backdrop colour",
        Entry::Choice("menu.color.text") => "Menu text colour in the custom theme",
        Entry::Choice("menu.font") => "The GDI typeface the panel draws with",
        Entry::Choice("menu.text") => "Row height and font size",
        Entry::Choice("menu.width") => "How wide the panel is drawn",
        Entry::Choice("menu.profile") => "Which local profile file Save and Load use",
        Entry::Action("menu.profile.save") => "Writes every setting to the chosen slot",
        Entry::Action("menu.profile.load") => "Reads the chosen slot back into the panel",
        Entry::Action("menu.profile.export") => {
            "Copies the chosen slot to profiles\\export.cfg and config\\exports"
        }
        Entry::Action("menu.profile.import") => {
            "Loads profiles\\import.cfg or config\\imports\\profile.cfg"
        }
        Entry::Action("menu.profile.open") => "Opens the local profile folder in Explorer",
        Entry::Action("menu.config.export") => {
            "Writes config\\export.cfg and a timestamped copy in config\\exports"
        }
        Entry::Choice("menu.config.file") => {
            "Left/Right picks one of the .cfg files found in the config folders"
        }
        Entry::Action("menu.config.import") => {
            "Applies the selected config, then writes it back in the current format"
        }
        Entry::Action("menu.config.refresh") => {
            "Rescans config and config\\imports and reloads the Left/Right list"
        }
        Entry::Action("menu.config.open") => "Opens the local config folder in Explorer",
        Entry::Action("menu.config.reset") => "Puts every panel setting back to its default",
        Entry::Choice("menu.banner.file") => {
            "Left/Right picks one of the images found in the banners folder"
        }
        Entry::Action("menu.banner.import") => "Loads the selected image and reloads it live",
        Entry::Action("menu.banner.refresh") => {
            "Rescans the banners folder and reloads the Left/Right list"
        }
        Entry::Action("menu.banner.export") => {
            "Writes PNG, JPG and GIF copies of the current header"
        }
        Entry::Action("menu.banner.open") => "Opens the local banners folder in Explorer",
        Entry::Action("menu.banner.reset") => "Deletes the custom header and uses the baked banner",
        Entry::Action("menu.theme.reset") => "Back to sunset, normal text and width",
        Entry::Readout("menu.profile.status") => "What the last save or load did",
        Entry::Readout("menu.config.status") => "What the last config action did",
        Entry::Readout("menu.banner.status") => "What the last banner action did",
        Entry::Submenu("Visual") => "How the panel itself is drawn",
        Entry::Submenu("Render") => "The frame meter and this panel's scale",
        Entry::Submenu("Mods") => "What the mod layer has taken over",
        Entry::Submenu("Session") => "The numbers for this run",
        Entry::Submenu("Keys") => "What each key does",
        Entry::Submenu("Diagnostics") => "Everything the runtime knows",
        Entry::Submenu("System") => "Build, files and the remembered position",
        Entry::Submenu("Menu") => "The panel's own switches",
        Entry::Submenu("About") => "What this runtime is",
        Entry::Submenu(_) => "Opens another page",
        Entry::Toggle("overlay.fps") => "A small stats box drawn over the frame",
        Entry::Toggle("overlay.frame") => "The frame time under the frame rate",
        Entry::Choice("overlay.corner") => "Which corner the FPS box sits in",
        Entry::Choice("overlay.size") => "How large the FPS box is drawn",
        Entry::Choice("overlay.toast.scale") => "How large a notification is drawn",
        Entry::Choice("overlay.toast.seconds") => "How long a notification stays on screen",
        Entry::Choice("menu.opacity") => "How solid the panel's backdrop is",
        Entry::Toggle("render.stats") => "The full diagnostics panel (also F3)",
        Entry::Choice("render.scale") => "How large this panel is drawn",
        Entry::Readout("frame") => "The size the title presents",
        Entry::Toggle("menu.banner") => "The looping header over the panel",
        Entry::Toggle("menu.border") => "The animated sunset frame",
        Entry::Toggle("menu.particles") => "The drifting specks over the header",
        Entry::Choice("menu.theme") => "The palette the chrome and the highlight use",
        Entry::Action("box.reset") => "Puts the panel back in the top left corner",
        Entry::Readout("aim") => "The archetype table the scan decoded",
        Entry::Action("aim.swap.hash") => "Rewrites the player's table entry to Monalisa's id",
        Entry::Action("aim.restore.hash") => "Puts the player's own id back",
        Entry::Action("aim.swap.mona") => "Points the player's model at Monalisa's; reversible",
        Entry::Action("aim.swap.restore") => "Puts the player's model handle back",
        Entry::Action("scan.step") => "One press of the scan: stand still, then walk",
        Entry::Action("player.mark") => "Remembers where you stand now",
        Entry::Action("player.teleport") => "Puts you back on the marked spot",
        Entry::Action("player.lift") => "Five metres straight up, if you are stuck",
        Entry::Toggle("player.hold") => "Pins you to the marked spot until switched off",
        Entry::Toggle("player.fly") => "Hovers where you are; no falling, no gravity",
        Entry::Toggle("player.noclip") => {
            "Fly through the world with WASD; eases in and out smoothly (F6 on builds that have it)"
        }
        Entry::Choice("player.noclip.speed") => "Metres per second while no-clip is on",
        Entry::Action("player.fly.up") => "Raises the hover two metres",
        Entry::Action("player.fly.down") => "Lowers the hover two metres",
        Entry::Readout("player.spot") => "The spot the last mark remembered",
        Entry::Readout("player.health") => "F10 at full health, then after a hit",
        Entry::Action("player.health.scan") => "One press of the health probe (also F10)",
        Entry::Toggle("player.god") => "Holds the found health at its full value",
        Entry::Action("test.all") => {
            "Queues money, spawn, weapons, weather, wardrobe, emote and heal at once"
        }
        Entry::Action("menu.close") => "Closes this panel",
        Entry::Action("menu.discord") => "Opens the Buns Menu Discord invite in your browser",
        Entry::Readout("fps") => "Frames presented each second",
        Entry::Readout("frame") => "Milliseconds for the last frame",
        Entry::Readout("player") => "Where the title keeps the player, once found",
        Entry::Readout("player.address") => "The address a scan or VICTORY_PLAYER_ADDR gave",
        Entry::Action("player.next") => "Tries the next address the scan narrowed to",
        Entry::Action("player.probe") => "Pushes each 5 m up; the body drags its copies",
        Entry::Readout("player.check") => "Whether the title kept the last move",
        Entry::Action("player.holdup") => "Twenty metres up for two seconds; the proof it took",
        Entry::Action("player.pin") => "Holds every copy 20 m up; safe, writes only",
        Entry::Readout("scan") => "F9: stand still, press, walk, press again",
        Entry::Readout("hooks") => "Functions of the title we have taken over",
        Entry::Readout("build") => "This runtime's own version",
        Entry::Readout("uptime") => "How long this run has lasted",
        Entry::Note(_) => "A note, not an item",
        _ => crate::extras::describe(entry).unwrap_or(""),
    }
}

/// `text` cut to `max` characters with a trailing mark, so a value never runs
/// into the name beside it.
fn fit(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max.saturating_sub(2)).collect();
    out.push_str("..");
    out
}

/// Builds the menu this runtime ships with: the categories on the root page,
/// then a page for each of them.
///
/// Call once, before the title presents its first frame. Calling it again
/// replaces the pages but keeps the switches as they were.
pub fn install_default() {
    crate::banner::install();
    let mut menu = global();
    if !menu.pages.is_empty() {
        return;
    }
    // The root, cut to the pages this build ships: self, wardrobe, vehicles,
    // spawner, money, weather, world and Hydra. Everything else stays out.
    menu.add_page(
        Page::new("Home")
            .with(Entry::Action("test.all"))
            .with(Entry::Submenu("Self"))
            .with(Entry::Submenu("Wardrobe"))
            .with(Entry::Submenu("Weapons"))
            .with(Entry::Submenu("Vehicles"))
            .with(Entry::Submenu("Spawners"))
            .with(Entry::Submenu("Money"))
            .with(Entry::Submenu("Weather"))
            .with(Entry::Submenu("World"))
            .with(Entry::Submenu("Emotes"))
            .with(Entry::Submenu("Hydra"))
            .with(Entry::Submenu("Overlay"))
            .with(Entry::Submenu("Settings"))
            .with(Entry::Action("menu.discord"))
            .with(Entry::Action("menu.close")),
    );
    // The old probe rows (position, address, candidates, spot, lift, health and
    // the two flight steps) were scaffolding. What is left are the live knobs.
    menu.add_page(
        Page::new("Self")
            .with(Entry::Toggle("player.hold"))
            .with(Entry::Toggle("player.fly"))
            .with(Entry::Toggle("player.noclip"))
            .with(Entry::Choice("player.noclip.speed"))
            .with(Entry::Toggle("player.god"))
            .with(Entry::Note("no-clip speed, flight and invincibility")),
    );
    menu.add_page(
        Page::new("Scan")
            .with(Entry::Readout("scan"))
            .with(Entry::Action("scan.step"))
            .with(Entry::Note("stand still, press, walk, press again")),
    );
    menu.add_page(
        Page::new("Overlay")
            .with(Entry::Toggle("overlay.fps"))
            .with(Entry::Toggle("overlay.frame"))
            .with(Entry::Choice("overlay.size"))
            .with(Entry::Choice("overlay.corner"))
            .with(Entry::Choice("overlay.toast.scale"))
            .with(Entry::Choice("overlay.toast.seconds"))
            .with(Entry::Choice("render.scale"))
            .with(Entry::Note(
                "menu scale resizes this panel; the rest is the FPS box and notifications",
            )),
    );
    menu.add_page(
        Page::new("Settings")
            .with(Entry::Submenu("Appearance"))
            .with(Entry::Submenu("Layout"))
            .with(Entry::Submenu("Text"))
            .with(Entry::Submenu("Colors"))
            .with(Entry::Submenu("Profiles"))
            .with(Entry::Submenu("Config"))
            .with(Entry::Action("menu.config.open"))
            .with(Entry::Readout("menu.config.status"))
            .with(Entry::Action("menu.theme.reset"))
            .with(Entry::Note(
                "X-Force-style settings; everything saves locally",
            )),
    );
    menu.add_page(
        Page::new("Appearance")
            .with(Entry::Submenu("Theme"))
            .with(Entry::Submenu("Banner Art"))
            .with(Entry::Submenu("Effects"))
            .with(Entry::Choice("menu.opacity"))
            .with(Entry::Note("visual groups; each one opens its own page")),
    );
    menu.add_page(
        Page::new("Theme")
            .with(Entry::Choice("menu.theme"))
            .with(Entry::Note(
                "set Theme to custom, then open Colors for every palette row",
            )),
    );
    menu.add_page(
        Page::new("Banner Art")
            .with(Entry::Toggle("menu.banner"))
            .with(Entry::Choice("menu.banner.tint"))
            .with(Entry::Choice("menu.banner.file"))
            .with(Entry::Action("menu.banner.import"))
            .with(Entry::Action("menu.banner.refresh"))
            .with(Entry::Action("menu.banner.export"))
            .with(Entry::Action("menu.banner.open"))
            .with(Entry::Action("menu.banner.reset"))
            .with(Entry::Readout("menu.banner.status"))
            .with(Entry::Note(
                "drop PNG/JPG/GIF/BMP/TIFF/WebP in the banner folder, Refresh folder, then Left/Right + Import selected image",
            )),
    );
    menu.add_page(
        Page::new("Effects")
            .with(Entry::Toggle("menu.border"))
            .with(Entry::Choice("menu.border.width"))
            .with(Entry::Choice("menu.border.speed"))
            .with(Entry::Toggle("menu.particles"))
            .with(Entry::Choice("menu.particles.amount"))
            .with(Entry::Choice("menu.particles.speed"))
            .with(Entry::Toggle("menu.hints"))
            .with(Entry::Toggle("menu.footer"))
            .with(Entry::Note("border, particles and the hint band")),
    );
    menu.add_page(
        Page::new("Layout")
            .with(Entry::Submenu("Position"))
            .with(Entry::Submenu("Size"))
            .with(Entry::Submenu("Rows"))
            .with(Entry::Note("position, panel size and row air")),
    );
    menu.add_page(
        Page::new("Position")
            .with(Entry::Choice("menu.pos.x"))
            .with(Entry::Choice("menu.pos.y"))
            .with(Entry::Note(
                "drag the panel to place it freely; these rows snap it",
            )),
    );
    menu.add_page(
        Page::new("Size")
            .with(Entry::Choice("menu.width"))
            .with(Entry::Choice("menu.opacity"))
            .with(Entry::Choice("menu.header"))
            .with(Entry::Note(
                "width, backdrop opacity and banner band height",
            )),
    );
    menu.add_page(
        Page::new("Rows")
            .with(Entry::Choice("menu.spacing"))
            .with(Entry::Toggle("menu.hints"))
            .with(Entry::Toggle("menu.footer"))
            .with(Entry::Note("row spacing and the two bands below the list")),
    );
    menu.add_page(
        Page::new("Text")
            .with(Entry::Submenu("Font"))
            .with(Entry::Submenu("Scale"))
            .with(Entry::Note("typeface and glyph size")),
    );
    menu.add_page(
        Page::new("Font")
            .with(Entry::Choice("menu.font"))
            .with(Entry::Note("the GDI typeface the panel draws with")),
    );
    menu.add_page(
        Page::new("Scale")
            .with(Entry::Choice("menu.text"))
            .with(Entry::Note("row height and font size")),
    );
    menu.add_page(
        Page::new("Profiles")
            .with(Entry::Choice("menu.profile"))
            .with(Entry::Action("menu.profile.save"))
            .with(Entry::Action("menu.profile.load"))
            .with(Entry::Action("menu.profile.export"))
            .with(Entry::Action("menu.profile.import"))
            .with(Entry::Action("menu.profile.open"))
            .with(Entry::Readout("menu.profile.status"))
            .with(Entry::Note(
                "profiles are local: %LOCALAPPDATA%\\VIctory\\config\\profiles",
            )),
    );
    menu.add_page(
        Page::new("Config")
            .with(Entry::Choice("menu.config.file"))
            .with(Entry::Action("menu.config.import"))
            .with(Entry::Action("menu.config.refresh"))
            .with(Entry::Action("menu.config.export"))
            .with(Entry::Action("menu.config.open"))
            .with(Entry::Action("menu.config.reset"))
            .with(Entry::Readout("menu.config.status"))
            .with(Entry::Note(
                "drop .cfg files in config or config\\imports, Refresh folder, then Left/Right + Import selected config",
            )),
    );
    menu.add_page(
        Page::new("Colors")
            .with(Entry::Submenu("Selection Colors"))
            .with(Entry::Submenu("Border Colors"))
            .with(Entry::Submenu("Chrome Colors"))
            .with(Entry::Submenu("Text Colors"))
            .with(Entry::Note("set Theme to custom for these colours")),
    );
    menu.add_page(
        Page::new("Selection Colors")
            .with(Entry::Choice("menu.color.sel.a"))
            .with(Entry::Choice("menu.color.sel.b"))
            .with(Entry::Choice("menu.color.selected"))
            .with(Entry::Note("the highlighted row and its gradient")),
    );
    menu.add_page(
        Page::new("Border Colors")
            .with(Entry::Choice("menu.color.edge.a"))
            .with(Entry::Choice("menu.color.edge.b"))
            .with(Entry::Note("the animated edge around the panel")),
    );
    menu.add_page(
        Page::new("Chrome Colors")
            .with(Entry::Choice("menu.color.ink"))
            .with(Entry::Choice("menu.color.strip"))
            .with(Entry::Choice("menu.color.title"))
            .with(Entry::Choice("menu.color.header"))
            .with(Entry::Note("backdrop, strip, title and header band")),
    );
    menu.add_page(
        Page::new("Text Colors")
            .with(Entry::Choice("menu.color.text"))
            .with(Entry::Choice("menu.color.value"))
            .with(Entry::Choice("menu.color.readout"))
            .with(Entry::Choice("menu.color.note"))
            .with(Entry::Choice("menu.color.footer"))
            .with(Entry::Note("labels, values, readouts, notes and footer")),
    );
    menu.add_page(
        Page::new("Visual")
            .with(Entry::Submenu("Panel"))
            .with(Entry::Choice("menu.theme")),
    );
    menu.add_page(
        Page::new("Panel")
            .with(Entry::Toggle("menu.banner"))
            .with(Entry::Toggle("menu.border"))
            .with(Entry::Toggle("menu.particles"))
            .with(Entry::Choice("menu.opacity")),
    );
    menu.add_page(
        Page::new("Render")
            .with(Entry::Toggle("render.stats"))
            .with(Entry::Choice("render.scale")),
    );
    menu.add_page(
        Page::new("Mods")
            .with(Entry::Submenu("Hooks"))
            .with(Entry::Readout("aim"))
            .with(Entry::Action("aim.swap.hash"))
            .with(Entry::Action("aim.restore.hash"))
            .with(Entry::Action("aim.swap.mona"))
            .with(Entry::Action("aim.swap.restore"))
            .with(Entry::Readout("scan")),
    );
    menu.add_page(
        Page::new("Hooks")
            .with(Entry::Readout("hooks"))
            .with(Entry::Note("no mods loaded: see victory-mods crate")),
    );
    menu.add_page(
        Page::new("Session")
            .with(Entry::Readout("fps"))
            .with(Entry::Readout("frame"))
            .with(Entry::Readout("uptime"))
            .with(Entry::Readout("hooks")),
    );
    menu.add_page(
        Page::new("Keys")
            .with(Entry::Note("F8 opens this panel; the FPS box is on Overlay"))
            .with(Entry::Note("Larp: F5 god, F6 no-clip, F12 waypoint"))
            .with(Entry::Note("Larp: F5 in the panel hands input back"))
            .with(Entry::Note("Larp keeps F1-F4, F7 and F9-F11 native"))
            .with(Entry::Note("controller: LB+RB opens, D-pad moves"))
            .with(Entry::Note("controller: A accepts, B goes back"))
            .with(Entry::Note("up and down move the cursor"))
            .with(Entry::Note("enter or click opens a page"))
            .with(Entry::Note("enter or click flips a switch"))
            .with(Entry::Note("left and right change a choice"))
            .with(Entry::Note("escape, delete or right click goes back")),
    );
    menu.add_page(
        Page::new("Diagnostics")
            .with(Entry::Toggle("render.stats"))
            .with(Entry::Readout("player"))
            .with(Entry::Readout("scan"))
            .with(Entry::Readout("hooks")),
    );
    menu.add_page(
        Page::new("System")
            .with(Entry::Readout("build"))
            .with(Entry::Readout("uptime"))
            .with(Entry::Action("box.reset")),
    );
    menu.add_page(
        Page::new("Menu")
            .with(Entry::Choice("menu.opacity"))
            .with(Entry::Action("box.reset"))
            .with(Entry::Action("menu.close")),
    );
    menu.add_page(
        Page::new("About")
            .with(Entry::Readout("build"))
            .with(Entry::Note("VIctory recomp: in-engine menu panel")),
    );
    crate::vehicles::install(&mut menu);
    crate::wardrobe::install(&mut menu);
    crate::weapons::install(&mut menu);
    crate::weather::install(&mut menu);
    crate::money::install(&mut menu);
    crate::extras::install(&mut menu);
    crate::emotes::install(&mut menu);
    // Pages the root never links and no runtime opens: leftovers from before
    // the root was cut to what ships. Every build drops them, so all four show
    // the same reachable set; Hydra's renderer adds its own pages afterwards,
    // at runtime, and the fork overlay removes Hydra's dead root row.
    const UNLINKED: &[&str] = &[
        "Scan",
        "Visual",
        "Panel",
        "Render",
        "Mods",
        "Hooks",
        "Session",
        "Keys",
        "Diagnostics",
        "System",
        "Menu",
        "About",
        "Chaos",
    ];
    menu.pages.retain(|page| !UNLINKED.contains(&page.name));
    // The eight root pages carry the full feature set each module installs:
    // the same natives FurrVI's trainer sends, all fingerprinted in this build.
    menu.choices.insert(
        "render.scale",
        (
            &["0.25x", "0.5x", "0.75x", "1x", "1.5x", "2x", "2.5x", "3x"][..],
            3,
        ),
    );
    menu.choices.insert(
        "overlay.corner",
        (
            &["top left", "top right", "bottom left", "bottom right"][..],
            0,
        ),
    );
    menu.choices.insert(
        "overlay.size",
        (&["small", "normal", "large", "extra large"][..], 1),
    );
    menu.choices.insert(
        "overlay.toast.scale",
        (&["small", "medium", "large"][..], 1),
    );
    menu.choices.insert(
        "overlay.toast.seconds",
        (&["0.5", "1", "1.5", "2", "3"][..], 1),
    );
    menu.choices
        .insert("menu.theme", (&["sunset", "vice", "mono", "custom"][..], 0));
    menu.choices
        .insert("menu.opacity", (&["solid", "glass", "clear"][..], 1));
    menu.choices
        .insert("menu.pos.x", (&["free", "left", "center", "right"][..], 0));
    menu.choices
        .insert("menu.pos.y", (&["free", "top", "middle", "bottom"][..], 0));
    menu.choices.insert(
        "menu.header",
        (&["small", "normal", "large", "tall"][..], 1),
    );
    menu.choices
        .insert("menu.spacing", (&["compact", "normal", "airy"][..], 1));
    menu.choices.insert(
        "menu.banner.tint",
        (&["none", "soft", "medium", "heavy"][..], 0),
    );
    menu.choices
        .insert("menu.border.width", (&["thin", "normal", "thick"][..], 1));
    menu.choices
        .insert("menu.border.speed", (&["slow", "normal", "fast"][..], 1));
    menu.choices
        .insert("menu.particles.amount", (&["low", "normal", "high"][..], 1));
    menu.choices
        .insert("menu.particles.speed", (&["slow", "normal", "fast"][..], 1));
    // Named colours, so a player can build a gradient in the panel without a
    // colour picker: Highlight A/B and Border A/B take any of these.
    let colors: &'static [&'static str] = &[
        "pink", "magenta", "orange", "gold", "lime", "cyan", "blue", "purple", "red", "white",
        "ink",
    ];
    menu.choices.insert("menu.color.sel.a", (colors, 2));
    menu.choices.insert("menu.color.sel.b", (colors, 3));
    menu.choices.insert("menu.color.edge.a", (colors, 0));
    menu.choices.insert("menu.color.edge.b", (colors, 2));
    menu.choices.insert("menu.color.ink", (colors, 10));
    menu.choices.insert("menu.color.text", (colors, 9));
    menu.choices.insert("menu.color.strip", (colors, 10));
    menu.choices.insert("menu.color.title", (colors, 9));
    menu.choices.insert("menu.color.header", (colors, 2));
    menu.choices.insert("menu.color.selected", (colors, 10));
    menu.choices.insert("menu.color.value", (colors, 3));
    menu.choices.insert("menu.color.readout", (colors, 5));
    menu.choices.insert("menu.color.note", (colors, 9));
    menu.choices.insert("menu.color.footer", (colors, 3));
    menu.choices.insert(
        "menu.font",
        (
            &[
                "bahnschrift",
                "segoe",
                "tahoma",
                "verdana",
                "georgia",
                "consolas",
                "impact",
                "trebuchet",
            ][..],
            0,
        ),
    );
    menu.choices.insert(
        "menu.text",
        (&["small", "normal", "large", "extra large"][..], 1),
    );
    menu.choices.insert(
        "menu.width",
        (&["narrow", "normal", "wide", "extra wide"][..], 1),
    );
    menu.choices.insert(
        "menu.profile",
        (&["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"][..], 0),
    );
    menu.set_options(
        "player.noclip.speed",
        &["5", "10", "20", "35", "50", "100", "250", "500", "1000", "2500", "5000", "7500", "10000"],
    );
    menu.set_choice("player.noclip.speed", "10");
    menu.refresh_config_files();
    menu.refresh_banner_files();
    for (name, on) in [
        ("overlay.fps", true),
        ("overlay.frame", true),
        ("render.stats", false),
        ("menu.banner", true),
        ("menu.border", true),
        ("menu.particles", true),
        ("menu.hints", true),
        ("menu.footer", true),
        ("player.hold", false),
        ("player.noclip", false),
        ("player.god", false),
        ("vehicle.spawn.enter", false),
    ] {
        menu.set_toggle(name, on);
    }
    menu.set_readout("menu.profile.status", "no profile loaded");
    menu.dirty = false;
    crate::player::load_saved_address();
}

/// Reads the saved menu choices. This is a separate step from
/// [`install_default`] so unit tests build the shipped defaults instead of
/// whatever the PC running them has saved; every runtime calls it once after
/// installing the pages.
pub fn load_saved() {
    global().load();
}

/// Saves the settings if anything changed; safe to call every frame.
pub fn autosave() {
    global().autosave();
}

/// Sets the readouts that come from the runtime rather than from a feature.
///
/// Called by whoever knows them; cheap enough to call every frame.
pub fn refresh_readouts() {
    let mut menu = global();
    if menu.take_action("scan.step") {
        let line = crate::scan::step();
        menu.set_readout("scan", line.clone());
        tracing::info!(target: "scan", "{line}");
    }
    if menu.take_action("player.mark") {
        match crate::player::mark_spot() {
            Some([x, y, z]) => {
                tracing::info!(target: "player", "spot marked: {x:.1}, {y:.1}, {z:.1}")
            }
            None => tracing::info!(target: "player", "nothing located to mark"),
        }
    }
    if menu.take_action("player.teleport") {
        let moved = crate::player::to_spot();
        tracing::info!(target: "player", moved, "teleport to spot");
    }
    if menu.take_action("player.pin") {
        let count = crate::player::pin_all(20.0);
        let line = if count == 0 {
            "pin: nothing to pin; run the scan first".to_owned()
        } else {
            format!("pin: holding {count} copies 20 m up for 2 s")
        };
        crate::scan::log(&line);
        menu.set_readout("scan", line);
    }
    if menu.take_action("aim.swap.hash") {
        let line = crate::aim::swap_hash();
        crate::scan::log(&line);
        menu.set_readout("aim", line);
    }
    if menu.take_action("aim.restore.hash") {
        let line = crate::aim::restore_hash();
        crate::scan::log(&line);
        menu.set_readout("aim", line);
    }
    if menu.take_action("aim.swap.mona") {
        let line = crate::aim::swap_monalisa();
        crate::scan::log(&line);
        menu.set_readout("aim", line);
    }
    if menu.take_action("aim.swap.restore") {
        let line = crate::aim::restore();
        crate::scan::log(&line);
        menu.set_readout("aim", line);
    }
    if menu.take_action("player.holdup") {
        let held = crate::player::hold_up(20.0);
        tracing::info!(target: "player", held, "hold up test");
        menu.set_readout("scan", format!("hold 20 m up: {held}"));
    }
    if menu.take_action("player.probe") {
        let line = crate::scan::probe_start();
        tracing::info!(target: "scan", "{line}");
        menu.set_readout("scan", line);
    }
    if menu.take_action("player.next") {
        match crate::scan::next_candidate() {
            Some(candidate) => {
                crate::player::set_address(Some(candidate.address));
                crate::player::remember_address(candidate.address);
                let line = format!(
                    "trying {:#x} = {:.1}, {:.1}, {:.1}",
                    candidate.address, candidate.value[0], candidate.value[1], candidate.value[2]
                );
                tracing::info!(target: "player", "{line}");
                menu.set_readout("scan", line);
            }
            None => tracing::info!(target: "player", "no candidates to choose from"),
        }
    }
    if menu.take_action("player.health.scan") {
        let line = crate::scan::health_step();
        tracing::info!(target: "scan", "{line}");
    }
    if menu.take_action("player.lift") {
        let lifted = crate::player::lift(5.0);
        tracing::info!(target: "player", lifted, "lift");
    }

    let installed = hooks::installed();
    let hooks = if installed.is_empty() {
        "none".to_owned()
    } else {
        installed
            .iter()
            .map(|h| format!("{}@{:#x}", h.name, h.target))
            .collect::<Vec<_>>()
            .join(", ")
    };
    menu.set_readout("hooks", hooks);
    menu.set_readout("player", crate::player::describe());
    menu.set_readout("player.spot", crate::player::describe_spot());
    menu.set_readout("player.check", crate::player::last_check());
    menu.set_readout("aim", crate::aim::status());
    menu.set_readout("player.health", crate::scan::health_status());
    menu.set_readout(
        "player.address",
        match crate::player::address() {
            Some(at) => format!("{at:#x}"),
            None => "not set".to_owned(),
        },
    );
    menu.set_readout("scan", crate::scan::status());
    menu.set_readout("build", format!("v{VERSION}"));
    menu.set_readout("uptime", uptime());
}

/// How long this process has been running, as minutes and seconds.
fn uptime() -> String {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    let seconds = START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The panel, line by line, as the shared menu has it.
pub fn lines() -> Vec<Line> {
    let mut out = global().lines();
    // The mod's own state, drawn with the panel so a test can be judged on screen.
    if let Some(status) = crate::pedpool::status() {
        out.push(Line::left(status, Kind::Note));
    }
    out
}

/// The panel lines for a panel that can show `max_entries` rows. The menu
/// scrolls just enough to keep the cursor in view; the returned range is the
/// first entry drawn and how many entries are in the window, so a click can be
/// mapped back to the page's own index.
pub fn scrolled_lines(max_entries: usize) -> (Vec<Line>, usize, usize) {
    let mut menu = global();
    let (first, count) = menu.window(max_entries);
    let mut out = menu.lines_window(first, count);
    drop(menu);
    if let Some(status) = crate::pedpool::status() {
        out.push(Line::left(status, Kind::Note));
    }
    (out, first, count)
}

/// Whether the panel is being shown.
pub fn visible() -> bool {
    global().open
}

/// Whether F5 inside the panel handed input back to the title.
static RELEASES_INPUT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// F5 inside the panel: keep the panel up but give the title the keyboard,
/// mouse and pad again.
pub fn set_releases_input(on: bool) {
    RELEASES_INPUT.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether input is handed back to the title right now.
pub fn releases_input() -> bool {
    RELEASES_INPUT.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether the panel is taking input from the title.
///
/// The runtime's input layer yields nothing while this is true, so navigating
/// the menu does not also drive the player. F5 clears it for a moment, as it
/// does in Hydra.
pub fn captures_input() -> bool {
    visible() && !releases_input()
}

/// The toggle `name`, as the shared menu has it.
pub fn toggle(name: &str) -> bool {
    global().toggle(name)
}

/// The option `name` is set to, as the shared menu has it.
pub fn choice(name: &str) -> Option<&'static str> {
    global().choice(name)
}

/// The GDI typeface the panel draws with.
pub fn font_face() -> &'static str {
    match choice("menu.font") {
        Some("segoe") => "Segoe UI Semibold",
        Some("tahoma") => "Tahoma",
        Some("verdana") => "Verdana",
        Some("georgia") => "Georgia",
        Some("consolas") => "Consolas",
        Some("impact") => "Impact",
        Some("trebuchet") => "Trebuchet MS",
        _ => "Bahnschrift SemiBold",
    }
}

/// Row-height multiplier from the panel's Text size choice.
pub fn text_scale() -> f32 {
    match choice("menu.text") {
        Some("small") => 0.85,
        Some("large") => 1.15,
        Some("extra large") => 1.3,
        _ => 1.0,
    }
}

/// Panel-width multiplier from the panel's Menu width choice.
pub fn width_factor() -> f32 {
    match choice("menu.width") {
        Some("narrow") => 0.85,
        Some("wide") => 1.15,
        Some("extra wide") => 1.3,
        _ => 1.0,
    }
}

/// Banner-band multiplier from the panel's Header height choice.
pub fn header_factor() -> f32 {
    match choice("menu.header") {
        Some("small") => 0.7,
        Some("large") => 1.2,
        Some("tall") => 1.45,
        _ => 1.0,
    }
}

/// Row-spacing multiplier, kept separate from the glyph size.
pub fn spacing_factor() -> f32 {
    match choice("menu.spacing") {
        Some("compact") => 0.85,
        Some("airy") => 1.2,
        _ => 1.0,
    }
}

/// Animated border thickness in pixels.
pub fn border_width() -> i32 {
    match choice("menu.border.width") {
        Some("thin") => 1,
        Some("thick") => 4,
        _ => 2,
    }
}

/// How fast the border gradient travels.
pub fn border_speed() -> f32 {
    match choice("menu.border.speed") {
        Some("slow") => 0.05,
        Some("fast") => 0.25,
        _ => 0.12,
    }
}

/// How many particles drift over the banner.
pub fn particle_amount() -> u32 {
    match choice("menu.particles.amount") {
        Some("low") => 14,
        Some("high") => 64,
        _ => 34,
    }
}

/// Particle drift speed.
pub fn particle_speed() -> f32 {
    match choice("menu.particles.speed") {
        Some("slow") => 0.2,
        Some("fast") => 0.8,
        _ => 0.4,
    }
}

/// Ink laid over the banner art; 0 leaves it untouched.
pub fn banner_tint() -> f32 {
    match choice("menu.banner.tint") {
        Some("soft") => 0.25,
        Some("medium") => 0.45,
        Some("heavy") => 0.7,
        _ => 0.0,
    }
}

/// The readout `name`, as the shared menu has it.
pub fn readout(name: &str) -> String {
    global().readout(name).to_owned()
}

/// Sets the readout `name` on the shared menu, from code that draws it.
pub fn set_readout(name: &'static str, value: impl Into<String>) {
    global().set_readout(name, value);
}

/// Takes a pending action, so it runs exactly once.
pub fn take_action(name: &str) -> bool {
    global().take_action(name)
}

/// A click on the item at `index`, as the shared menu has it.
pub fn click(index: usize) -> bool {
    global().click(index)
}

/// Puts the cursor on the item at `index`, if it can take it: what a hover does.
pub fn point_at(index: usize) -> bool {
    global().point_at(index)
}

/// Offers one key to the shared menu.
pub fn key(key: Key) -> bool {
    global().key(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> Menu {
        let mut m = Menu::new();
        m.add_page(
            Page::new("Home")
                .with(Entry::Submenu("A"))
                .with(Entry::Submenu("B")),
        );
        m.add_page(
            Page::new("A")
                .with(Entry::Readout("r"))
                .with(Entry::Toggle("one"))
                .with(Entry::Choice("two"))
                .with(Entry::Note("n")),
        );
        m.add_page(Page::new("B").with(Entry::Submenu("Deep")));
        m.add_page(Page::new("Deep").with(Entry::Toggle("three")));
        m.choices.insert("two", (&["x", "y"][..], 0));
        m
    }

    #[test]
    fn a_file_picker_wraps_with_left_and_right_and_keeps_its_file_on_refresh() {
        let mut m = Menu::new();
        m.add_page(Page::new("Files").with(Entry::Choice("files")));
        m.open = true;
        m.set_file_options(
            "files",
            vec![
                ("a.cfg".to_owned(), std::path::PathBuf::from("a")),
                ("b.cfg".to_owned(), std::path::PathBuf::from("b")),
            ],
        );
        assert_eq!(
            m.selected_file("files"),
            Some(std::path::PathBuf::from("a"))
        );
        m.turn(1);
        assert_eq!(
            m.selected_file("files"),
            Some(std::path::PathBuf::from("b"))
        );
        m.turn(1);
        assert_eq!(
            m.selected_file("files"),
            Some(std::path::PathBuf::from("a"))
        );
        m.turn(-1);
        assert_eq!(
            m.selected_file("files"),
            Some(std::path::PathBuf::from("b"))
        );

        // A refresh that still contains b keeps the cursor on b; a refresh
        // without it starts over at the first file.
        m.set_file_options(
            "files",
            vec![
                ("c.cfg".to_owned(), std::path::PathBuf::from("c")),
                ("b.cfg".to_owned(), std::path::PathBuf::from("b")),
            ],
        );
        assert_eq!(
            m.selected_file("files"),
            Some(std::path::PathBuf::from("b"))
        );
        m.set_file_options(
            "files",
            vec![("c.cfg".to_owned(), std::path::PathBuf::from("c"))],
        );
        assert_eq!(
            m.selected_file("files"),
            Some(std::path::PathBuf::from("c"))
        );
        assert_eq!(m.file_count("files"), 1);
    }

    #[test]
    fn the_root_is_a_list_of_categories() {
        let m = menu();
        assert_eq!(m.path(), "Home");
        let lines = m.lines();
        assert_eq!(lines[0].text, "Home");
        assert_eq!(lines[0].right, "1/2");
        assert!(lines.iter().any(|l| l.text == "A" && l.right == ">"));
    }

    #[test]
    fn a_submenu_opens_and_goes_back() {
        let mut m = menu();
        m.open = true;
        assert_eq!(m.cursor, 0, "the first category");
        m.enter();
        assert_eq!(m.path(), "Home > A");
        assert_eq!(m.cursor, 1, "skipped the readout");
        m.back();
        assert_eq!(m.path(), "Home");
        assert_eq!(m.cursor, 0, "back on the category that was opened");
    }

    #[test]
    fn submenus_nest_two_deep() {
        let mut m = menu();
        m.open = true;
        m.cursor = 1;
        m.key(Key::Enter);
        assert_eq!(m.path(), "Home > B");
        m.key(Key::Enter);
        assert_eq!(m.path(), "Home > B > Deep");
        assert_eq!(m.depth(), 3);
        m.key(Key::Esc);
        assert_eq!(m.path(), "Home > B", "escape goes back one page");
        m.key(Key::Esc);
        assert_eq!(m.path(), "Home");
        m.key(Key::Esc);
        assert!(!m.open, "at the root it closes");
    }

    #[test]
    fn left_and_right_change_a_choice_and_page_elsewhere() {
        let mut m = menu();
        m.open = true;
        m.enter();
        assert_eq!(m.cursor, 1, "the toggle");
        m.key(Key::Right);
        assert_eq!(m.path(), "Home > A", "on a toggle, right does nothing");
        m.move_cursor(1);
        assert_eq!(m.choice("two"), Some("x"));
        m.key(Key::Right);
        assert_eq!(m.choice("two"), Some("y"));
        m.key(Key::Right);
        assert_eq!(m.choice("two"), Some("x"), "wraps");
        m.key(Key::Left);
        assert_eq!(m.choice("two"), Some("y"), "left turns back");
        assert_eq!(m.path(), "Home > A", "and stays on the page");
    }

    #[test]
    fn the_cursor_skips_readouts_and_notes() {
        let mut m = menu();
        m.enter();
        assert_eq!(m.cursor, 1, "the toggle, past the readout");
        m.move_cursor(1);
        assert_eq!(m.cursor, 2, "the choice, skipping the note");
        m.move_cursor(1);
        assert_eq!(m.cursor, 1, "wraps back over the readout");
    }

    #[test]
    fn enter_flips_only_toggles() {
        let mut m = menu();
        m.open = true;
        m.enter();
        m.cursor = 0;
        m.activate();
        assert!(!m.toggle("one"), "the cursor is on a readout");
        m.cursor = 1;
        m.activate();
        assert!(m.toggle("one"));
        m.activate();
        assert!(!m.toggle("one"));
    }

    #[test]
    fn settings_reach_the_disk() {
        let dir = std::env::temp_dir().join(format!("victory-settings-{}", std::process::id()));
        // This is the only test that reads or writes the variable.
        // SAFETY: no other test touches LOCALAPPDATA, and it is set before
        // the directory is used.
        unsafe { std::env::set_var("LOCALAPPDATA", &dir) };
        let mut menu = Menu::new();
        menu.toggles.insert("one", false);
        menu.set_toggle("one", true);
        menu.dirty = true;
        menu.autosave();
        let text =
            std::fs::read_to_string(dir.join("VIctory").join("config").join("menu.cfg")).unwrap();
        assert!(text.contains("toggle one=1"), "written: {text:?}");
        assert!(
            text.contains("format=buns-menu-config"),
            "written: {text:?}"
        );
        assert!(
            text.contains(&format!("version={VERSION}")),
            "written: {text:?}"
        );
        // A fresh menu on the next launch reads the same file back.
        let mut next_launch = Menu::new();
        next_launch.toggles.insert("one", false);
        next_launch.load();
        assert!(next_launch.toggle("one"), "the saved toggle came back");
        crate::banner::export_all().expect("banner export");
        for name in ["export.png", "export.jpg", "export.gif"] {
            assert!(
                dir.join("VIctory").join("banners").join(name).is_file(),
                "{name} was written"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_changed_toggle_marks_the_menu_dirty() {
        let mut menu = Menu::new();
        assert!(!menu.dirty);
        menu.set_toggle("one", true);
        assert!(menu.dirty);
        menu.dirty = false;
        menu.set_toggle("one", true);
        assert!(!menu.dirty, "the same value does not need a write");
    }

    #[test]
    fn a_changed_choice_marks_the_menu_dirty() {
        let mut menu = Menu::new();
        menu.choices.insert("size", (&["a", "b"][..], 0));
        menu.set_choice("size", "b");
        assert!(menu.dirty);
        menu.dirty = false;
        menu.set_choice("size", "b");
        assert!(!menu.dirty, "the same option does not need a write");
    }

    #[test]
    fn settings_round_trip() {
        let mut saved = Menu::new();
        saved.toggles.insert("one", false);
        saved.toggles.insert("two", true);
        saved.choices.insert("size", (&["a", "b", "c"][..], 1));
        let text = saved.settings_text();

        let mut fresh = Menu::new();
        fresh.toggles.insert("one", true);
        fresh.toggles.insert("two", false);
        fresh.choices.insert("size", (&["a", "b", "c"][..], 2));
        fresh.apply_settings(&text);
        assert!(!fresh.toggle("one"));
        assert!(fresh.toggle("two"));
        assert_eq!(
            fresh.choice("size"),
            Some("b"),
            "a choice is saved by its label"
        );

        // A file from another build, or a damaged one, does no harm.
        fresh.apply_settings(
            "toggle nope=1
choice nope=z
bogus
choice size=gone
",
        );
        assert_eq!(
            fresh.choice("size"),
            Some("b"),
            "an unknown label keeps the setting"
        );
    }

    #[test]
    fn an_old_config_is_applied_then_upgraded() {
        let mut menu = Menu::new();
        menu.toggles.insert("menu.banner", true);
        menu.choices
            .insert("menu.theme", (&["sunset", "vice", "mono", "custom"][..], 0));
        let report = menu.apply_settings(
            "# old build\nformat=buns-menu-config\nversion=0.4.7.9\ntoggle menu.banner=0\nchoice menu.theme=vice\ntoggle future.key=1\n",
        );
        assert_eq!(report.version.as_deref(), Some("0.4.7.9"));
        assert_eq!(report.applied, 2);
        assert_eq!(report.skipped, 1);
        assert!(!menu.toggle("menu.banner"));
        assert_eq!(menu.choice("menu.theme"), Some("vice"));

        // This is what Import config writes after applying the old file.
        let upgraded = menu.settings_text();
        assert!(upgraded.contains("format=buns-menu-config"));
        assert!(upgraded.contains(&format!("version={VERSION}")));
        assert!(upgraded.contains("choice menu.theme=vice"));
        assert!(!upgraded.contains("future.key"), "unknown keys stay out");
    }

    #[test]
    fn a_foreign_config_is_not_mistaken_for_settings() {
        assert!(Menu::looks_like_config(
            "format=buns-menu-config\nversion=0.4.8.3\n"
        ));
        assert!(Menu::looks_like_config("toggle menu.banner=1\n"));
        assert!(!Menu::looks_like_config("hello=world\n"));
        assert!(!Menu::looks_like_config(
            "format=another-app\ntoggle menu.banner=1\n"
        ));
    }

    #[test]
    fn f8_toggles_the_panel_from_closed_and_escape_closes_it() {
        let mut m = menu();
        assert!(!m.open);
        assert!(m.key(Key::F8));
        assert!(m.open);
        assert!(m.key(Key::Esc));
        assert!(!m.open);
    }

    #[test]
    fn a_closed_menu_ignores_navigation() {
        let mut m = menu();
        assert!(!m.key(Key::Down));
        assert_eq!(m.path(), "Home");
    }

    #[test]
    fn lines_are_a_header_rows_a_footer_and_a_hint() {
        let mut m = menu();
        m.open = true;
        m.enter();
        m.cursor = 2;
        m.set_readout("fps", "60.0 fps");
        let lines = m.lines();
        assert_eq!(lines[0].kind, Kind::Header);
        assert_eq!(lines[0].right, "3/4", "the item's place in the page");
        assert!(lines.iter().any(|l| l.text == "Two" && l.right == "< x >"));
        assert!(lines.iter().any(|l| l.text == "One" && l.right == "OFF"));
        assert_eq!(lines[lines.len() - 2].kind, Kind::Footer);
        assert_eq!(lines[lines.len() - 2].right, "60.0 fps");
        assert_eq!(lines.last().unwrap().kind, Kind::Note);
    }

    #[test]
    fn a_long_page_scrolls_to_keep_the_cursor_in_view() {
        let mut page = Page::new("Long");
        for i in 0..20 {
            let name: &'static str = Box::leak(format!("item.{i}").into_boxed_str());
            page.entries.push(Entry::Toggle(name));
        }
        let mut m = Menu::new();
        m.add_page(page);

        assert_eq!(m.window(5), (0, 5));
        m.cursor = 4;
        assert_eq!(m.window(5), (0, 5), "the last visible row does not scroll");
        m.cursor = 5;
        assert_eq!(
            m.window(5),
            (1, 5),
            "one past the window follows the cursor"
        );
        m.cursor = 9;
        assert_eq!(m.window(5), (5, 5));
        m.cursor = 7;
        assert_eq!(
            m.window(5),
            (5, 5),
            "moving inside the window leaves it alone"
        );
        m.cursor = 5;
        assert_eq!(m.window(5), (5, 5), "the top row of the window stays");
        m.cursor = 4;
        assert_eq!(m.window(5), (4, 5), "moving above the window scrolls up");
        m.cursor = 19;
        assert_eq!(m.window(5), (15, 5));

        let lines = m.lines();
        assert_eq!(lines[0].kind, Kind::Header);
        assert_eq!(lines[0].right, "20/20");
        assert_eq!(lines[1 + 19].kind, Kind::Selected);
        assert_eq!(lines.len(), 1 + 20 + 2, "header, entries, footer, hint");
    }

    #[test]
    fn a_switch_shows_its_state_in_the_value_column() {
        let mut m = menu();
        m.set_toggle("one", true);
        m.enter();
        m.cursor = 1;
        let lines = m.lines();
        let row = lines.iter().find(|l| l.text == "One").unwrap();
        assert_eq!(row.right, "ON");
        assert_eq!(row.kind, Kind::Selected);
    }

    #[test]
    fn an_action_runs_once() {
        let mut m = Menu::new();
        m.add_page(Page::new("S").with(Entry::Action("box.reset")));
        m.cursor = 0;
        m.activate();
        assert!(m.take_action("box.reset"));
        assert!(!m.take_action("box.reset"), "taken once");
    }

    #[test]
    fn closing_from_an_action_shuts_the_panel() {
        let mut m = Menu::new();
        m.add_page(Page::new("Home").with(Entry::Action("menu.close")));
        m.open = true;
        m.activate();
        assert!(!m.open);
    }

    #[test]
    fn a_click_opens_the_row_it_landed_on() {
        let mut m = menu();
        m.open = true;
        assert!(m.click(1), "the second category");
        assert_eq!(m.path(), "Home > B");
        assert_eq!(m.cursor, 0, "on the only item of B");
    }

    #[test]
    fn a_click_flips_a_switch_and_steps_a_choice() {
        let mut m = menu();
        m.open = true;
        m.enter();
        assert!(m.click(1), "the toggle");
        assert!(m.toggle("one"));
        assert!(m.click(2), "the choice");
        assert_eq!(m.choice("two"), Some("y"), "a click steps it on");
        assert!(!m.click(0), "a readout takes no click");
    }

    #[test]
    fn delete_goes_back_a_page_like_a_back_button() {
        let mut m = menu();
        m.open = true;
        m.enter();
        assert_eq!(m.path(), "Home > A");
        assert!(m.key(Key::Delete));
        assert_eq!(m.path(), "Home");
        m.key(Key::Delete);
        assert!(!m.open, "at the root it closes");
    }

    #[test]
    fn long_values_are_cut_before_they_reach_the_name() {
        assert_eq!(fit("short", 10), "short");
        assert_eq!(fit("0123456789abcdef", 6), "0123..");
    }
}
