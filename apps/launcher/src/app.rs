//! The launcher window: animated GTA VI scene, install state, update control,
//! keybinds and one action button.

use std::f32::consts::{PI, TAU};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke};

use crate::github::{self, Release};
use crate::install;
use crate::paths::{GAME_EXE, Paths};

const BG: Color32 = Color32::from_rgb(4, 9, 22);
const CARD: Color32 = Color32::from_rgb(7, 18, 30);
const CARD_SOFT: Color32 = Color32::from_rgb(10, 24, 36);
const BORDER: Color32 = Color32::from_rgb(38, 111, 132);
const TEXT: Color32 = Color32::from_rgb(238, 248, 252);
const MUTED: Color32 = Color32::from_rgb(156, 181, 198);
const DIM: Color32 = Color32::from_rgb(102, 133, 151);
const CYAN: Color32 = Color32::from_rgb(82, 229, 255);
const PINK: Color32 = Color32::from_rgb(255, 74, 157);
const ORANGE: Color32 = Color32::from_rgb(255, 164, 83);
const GREEN: Color32 = Color32::from_rgb(82, 240, 174);
const AMBER: Color32 = Color32::from_rgb(255, 207, 102);
const RED: Color32 = Color32::from_rgb(255, 108, 126);

const DOWNLOAD_PAGE: &str = "https://github.com/FaZeBuns/Leonida-Buns-Menu/releases/latest";
const DISPLAY_FONT: &str = "Bebas Neue";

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

