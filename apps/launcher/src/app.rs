//! Leonida Buns Menu — sleek, zero-scroll GTA VI themed launcher.
//!
//! Animated Vice City twilight scene, embedded animated Buns Menu hero banner,
//! live installation/update status, complete keyboard & controller reference,
//! and a unified launch dock.

use std::f32::consts::{PI, TAU};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind,
    UiBuilder, Vec2,
};

use crate::builds::Build;
use crate::github::{self, Release};
use crate::install;
use crate::library::SaveLibrary;
use crate::paths::{self, GAME_EXE, Hotkeys, Paths};

// Palette harmonized with docs/banner.gif (deep Leonida night + Vice sunset).
const BG_TOP: Color32 = Color32::from_rgb(7, 9, 21);
const BG_MID: Color32 = Color32::from_rgb(20, 12, 38);
const BG_HORIZON: Color32 = Color32::from_rgb(44, 17, 52);
const BG_BOTTOM: Color32 = Color32::from_rgb(7, 17, 29);

const SURFACE: Color32 = Color32::from_rgba_premultiplied(10, 14, 26, 224);
const SURFACE_DOCK: Color32 = Color32::from_rgba_premultiplied(8, 12, 23, 238);
const TILE_BG: Color32 = Color32::from_rgba_premultiplied(15, 22, 38, 196);
const TILE_HOVER: Color32 = Color32::from_rgba_premultiplied(22, 32, 54, 228);

const BORDER_SUBTLE: Color32 = Color32::from_rgba_premultiplied(115, 165, 195, 42);
const BORDER_BRIGHT: Color32 = Color32::from_rgba_premultiplied(82, 229, 255, 120);
const DIVIDER: Color32 = Color32::from_rgba_premultiplied(140, 180, 210, 28);

const TEXT_PRIMARY: Color32 = Color32::from_rgb(242, 247, 252);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(168, 186, 204);
const TEXT_MUTED: Color32 = Color32::from_rgb(112, 134, 156);
const TEXT_DARK: Color32 = Color32::from_rgb(7, 13, 24);

const CYAN: Color32 = Color32::from_rgb(74, 228, 250);
const AQUA: Color32 = Color32::from_rgb(46, 216, 212);
const PINK: Color32 = Color32::from_rgb(255, 68, 154);
const CORAL: Color32 = Color32::from_rgb(255, 138, 92);
const GREEN: Color32 = Color32::from_rgb(66, 235, 168);
const AMBER: Color32 = Color32::from_rgb(255, 202, 98);
const RED: Color32 = Color32::from_rgb(255, 102, 124);

const REPO_PAGE: &str = "https://github.com/FaZeBuns/Leonida-Buns-Menu";

const DISPLAY_FONT: &str = "Bebas Neue";
const SEMIBOLD_FONT: &str = "Semibold";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Checking,
    Setup,
    Locate,
    Ready,
    Installing,
    Launching,
    Error,
}

/// One Buns hotkey that the launcher can remap or switch off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hotkey {
    God,
    Noclip,
    NoclipUp,
    NoclipDown,
    Waypoint,
    Vehicle,
    Boost,
    Flip,
    Heal,
    Wanted,
    Fps,
}

impl Hotkey {
    const ALL: [Self; 11] = [
        Self::God,
        Self::Noclip,
        Self::NoclipUp,
        Self::NoclipDown,
        Self::Waypoint,
        Self::Vehicle,
        Self::Boost,
        Self::Flip,
        Self::Heal,
        Self::Wanted,
        Self::Fps,
    ];

    /// Free letter keys an action gets when it is switched on and has no
    /// documented default. Letters the game uses are picked last, not first.
    const SPARE_KEYS: [&'static str; 16] = [
        "J", "K", "L", "U", "Y", "P", "O", "I", "G", "T", "R", "N", "M", "H", "V", "B",
    ];

    fn label(self) -> &'static str {
        match self {
            Self::God => "God mode",
            Self::Noclip => "No-clip",
            Self::NoclipUp => "No-clip fly up",
            Self::NoclipDown => "No-clip fly down",
            Self::Waypoint => "Waypoint teleport",
            Self::Vehicle => "Bring nearest vehicle",
            Self::Boost => "Vehicle boost",
            Self::Flip => "Flip vehicle",
            Self::Heal => "Heal player",
            Self::Wanted => "Clear wanted level",
            Self::Fps => "FPS overlay",
        }
    }

    /// The short name printed in the launcher card.
    fn short(self) -> &'static str {
        match self {
            Self::God => "God mode",
            Self::Noclip => "No-clip",
            Self::NoclipUp => "Fly up",
            Self::NoclipDown => "Fly down",
            Self::Waypoint => "Waypoint",
            Self::Vehicle => "Car",
            Self::Boost => "Boost",
            Self::Flip => "Flip",
            Self::Heal => "Heal",
            Self::Wanted => "Wanted",
            Self::Fps => "FPS",
        }
    }

    fn group(self) -> &'static str {
        match self {
            Self::God | Self::Noclip | Self::NoclipUp | Self::NoclipDown | Self::Heal | Self::Wanted => {
                "PLAYER"
            }
            Self::Vehicle | Self::Boost | Self::Flip => "VEHICLE",
            Self::Waypoint | Self::Fps => "WORLD",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Self::God => "Turn god mode on or off",
            Self::Noclip => "Turn no-clip fly on or off",
            Self::NoclipUp => "Hold to fly up while no-clip is on",
            Self::NoclipDown => "Hold to fly down while no-clip is on",
            Self::Waypoint => "Teleport to the map waypoint",
            Self::Vehicle => "Bring the nearest vehicle to you",
            Self::Boost => "Shoot the vehicle you are in forward",
            Self::Flip => "Put the vehicle you are in back on its wheels",
            Self::Heal => "Refill your health",
            Self::Wanted => "Clear your wanted level",
            Self::Fps => "Show or hide the FPS overlay",
        }
    }

    fn key<'a>(self, keys: &'a Hotkeys) -> &'a str {
        match self {
            Self::God => &keys.god,
            Self::Noclip => &keys.noclip,
            Self::NoclipUp => &keys.noclip_up,
            Self::NoclipDown => &keys.noclip_down,
            Self::Waypoint => &keys.waypoint,
            Self::Vehicle => &keys.vehicle,
            Self::Boost => &keys.boost,
            Self::Flip => &keys.flip,
            Self::Heal => &keys.heal,
            Self::Wanted => &keys.wanted,
            Self::Fps => &keys.fps,
        }
    }

    fn key_mut<'a>(self, keys: &'a mut Hotkeys) -> &'a mut String {
        match self {
            Self::God => &mut keys.god,
            Self::Noclip => &mut keys.noclip,
            Self::NoclipUp => &mut keys.noclip_up,
            Self::NoclipDown => &mut keys.noclip_down,
            Self::Waypoint => &mut keys.waypoint,
            Self::Vehicle => &mut keys.vehicle,
            Self::Boost => &mut keys.boost,
            Self::Flip => &mut keys.flip,
            Self::Heal => &mut keys.heal,
            Self::Wanted => &mut keys.wanted,
            Self::Fps => &mut keys.fps,
        }
    }

    /// The key cap text: `OFF` when the action is disabled.
    fn display(self, keys: &Hotkeys) -> String {
        let key = self.key(keys);
        if key.is_empty() {
            "OFF".to_owned()
        } else {
            key.to_owned()
        }
    }

    /// The key this action gets when it is switched back on. Empty for the
    /// actions that start off, so switching one on picks a free letter.
    fn default_key(self) -> &'static str {
        match self {
            Self::God => "F5",
            Self::Noclip => "F6",
            Self::NoclipUp => "Space",
            Self::NoclipDown => "Shift",
            Self::Waypoint => "F12",
            Self::Vehicle => "F4",
            Self::Boost | Self::Flip | Self::Heal | Self::Wanted => "",
            Self::Fps => "F7",
        }
    }

    /// The first spare key no other action uses.
    fn suggested_key(self, keys: &Hotkeys) -> Option<&'static str> {
        Self::SPARE_KEYS
            .into_iter()
            .find(|key| self.other_uses(keys, key).is_none())
    }

    /// Another action that already uses `key`, so two actions never share one.
    fn other_uses(self, keys: &Hotkeys, key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|other| {
            *other != self
                && !other.key(keys).is_empty()
                && other.key(keys).eq_ignore_ascii_case(key)
        })
    }
}

enum Msg {
    Checked(Result<Release, String>),
    LauncherUpdating(String),
    LauncherFailed(String),
    Progress(&'static str, f32),
    Installed(Build, String),
    Failed(String),
}

pub struct LauncherApp {
    paths: Paths,
    build: Build,
    game_dir: Option<PathBuf>,
    game_ready: bool,
    runtime_ready: bool,
    d3d12_ready: bool,
    installed_version: Option<String>,
    release: Option<Release>,
    phase: Phase,
    status: String,
    status_error: bool,
    progress: Option<(String, f32)>,
    pending_setup: bool,
    launcher_note: Option<String>,
    saves_open: bool,
    library: SaveLibrary,
    banner: Option<Banner>,
    logo: Option<egui::TextureHandle>,
    larp_fix_open: bool,
    larp_health: Option<install::LarpHealth>,
    larp_fix_pending: Option<std::time::Instant>,
    larp_fix_next: Option<std::time::Instant>,
    larp_message: Option<(String, bool)>,
    keybinds_open: bool,
    keybinds: Hotkeys,
    keybind_target: Hotkey,
    keybind_note: Option<(String, bool)>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl LauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_style(&cc.egui_ctx);
        install_fonts(&cc.egui_ctx);

        let paths = Paths::discover();
        let game_dir = paths.configured_game_dir();
        let game_ready = game_dir.as_deref().is_some_and(Paths::is_game_dir);
        let build = paths.selected_build();
        let runtime_ready = paths.build_ready(build);
        let d3d12_ready = !build.needs_d3d12() || paths.build_d3d12(build).is_file();
        let installed_version = paths.installed_version_for(build);
        let banner = load_banner(cc);
        let logo = load_logo(cc);
        let (tx, rx) = mpsc::channel();
        let mut library = SaveLibrary::default();
        library.refresh(&paths);
        let keybinds = paths.hotkeys();

        let mut app = Self {
            paths,
            build,
            game_dir,
            game_ready,
            runtime_ready,
            d3d12_ready,
            installed_version,
            release: None,
            phase: Phase::Checking,
            status: "Checking the latest release...".to_owned(),
            status_error: false,
            progress: None,
            pending_setup: false,
            launcher_note: None,
            saves_open: false,
            library,
            banner,
            logo,
            larp_fix_open: false,
            larp_health: None,
            larp_fix_pending: None,
            larp_fix_next: None,
            larp_message: None,
            keybinds_open: false,
            keybinds,
            keybind_target: Hotkey::God,
            keybind_note: None,
            tx,
            rx,
        };
        app.phase = app.base_phase();
        app.start_check();
        app
    }

    /// Whether this release genuinely has no build for the selected runtime.
    /// `latest` is the offline fallback route, which cannot list assets; it
    /// downloads the public asset URL instead.
    fn release_lacks_build(&self, release: &Release) -> bool {
        !github::has_asset(release, self.build.asset()) && release.tag != "latest"
    }

    /// The one wording for a release that does not carry the selected build.
    fn unavailable_status(&self, tag: &str) -> String {
        if self.runtime_ready {
            format!(
                "{} has no {} build; installed {} stays playable.",
                tag,
                self.build.label(),
                self.installed_version.as_deref().unwrap_or("build")
            )
        } else {
            format!(
                "{} has no {} build yet. Nothing was downloaded.",
                tag,
                self.build.label()
            )
        }
    }

    fn base_phase(&self) -> Phase {
        if !self.runtime_ready || !self.d3d12_ready {
            Phase::Setup
        } else if !self.game_ready {
            Phase::Locate
        } else {
            Phase::Ready
        }
    }

    fn refresh(&mut self) {
        self.runtime_ready = self.paths.build_ready(self.build);
        self.d3d12_ready =
            !self.build.needs_d3d12() || self.paths.build_d3d12(self.build).is_file();
        self.game_ready = self.game_dir.as_deref().is_some_and(Paths::is_game_dir);
        self.installed_version = self.paths.installed_version_for(self.build);
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(message) = self.rx.try_recv() {
            match message {
                Msg::LauncherUpdating(tag) => {
                    self.phase = Phase::Installing;
                    self.progress = None;
                    self.status_error = false;
                    self.status =
                        format!("Updating the launcher to {tag}; it will restart itself...");
                }
                Msg::LauncherFailed(error) => {
                    self.launcher_note = Some(format!("Launcher update failed: {error}"));
                }
                Msg::Checked(Ok(release)) => {
                    let launcher_note = self.launcher_note.take();
                    self.release = Some(release.clone());
                    let offered = github::has_asset(&release, self.build.asset());
                    if self.runtime_ready
                        && offered
                        && github::is_newer(&release.tag, self.installed_version.as_deref())
                    {
                        self.start_install(release, true);
                    } else if self.pending_setup {
                        self.pending_setup = false;
                        self.start_install(release, false);
                    } else {
                        self.phase = self.base_phase();
                        self.status_error = false;
                        self.status = if self.release_lacks_build(&release) {
                            self.unavailable_status(&release.tag)
                        } else if self.runtime_ready && self.game_ready {
                            "Up to date. Press Play when you are ready.".to_owned()
                        } else if self.runtime_ready {
                            "Runtime ready. Choose the folder containing the game.".to_owned()
                        } else {
                            format!(
                                "Latest release {} ready. Choose your game folder and press Setup.",
                                release.tag
                            )
                        };
                    }
                    if let Some(note) = launcher_note {
                        self.status = format!("{note}. {}", self.status);
                        self.status_error = true;
                    }
                }
                Msg::Checked(Err(error)) => {
                    self.release = Some(github::fallback());
                    self.phase = if self.runtime_ready {
                        self.base_phase()
                    } else {
                        Phase::Setup
                    };
                    self.pending_setup = false;
                    self.status_error = true;
                    self.status = format!(
                        "Could not check GitHub ({error}). Installed runtime stays playable."
                    );
                    if let Some(note) = self.launcher_note.take() {
                        self.status = format!("{note}. {}", self.status);
                    }
                }
                Msg::Progress(stage, fraction) => {
                    self.progress = Some((format!("{stage}  {:.0}%", fraction * 100.0), fraction));
                }
                Msg::Installed(build, tag) => {
                    self.progress = None;
                    let tag = install::installed_tag(build, &tag);
                    if let Err(error) = self.paths.set_installed_version(build, &tag) {
                        self.status_error = true;
                        self.status = format!("Installed, but could not save the version: {error}");
                    } else {
                        self.refresh();
                        self.phase = self.base_phase();
                        self.status_error = false;
                        self.status = if self.game_ready {
                            format!("{tag} installed. Press Play to start.")
                        } else {
                            "Runtime installed. Choose the folder containing the game.".to_owned()
                        };
                    }
                }
                Msg::Failed(error) => {
                    self.progress = None;
                    self.refresh();
                    self.phase = if self.runtime_ready {
                        self.base_phase()
                    } else {
                        Phase::Error
                    };
                    self.status_error = true;
                    self.status = format!("Install failed: {error}");
                }
            }
        }
        // The elevated nv-profile run is a separate process; re-read the
        // heap every two seconds until it is set (the UAC prompt can stay
        // open), or for 30 seconds if it was declined.
        if let Some(started) = self.larp_fix_pending {
            let now = std::time::Instant::now();
            if self.larp_fix_next.is_some_and(|next| now >= next) {
                let health = install::larp_health(&self.paths);
                let fixed = matches!(health.heap, Some(install::ShaderHeap::Set(_)));
                self.larp_health = Some(health);
                if fixed {
                    self.larp_fix_pending = None;
                    self.larp_fix_next = None;
                    self.larp_message = Some((
                        "Shader heap is set. Restart LARP for the driver to apply it.".to_owned(),
                        false,
                    ));
                } else if now.duration_since(started) >= Duration::from_secs(30) {
                    self.larp_fix_pending = None;
                    self.larp_fix_next = None;
                } else {
                    self.larp_fix_next = Some(now + Duration::from_secs(2));
                }
            }
        }
        ctx.request_repaint_after(Duration::from_millis(33));
    }