enum Msg {
    Checked(Result<Release, String>),
    Progress(&'static str, f32),
    Installed(String),
    Failed(String),
}

pub struct LauncherApp {
    paths: Paths,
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
    show_keybinds: bool,
    banner: Option<Banner>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl LauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        install_fonts(&cc.egui_ctx);
        let paths = Paths::discover();
        let game_dir = paths.configured_game_dir();
        let game_ready = game_dir.as_deref().is_some_and(Paths::is_game_dir);
        let runtime_ready = paths.runtime_ready();
        let d3d12_ready = paths.d3d12_ready();
        let installed_version = paths.installed_version();
        let banner = load_banner(cc);
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            paths,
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
            show_keybinds: false,
            banner,
            tx,
            rx,
        };
        app.phase = app.base_phase();
        app.start_check();
        app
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
        self.runtime_ready = self.paths.runtime_ready();
        self.d3d12_ready = self.paths.d3d12_ready();
        self.game_ready = self.game_dir.as_deref().is_some_and(Paths::is_game_dir);
        self.installed_version = self.paths.installed_version();
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(message) = self.rx.try_recv() {
            match message {
                Msg::Checked(Ok(release)) => {
                    self.release = Some(release.clone());
                    if self.runtime_ready
                        && github::is_newer(&release.tag, self.installed_version.as_deref())
                    {
                        self.start_install(release, true);
                    } else if self.pending_setup {
                        self.pending_setup = false;
                        self.start_install(release, false);
                    } else {
                        self.phase = self.base_phase();
                        self.status = if self.runtime_ready {
                            "Up to date. Press Play when you are ready.".to_owned()
                        } else {
                            format!(
                                "Latest release {}. Choose your game folder and press Setup.",
                                release.tag
                            )
                        };
                        self.status_error = false;
                    }
                }
                Msg::Checked(Err(error)) => {
                    // The REST API can be rate-limited without blocking public
                    // release downloads. Keep a fallback so Setup still works.
                    self.release = Some(github::fallback());
                    self.phase = if self.runtime_ready {
                        self.base_phase()
                    } else {
                        Phase::Setup
                    };
                    self.pending_setup = false;
                    self.status_error = true;
                    self.status = format!(
                        "Could not check GitHub ({error}). Setup will try the direct download."
                    );
                }
                Msg::Progress(stage, fraction) => {
                    self.progress = Some((format!("{stage} {:.0}%", fraction * 100.0), fraction));
                }
                Msg::Installed(tag) => {
                    self.progress = None;
                    if let Err(error) = self.paths.set_installed_version(&tag) {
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
        // Keep the title gradient, outline, particles, palms and banner alive.
        ctx.request_repaint_after(Duration::from_millis(33));
    }

    fn start_check(&mut self) {
        if self.phase == Phase::Installing {
            return;
        }
        self.phase = Phase::Checking;
        self.status = "Checking the latest release...".to_owned();
        self.status_error = false;
        self.progress = None;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let agent = github::agent();
            let result = github::latest(&agent).map_err(|error| error.to_string());
            let _ = tx.send(Msg::Checked(result));
        });
    }

    fn start_install(&mut self, release: Release, automatic: bool) {
        if self.phase == Phase::Installing {
            return;
        }
        self.phase = Phase::Installing;
        self.progress = Some(("Starting...".to_owned(), 0.0));
        self.status = if automatic {
            format!("Updating to {}...", release.tag)
        } else {
            format!("Installing {}...", release.tag)
        };
        self.status_error = false;
        let tx = self.tx.clone();
        let paths = self.paths.clone();
        std::thread::spawn(move || {
            let agent = github::agent();
            let mut progress = |stage: &'static str, fraction: f32| {
                let _ = tx.send(Msg::Progress(stage, fraction));
            };
            match install::install_release(&agent, &release, &paths, &mut progress) {
                Ok(()) => {
                    let _ = tx.send(Msg::Installed(release.tag));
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
                "{} was not found in that folder. Select the folder that contains it.",
                GAME_EXE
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
            "Game folder saved. Press Play.".to_owned()
        } else {
            "Game folder saved. Press Setup to install the runtime.".to_owned()
        };
        true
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
        match install::launch(&self.paths, &folder) {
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

    fn banner(&self, ui: &mut egui::Ui) {
        let width = ui.available_width().min(720.0);
        let height = width * 9.0 / 16.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
        let painter = ui.painter();
        let time = ui.input(|input| input.time) as f32;
        let pulse = (time * 1.8).sin() * 0.5 + 0.5;
        painter.rect_filled(
            rect.expand(5.0),
            18.0,
            Color32::from_rgba_unmultiplied(255, 62, 151, (24.0 + 34.0 * pulse) as u8),
        );
        painter.rect_filled(
            rect.expand(2.0),
            16.0,
            Color32::from_rgba_unmultiplied(77, 224, 255, (38.0 + 52.0 * pulse) as u8),
        );
        if let Some(texture) = self.banner.as_ref().and_then(|banner| banner.frame(time)) {
            painter.image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            painter.rect_filled(rect, 12.0, Color32::from_rgb(10, 20, 30));
        }
        let scan_y = rect.top() + ((time * 0.20) % 1.0) * rect.height();
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(rect.left(), scan_y),
                egui::pos2(rect.right(), (scan_y + 2.0).min(rect.bottom())),
            ),
            0.0,
            Color32::from_rgba_unmultiplied(160, 236, 255, 55),
        );
    }

    fn title(&self, ui: &mut egui::Ui) {
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 94.0), Sense::hover());
        paint_title(ui.painter(), rect, ui.input(|input| input.time) as f32);
    }

    fn updates(&mut self, ui: &mut egui::Ui) {
        let (summary, color, detail) = self.update_summary();
        ui.label(RichText::new("UPDATES").size(12.0).strong().color(MUTED));
        ui.label(RichText::new(summary).font(display_font(30.0)).color(color));
        ui.label(RichText::new(detail).size(13.0).color(MUTED));
        ui.add_space(7.0);

        let checking = self.phase == Phase::Checking;
        let installing = self.phase == Phase::Installing;
        let label = if checking {
            "CHECKING GITHUB..."
        } else if installing {
            "INSTALLING RUNTIME..."
        } else {
            "CHECK FOR UPDATES"
        };
        let response = action_button(ui, label, 370.0, 52.0, true, !checking && !installing, true);
        if response.clicked() {
            self.start_check();
        }
        if let Some((progress_label, fraction)) = &self.progress {
            ui.add_space(5.0);
            ui.add_sized(
                [370.0, 16.0],
                egui::ProgressBar::new(*fraction)
                    .text(progress_label.clone())
                    .fill(PINK),
            );
        }
        ui.add_space(6.0);
    }

    fn update_summary(&self) -> (String, Color32, String) {
        let installed = self
            .installed_version
            .clone()
            .unwrap_or_else(|| "not installed".to_owned());

        if self.phase == Phase::Checking {
            return (
                "CHECKING GITHUB...".to_owned(),
                CYAN,
                "The launcher reads the public release feed. No account is needed.".to_owned(),
            );
        }
        if self.phase == Phase::Installing {
            let tag = self
                .release
                .as_ref()
                .map(|release| release.tag.clone())
                .unwrap_or_else(|| "runtime".to_owned());
            return (
                format!("INSTALLING {tag}"),
                PINK,
                "Downloading the public runtime and DirectX 12 files.".to_owned(),
            );
        }

        if let Some(release) = &self.release {
            if release.tag == "latest" {
                return (
                    "CHECK FAILED".to_owned(),
                    RED,
                    "GitHub could not be checked. Your installed runtime is still usable."
                        .to_owned(),
                );
            }
            let newer = self.installed_version.is_none()
                || github::is_newer(&release.tag, self.installed_version.as_deref());
            if newer {
                return (
                    format!("{} AVAILABLE", release.tag),
                    AMBER,
                    format!("Installed: {installed}  ·  Latest: {}", release.tag),
                );
            }
            return (
                format!("UP TO DATE  ·  {}", release.tag),
                GREEN,
                format!(
                    "Installed: {installed}  ·  BunsMenu.exe and Victory-Hydra.exe are current."
                ),
            );
        }

        if self.status_error {
            (
                "CHECK FAILED".to_owned(),
                RED,
                "GitHub could not be checked. Your installed runtime is still usable.".to_owned(),
            )
        } else {
            (
                "CHECKING GITHUB...".to_owned(),
                CYAN,
                "The launcher reads the public release feed. No account is needed.".to_owned(),
            )
        }
    }

    fn installation_card(&self, ui: &mut egui::Ui) {
        card(ui, "INSTALLATION", |ui| {
            status_row(
                ui,
                "Game folder",
                if self.game_ready { "READY" } else { "NOT SET" },
                if self.game_ready { GREEN } else { AMBER },
            );
            let runtime = match (&self.installed_version, self.runtime_ready) {
                (Some(version), true) => format!("READY  {version}"),
                (None, true) => "READY".to_owned(),
                _ => "NOT INSTALLED".to_owned(),
            };
            status_row(
                ui,
                "Victory-Hydra runtime",
                &runtime,
                if self.runtime_ready { GREEN } else { AMBER },
            );
            status_row(
                ui,
                "DirectX 12",
                if self.d3d12_ready { "READY" } else { "MISSING" },
                if self.d3d12_ready { GREEN } else { AMBER },
            );
            let settings_saved = self.paths.hydra_settings_path().is_file();
            status_row(
                ui,
                "Hydra settings",
                if settings_saved { "SAVED" } else { "DEFAULTS" },
                if settings_saved { GREEN } else { AMBER },
            );
            status_row(ui, "Launch profile", "SERIES X  ·  HYDRA", GREEN);
            if let Some(folder) = &self.game_dir {
                ui.add_space(5.0);
                ui.label(
                    RichText::new(folder.display().to_string())
                        .monospace()
                        .size(11.0)
                        .color(DIM),
                );
            }
        });
    }

    fn keybinds(&mut self, ui: &mut egui::Ui) {
        let label = if self.show_keybinds {
            "HIDE KEYBINDS  ▲"
        } else {
            "SHOW KEYBINDS  ▼"
        };
        let response = egui::Button::new(RichText::new(label).font(display_font(22.0)).color(TEXT))
            .fill(CARD_SOFT)
            .stroke(Stroke::new(1.2_f32, BORDER))
            .min_size(egui::vec2(ui.available_width(), 50.0));
        if ui.add(response).clicked() {
            self.show_keybinds = !self.show_keybinds;
        }
        if self.show_keybinds {
            ui.add_space(7.0);
            card(ui, "KEYBINDS", |ui| {
                egui::Grid::new("launcher-keybinds")
                    .num_columns(2)
                    .spacing([28.0, 8.0])
                    .show(ui, |ui| {
                        keybind(ui, "F1 / F8", "Open / close menu");
                        keybind(ui, "Arrows + Enter", "Move and accept");
                        keybind(ui, "Esc / Backspace", "Back / close menu");
                        keybind(ui, "LB + RB", "Open / close menu (controller)");
                        keybind(ui, "D-pad + A", "Move and accept (controller)");
                        keybind(ui, "B", "Back / close menu (controller)");
                        keybind(ui, "F5", "God mode");
                        keybind(ui, "F6", "No-clip");
                        keybind(ui, "F7", "FPS overlay");
                        keybind(ui, "F9", "Memory scan");
                        keybind(ui, "F10", "Health probe");
                        keybind(ui, "F11", "Money scan");
                        keybind(ui, "F12", "Waypoint teleport");
                        keybind(ui, "F4", "Bring nearby vehicle");
                    });
            });
        }
    }

    fn actions(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let (label, enabled) = self.primary_label();
        ui.horizontal(|ui| {
            let play = action_button(ui, label, 360.0, 62.0, true, enabled, true);
            if play.clicked() {
                self.on_primary(ctx);
            }
            ui.add_space(8.0);
            let change = action_button(ui, "CHANGE GAME FOLDER", 225.0, 62.0, false, true, false);
            if change.clicked() {
                self.choose_game();
            }
            ui.add_space(8.0);
            let open = action_button(ui, "OPEN INSTALL FOLDER", 225.0, 62.0, false, true, false);
            if open.clicked() {
                let _ = install::open_folder(&self.paths.root);
            }
        });
        ui.add_space(6.0);
        let color = if self.status_error { RED } else { MUTED };
        ui.add(egui::Label::new(RichText::new(&self.status).color(color).size(14.0)).wrap());
        if let Some((label, fraction)) = &self.progress {
            ui.add_space(4.0);
            ui.add_sized(
                [620.0, 18.0],
                egui::ProgressBar::new(*fraction)
                    .text(label.clone())
                    .fill(PINK),
            );
        }
    }

    fn footer(&self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "BUNS MENU {}  ·  BUILT ON VICTORY-HYDRA  ·  GPL-3.0-OR-LATER",
                    env!("CARGO_PKG_VERSION")
                ))
                .size(10.5)
                .color(DIM),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.hyperlink_to(
                    RichText::new("DOWNLOADS & SOURCE").size(11.0).color(CYAN),
                    DOWNLOAD_PAGE,
                );
            });
        });
    }

    fn contents(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.add_space(10.0);
        ui.vertical_centered(|ui| {
            ui.set_max_width(1040.0);
            self.banner(ui);
            ui.add_space(7.0);
            self.title(ui);
            ui.label(
                RichText::new("GTA VI THEMED MOD MENU  ·  BUILT ON VICTORY-HYDRA")
                    .size(13.5)
                    .strong()
                    .color(MUTED),
            );
            ui.add_space(10.0);
            self.updates(ui);
            ui.add_space(2.0);
            self.actions(ui, ctx);
            ui.add_space(10.0);
            self.installation_card(ui);
            ui.add_space(10.0);
            self.keybinds(ui);
            ui.add_space(8.0);
            self.footer(ui);
            ui.add_space(10.0);
        });
    }
}

impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        let panel = egui::CentralPanel::default().frame(egui::Frame::default().fill(BG));
        panel.show(ctx, |ui| {
            let time = ctx.input(|input| input.time) as f32;
            paint_scene(ui.painter(), ui.max_rect(), time);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| self.contents(ui, ctx));
        });
    }
}

fn action_button(
    ui: &mut egui::Ui,
    label: &str,
    width: f32,
    height: f32,
    primary: bool,
    enabled: bool,
    accent: bool,
) -> egui::Response {
    let fill = if !enabled {
        Color32::from_rgba_unmultiplied(24, 38, 50, 210)
    } else if primary {
        CYAN
    } else {
        CARD
    };
    let text = if !enabled {
        MUTED
    } else if primary {
        BG
    } else {
        TEXT
    };
    let stroke = if accent {
        if enabled { PINK } else { BORDER }
    } else if enabled {
        BORDER
    } else {
        Color32::from_rgba_unmultiplied(38, 58, 70, 150)
    };
    ui.add_enabled(
        enabled,
        egui::Button::new(
            RichText::new(label)
                .font(display_font((height * 0.42).clamp(20.0, 30.0)))
                .color(text),
        )
        .fill(fill)
        .stroke(Stroke::new(1.5_f32, stroke))
        .min_size(egui::vec2(width, height)),
    )
}