    fn start_check(&mut self) {
        if self.phase == Phase::Installing {
            return;
        }
        self.phase = Phase::Checking;
        self.status = "Checking GitHub for the latest release...".to_owned();
        self.status_error = false;
        self.progress = None;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let agent = github::agent();
            let result = github::latest(&agent).map_err(|error| error.to_string());
            // The launcher replaces itself before the runtime is considered:
            // a newer release may add builds or fix this UI, and the restarted
            // exe checks the runtime again. A failed download keeps this exe.
            if let Ok(release) = &result {
                if crate::selfupdate::available(release) {
                    let _ = tx.send(Msg::LauncherUpdating(release.tag.clone()));
                    if let Err(error) = crate::selfupdate::install(release) {
                        let _ = tx.send(Msg::LauncherFailed(error.to_string()));
                    }
                }
            }
            let _ = tx.send(Msg::Checked(result));
        });
    }

    fn start_install(&mut self, release: Release, automatic: bool) {
        if self.phase == Phase::Installing {
            return;
        }
        let build = self.build;
        if self.release_lacks_build(&release) {
            // The release does not carry this build. Do not start a download
            // that can only 404; keep the installed build playable.
            self.phase = self.base_phase();
            self.progress = None;
            self.pending_setup = false;
            self.status_error = false;
            self.status = self.unavailable_status(&release.tag);
            return;
        }
        self.phase = Phase::Installing;
        self.progress = Some(("Starting...".to_owned(), 0.0));
        self.status = if automatic {
            format!("Updating runtime to {}...", release.tag)
        } else {
            format!("Installing runtime {}...", release.tag)
        };
        self.status_error = false;
        let tx = self.tx.clone();
        let paths = self.paths.clone();
        std::thread::spawn(move || {
            let agent = github::agent();
            let mut progress = |stage: &'static str, fraction: f32| {
                let _ = tx.send(Msg::Progress(stage, fraction));
            };
            match install::install_release(&agent, &release, &paths, build, &mut progress) {
                Ok(()) => {
                    let _ = tx.send(Msg::Installed(build, release.tag));
                }
                Err(error) => {
                    let _ = tx.send(Msg::Failed(error.to_string()));
                }
            }
        });
    }

    fn choose_game(&mut self) -> bool {
        let Some(folder) = rfd::FileDialog::new()
            .set_title("Select the folder containing game_scarlett_master.exe")
            .pick_folder()
        else {
            return false;
        };
        if !Paths::is_game_dir(&folder) {
            self.status_error = true;
            self.status = format!(
                "{GAME_EXE} was not found in that folder. Select the folder that contains it."
            );
            return false;
        }
        if let Err(error) = self.paths.save_game_dir(&folder) {
            self.status_error = true;
            self.status = format!("Could not save the game folder: {error}");
            return false;
        }
        self.game_dir = Some(folder);
        self.game_ready = true;
        self.phase = self.base_phase();
        self.status_error = false;
        self.status = if self.runtime_ready {
            "Game folder saved. Press Play when you are ready.".to_owned()
        } else {
            "Game folder saved. Press Setup to install the runtime.".to_owned()
        };
        true
    }

    fn set_build(&mut self, build: Build) {
        if self.phase == Phase::Installing || build == self.build {
            return;
        }
        self.build = build;
        self.larp_health = None;
        self.larp_message = None;
        let saved = self.paths.save_build(build);
        self.refresh();
        self.phase = self.base_phase();
        match saved {
            Ok(()) if self.runtime_ready => {
                // Switching to a build that this release replaced (an old
                // Darner or Hydra) installs the current asset instead of
                // launching the stale binary.
                if let Some(release) = self.release.clone()
                    && github::is_newer(&release.tag, self.installed_version.as_deref())
                {
                    self.start_install(release, true);
                    return;
                }
                self.status_error = false;
                self.status = format!("{} selected. Press Play when you are ready.", build.label());
            }
            Ok(()) => {
                self.status_error = false;
                self.status = format!("{} selected. Press Setup to install it.", build.label());
            }
            Err(error) => {
                self.status_error = true;
                self.status = format!(
                    "{} selected, but the choice could not be saved: {error}",
                    build.label()
                );
            }
        }
    }

    fn primary_label(&self) -> (&'static str, bool) {
        match self.phase {
            Phase::Checking => ("CHECKING...", false),
            Phase::Setup => ("SETUP", true),
            Phase::Locate => ("LOCATE GAME", true),
            Phase::Ready => ("PLAY", true),
            Phase::Installing => ("INSTALLING...", false),
            Phase::Launching => ("STARTING...", false),
            Phase::Error => ("RETRY", true),
        }
    }

    fn on_primary(&mut self, ctx: &egui::Context) {
        match self.phase {
            Phase::Setup => {
                if !self.game_ready && !self.choose_game() {
                    return;
                }
                if let Some(release) = self.release.clone() {
                    self.start_install(release, false);
                } else {
                    self.pending_setup = true;
                    self.start_check();
                }
            }
            Phase::Locate => {
                self.choose_game();
            }
            Phase::Ready => self.play(ctx),
            Phase::Error => self.start_check(),
            Phase::Checking | Phase::Installing | Phase::Launching => {}
        }
    }

    fn play(&mut self, ctx: &egui::Context) {
        let Some(folder) = self
            .game_dir
            .clone()
            .filter(|folder| Paths::is_game_dir(folder))
        else {
            self.phase = Phase::Locate;
            self.game_ready = false;
            self.status = "Choose the folder containing the game first.".to_owned();
            self.status_error = true;
            return;
        };
        match install::launch(&self.paths, &folder, self.build) {
            Ok(()) => {
                self.phase = Phase::Launching;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(error) => {
                self.phase = Phase::Ready;
                self.status_error = true;
                self.status = format!("Could not start the game: {error}");
            }
        }
    }

    fn update_badge(&self) -> (String, Color32, String) {
        let installed = self
            .installed_version
            .clone()
            .unwrap_or_else(|| "not installed".to_owned());

        if self.phase == Phase::Checking {
            return (
                "CHECKING".to_owned(),
                CYAN,
                "Reading the public GitHub release feed...".to_owned(),
            );
        }
        if self.phase == Phase::Installing {
            let tag = self
                .release
                .as_ref()
                .map(|r| r.tag.clone())
                .unwrap_or_else(|| "runtime".to_owned());
            return (
                format!("INSTALLING {tag}"),
                PINK,
                if self.build.needs_d3d12() {
                    format!("Downloading {} and D3D12Core.dll", self.build.asset())
                } else {
                    format!("Downloading {} ({})", self.build.asset(), self.build.repo())
                },
            );
        }
        if let Some(release) = &self.release {
            if self.release_lacks_build(release) {
                return if self.runtime_ready {
                    (
                        format!("{} INSTALLED", self.build.label().to_uppercase()),
                        AMBER,
                        self.unavailable_status(&release.tag),
                    )
                } else {
                    (
                        "NOT AVAILABLE".to_owned(),
                        AMBER,
                        self.unavailable_status(&release.tag),
                    )
                };
            }
        }
        if !self.runtime_ready {
            return (
                format!("{} NOT INSTALLED", self.build.label()),
                AMBER,
                format!(
                    "Selected build: {} ({})",
                    self.build.label(),
                    self.build.asset()
                ),
            );
        }
        if let Some(release) = &self.release {
            if release.tag == "latest" {
                return (
                    "OFFLINE".to_owned(),
                    RED,
                    "GitHub check failed. Installed runtime remains playable.".to_owned(),
                );
            }
            // Every build, Darner included, ships from this repository's
            // releases, so a newer tag is an update for all of them. Gating
            // this on `is_victory` left Darner players shown "UP TO DATE"
            // while their runtime was behind.
            let newer = self.installed_version.is_none()
                || github::is_newer(&release.tag, self.installed_version.as_deref());
            if newer {
                return (
                    format!("UPDATE {}", release.tag),
                    AMBER,
                    format!("Installed: {installed} | Latest: {}", release.tag),
                );
            }
            // Name the build that is actually on disk: a local or pre-release
            // install can be newer than the public release tag.
            let shown = self.installed_version.as_deref().unwrap_or(&release.tag);
            return (
                format!("UP TO DATE  {shown}"),
                GREEN,
                format!("Installed: {installed} (current)"),
            );
        }
        if self.status_error {
            (
                "OFFLINE".to_owned(),
                RED,
                "GitHub check failed. Installed runtime remains playable.".to_owned(),
            )
        } else {
            (
                "CHECKING".to_owned(),
                CYAN,
                "Reading the public GitHub release feed...".to_owned(),
            )
        }
    }

    fn draw_header(&mut self, ui: &mut egui::Ui, rect: Rect, time: f32) {
        let painter = ui.painter();

        // Left: App icon badge + clean GTA VI title + subtitle
        let icon_size = 34.0;
        let icon_rect = Rect::from_min_size(
            egui::pos2(rect.left(), rect.center().y - icon_size * 0.5),
            Vec2::splat(icon_size),
        );
        if let Some(logo) = &self.logo {
            painter.rect_filled(
                icon_rect.expand(1.5),
                CornerRadius::same(9),
                Color32::from_rgba_unmultiplied(82, 229, 255, 55),
            );
            egui::Image::new(logo)
                .corner_radius(8.0)
                .paint_at(ui, icon_rect);
        } else {
            painter.rect_filled(icon_rect, CornerRadius::same(8), TILE_BG);
        }

        let title_x = icon_rect.right() + 12.0;
        let title_y = rect.center().y - 1.0;
        paint_clean_wordmark(painter, egui::pos2(title_x, title_y), time);

        // Subtle divider + subtitle tag next to title
        let title_galley = painter.layout_no_wrap(
            "LEONIDA BUNS MENU".to_owned(),
            display_font(30.0),
            TEXT_PRIMARY,
        );
        let sep_x = title_x + title_galley.size().x + 14.0;
        painter.line_segment(
            [
                egui::pos2(sep_x, rect.center().y - 9.0),
                egui::pos2(sep_x, rect.center().y + 9.0),
            ],
            Stroke::new(1.0_f32, DIVIDER),
        );
        painter.text(
            egui::pos2(sep_x + 12.0, rect.center().y),
            Align2::LEFT_CENTER,
            "GTA VI LAUNCHER  /  VICTORY-HYDRA",
            semibold_font(11.0),
            TEXT_MUTED,
        );

        // Right: Status pill + Check Updates + GitHub
        let (badge_text, badge_color, badge_tip) = self.update_badge();
        let checking = self.phase == Phase::Checking;
        let installing = self.phase == Phase::Installing;
        let mut trigger_check = false;

        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ghost_button(ui, "GITHUB", 78.0, 30.0, true, None)
                    .on_hover_text(REPO_PAGE)
                    .clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(REPO_PAGE));
                }

                ui.add_space(8.0);

                let check_label = if checking {
                    "CHECKING"
                } else {
                    "CHECK UPDATES"
                };
                if ghost_button(ui, check_label, 114.0, 30.0, !checking && !installing, None)
                    .on_hover_text("Check GitHub for a newer Victory-Hydra release")
                    .clicked()
                {
                    trigger_check = true;
                }

                ui.add_space(10.0);

                // Clean status capsule with vector LED dot
                let text_galley = ui.painter().layout_no_wrap(
                    badge_text.clone(),
                    semibold_font(11.0),
                    badge_color,
                );
                let pill_w = text_galley.size().x + 30.0;
                let (pill_rect, pill_resp) =
                    ui.allocate_exact_size(Vec2::new(pill_w, 28.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(
                    pill_rect,
                    CornerRadius::same(14),
                    Color32::from_rgba_unmultiplied(10, 15, 28, 215),
                );
                p.rect_filled(
                    pill_rect,
                    CornerRadius::same(14),
                    Color32::from_rgba_unmultiplied(
                        badge_color.r(),
                        badge_color.g(),
                        badge_color.b(),
                        26,
                    ),
                );
                p.rect_stroke(
                    pill_rect,
                    CornerRadius::same(14),
                    Stroke::new(
                        1.0_f32,
                        Color32::from_rgba_unmultiplied(
                            badge_color.r(),
                            badge_color.g(),
                            badge_color.b(),
                            95,
                        ),
                    ),
                    StrokeKind::Inside,
                );
                let pulse = (time * 2.4).sin() * 0.5 + 0.5;
                paint_status_dot(
                    p,
                    egui::pos2(pill_rect.left() + 13.0, pill_rect.center().y),
                    3.2,
                    badge_color,
                    0.5 + 0.5 * pulse,
                );
                p.text(
                    egui::pos2(pill_rect.left() + 22.0, pill_rect.center().y),
                    Align2::LEFT_CENTER,
                    badge_text,
                    semibold_font(11.0),
                    badge_color,
                );
                pill_resp.on_hover_text(badge_tip);
            });
        });

        if trigger_check {
            self.start_check();
        }
    }

    fn draw_banner(&self, ui: &mut egui::Ui, rect: Rect, time: f32) {
        let painter = ui.painter();
        let pulse = (time * 1.4).sin() * 0.5 + 0.5;

        // Subtle Vice dusk outer ambient aura (clean, never muddy)
        painter.rect_filled(
            rect.expand(4.0),
            CornerRadius::same(16),
            Color32::from_rgba_unmultiplied(255, 68, 154, (14.0 + 16.0 * pulse) as u8),
        );
        painter.rect_filled(
            rect.expand(2.0),
            CornerRadius::same(14),
            Color32::from_rgba_unmultiplied(74, 228, 250, (20.0 + 20.0 * pulse) as u8),
        );

        // Animated GIF hero image with crisp rounded corners
        if let Some(texture) = self.banner.as_ref().and_then(|banner| banner.frame(time)) {
            egui::Image::new(texture)
                .corner_radius(12.0)
                .paint_at(ui, rect);
        } else {
            painter.rect_filled(rect, CornerRadius::same(12), Color32::from_rgb(10, 18, 30));
        }

        // Subtle dark scrim along bottom edge matching the rounded bottom corners
        let scrim = Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 50.0), rect.max);
        paint_bottom_rounded_vertical_gradient(
            painter,
            scrim,
            12.0,
            Color32::from_rgba_unmultiplied(6, 9, 18, 0),
            Color32::from_rgba_unmultiplied(6, 9, 18, 195),
        );

        // Crisp subtle glass border over the rounded banner
        painter.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 34)),
            StrokeKind::Inside,
        );

        // Minimal corner badges inside bottom of banner
        let left_tag = "SERIES X  /  DIRECTX 12";
        paint_overlay_tag(
            painter,
            egui::pos2(rect.left() + 12.0, rect.bottom() - 12.0),
            Align2::LEFT_BOTTOM,
            left_tag,
            CYAN,
        );

        let right_tag = self
            .installed_version
            .clone()
            .unwrap_or_else(|| format!("v{}", crate::VERSION));
        paint_overlay_tag(
            painter,
            egui::pos2(rect.right() - 12.0, rect.bottom() - 12.0),
            Align2::RIGHT_BOTTOM,
            &right_tag,
            TEXT_PRIMARY,
        );
    }

    fn draw_installation_card(&mut self, ui: &mut egui::Ui, rect: Rect, time: f32) {
        paint_glass_card(ui.painter(), rect);

        let inner = rect.shrink2(Vec2::new(16.0, 12.0));
        let mut pick_game = false;

        let game_ready = self.game_ready;
        let runtime_ready = self.runtime_ready;
        let d3d12_ready = self.d3d12_ready;
        let build = self.build;
        let installed_ver = self.installed_version.clone();
        let full_path = self.game_dir.as_ref().map(|p| p.display().to_string());
        let short_path = full_path
            .as_deref()
            .map(|p| truncate_left(p, 32))
            .unwrap_or_else(|| "No game folder selected".to_owned());

        // Header strip
        let header_h = 22.0;
        let header_rect = Rect::from_min_size(inner.min, Vec2::new(inner.width(), header_h));
        paint_section_title(ui.painter(), header_rect.min, "INSTALLATION STATUS", PINK);

        ui.scope_builder(UiBuilder::new().max_rect(header_rect), |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Change")
                                .font(semibold_font(11.0))
                                .color(CYAN),
                        )
                        .frame(false),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Select the folder containing game_scarlett_master.exe")
                    .clicked()
                {
                    pick_game = true;
                }

                ui.add_space(6.0);

                let path_resp = ui.label(
                    egui::RichText::new(short_path)
                        .font(FontId::monospace(10.5))
                        .color(if game_ready { TEXT_MUTED } else { AMBER }),
                );
                if let Some(full) = &full_path {
                    path_resp.on_hover_text(full);
                }
            });
        });

        let sep_y = header_rect.bottom() + 6.0;
        ui.painter().line_segment(
            [
                egui::pos2(inner.left(), sep_y),
                egui::pos2(inner.right(), sep_y),
            ],
            Stroke::new(1.0_f32, DIVIDER),
        );

        // Status tiles: the two install checks across the top, the selected
        // build spanning the bottom. The build selector itself sits in the
        // launch dock, directly above the Play button.
        let grid_top = sep_y + 8.0;
        let grid_h = (inner.bottom() - grid_top).max(60.0);
        let gap_x = 10.0;
        let gap_y = 8.0;
        let tile_w = (inner.width() - gap_x) * 0.5;
        let tile_h = (grid_h - gap_y) * 0.5;

        let runtime_val = match (&installed_ver, runtime_ready) {
            (Some(v), true) => v.clone(),
            (None, true) => "READY".to_owned(),
            _ => "MISSING".to_owned(),
        };

        let pulse = (time * 2.0).sin() * 0.5 + 0.5;
        let checks = [
            (
                "Game Folder",
                if game_ready { "READY" } else { "NOT SET" },
                if game_ready { GREEN } else { AMBER },
            ),
            (
                if build.needs_d3d12() {
                    "DirectX 12"
                } else {
                    "Translator"
                },
                if !build.needs_d3d12() {
                    "BUNDLED"
                } else if d3d12_ready {
                    "READY"
                } else {
                    "MISSING"
                },
                if d3d12_ready { GREEN } else { AMBER },
            ),
        ];
        for (idx, (label, value, color)) in checks.iter().enumerate() {
            let tile_rect = Rect::from_min_size(
                egui::pos2(inner.left() + idx as f32 * (tile_w + gap_x), grid_top),
                Vec2::new(tile_w, tile_h),
            );
            paint_status_tile(ui.painter(), tile_rect, label, value, *color, pulse);
        }

        let build_rect = Rect::from_min_size(
            egui::pos2(inner.left(), grid_top + tile_h + gap_y),
            Vec2::new(inner.width(), tile_h),
        );
        paint_status_tile(
            ui.painter(),
            build_rect,
            build.label(),
            &runtime_val,
            if runtime_ready { GREEN } else { AMBER },
            pulse,
        );

        if pick_game {
            self.choose_game();
        }
    }

    fn draw_keybinds_card(&mut self, ui: &mut egui::Ui, rect: Rect, time: f32) {
        let painter = ui.painter().clone();
        paint_glass_card(&painter, rect);

        let inner = rect.shrink2(Vec2::new(16.0, 14.0));
        let larp = self.build == Build::Larp;

        // Card Header
        let header_h = 30.0;
        paint_section_title(
            &painter,
            inner.min,
            if larp {
                "LARP CONTROLS"
            } else {
                "CONTROLS & KEYBINDS"
            },
            CYAN,
        );

        // The remapper entry point: a big green button that pulses, with a
        // small red NEW tag, so it is easy to find after an update.
        let pulse = (time * 4.0).sin() * 0.5 + 0.5;
        let button_rect = Rect::from_min_size(
            egui::pos2(inner.right() - 108.0, inner.top() - 2.0),
            Vec2::new(108.0, 28.0),
        );
        let response = ui
            .allocate_rect(button_rect, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Change or switch off the Buns world hotkeys");
        painter.rect_filled(
            button_rect.expand(3.0),
            CornerRadius::same(9),
            Color32::from_rgba_unmultiplied(66, 235, 168, (24.0 + 52.0 * pulse) as u8),
        );
        painter.rect_filled(
            button_rect,
            CornerRadius::same(7),
            Color32::from_rgb(
                (36.0 + 26.0 * pulse) as u8,
                (188.0 + 38.0 * pulse) as u8,
                (118.0 + 28.0 * pulse) as u8,
            ),
        );
        painter.rect_stroke(
            button_rect,
            CornerRadius::same(7),
            Stroke::new(1.0_f32, GREEN),
            StrokeKind::Inside,
        );
        painter.text(
            button_rect.center(),
            Align2::CENTER_CENTER,
            "REMAP",
            semibold_font(13.0),
            TEXT_DARK,
        );
        let badge = Rect::from_min_size(
            egui::pos2(button_rect.right() - 34.0, button_rect.top() - 7.0),
            Vec2::new(34.0, 13.0),
        );
        painter.rect_filled(badge, CornerRadius::same(4), RED);
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            "NEW",
            semibold_font(8.5),
            Color32::WHITE,
        );
        if response.clicked() {
            self.keybinds_open = true;
            self.keybind_note = None;
        }

        let mut y = inner.top() + header_h + 6.0;
        painter.line_segment(
            [egui::pos2(inner.left(), y), egui::pos2(inner.right(), y)],
            Stroke::new(1.0_f32, DIVIDER),
        );
        y += 10.0;

        // Every hotkey fits in two columns, so the whole feature list stays
        // on the card. Row height is shared with the menu rows above.
        let hotkey_cells: Vec<(String, &'static str)> = if larp {
            vec![
                (Hotkey::God.display(&self.keybinds), "God mode"),
                (Hotkey::Noclip.display(&self.keybinds), "No-clip"),
                (Hotkey::Waypoint.display(&self.keybinds), "Waypoint"),
                ("F10 / F".to_owned(), "Settings"),
                ("Space".to_owned(), "Narration"),
            ]
        } else {
            Hotkey::ALL
                .into_iter()
                .map(|action| (action.display(&self.keybinds), action.short()))
                .collect()
        };
        let hotkey_rows = hotkey_cells.len().div_ceil(2);
        let fixed_overhead = 18.0 + 18.0 + 18.0 + 14.0 + 14.0 + 30.0;
        let remaining_for_rows = (inner.bottom() - y - fixed_overhead).max(200.0);
        let row_h = (remaining_for_rows / (5 + hotkey_rows) as f32).clamp(20.0, 27.5);

        // Section 1: Menu & Input
        paint_group_label(
            &painter,
            egui::pos2(inner.left(), y),
            if larp { "BUNS MENU" } else { "MENU & INPUT" },
        );
        y += 18.0;

        const MENU_KEYS: &[(&str, &str)] = &[
            ("F1 / F8", "Open or close Buns Menu"),
            ("Arrows + Enter", "Navigate pages and select"),
            ("Esc / Backspace", "Go back or close menu"),
            ("F5 (in menu)", "Switch menu / game input"),
            ("~ / F2 / Win", "Lock or unlock mouse look"),
        ];
        const LARP_MENU_KEYS: &[(&str, &str)] = &[
            ("F8", "Open or close Buns Menu"),
            ("Arrows + Enter", "Navigate pages and select"),
            ("Esc / Backspace", "Go back or close menu"),
            ("F5 (in menu)", "Switch menu / game input"),
            ("LB + RB", "Controller opens or closes it"),
        ];
        for (key, desc) in if larp { LARP_MENU_KEYS } else { MENU_KEYS } {
            let row_rect =
                Rect::from_min_size(egui::pos2(inner.left(), y), Vec2::new(inner.width(), row_h));
            paint_keybind_row(&painter, row_rect, key, desc);
            y += row_h;
        }

        y += 6.0;
        painter.line_segment(
            [egui::pos2(inner.left(), y), egui::pos2(inner.right(), y)],
            Stroke::new(1.0_f32, DIVIDER),
        );
        y += 8.0;

        // Section 2: Feature Hotkeys, two compact columns so every one fits.
        paint_group_label(
            &painter,
            egui::pos2(inner.left(), y),
            if larp {
                "BUNS + LARP KEYS"
            } else {
                "FEATURE HOTKEYS"
            },
        );
        y += 18.0;

        let col_gap = 8.0;
        let col_w = (inner.width() - col_gap) * 0.5;
        for (index, (key, desc)) in hotkey_cells.iter().enumerate() {
            let col = (index % 2) as f32;
            let row = (index / 2) as f32;
            let cell = Rect::from_min_size(
                egui::pos2(inner.left() + col * (col_w + col_gap), y + row * row_h),
                Vec2::new(col_w, row_h),
            );
            paint_keybind_row(&painter, cell, key, desc);
        }
        y += hotkey_rows as f32 * row_h;

        y += 6.0;
        painter.line_segment(
            [egui::pos2(inner.left(), y), egui::pos2(inner.right(), y)],
            Stroke::new(1.0_f32, DIVIDER),
        );
        y += 8.0;

        // Section 3: Controller compact strip
        paint_group_label(
            &painter,
            egui::pos2(inner.left(), y),
            "CONTROLLER (XINPUT)",
        );
        y += 18.0;

        let strip_h = (inner.bottom() - y).clamp(24.0, 30.0);
        let gap = 8.0;
        let avail = inner.width() - gap * 2.0;
        let pad_items = [
            ("LB + RB", "Menu", 0.34_f32),
            ("D-Pad + A", "Select", 0.41_f32),
            ("B", "Back", 0.25_f32),
        ];
        let mut cx = inner.left();
        for (btn, act, weight) in pad_items {
            let w = (avail * weight).round();
            let cell = Rect::from_min_size(egui::pos2(cx, y), Vec2::new(w, strip_h));
            paint_controller_pill(&painter, cell, btn, act);
            cx += w + gap;
        }
    }

    fn draw_launch_dock(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, rect: Rect, time: f32) {
        let painter = ui.painter();

        // Dock container with subtle neon top highlight
        painter.rect_filled(rect, CornerRadius::same(12), SURFACE_DOCK);
        painter.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(1.0_f32, BORDER_SUBTLE),
            StrokeKind::Inside,
        );
        // Thin accent gradient shimmer on the top border
        let top_line = Rect::from_min_max(
            egui::pos2(rect.left() + 14.0, rect.top()),
            egui::pos2(rect.right() - 14.0, rect.top() + 1.5),
        );
        paint_horizontal_gradient(
            painter,
            top_line,
            Color32::from_rgba_unmultiplied(255, 68, 154, 90),
            Color32::from_rgba_unmultiplied(74, 228, 250, 120),
        );

        let inner = rect.shrink2(Vec2::new(16.0, 12.0));

        // Right side: the build selector sits directly above Play.
        let hero_w = 192.0;
        let sec_w = 128.0;
        let saves_w = 84.0;
        let btn_h = 46.0;
        let btn_y = inner.bottom() - btn_h;
        let combo_h = 26.0;
        let combo_rect = Rect::from_min_size(
            egui::pos2(inner.right() - hero_w, btn_y - 6.0 - combo_h),
            Vec2::new(hero_w, combo_h),
        );

        let hero_rect = Rect::from_min_size(
            egui::pos2(inner.right() - hero_w, btn_y),
            Vec2::new(hero_w, btn_h),
        );
        let game_dir_rect = Rect::from_min_size(
            egui::pos2(hero_rect.left() - 10.0 - sec_w, btn_y),
            Vec2::new(sec_w, btn_h),
        );
        let saves_rect = Rect::from_min_size(
            egui::pos2(game_dir_rect.left() - 10.0 - saves_w, btn_y),
            Vec2::new(saves_w, btn_h),
        );
        let install_dir_rect = Rect::from_min_size(
            egui::pos2(saves_rect.left() - 8.0 - sec_w, btn_y),
            Vec2::new(sec_w, btn_h),
        );
        // Larp only: the mid-game close and the NVIDIA shader-heap fix. It
        // sits above SAVES in the dock's free top band, so the status text
        // keeps its width.
        let larp_fix_rect = Rect::from_min_size(
            egui::pos2(saves_rect.left(), btn_y - 6.0 - 26.0),
            Vec2::new(saves_w, 26.0),
        );

        // Left side: Status + progress or metadata
        let left_w = (install_dir_rect.left() - inner.left() - 18.0).max(160.0);
        let dot_color = if self.status_error {
            RED
        } else if self.phase == Phase::Installing {
            PINK
        } else if self.phase == Phase::Checking {
            CYAN
        } else if self.phase == Phase::Ready {
            GREEN
        } else {
            AMBER
        };

        let status_y = inner.center().y - 9.0;
        let pulse = (time * 2.2).sin() * 0.5 + 0.5;
        paint_status_dot(
            painter,
            egui::pos2(inner.left() + 5.0, status_y),
            3.8,
            dot_color,
            0.55 + 0.45 * pulse,
        );

        let status_text = truncate_right(&self.status, 46);
        painter.text(
            egui::pos2(inner.left() + 17.0, status_y),
            Align2::LEFT_CENTER,
            status_text,
            semibold_font(12.5),
            if self.status_error { RED } else { TEXT_PRIMARY },
        );

        let bottom_y = inner.center().y + 11.0;
        if let Some((prog_label, fraction)) = &self.progress {
            let bar_rect = Rect::from_min_size(
                egui::pos2(inner.left(), bottom_y - 7.0),
                Vec2::new((left_w - 110.0).max(120.0), 12.0),
            );
            paint_progress_bar(painter, bar_rect, *fraction);
            painter.text(
                egui::pos2(bar_rect.right() + 10.0, bottom_y - 1.0),
                Align2::LEFT_CENTER,
                prog_label,
                semibold_font(10.5),
                TEXT_SECONDARY,
            );
        } else {
            let ver = crate::VERSION;
            painter.text(
                egui::pos2(inner.left() + 17.0, bottom_y),
                Align2::LEFT_CENTER,
                format!(
                    "Buns Menu v{ver}  /  {}  /  Series X  /  GPL-3.0",
                    self.build.label()
                ),
                FontId::proportional(11.0),
                TEXT_MUTED,
            );
        }

        // Build selector, directly above the Play button. Each row carries
        // the age of that build's GitHub asset, and the menu opens with a
        // Build Name / Days Old header.
        let mut chosen_build = None;
        let combo_width = (combo_rect.width() - 12.0).max(80.0);
        let row_width = combo_width.max(190.0);
        let selected_build = self.build;
        let ages: Vec<(Build, Option<u64>)> = Build::ALL
            .iter()
            .map(|build| {
                let age = self
                    .release
                    .as_ref()
                    .and_then(|release| release.asset_age_days(build.asset()));
                (*build, age)
            })
            .collect();
        ui.scope_builder(UiBuilder::new().max_rect(combo_rect), |ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                egui::ComboBox::from_id_salt("build-select")
                    .width(combo_width)
                    .selected_text(
                        egui::RichText::new(selected_build.label())
                            .font(semibold_font(11.0))
                            .color(TEXT_PRIMARY),
                    )
                    .show_ui(ui, |ui| {
                        ui.set_min_width(row_width);
                        let (header, _) =
                            ui.allocate_exact_size(Vec2::new(row_width, 20.0), Sense::hover());
                        let painter = ui.painter();
                        painter.rect_filled(
                            header,
                            CornerRadius::same(4),
                            Color32::from_rgba_unmultiplied(10, 15, 28, 190),
                        );
                        painter.text(
                            egui::pos2(header.left() + 7.0, header.center().y),
                            Align2::LEFT_CENTER,
                            "Build Name",
                            semibold_font(10.0),
                            TEXT_MUTED,
                        );
                        painter.text(
                            egui::pos2(header.right() - 7.0, header.center().y),
                            Align2::RIGHT_CENTER,
                            "Days Old",
                            semibold_font(10.0),
                            TEXT_MUTED,
                        );
                        painter.line_segment(
                            [
                                egui::pos2(header.center().x, header.top() + 3.0),
                                egui::pos2(header.center().x, header.bottom() - 3.0),
                            ],
                            Stroke::new(1.0_f32, DIVIDER),
                        );
                        ui.add_space(3.0);
                        for (option, age) in &ages {
                            let selected = *option == selected_build;
                            let (row, response) =
                                ui.allocate_exact_size(Vec2::new(row_width, 24.0), Sense::click());
                            let fill = if selected {
                                Color32::from_rgba_unmultiplied(74, 228, 250, 44)
                            } else if response.hovered() {
                                TILE_HOVER
                            } else {
                                Color32::TRANSPARENT
                            };
                            ui.painter().rect_filled(row, CornerRadius::same(4), fill);
                            ui.painter().text(
                                egui::pos2(row.left() + 7.0, row.center().y),
                                Align2::LEFT_CENTER,
                                option.label(),
                                semibold_font(11.0),
                                if selected { CYAN } else { TEXT_PRIMARY },
                            );
                            ui.painter().text(
                                egui::pos2(row.right() - 7.0, row.center().y),
                                Align2::RIGHT_CENTER,
                                age_label(*age),
                                semibold_font(10.5),
                                if selected { CYAN } else { TEXT_SECONDARY },
                            );
                            let response = response.on_hover_text(option.description());
                            if response.clicked() {
                                chosen_build = Some(*option);
                                ui.close_menu();
                            }
                        }
                    });
            });
        });
        if let Some(chosen) = chosen_build {
            self.set_build(chosen);
        }

        // Interactive buttons
        if secondary_dock_button(ui, install_dir_rect, "INSTALL FOLDER")
            .on_hover_text(format!("Open {}", self.paths.root.display()))
            .clicked()
        {
            let _ = install::open_folder(&self.paths.root);
        }

        if self.build == Build::Larp
            && secondary_dock_button(ui, larp_fix_rect, "LARP FIX")
                .on_hover_text("Why LARP closes mid-game, and the one-click NVIDIA shader-heap fix")
                .clicked()
        {
            self.larp_fix_open = true;
            self.larp_message = None;
            self.larp_health = Some(install::larp_health(&self.paths));
        }

        let game_tip = self
            .game_dir
            .as_ref()
            .map(|p| format!("Current: {}", p.display()))
            .unwrap_or_else(|| "Select the folder containing game_scarlett_master.exe".to_owned());
        if secondary_dock_button(ui, game_dir_rect, "GAME FOLDER")
            .on_hover_text(game_tip)
            .clicked()
        {
            self.choose_game();
        }

        let saves_tip = format!(
            "Save library: export, import or load a save. Shared folder: {}",
            self.paths.save_root().display()
        );
        if secondary_dock_button(ui, saves_rect, "SAVES")
            .on_hover_text(saves_tip)
            .clicked()
        {
            self.saves_open = true;
            self.library.refresh(&self.paths);
        }

        let (label, enabled) = self.primary_label();
        let show_play_icon = self.phase == Phase::Ready;
        let accent_pink = matches!(self.phase, Phase::Setup | Phase::Locate | Phase::Error);
        if hero_play_button(
            ui,
            hero_rect,
            label,
            enabled,
            show_play_icon,
            accent_pink,
            time,
        )
        .clicked()
        {
            self.on_primary(ctx);
        }
    }

    /// The save window: the current save, export/import and the library list.
    fn draw_saves_window(&mut self, ctx: &egui::Context) {
        if !self.saves_open {
            return;
        }
        let mut open = true;
        egui::Window::new("Save Library")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(540.0)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("ONE SAVE FOR EVERY BUILD")
                        .font(semibold_font(11.0))
                        .color(CYAN),
                );
                let summary = paths::save_progress_summary(&self.paths.save_root())
                    .unwrap_or_else(|| "No save yet. Play once to create one.".to_owned());
                ui.label(egui::RichText::new(summary).size(14.0).color(TEXT_PRIMARY));
                ui.label(
                    egui::RichText::new(self.paths.save_root().display().to_string())
                        .font(FontId::monospace(9.5))
                        .color(TEXT_MUTED),
                );

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .button("EXPORT ZIP")
                        .on_hover_text("Zip the current save into the library to share it")
                        .clicked()
                    {
                        match self.library.export(&self.paths) {
                            Ok(zip) => {
                                if let Err(error) = install::reveal(&zip) {
                                    self.library.report_error(error);
                                }
                            }
                            Err(error) => self.library.report_error(format!("Export failed: {error}")),
                        }
                    }
                    if ui
                        .button("IMPORT ZIP...")
                        .on_hover_text("Copy a save zip you downloaded into the library")
                        .clicked()
                        && let Some(file) = rfd::FileDialog::new()
                            .add_filter("Save zip", &["zip"])
                            .pick_file()
                        && let Err(error) = self.library.import(&self.paths, &file)
                    {
                        self.library.report_error(format!("Import failed: {error}"));
                    }
                    if ui.button("OPEN LIBRARY").clicked() {
                        let _ = install::open_folder(&self.paths.library_dir());
                    }
                    if ui
                        .button("OPEN SAVE FOLDER")
                        .on_hover_text("Open the shared folder every build reads and writes")
                        .clicked()
                    {
                        let _ = install::open_folder(&self.paths.save_root());
                    }
                });

                ui.separator();

                if let Some(target) = self.library.pending.clone() {
                    let selected = self
                        .library
                        .entries
                        .iter()
                        .find(|entry| entry.path == target)
                        .cloned();
                    if let Some(entry) = selected {
                        ui.label(
                            egui::RichText::new(format!("Load {}?", entry.name))
                                .font(semibold_font(13.0))
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            egui::RichText::new(format!(
                                "{}  ({})",
                                entry.summary,
                                entry.kind.label()
                            ))
                            .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            egui::RichText::new(
                                "This merges the selected save into your current save. \
                                 Close the game first. Your current save is kept as a \
                                 backup folder.",
                            )
                            .color(TEXT_MUTED),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.button("LOAD SAVE").clicked() {
                                if install::runtime_running() {
                                    self.library
                                        .report_error("Close the game before loading a save.");
                                } else if let Err(error) =
                                    self.library.load(&self.paths, &target)
                                {
                                    self.library
                                        .report_error(format!("Load failed: {error}"));
                                }
                                self.library.pending = None;
                            }
                            if ui.button("CANCEL").clicked() {
                                self.library.pending = None;
                            }
                        });
                    } else {
                        self.library.pending = None;
                    }
                } else {
                    ui.label(
                        egui::RichText::new("SAVE LIBRARY")
                            .font(semibold_font(11.0))
                            .color(PINK),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Drop save zips (or folders) into the library and press Refresh. \
                             Each one is a save you can load.",
                        )
                        .small()
                        .color(TEXT_MUTED),
                    );
                    ui.add_space(4.0);
                    if ui.button("REFRESH").clicked() {
                        self.library.refresh(&self.paths);
                    }
                    egui::ScrollArea::vertical()
                        .max_height(210.0)
                        .show(ui, |ui| {
                            if self.library.entries.is_empty() {
                                ui.label(
                                    egui::RichText::new("No shared saves yet.")
                                        .color(TEXT_MUTED),
                                );
                            }
                            let mut load = None;
                            for entry in &self.library.entries {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(&entry.name).color(TEXT_PRIMARY),
                                    );
                                    ui.label(
                                        egui::RichText::new(entry.kind.label())
                                            .small()
                                            .color(TEXT_MUTED),
                                    );
                                    ui.label(
                                        egui::RichText::new(&entry.summary)
                                            .small()
                                            .color(TEXT_SECONDARY),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add_enabled(
                                                    entry.usable,
                                                    egui::Button::new("LOAD"),
                                                )
                                                .clicked()
                                            {
                                                load = Some(entry.path.clone());
                                            }
                                        },
                                    );
                                });
                            }
                            if let Some(path) = load {
                                self.library.pending = Some(path);
                            }
                        });
                }

                if let Some(status) = &self.library.status {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(status)
                            .small()
                            .color(if self.library.status_error { RED } else { GREEN }),
                    );
                }
            });
        if !open {
            self.saves_open = false;
        }
    }

    /// The keybind remapper: every feature with an ON/OFF switch and a key.
    fn draw_keybinds_window(&mut self, ctx: &egui::Context) {
        if !self.keybinds_open {
            return;
        }
        let mut open = true;
        egui::Window::new("Keybind Remapper")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(720.0)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("FEATURE HOTKEYS")
                        .font(semibold_font(11.0))
                        .color(CYAN),
                );
                ui.label(
                    egui::RichText::new(
                        "Switch any feature ON or OFF. Click its name, then click a key below. \
                         OFF features do not listen to any key.",
                    )
                    .color(TEXT_SECONDARY),
                );
                ui.add_space(6.0);

                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for group in ["PLAYER", "VEHICLE", "WORLD"] {
                            ui.label(
                                egui::RichText::new(group)
                                    .font(semibold_font(10.0))
                                    .color(TEXT_MUTED),
                            );
                            egui::Grid::new(group)
                                .num_columns(3)
                                .spacing([10.0, 5.0])
                                .show(ui, |ui| {
                                    for action in Hotkey::ALL
                                        .into_iter()
                                        .filter(|action| action.group() == group)
                                    {
                                        self.keybind_row(ui, action);
                                    }
                                });
                            ui.add_space(5.0);
                        }
                    });

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(6.0);

                let target = self.keybind_target;
                ui.label(
                    egui::RichText::new(format!(
                        "CLICK A KEY FOR {}",
                        target.label().to_uppercase()
                    ))
                    .font(semibold_font(11.0))
                    .color(PINK),
                );
                ui.label(
                    egui::RichText::new(
                        "The key is saved at once. F1 and F8 stay with the Buns Menu. \
                         Modifier keys, Esc, Enter, Backspace and the arrow keys cannot be hotkeys.",
                    )
                    .small()
                    .color(TEXT_MUTED),
                );
                ui.add_space(6.0);

                self.draw_keyboard(ui);

                ui.add_space(8.0);
                if let Some((note, error)) = &self.keybind_note {
                    ui.label(egui::RichText::new(note).color(if *error { RED } else { GREEN }));
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("RESET DEFAULTS").clicked() {
                        self.keybinds = Hotkeys::default();
                        self.keybind_target = Hotkey::God;
                        self.persist_keybinds("Default keys restored.".to_owned());
                    }
                    ui.label(
                        egui::RichText::new("Changes apply the next time you press Play.")
                            .small()
                            .color(TEXT_MUTED),
                    );
                });
            });
        if !open {
            self.keybinds_open = false;
        }
    }

    /// One action row: name, its key, and an ON/OFF switch.
    fn keybind_row(&mut self, ui: &mut egui::Ui, action: Hotkey) {
        let selected = self.keybind_target == action;
        let label = egui::RichText::new(action.label())
            .font(semibold_font(13.0))
            .color(if selected { CYAN } else { TEXT_PRIMARY });
        if ui
            .selectable_label(selected, label)
            .on_hover_text(action.hint())
            .clicked()
        {
            self.keybind_target = action;
        }

        let key = action.key(&self.keybinds);
        let on = !key.is_empty();
        let key_text = if on { key.to_owned() } else { "OFF".to_owned() };
        let key_button = egui::Button::new(
            egui::RichText::new(key_text)
                .font(FontId::monospace(12.0))
                .color(if on { CYAN } else { TEXT_MUTED }),
        )
        .min_size(Vec2::new(104.0, 26.0));
        if ui.add(key_button).on_hover_text(action.hint()).clicked() {
            self.keybind_target = action;
        }

        let toggle = egui::Button::new(
            egui::RichText::new(if on { "ON" } else { "OFF" })
                .font(semibold_font(10.0))
                .color(if on { TEXT_DARK } else { TEXT_MUTED }),
        )
        .min_size(Vec2::new(48.0, 26.0))
        .fill(if on { GREEN } else { TILE_BG });
        if ui
            .add(toggle)
            .on_hover_text(if on {
                "Switch this hotkey off"
            } else {
                "Switch this hotkey on"
            })
            .clicked()
        {
            self.keybind_target = action;
            if on {
                action.key_mut(&mut self.keybinds).clear();
                self.persist_keybinds(format!("{} is off.", action.label()));
            } else {
                let default = action.default_key();
                let key = if default.is_empty() {
                    action.suggested_key(&self.keybinds)
                } else {
                    Some(default)
                };
                match key {
                    None => {
                        self.keybind_note = Some((
                            format!("No free key for {}. Pick one below.", action.label()),
                            true,
                        ));
                    }
                    Some(key) => {
                        if let Some(other) = action.other_uses(&self.keybinds, key) {
                            self.keybind_note = Some((
                                format!(
                                    "{key} is used by {}. Pick another key below.",
                                    other.label()
                                ),
                                true,
                            ));
                        } else {
                            *action.key_mut(&mut self.keybinds) = key.to_owned();
                            self.persist_keybinds(format!(
                                "{} is on with {}.",
                                action.label(),
                                key_cap_label(key)
                            ));
                        }
                    }
                }
            }
        }
        ui.end_row();
    }

    /// A full keyboard. Click a key to give it to the selected action.
    fn draw_keyboard(&mut self, ui: &mut egui::Ui) {
        let old_spacing = ui.spacing().item_spacing;
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);

        // Function row.
        ui.horizontal(|ui| {
            self.key_cap(ui, "Esc", 40.0, false, "Menu key");
            for n in 1..=12 {
                let label = format!("F{n}");
                self.key_cap(ui, &label, 36.0, true, "");
            }
        });
        // Number row.
        ui.horizontal(|ui| {
            self.key_cap(ui, "Backtick", 36.0, true, "");
            for n in 1..=9 {
                self.key_cap(ui, &n.to_string(), 36.0, true, "");
            }
            self.key_cap(ui, "0", 36.0, true, "");
            self.key_cap(ui, "Minus", 36.0, true, "");
            self.key_cap(ui, "Equals", 36.0, true, "");
            self.key_cap(ui, "Backspace", 64.0, false, "Menu key");
        });
        // Top letter row.
        ui.horizontal(|ui| {
            self.key_cap(ui, "Tab", 56.0, true, "");
            for label in ["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"] {
                self.key_cap(ui, label, 36.0, true, "");
            }
            self.key_cap(ui, "OpenBracket", 36.0, true, "");
            self.key_cap(ui, "CloseBracket", 36.0, true, "");
            self.key_cap(ui, "Backslash", 48.0, true, "");
        });
        // Home row.
        ui.horizontal(|ui| {
            self.key_cap(ui, "Caps", 64.0, false, "Modifier key");
            for label in ["A", "S", "D", "F", "G", "H", "J", "K", "L"] {
                self.key_cap(ui, label, 36.0, true, "");
            }
            self.key_cap(ui, "Semicolon", 36.0, true, "");
            self.key_cap(ui, "Quote", 36.0, true, "");
            self.key_cap(ui, "Enter", 64.0, false, "Menu key");
        });
        // Bottom letter row.
        ui.horizontal(|ui| {
            self.key_cap(ui, "Shift", 84.0, false, "Modifier key");
            for label in ["Z", "X", "C", "V", "B", "N", "M"] {
                self.key_cap(ui, label, 36.0, true, "");
            }
            self.key_cap(ui, "Comma", 36.0, true, "");
            self.key_cap(ui, "Period", 36.0, true, "");
            self.key_cap(ui, "Slash", 36.0, true, "");
            self.key_cap(ui, "Shift", 84.0, false, "Modifier key");
        });
        // Space bar row.
        ui.horizontal(|ui| {
            self.key_cap(ui, "Ctrl", 56.0, false, "Modifier key");
            self.key_cap(ui, "Win", 40.0, false, "Modifier key");
            self.key_cap(ui, "Alt", 40.0, false, "Modifier key");
            self.key_cap(ui, "Space", 240.0, true, "");
            self.key_cap(ui, "Alt", 40.0, false, "Modifier key");
            self.key_cap(ui, "Win", 40.0, false, "Modifier key");
            self.key_cap(ui, "Menu", 40.0, false, "Modifier key");
            self.key_cap(ui, "Ctrl", 56.0, false, "Modifier key");
        });
        // Navigation cluster.
        ui.horizontal(|ui| {
            self.key_cap(ui, "Insert", 52.0, true, "");
            self.key_cap(ui, "Home", 52.0, true, "");
            self.key_cap(ui, "PageUp", 52.0, true, "");
            self.key_cap(ui, "Delete", 52.0, true, "");
            self.key_cap(ui, "End", 52.0, true, "");
            self.key_cap(ui, "PageDown", 52.0, true, "");
            self.key_cap(ui, "ArrowUp", 40.0, false, "Menu key");
            self.key_cap(ui, "ArrowLeft", 40.0, false, "Menu key");
            self.key_cap(ui, "ArrowDown", 40.0, false, "Menu key");
            self.key_cap(ui, "ArrowRight", 40.0, false, "Menu key");
        });

        ui.spacing_mut().item_spacing = old_spacing;
    }

    /// One key cap. `bindable` is false for keys that cannot be hotkeys.
    fn key_cap(&mut self, ui: &mut egui::Ui, label: &str, width: f32, bindable: bool, why: &str) {
        let target = self.keybind_target;
        let display = key_cap_label(label);
        let current = target.key(&self.keybinds).eq_ignore_ascii_case(label);
        let text = egui::RichText::new(display)
            .font(FontId::monospace(if display.chars().count() > 2 {
                9.5
            } else {
                11.0
            }))
            .color(if current { TEXT_DARK } else { TEXT_PRIMARY });
        let mut button = egui::Button::new(text).min_size(Vec2::new(width, 30.0));
        if current {
            button = button.fill(GREEN);
        }
        let response = ui.add_enabled(bindable, button);
        let response = if bindable {
            if menu_key(label) {
                response.on_hover_text("Buns Menu key")
            } else if why.is_empty() {
                response.on_hover_text(format!("Use {display} for {}", target.label()))
            } else {
                response.on_hover_text(why)
            }
        } else {
            response.on_hover_text(why)
        };
        if response.clicked() {
            if menu_key(label) {
                self.keybind_note = Some((
                    format!("{display} opens the Buns Menu. Pick another key."),
                    true,
                ));
            } else if let Some(other) = target.other_uses(&self.keybinds, label) {
                self.keybind_note = Some((
                    format!("{display} is used by {}.", other.label()),
                    true,
                ));
            } else {
                *target.key_mut(&mut self.keybinds) = label.to_owned();
                self.persist_keybinds(format!(
                    "{} is now {display}. It applies the next time you press Play.",
                    target.label()
                ));
            }
        }
    }

    /// Saves the keybinds and shows the result in the keybind window.
    fn persist_keybinds(&mut self, message: String) {
        match self.paths.save_hotkeys(&self.keybinds) {
            Ok(()) => self.keybind_note = Some((message, false)),
            Err(error) => {
                self.keybind_note = Some((format!("Could not save the keybinds: {error:#}"), true))
            }
        }
    }

    /// Larp's mid-game close: the NVIDIA shader heap its own docs name as the
    /// cause, the last crash it recorded, and the elevated one-click fix.
    fn draw_larp_fix_window(&mut self, ctx: &egui::Context) {
        if !self.larp_fix_open {
            return;
        }
        let mut open = true;
        egui::Window::new("LARP Fix")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(560.0)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("LARP CLOSES MID-GAME?")
                        .font(semibold_font(11.0))
                        .color(AMBER),
                );
                ui.label(
                    egui::RichText::new(
                        "Larp's crash log records DXGI_ERROR_DEVICE_REMOVED (0x887A0005). \
                         On NVIDIA cards that is usually the driver's 512 MiB shader heap \
                         filling up after a few minutes of play -- not the game or the Buns menu.",
                    )
                    .color(TEXT_SECONDARY),
                );
                ui.add_space(8.0);

                if let Some(health) = &self.larp_health {
                    match &health.heap {
                        Some(install::ShaderHeap::Default) => {
                            ui.label(
                                egui::RichText::new(
                                    "NVIDIA shader heap: 512 MiB (driver default) - NOT FIXED",
                                )
                                .color(AMBER),
                            );
                        }
                        Some(install::ShaderHeap::Set(mb)) => {
                            ui.label(
                                egui::RichText::new(format!(
                                    "NVIDIA shader heap: {mb} MiB - FIXED"
                                ))
                                .color(GREEN),
                            );
                        }
                        Some(install::ShaderHeap::Unknown(reason)) => {
                            ui.label(
                                egui::RichText::new(format!(
                                    "NVIDIA shader heap: not readable ({reason})"
                                ))
                                .color(TEXT_MUTED),
                            );
                        }
                        None => {}
                    }
                    if matches!(health.heap, Some(install::ShaderHeap::Default)) {
                        ui.add_space(6.0);
                        if ui.button("FIX: SET SHADER HEAP TO 2048 MiB").clicked() {
                            match install::apply_larp_shader_heap(&self.paths, 2048) {
                                Ok(()) => {
                                    self.larp_message = Some((
                                        "Windows is asking for Administrator approval. \
                                         Restart LARP after it finishes."
                                            .to_owned(),
                                        false,
                                    ));
                                    let now = std::time::Instant::now();
                                    self.larp_fix_pending = Some(now);
                                    self.larp_fix_next = Some(now + Duration::from_secs(2));
                                }
                                Err(error) => {
                                    self.larp_message =
                                        Some((format!("Could not start the fix: {error}"), true));
                                }
                            }
                        }
                        ui.label(
                            egui::RichText::new(
                                "Windows asks once (UAC). LARP must be restarted for the \
                                 driver to apply it.",
                            )
                            .small()
                            .color(TEXT_MUTED),
                        );
                    }

                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("LAST LARP CRASH")
                            .font(semibold_font(11.0))
                            .color(PINK),
                    );
                    if let Some(crash) = &health.crash {
                        ui.label(
                            egui::RichText::new(format!(
                                "{}  /  {}",
                                crash_age(crash.unix),
                                if crash.device_removed {
                                    "GPU device removed (0x887A0005)"
                                } else {
                                    "see crashes.log"
                                }
                            ))
                            .color(if crash.device_removed {
                                AMBER
                            } else {
                                TEXT_SECONDARY
                            }),
                        );
                        ui.label(
                            egui::RichText::new(truncate_text(&crash.reason, 420))
                                .font(FontId::monospace(9.5))
                                .color(TEXT_MUTED),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("No crash recorded in the shared save folder.")
                                .color(TEXT_MUTED),
                        );
                    }
                } else {
                    ui.label(
                        egui::RichText::new("Reading LARP's NVIDIA profile...").color(TEXT_MUTED),
                    );
                }

                if let Some((message, error)) = &self.larp_message {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(message).color(if *error { RED } else { GREEN }));
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("REFRESH").clicked() {
                        self.larp_health = Some(install::larp_health(&self.paths));
                    }
                    if ui.button("OPEN CRASH LOG").clicked() {
                        let log = self.paths.save_root().join("crashes.log");
                        if log.is_file() {
                            let _ = install::reveal(&log);
                        } else {
                            let _ = install::open_folder(&self.paths.save_root());
                        }
                    }
                    if ui.button("OPEN LARP FOLDER").clicked() {
                        let _ = install::open_folder(&self.paths.build_dir(Build::Larp));
                    }
                });
            });
        if !open {
            self.larp_fix_open = false;
        }
    }
}

impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);

        let panel = egui::CentralPanel::default().frame(egui::Frame::NONE.fill(BG_TOP));
        panel.show(ctx, |ui| {
            let full = ui.max_rect();
            let time = ctx.input(|input| input.time) as f32;

            // Continuous atmospheric GTA VI twilight scene across the entire window
            paint_scene(ui.painter(), full, time);

            // Deterministic zero-scroll layout inside clean outer margins
            let content = full.shrink2(Vec2::new(22.0, 18.0));
            let header_h = 42.0;
            let dock_h = 102.0;
            let gap = 14.0;

            let header_rect =
                Rect::from_min_size(content.min, Vec2::new(content.width(), header_h));
            let dock_rect = Rect::from_min_size(
                egui::pos2(content.left(), content.bottom() - dock_h),
                Vec2::new(content.width(), dock_h),
            );
            let body_rect = Rect::from_min_max(
                egui::pos2(content.left(), header_rect.bottom() + gap),
                egui::pos2(content.right(), dock_rect.top() - gap),
            );

            // Split body: Left (Hero GIF + Installation Status) | Right (Keybinds)
            let col_gap = 16.0;
            let left_w = ((body_rect.width() - col_gap) * 0.545).round();
            let right_w = body_rect.width() - col_gap - left_w;

            // Compute exact 16:9 banner height capped so installation card always gets >= 124px
            let max_banner_h = (body_rect.height() - gap - 126.0).max(200.0);
            let banner_h = (left_w * 9.0 / 16.0).round().min(max_banner_h);

            let banner_rect = Rect::from_min_size(body_rect.min, Vec2::new(left_w, banner_h));
            let install_rect = Rect::from_min_max(
                egui::pos2(body_rect.left(), banner_rect.bottom() + gap),
                egui::pos2(body_rect.left() + left_w, body_rect.bottom()),
            );
            let right_rect = Rect::from_min_size(
                egui::pos2(body_rect.left() + left_w + col_gap, body_rect.top()),
                Vec2::new(right_w, body_rect.height()),
            );

            self.draw_header(ui, header_rect, time);
            self.draw_banner(ui, banner_rect, time);
            self.draw_installation_card(ui, install_rect, time);
            self.draw_keybinds_card(ui, right_rect, time);
            self.draw_launch_dock(ui, ctx, dock_rect, time);
        });

        self.draw_saves_window(ctx);
        self.draw_keybinds_window(ctx);
        self.draw_larp_fix_window(ctx);
    }
}

// ---------------------------------------------------------------------------
// Custom painted widgets & typography
// ---------------------------------------------------------------------------

fn configure_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_TOP;
    visuals.panel_fill = BG_TOP;
    visuals.hyperlink_color = CYAN;
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(74, 228, 250, 60);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);
    ctx.set_visuals(visuals);
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    // Embedded condensed GTA-style display font
    fonts.font_data.insert(
        "bebas-neue".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/BebasNeue-Regular.ttf")).into(),
    );
    fonts.families.insert(
        egui::FontFamily::Name(DISPLAY_FONT.into()),
        vec!["bebas-neue".to_owned()],
    );

    // Runtime Windows system fonts for ultra-crisp native typography (graceful fallback on CI/Linux)
    let mut semibold_chain = Vec::new();
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert(
            "segoe-ui".to_owned(),
            egui::FontData::from_owned(bytes).into(),
        );
        if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            fam.insert(0, "segoe-ui".to_owned());
        }
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\seguisb.ttf") {
        fonts.font_data.insert(
            "segoe-ui-sb".to_owned(),
            egui::FontData::from_owned(bytes).into(),
        );
        semibold_chain.push("segoe-ui-sb".to_owned());
    }
    if let Some(prop) = fonts.families.get(&egui::FontFamily::Proportional) {
        semibold_chain.extend(prop.iter().cloned());
    }
    fonts
        .families
        .insert(egui::FontFamily::Name(SEMIBOLD_FONT.into()), semibold_chain);

    for candidate in [
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\consola.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(candidate) {
            fonts.font_data.insert(
                "win-mono".to_owned(),
                egui::FontData::from_owned(bytes).into(),
            );
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                fam.insert(0, "win-mono".to_owned());
            }
            break;
        }
    }

    ctx.set_fonts(fonts);
}