fn card(ui: &mut egui::Ui, title: &str, contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::group(ui.style())
        .fill(CARD)
        .stroke(Stroke::new(1.2_f32, BORDER))
        .inner_margin(16.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).font(display_font(20.0)).color(PINK));
            ui.add_space(5.0);
            ui.separator();
            ui.add_space(5.0);
            contents(ui);
        });
}

fn status_row(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.colored_label(color, "●");
        ui.label(RichText::new(label).color(MUTED).size(13.5));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).color(color).strong().size(12.5));
        });
    });
    ui.add_space(2.0);
}

fn keybind(ui: &mut egui::Ui, key: &str, action: &str) {
    ui.label(
        RichText::new(key)
            .monospace()
            .strong()
            .size(13.0)
            .color(CYAN),
    );
    ui.label(RichText::new(action).size(13.0).color(MUTED));
    ui.end_row();
}

fn paint_scene(painter: &egui::Painter, rect: Rect, time: f32) {
    // The sky: deep Leonida night bleeding into a hot Vice City sunset.
    let top = Color32::from_rgb(4, 9, 22);
    let middle = Color32::from_rgb(26, 12, 44);
    let horizon = Color32::from_rgb(115, 26, 83);
    let low = Color32::from_rgb(10, 42, 55);
    let bottom = Color32::from_rgb(2, 10, 18);
    let bands = 72;
    for i in 0..bands {
        let t = i as f32 / (bands - 1) as f32;
        let color = if t < 0.45 {
            mix(top, middle, t / 0.45)
        } else if t < 0.64 {
            mix(middle, horizon, (t - 0.45) / 0.19)
        } else if t < 0.80 {
            mix(horizon, low, (t - 0.64) / 0.16)
        } else {
            mix(low, bottom, (t - 0.80) / 0.20)
        };
        let y0 = rect.top() + rect.height() * i as f32 / bands as f32;
        let y1 = rect.top() + rect.height() * (i + 1) as f32 / bands as f32;
        painter.rect_filled(
            Rect::from_min_max(egui::pos2(rect.left(), y0), egui::pos2(rect.right(), y1)),
            0.0,
            color,
        );
    }

    // Sun and its glow, low over the water.
    let sun = egui::pos2(
        rect.left() + rect.width() * 0.72,
        rect.top() + rect.height() * 0.29,
    );
    painter.circle_filled(
        sun,
        150.0,
        Color32::from_rgba_unmultiplied(255, 66, 135, 10),
    );
    painter.circle_filled(
        sun,
        105.0,
        Color32::from_rgba_unmultiplied(255, 112, 110, 16),
    );
    painter.circle_filled(
        sun,
        72.0,
        Color32::from_rgba_unmultiplied(255, 186, 116, 40),
    );
    painter.circle_filled(
        sun,
        58.0,
        Color32::from_rgba_unmultiplied(255, 216, 144, 70),
    );

    // A neon horizon and water lines.
    let horizon_y = rect.top() + rect.height() * 0.62;
    painter.line_segment(
        [
            egui::pos2(rect.left(), horizon_y),
            egui::pos2(rect.right(), horizon_y),
        ],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 91, 176, 38)),
    );
    for i in 0..16 {
        let t = i as f32 / 15.0;
        let y = horizon_y + 12.0 + t * rect.height() * 0.30;
        let inset = (1.0 - t) * rect.width() * 0.18;
        let alpha = (10.0 + 24.0 * (1.0 - t)) as u8;
        painter.line_segment(
            [
                egui::pos2(rect.left() + inset, y),
                egui::pos2(rect.right() - inset, y),
            ],
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(92, 230, 255, alpha),
            ),
        );
    }

    // Leonida palms on both edges. They sway slowly.
    palm(
        painter,
        egui::pos2(rect.left() + 82.0, rect.bottom() + 54.0),
        rect.height() * 0.52,
        time,
        0.2,
        1.0,
    );
    palm(
        painter,
        egui::pos2(rect.right() - 72.0, rect.bottom() + 38.0),
        rect.height() * 0.60,
        time,
        1.9,
        -1.0,
    );

    // Floating neon dust.
    for i in 0..38u32 {
        let seed = hash01(i);
        let drift = (time * (0.018 + seed * 0.045) + seed) % 1.0;
        let x = rect.left()
            + hash01(i.wrapping_mul(7).wrapping_add(3)) * rect.width()
            + (time * 0.45 + seed * TAU).sin() * 12.0;
        let y = rect.bottom() - drift * rect.height();
        let radius = 1.0 + hash01(i.wrapping_mul(11).wrapping_add(5)) * 2.2;
        let twinkle = 0.35 + 0.65 * (time * (0.8 + seed) + seed * TAU).sin().abs();
        let alpha = (twinkle * 0.75 * 255.0) as u8;
        let color = if i % 3 == 0 { PINK } else { CYAN };
        painter.circle_filled(
            egui::pos2(x, y),
            radius * 3.2,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha / 5),
        );
        painter.circle_filled(
            egui::pos2(x, y),
            radius,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
        );
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "bebas-neue".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/BebasNeue-Regular.ttf")).into(),
    );
    fonts.families.insert(
        egui::FontFamily::Name(DISPLAY_FONT.into()),
        vec!["bebas-neue".to_owned()],
    );
    ctx.set_fonts(fonts);
}