/// Whether a key already belongs to the menu itself and must stay free.
fn menu_key(key: &str) -> bool {
    key.eq_ignore_ascii_case("F8") || key.eq_ignore_ascii_case("F1")
}

/// The short label printed on a key cap.
fn key_cap_label(label: &str) -> &str {
    match label {
        "Backtick" => "`",
        "Minus" => "-",
        "Equals" => "=",
        "OpenBracket" => "[",
        "CloseBracket" => "]",
        "Backslash" => "\\",
        "Semicolon" => ";",
        "Quote" => "'",
        "Comma" => ",",
        "Period" => ".",
        "Slash" => "/",
        "PageUp" => "PgUp",
        "PageDown" => "PgDn",
        "Insert" => "Ins",
        "Delete" => "Del",
        "ArrowUp" => "↑",
        "ArrowDown" => "↓",
        "ArrowLeft" => "←",
        "ArrowRight" => "→",
        other => other,
    }
}

/// The build menu's right-hand column: GitHub's asset age in whole days.
fn age_label(age: Option<u64>) -> String {
    match age {
        Some(1) => "(1 day)".to_owned(),
        Some(days) => format!("({days} days)"),
        None => "(—)".to_owned(),
    }
}

fn display_font(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name(DISPLAY_FONT.into()))
}

fn semibold_font(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name(SEMIBOLD_FONT.into()))
}

fn paint_clean_wordmark(painter: &egui::Painter, left_center: Pos2, time: f32) {
    let text = "LEONIDA BUNS MENU";
    let font = display_font(30.0);
    let pulse = (time * 1.3).sin() * 0.5 + 0.5;

    // Subtle soft magenta/cyan ambient edge behind the letters
    painter.text(
        left_center + Vec2::new(-1.0, 0.5),
        Align2::LEFT_CENTER,
        text,
        font.clone(),
        Color32::from_rgba_unmultiplied(255, 68, 154, (45.0 + 25.0 * pulse) as u8),
    );
    painter.text(
        left_center + Vec2::new(1.0, 0.5),
        Align2::LEFT_CENTER,
        text,
        font.clone(),
        Color32::from_rgba_unmultiplied(74, 228, 250, (45.0 + 25.0 * pulse) as u8),
    );
    // Razor-sharp foreground wordmark
    painter.text(left_center, Align2::LEFT_CENTER, text, font, TEXT_PRIMARY);
}

fn paint_glass_card(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, CornerRadius::same(12), SURFACE);
    painter.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        StrokeKind::Inside,
    );
}

fn paint_section_title(painter: &egui::Painter, top_left: Pos2, title: &str, accent: Color32) {
    let bar = Rect::from_min_size(top_left + Vec2::new(0.0, 4.0), Vec2::new(3.0, 14.0));
    painter.rect_filled(bar, CornerRadius::same(2), accent);
    painter.text(
        top_left + Vec2::new(10.0, 11.0),
        Align2::LEFT_CENTER,
        title,
        display_font(18.0),
        TEXT_PRIMARY,
    );
}

fn paint_group_label(painter: &egui::Painter, top_left: Pos2, label: &str) {
    painter.text(
        top_left + Vec2::new(0.0, 7.0),
        Align2::LEFT_CENTER,
        label,
        semibold_font(10.0),
        TEXT_MUTED,
    );
}

fn paint_status_dot(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    color: Color32,
    glow_strength: f32,
) {
    painter.circle_filled(
        center,
        radius * 2.2,
        Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            (38.0 * glow_strength) as u8,
        ),
    );
    painter.circle_filled(center, radius, color);
}

fn paint_status_tile(
    painter: &egui::Painter,
    rect: Rect,
    label: &str,
    value: &str,
    color: Color32,
    pulse: f32,
) {
    painter.rect_filled(rect, CornerRadius::same(8), TILE_BG);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(120, 170, 200, 24)),
        StrokeKind::Inside,
    );

    let cy = rect.center().y;
    paint_status_dot(
        painter,
        egui::pos2(rect.left() + 14.0, cy),
        3.3,
        color,
        0.5 + 0.5 * pulse,
    );
    painter.text(
        egui::pos2(rect.left() + 26.0, cy),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        TEXT_SECONDARY,
    );
    painter.text(
        egui::pos2(rect.right() - 12.0, cy),
        Align2::RIGHT_CENTER,
        value,
        semibold_font(11.5),
        color,
    );
}

fn paint_keybind_row(painter: &egui::Painter, rect: Rect, key: &str, action: &str) {
    let cy = rect.center().y;
    let key_font = FontId::monospace(10.8);
    let galley = painter.layout_no_wrap(key.to_owned(), key_font.clone(), CYAN);
    let cap_w = (galley.size().x + 14.0).max(34.0);
    let cap_h = (rect.height() - 5.0).clamp(18.0, 22.0);
    let cap_rect = Rect::from_min_size(
        egui::pos2(rect.left(), cy - cap_h * 0.5),
        Vec2::new(cap_w, cap_h),
    );

    painter.rect_filled(
        cap_rect,
        CornerRadius::same(5),
        Color32::from_rgba_unmultiplied(74, 228, 250, 18),
    );
    painter.rect_stroke(
        cap_rect,
        CornerRadius::same(5),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(74, 228, 250, 72)),
        StrokeKind::Inside,
    );
    painter.text(
        cap_rect.center(),
        Align2::CENTER_CENTER,
        key,
        key_font,
        CYAN,
    );

    painter.text(
        egui::pos2(rect.right(), cy),
        Align2::RIGHT_CENTER,
        action,
        FontId::proportional(12.0),
        TEXT_SECONDARY,
    );
}

fn paint_controller_pill(painter: &egui::Painter, rect: Rect, button: &str, action: &str) {
    painter.rect_filled(rect, CornerRadius::same(7), TILE_BG);
    painter.rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 68, 154, 48)),
        StrokeKind::Inside,
    );
    let cy = rect.center().y;
    painter.text(
        egui::pos2(rect.left() + 10.0, cy),
        Align2::LEFT_CENTER,
        button,
        FontId::monospace(10.5),
        PINK,
    );
    painter.text(
        egui::pos2(rect.right() - 10.0, cy),
        Align2::RIGHT_CENTER,
        action,
        FontId::proportional(11.5),
        TEXT_SECONDARY,
    );
}

fn paint_overlay_tag(
    painter: &egui::Painter,
    anchor: Pos2,
    align: Align2,
    text: &str,
    color: Color32,
) {
    let font = semibold_font(10.0);
    let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), color);
    let pad = Vec2::new(8.0, 4.0);
    let size = galley.size() + pad * 2.0;
    let rect = align.anchor_size(anchor, size);
    painter.rect_filled(
        rect,
        CornerRadius::same(6),
        Color32::from_rgba_unmultiplied(7, 10, 20, 195),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
        StrokeKind::Inside,
    );
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, color);
}

fn paint_progress_bar(painter: &egui::Painter, rect: Rect, fraction: f32) {
    let frac = fraction.clamp(0.0, 1.0);
    painter.rect_filled(rect, CornerRadius::same(6), TILE_BG);
    if frac > 0.01 {
        let fill_w = (rect.width() * frac).max(12.0);
        let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
        paint_rounded_horizontal_gradient(painter, fill_rect, 6.0, CYAN, PINK);
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        StrokeKind::Inside,
    );
}

fn ghost_button(
    ui: &mut egui::Ui,
    label: &str,
    width: f32,
    height: f32,
    enabled: bool,
    accent: Option<Color32>,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    let response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };

    let hovered = enabled && response.hovered();
    let fill = if !enabled {
        Color32::from_rgba_unmultiplied(15, 22, 36, 120)
    } else if hovered {
        TILE_HOVER
    } else {
        TILE_BG
    };
    let stroke_color = if !enabled {
        Color32::from_rgba_unmultiplied(100, 130, 155, 28)
    } else if hovered {
        accent.unwrap_or(BORDER_BRIGHT)
    } else {
        BORDER_SUBTLE
    };
    let text_color = if !enabled {
        TEXT_MUTED
    } else if hovered {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, stroke_color),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        semibold_font(11.0),
        text_color,
    );
    response
}

fn secondary_dock_button(ui: &mut egui::Ui, rect: Rect, label: &str) -> egui::Response {
    let response = ui
        .allocate_rect(rect, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = response.hovered();
    let painter = ui.painter();

    painter.rect_filled(
        rect,
        CornerRadius::same(9),
        if hovered { TILE_HOVER } else { TILE_BG },
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(
            1.0_f32,
            if hovered {
                BORDER_BRIGHT
            } else {
                BORDER_SUBTLE
            },
        ),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        semibold_font(11.5),
        if hovered {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
    );
    response
}

fn hero_play_button(
    ui: &mut egui::Ui,
    rect: Rect,
    label: &str,
    enabled: bool,
    show_play_icon: bool,
    accent_pink: bool,
    time: f32,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.allocate_rect(rect, sense);
    let response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };

    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let painter = ui.painter();

    if !enabled {
        painter.rect_filled(
            rect,
            CornerRadius::same(10),
            Color32::from_rgba_unmultiplied(24, 34, 52, 200),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0_f32, BORDER_SUBTLE),
            StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            display_font(22.0),
            TEXT_MUTED,
        );
        return response;
    }

    let (left_c, right_c, glow_c) = if accent_pink {
        (PINK, CORAL, PINK)
    } else {
        (AQUA, CYAN, CYAN)
    };

    // Subtle animated outer neon glow
    let pulse = (time * 2.2).sin() * 0.5 + 0.5;
    let glow_alpha = if hovered {
        72
    } else {
        (26.0 + 22.0 * pulse) as u8
    };
    painter.rect_filled(
        rect.expand(if hovered { 4.0 } else { 3.0 }),
        CornerRadius::same(13),
        Color32::from_rgba_unmultiplied(glow_c.r(), glow_c.g(), glow_c.b(), glow_alpha),
    );

    // Base rounded fill + smooth GPU horizontal gradient inside
    let left_fill = if pressed {
        mix(left_c, TEXT_DARK, 0.14)
    } else if hovered {
        mix(left_c, Color32::WHITE, 0.16)
    } else {
        left_c
    };
    let right_fill = if pressed {
        mix(right_c, TEXT_DARK, 0.14)
    } else if hovered {
        mix(right_c, Color32::WHITE, 0.16)
    } else {
        right_c
    };

    paint_rounded_horizontal_gradient(painter, rect, 10.0, left_fill, right_fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(
            1.2_f32,
            Color32::from_rgba_unmultiplied(255, 255, 255, if hovered { 160 } else { 90 }),
        ),
        StrokeKind::Inside,
    );

    // Crisp label (+ painted play triangle for READY state)
    let font = display_font(25.0);
    if show_play_icon {
        let galley = painter.layout_no_wrap(label.to_owned(), font.clone(), TEXT_DARK);
        let tri_w = 11.0;
        let gap = 9.0;
        let total_w = tri_w + gap + galley.size().x;
        let start_x = rect.center().x - total_w * 0.5;
        let cy = rect.center().y;
        let tri = vec![
            egui::pos2(start_x, cy - 7.0),
            egui::pos2(start_x + tri_w, cy),
            egui::pos2(start_x, cy + 7.0),
        ];
        painter.add(Shape::convex_polygon(tri, TEXT_DARK, Stroke::NONE));
        painter.text(
            egui::pos2(start_x + tri_w + gap, cy + 0.5),
            Align2::LEFT_CENTER,
            label,
            font,
            TEXT_DARK,
        );
    } else {
        painter.text(
            rect.center() + Vec2::new(0.0, 0.5),
            Align2::CENTER_CENTER,
            label,
            font,
            TEXT_DARK,
        );
    }

    response
}

// ---------------------------------------------------------------------------
// Atmospheric Vice City twilight background (GPU smooth gradients + subtle motion)
// ---------------------------------------------------------------------------

fn paint_scene(painter: &egui::Painter, rect: Rect, time: f32) {
    // 1. Silky smooth multi-stop GPU sky gradient (zero banding)
    let y_mid = rect.top() + rect.height() * 0.44;
    let y_hor = rect.top() + rect.height() * 0.72;
    paint_vertical_gradient(
        painter,
        Rect::from_min_max(rect.min, egui::pos2(rect.right(), y_mid)),
        BG_TOP,
        BG_MID,
    );
    paint_vertical_gradient(
        painter,
        Rect::from_min_max(
            egui::pos2(rect.left(), y_mid),
            egui::pos2(rect.right(), y_hor),
        ),
        BG_MID,
        BG_HORIZON,
    );
    paint_vertical_gradient(
        painter,
        Rect::from_min_max(egui::pos2(rect.left(), y_hor), rect.max),
        BG_HORIZON,
        BG_BOTTOM,
    );

    // 2. Silky smooth radial dusk glows (zero concentric ring banding)
    let breathe = (time * 0.65).sin() * 0.5 + 0.5;
    let sun = egui::pos2(
        rect.left() + rect.width() * 0.78,
        rect.top() + rect.height() * 0.24,
    );
    paint_radial_glow(painter, sun, 340.0, PINK, 24.0 + 10.0 * breathe);
    paint_radial_glow(painter, sun, 210.0, CORAL, 26.0 + 10.0 * breathe);
    paint_radial_glow(painter, sun, 110.0, AMBER, 22.0 + 8.0 * breathe);

    let cool = egui::pos2(
        rect.left() + rect.width() * 0.14,
        rect.top() + rect.height() * 0.86,
    );
    paint_radial_glow(painter, cool, 300.0, AQUA, 22.0 + 8.0 * breathe);

    // 3. Subtle animated synthwave horizon glow + gently moving water/grid lines
    let horizon_y = rect.top() + rect.height() * 0.72;
    painter.line_segment(
        [
            egui::pos2(rect.left(), horizon_y),
            egui::pos2(rect.right(), horizon_y),
        ],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 80, 165, 32)),
    );
    let scroll = (time * 0.14) % 1.0;
    for i in 0..9 {
        let t = ((i as f32 + scroll) / 9.0).clamp(0.0, 1.0);
        let depth = t * t;
        let y = horizon_y + 8.0 + depth * (rect.bottom() - horizon_y - 8.0);
        let alpha = (6.0 + 18.0 * (1.0 - t)) as u8;
        painter.line_segment(
            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(74, 228, 250, alpha),
            ),
        );
    }

    // 4. Tasteful silhouetted palms framing only the outer left/right edges
    palm_silhouette(
        painter,
        egui::pos2(rect.left() + 18.0, rect.bottom() + 26.0),
        rect.height() * 0.44,
        time,
        0.3,
        1.0,
    );
    palm_silhouette(
        painter,
        egui::pos2(rect.right() - 18.0, rect.bottom() + 22.0),
        rect.height() * 0.48,
        time,
        2.1,
        -1.0,
    );

    // 5. Fine drifting neon bokeh embers
    for i in 0..22u32 {
        let seed = hash01(i.wrapping_add(17));
        let drift = (time * (0.012 + seed * 0.024) + seed) % 1.0;
        let x = rect.left()
            + hash01(i.wrapping_mul(7).wrapping_add(3)) * rect.width()
            + (time * 0.35 + seed * TAU).sin() * 10.0;
        let y = rect.bottom() - drift * rect.height();
        let radius = 0.9 + hash01(i.wrapping_mul(11).wrapping_add(5)) * 1.4;
        let twinkle = 0.3 + 0.7 * (time * (0.6 + seed * 0.8) + seed * TAU).sin().abs();
        let alpha = (twinkle * 0.45 * 255.0) as u8;
        let color = if i % 3 == 0 { PINK } else { CYAN };
        painter.circle_filled(
            egui::pos2(x, y),
            radius * 2.8,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha / 6),
        );
        painter.circle_filled(
            egui::pos2(x, y),
            radius,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
        );
    }
}