fn display_font(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name(DISPLAY_FONT.into()))
}

fn paint_title(painter: &egui::Painter, rect: Rect, time: f32) {
    let text = "LEONIDA BUNS MENU";
    let font = display_font(76.0);
    let center = rect.center();
    let pulse = (time * 1.7).sin() * 0.5 + 0.5;

    // Soft neon bloom behind the wordmark.
    let bloom = Rect::from_center_size(center, egui::vec2(rect.width() * 0.74, 76.0));
    painter.rect_filled(
        bloom,
        22.0,
        Color32::from_rgba_unmultiplied(255, 52, 145, (5.0 + 9.0 * pulse) as u8),
    );

    // Wide, soft glow.
    for &(dx, dy, alpha) in &[
        (0.0, 0.0, 18),
        (-7.0, 0.0, 12),
        (7.0, 0.0, 12),
        (0.0, -6.0, 12),
        (0.0, 6.0, 12),
        (-5.0, -5.0, 8),
        (5.0, 5.0, 8),
    ] {
        painter.text(
            center + egui::vec2(dx, dy),
            Align2::CENTER_CENTER,
            text,
            font.clone(),
            Color32::from_rgba_unmultiplied(93, 229, 255, alpha),
        );
    }

    // The animated outline: its colour travels around the wordmark.
    let outline = cycle_color(time * 0.8, 0.0);
    for &(dx, dy) in &[
        (-3.0, 0.0),
        (3.0, 0.0),
        (0.0, -3.0),
        (0.0, 3.0),
        (-2.0, -2.0),
        (2.0, -2.0),
        (-2.0, 2.0),
        (2.0, 2.0),
    ] {
        painter.text(
            center + egui::vec2(dx, dy),
            Align2::CENTER_CENTER,
            text,
            font.clone(),
            Color32::from_rgba_unmultiplied(outline.r(), outline.g(), outline.b(), 230),
        );
    }
    // Dark inner edge keeps the gradient letters readable over the bloom.
    for &(dx, dy) in &[(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        painter.text(
            center + egui::vec2(dx, dy),
            Align2::CENTER_CENTER,
            text,
            font.clone(),
            Color32::from_rgba_unmultiplied(3, 9, 20, 245),
        );
    }
    // A solid base keeps the wordmark filled even where the thin default font
    // leaves only a few pixels for the gradient bands.
    painter.text(center, Align2::CENTER_CENTER, text, font.clone(), PINK);

    // Sunset gradient fill, clipped into horizontal bands. The extra offset
    // passes keep the wordmark reading as a solid, painted sign.
    let top = center.y - 44.0;
    let height = 88.0;
    for i in 0..18 {
        let t = i as f32 / 17.0;
        let y0 = top + height * i as f32 / 18.0;
        let y1 = top + height * (i + 1) as f32 / 18.0;
        let band = Rect::from_min_max(egui::pos2(rect.left(), y0), egui::pos2(rect.right(), y1));
        let color = gradient_word(t, time);
        for &(dx, dy) in &[(0.0, 0.0), (0.7, 0.0), (-0.7, 0.0), (0.0, 0.7), (0.0, -0.7)] {
            painter.with_clip_rect(band).text(
                center + egui::vec2(dx, dy),
                Align2::CENTER_CENTER,
                text,
                font.clone(),
                color,
            );
        }
    }

    // Moving neon underline.
    let underline_y = center.y + 45.0;
    let width = 330.0 + 26.0 * pulse;
    painter.line_segment(
        [
            egui::pos2(center.x - width, underline_y),
            egui::pos2(center.x + width, underline_y),
        ],
        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 74, 157, 110)),
    );

    // Sparkles around the wordmark.
    for i in 0..12u32 {
        let seed = hash01(i + 200);
        let x = center.x + (seed - 0.5) * rect.width() * 0.86;
        let y = center.y + ((time * (0.14 + seed * 0.10) + seed) % 1.0 - 0.5) * 78.0;
        let radius = 1.0 + hash01(i + 301) * 1.8;
        let color = if i % 2 == 0 { PINK } else { CYAN };
        painter.circle_filled(
            egui::pos2(x, y),
            radius * 2.5,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 18),
        );
        painter.circle_filled(
            egui::pos2(x, y),
            radius,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 190),
        );
    }
}