fn palm_silhouette(
    painter: &egui::Painter,
    base: Pos2,
    height: f32,
    time: f32,
    phase: f32,
    side: f32,
) {
    let dark = Color32::from_rgba_unmultiplied(4, 7, 16, 150);
    let sway = (time * 0.45 + phase).sin() * 0.028;
    let mut trunk = Vec::with_capacity(12);
    for i in 0..=11 {
        let t = i as f32 / 11.0;
        let x = base.x + side * (t * t * 14.0 + (time * 0.3 + phase + t).sin() * t * 3.5);
        let y = base.y - height * t;
        trunk.push(egui::pos2(x, y));
    }
    painter.add(Shape::line(trunk.clone(), Stroke::new(6.0_f32, dark)));
    let Some(&top) = trunk.last() else {
        return;
    };
    for i in 0..6 {
        let angle = -2.65 + i as f32 * 0.48 + sway;
        let dir = Vec2::new(angle.cos() * side, angle.sin());
        let end = top + dir * height * 0.30;
        let control = top + dir * height * 0.16 + Vec2::new(0.0, -height * 0.06);
        let mut frond = Vec::with_capacity(10);
        for j in 0..=9 {
            let t = j as f32 / 9.0;
            let p = quadratic(top, control, end, t);
            frond.push(p + Vec2::new(0.0, (t * PI + phase).sin() * 1.5));
        }
        painter.add(Shape::line(frond, Stroke::new(3.2_f32, dark)));
    }
}

fn paint_vertical_gradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    let uv = egui::epaint::WHITE_UV;
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.left_top(),
        uv,
        color: top,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.right_top(),
        uv,
        color: top,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.right_bottom(),
        uv,
        color: bottom,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.left_bottom(),
        uv,
        color: bottom,
    });
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

fn paint_horizontal_gradient(painter: &egui::Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = egui::Mesh::default();
    let uv = egui::epaint::WHITE_UV;
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.left_top(),
        uv,
        color: left,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.right_top(),
        uv,
        color: right,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.right_bottom(),
        uv,
        color: right,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.left_bottom(),
        uv,
        color: left,
    });
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Multi-ring smooth radial falloff glow using GPU vertex interpolation (no visible ring edges).
fn paint_radial_glow(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    color: Color32,
    peak_alpha: f32,
) {
    let segs: u32 = 40;
    let rings: &[(f32, f32)] = &[(0.32, 0.62), (0.66, 0.20), (1.0, 0.0)];
    let uv = egui::epaint::WHITE_UV;
    let mut mesh = egui::Mesh::default();

    let rgba = |factor: f32| {
        Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            (peak_alpha * factor).clamp(0.0, 255.0) as u8,
        )
    };

    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv,
        color: rgba(1.0),
    });

    for &(r_frac, a_frac) in rings {
        let r = radius * r_frac;
        let c = rgba(a_frac);
        for s in 0..segs {
            let ang = TAU * s as f32 / segs as f32;
            mesh.vertices.push(egui::epaint::Vertex {
                pos: center + Vec2::new(ang.cos() * r, ang.sin() * r),
                uv,
                color: c,
            });
        }
    }

    // Center fan to ring 0
    for s in 0..segs {
        let next = (s + 1) % segs;
        mesh.add_triangle(0, 1 + s, 1 + next);
    }
    // Ring-to-ring quads
    for ring in 0..(rings.len() as u32 - 1) {
        let inner_base = 1 + ring * segs;
        let outer_base = 1 + (ring + 1) * segs;
        for s in 0..segs {
            let next = (s + 1) % segs;
            mesh.add_triangle(inner_base + s, outer_base + s, outer_base + next);
            mesh.add_triangle(inner_base + s, outer_base + next, inner_base + next);
        }
    }

    painter.add(Shape::mesh(mesh));
}

/// GPU-interpolated horizontal gradient clipped accurately to a rounded rectangle.
fn paint_rounded_horizontal_gradient(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    left: Color32,
    right: Color32,
) {
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let steps = 6;
    let mut pts = Vec::with_capacity((steps + 1) * 4);
    let corners = [
        (egui::pos2(rect.right() - r, rect.top() + r), -PI * 0.5, 0.0),
        (
            egui::pos2(rect.right() - r, rect.bottom() - r),
            0.0,
            PI * 0.5,
        ),
        (egui::pos2(rect.left() + r, rect.bottom() - r), PI * 0.5, PI),
        (egui::pos2(rect.left() + r, rect.top() + r), PI, PI * 1.5),
    ];
    for (c, start, end) in corners {
        for i in 0..=steps {
            let a = start + (end - start) * (i as f32 / steps as f32);
            pts.push(c + Vec2::new(a.cos() * r, a.sin() * r));
        }
    }

    let w = rect.width().max(1.0);
    let uv = egui::epaint::WHITE_UV;
    let mut mesh = egui::Mesh::default();
    let center = rect.center();
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv,
        color: mix(left, right, 0.5),
    });
    for p in &pts {
        let t = ((p.x - rect.left()) / w).clamp(0.0, 1.0);
        mesh.vertices.push(egui::epaint::Vertex {
            pos: *p,
            uv,
            color: mix(left, right, t),
        });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(Shape::mesh(mesh));
}

/// Vertical gradient whose bottom two corners follow a rounded radius (for hero image scrims).
fn paint_bottom_rounded_vertical_gradient(
    painter: &egui::Painter,
    rect: Rect,
    bottom_radius: f32,
    top: Color32,
    bottom: Color32,
) {
    let r = bottom_radius.min(rect.width() * 0.5).min(rect.height());
    let steps = 6;
    let mut pts = Vec::with_capacity(2 + (steps + 1) * 2);
    pts.push(rect.left_top());
    pts.push(rect.right_top());
    for (c, start, end) in [
        (
            egui::pos2(rect.right() - r, rect.bottom() - r),
            0.0,
            PI * 0.5,
        ),
        (egui::pos2(rect.left() + r, rect.bottom() - r), PI * 0.5, PI),
    ] {
        for i in 0..=steps {
            let a = start + (end - start) * (i as f32 / steps as f32);
            pts.push(c + Vec2::new(a.cos() * r, a.sin() * r));
        }
    }

    let h = rect.height().max(1.0);
    let uv = egui::epaint::WHITE_UV;
    let mut mesh = egui::Mesh::default();
    let lerp_rgba = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        let l = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
        Color32::from_rgba_unmultiplied(
            l(top.r(), bottom.r()),
            l(top.g(), bottom.g()),
            l(top.b(), bottom.b()),
            l(top.a(), bottom.a()),
        )
    };
    let center = rect.center();
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv,
        color: lerp_rgba(0.5),
    });
    for p in &pts {
        let t = ((p.y - rect.top()) / h).clamp(0.0, 1.0);
        mesh.vertices.push(egui::epaint::Vertex {
            pos: *p,
            uv,
            color: lerp_rgba(t),
        });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(Shape::mesh(mesh));
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
}

fn hash01(i: u32) -> f32 {
    let mut x = i.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    x = ((x >> ((x >> 28).wrapping_add(4))) ^ x).wrapping_mul(277_803_737);
    x = (x >> 22) ^ x;
    (x & 0xFFFF) as f32 / 65_535.0
}

fn quadratic(a: Pos2, b: Pos2, c: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    egui::pos2(
        u * u * a.x + 2.0 * u * t * b.x + t * t * c.x,
        u * u * a.y + 2.0 * u * t * b.y + t * t * c.y,
    )
}

/// A character-safe cut for a long log line.
fn truncate_text(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    format!("{}...", text.chars().take(max_chars).collect::<String>())
}

/// "just now", "12 min ago", "3 h ago", "2 days ago" for a crash stamp.
fn crash_age(unix: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(unix);
    let seconds = now.saturating_sub(unix);
    if seconds < 90 {
        "just now".to_owned()
    } else if seconds < 3_600 {
        format!("{} min ago", seconds / 60)
    } else if seconds < 86_400 {
        format!("{} h ago", seconds / 3_600)
    } else {
        format!("{} days ago", seconds / 86_400)
    }
}

fn truncate_left(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    let keep = max_chars.saturating_sub(3);
    let tail: String = text.chars().skip(count - keep).collect();
    format!("...{tail}")
}

fn truncate_right(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    let keep = max_chars.saturating_sub(3);
    let head: String = text.chars().take(keep).collect();
    format!("{head}...")
}

// ---------------------------------------------------------------------------
// Embedded animated GIF banner & icon loader
// ---------------------------------------------------------------------------

struct Banner {
    frames: Vec<egui::TextureHandle>,
    fps: f32,
}

impl Banner {
    fn frame(&self, time: f32) -> Option<&egui::TextureHandle> {
        if self.frames.is_empty() {
            return None;
        }
        let at = ((time.max(0.0) * self.fps) as usize) % self.frames.len();
        self.frames.get(at)
    }
}

fn load_banner(cc: &eframe::CreationContext<'_>) -> Option<Banner> {
    use image::AnimationDecoder as _;
    use image::codecs::gif::GifDecoder;

    let bytes = include_bytes!("../../../docs/banner.gif");
    if let Ok(decoder) = GifDecoder::new(std::io::Cursor::new(bytes))
        && let Ok(decoded) = decoder.into_frames().collect_frames()
    {
        let mut frames = Vec::with_capacity(decoded.len().min(48));
        for (index, frame) in decoded.into_iter().take(48).enumerate() {
            let picture = frame.into_buffer();
            let pixels = egui::ColorImage::from_rgba_unmultiplied(
                [picture.width() as usize, picture.height() as usize],
                picture.as_raw(),
            );
            frames.push(cc.egui_ctx.load_texture(
                format!("launcher-banner-{index}"),
                pixels,
                egui::TextureOptions::LINEAR,
            ));
        }
        if !frames.is_empty() {
            return Some(Banner { frames, fps: 10.0 });
        }
    }

    let image = image::load_from_memory(include_bytes!("../../../docs/banner.jpg")).ok()?;
    let image = image.to_rgba8();
    let pixels = egui::ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    );
    Some(Banner {
        frames: vec![cc.egui_ctx.load_texture(
            "launcher-banner",
            pixels,
            egui::TextureOptions::LINEAR,
        )],
        fps: 1.0,
    })
}

fn load_logo(cc: &eframe::CreationContext<'_>) -> Option<egui::TextureHandle> {
    let image = image::load_from_memory(include_bytes!("../assets/buns-icon.png"))
        .ok()?
        .to_rgba8();
    let pixels = egui::ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    );
    Some(
        cc.egui_ctx
            .load_texture("launcher-logo", pixels, egui::TextureOptions::LINEAR),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::AnimationDecoder as _;
    use image::codecs::gif::GifDecoder;

    #[test]
    fn every_remappable_key_has_an_egui_name() {
        for (label, _) in paths::REMAP_KEYS {
            assert!(
                egui::Key::from_name(label).is_some(),
                "{label} must be capturable"
            );
        }
    }

    #[test]
    fn keybind_rows_hide_or_name_their_key() {
        let keys = Hotkeys {
            god: "F5".to_owned(),
            noclip: String::new(),
            waypoint: "PageUp".to_owned(),
            ..Hotkeys::default()
        };
        assert_eq!(Hotkey::God.display(&keys), "F5");
        assert_eq!(Hotkey::Noclip.display(&keys), "OFF");
        assert_eq!(Hotkey::Waypoint.display(&keys), "PageUp");
    }

    #[test]
    fn a_key_already_in_use_is_named() {
        let keys = Hotkeys {
            god: "F5".to_owned(),
            noclip: String::new(),
            waypoint: "f5".to_owned(),
            ..Hotkeys::default()
        };
        assert_eq!(Hotkey::God.other_uses(&keys, "F5"), Some(Hotkey::Waypoint));
        assert_eq!(Hotkey::Noclip.other_uses(&keys, "F6"), None);
    }

    #[test]
    fn every_feature_has_a_unique_starting_key() {
        let keys = Hotkeys::default();
        for action in Hotkey::ALL {
            let default = action.default_key();
            if default.is_empty() {
                assert!(action.key(&keys).is_empty());
                continue;
            }
            assert_eq!(action.key(&keys), default);
            assert_eq!(
                action.other_uses(&keys, default),
                None,
                "{default} is shared by two features"
            );
            assert!(
                default == "Shift" || paths::windows_key_code(default) != 0,
                "{default} must reach the mod"
            );
        }
    }

    #[test]
    fn an_off_feature_gets_a_free_key_when_switched_on() {
        let keys = Hotkeys::default();
        let key = Hotkey::Boost.suggested_key(&keys).unwrap();
        assert_ne!(key, "F5");
        assert_ne!(key, "Space");
        assert_ne!(key, "Shift");
    }

    #[test]
    fn the_menu_keys_stay_reserved() {
        assert!(menu_key("F8"));
        assert!(menu_key("f1"));
        assert!(!menu_key("F6"));
    }

    #[test]
    fn the_embedded_buns_banner_decodes() {
        let decoder = GifDecoder::new(std::io::Cursor::new(include_bytes!(
            "../../../docs/banner.gif"
        )))
        .expect("the launcher banner is a GIF");
        let frames = decoder
            .into_frames()
            .collect_frames()
            .expect("every banner frame decodes");
        assert_eq!(frames.len(), 16);
        let first = frames[0].buffer();
        assert_eq!((first.width(), first.height()), (960, 540));
    }

    #[test]
    fn the_embedded_icon_decodes() {
        let icon = image::load_from_memory(include_bytes!("../assets/buns-icon.png"))
            .expect("the window icon is a PNG")
            .to_rgba8();
        assert_eq!((icon.width(), icon.height()), (256, 256));
    }
}