fn gradient_word(t: f32, time: f32) -> Color32 {
    let shift = (time * 0.35).sin() * 0.06;
    let t = (t + shift).clamp(0.0, 1.0);
    if t < 0.42 {
        mix(ORANGE, PINK, t / 0.42)
    } else {
        mix(PINK, CYAN, (t - 0.42) / 0.58)
    }
}

fn cycle_color(t: f32, offset: f32) -> Color32 {
    let r = (0.5 + 0.5 * (t + offset).sin()) * 255.0;
    let g = (0.5 + 0.5 * (t + offset + 2.094).sin()) * 255.0;
    let b = (0.5 + 0.5 * (t + offset + 4.188).sin()) * 255.0;
    Color32::from_rgb(r as u8, g as u8, b as u8)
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

fn palm(painter: &egui::Painter, base: Pos2, height: f32, time: f32, phase: f32, side: f32) {
    let dark = Color32::from_rgba_unmultiplied(2, 10, 16, 235);
    let rim = Color32::from_rgba_unmultiplied(85, 224, 255, 22);
    let sway = (time * 0.55 + phase).sin() * 0.035;
    let mut trunk = Vec::with_capacity(14);
    for i in 0..=13 {
        let t = i as f32 / 13.0;
        let x = base.x + side * (t * t * 18.0 + (time * 0.35 + phase + t).sin() * t * 5.0);
        let y = base.y - height * t;
        trunk.push(egui::pos2(x, y));
    }
    painter.add(egui::Shape::line(trunk.clone(), Stroke::new(8.0_f32, dark)));
    painter.add(egui::Shape::line(trunk.clone(), Stroke::new(1.5_f32, rim)));
    let Some(&top) = trunk.last() else { return };

    for i in 0..7 {
        let angle = -2.72 + i as f32 * 0.43 + sway + (i as f32 * 0.37 + phase).sin() * 0.04;
        let dir = egui::vec2(angle.cos() * side, angle.sin());
        let end = top + dir * height * 0.30;
        let control = top + dir * height * 0.17 + egui::vec2(0.0, -height * 0.06);
        let mut frond = Vec::with_capacity(12);
        for j in 0..=11 {
            let t = j as f32 / 11.0;
            let p = quadratic(top, control, end, t);
            frond.push(p + egui::vec2(0.0, (t * PI + phase).sin() * 2.0));
        }
        painter.add(egui::Shape::line(frond.clone(), Stroke::new(4.0_f32, dark)));
        painter.add(egui::Shape::line(frond, Stroke::new(1.0_f32, rim)));
        for j in 3..=10 {
            let t = j as f32 / 11.0;
            let p = quadratic(top, control, end, t);
            let leaf_dir = egui::vec2(-dir.y, dir.x) * side;
            let leaf = leaf_dir * (5.0 + t * 12.0) + egui::vec2(0.0, 2.5);
            painter.line_segment([p, p + leaf], Stroke::new(1.8_f32, dark));
        }
    }
}

fn quadratic(a: Pos2, b: Pos2, c: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    egui::pos2(
        u * u * a.x + 2.0 * u * t * b.x + t * t * c.x,
        u * u * a.y + 2.0 * u * t * b.y + t * t * c.y,
    )
}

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
    if let Ok(decoder) = GifDecoder::new(std::io::Cursor::new(bytes)) {
        if let Ok(decoded) = decoder.into_frames().collect_frames() {
            let mut frames = Vec::with_capacity(decoded.len().min(48));
            for (index, frame) in decoded.into_iter().take(48).enumerate() {
                let picture = image::imageops::resize(
                    &frame.into_buffer(),
                    640,
                    360,
                    image::imageops::FilterType::Triangle,
                );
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

#[cfg(test)]
mod tests {
    use image::AnimationDecoder as _;
    use image::codecs::gif::GifDecoder;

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
