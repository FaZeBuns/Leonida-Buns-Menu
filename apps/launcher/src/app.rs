//! The launcher window: banner, install state, keybinds and one action button.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use eframe::egui::{self, Color32, RichText, Stroke};
use crate::github::{self, Release};
use crate::install;
use crate::paths::{GAME_EXE, Paths};

const BG: Color32 = Color32::from_rgb(6, 10, 18);
const CARD: Color32 = Color32::from_rgb(13, 20, 32);
const BORDER: Color32 = Color32::from_rgb(31, 48, 66);
const TEXT: Color32 = Color32::from_rgb(232, 242, 250);
const MUTED: Color32 = Color32::from_rgb(139, 160, 181);
const DIM: Color32 = Color32::from_rgb(92, 112, 133);
const CYAN: Color32 = Color32::from_rgb(92, 224, 255);
const GREEN: Color32 = Color32::from_rgb(95, 232, 157);
const AMBER: Color32 = Color32::from_rgb(255, 199, 92);
const RED: Color32 = Color32::from_rgb(255, 112, 112);

const DOWNLOAD_PAGE: &str = "https://github.com/FaZeBuns/Leonida-Buns-Menu/releases/latest";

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
    banner: Option<Banner>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl LauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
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
        self.game_ready = self
            .game_dir
            .as_deref()
            .is_some_and(Paths::is_game_dir);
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
        // Keep the banner glow and scanline moving even when the pointer is idle.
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
        let width = ui.available_width().min(820.0);
        let height = width * 9.0 / 16.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        let painter = ui.painter();
        let time = ui.input(|input| input.time) as f32;
        let pulse = (time * 1.8).sin() * 0.5 + 0.5;
        painter.rect_filled(
            rect.expand(4.0),
            16.0,
            Color32::from_rgba_unmultiplied(86, 224, 255, (28.0 + 42.0 * pulse) as u8),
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

    fn installation_card(&self, ui: &mut egui::Ui) {
        card(ui, "Installation", |ui| {
            status_row(
                ui,
                "Game folder",
                if self.game_ready { "READY" } else { "NOT SET" },
                if self.game_ready { GREEN } else { AMBER },
            );
            let runtime = match (&self.installed_version, self.runtime_ready) {
                (Some(version), true) => format!("READY {version}"),
                (None, true) => "READY".to_owned(),
                _ => "NOT INSTALLED".to_owned(),
            };
            status_row(
                ui,
                "Runtime",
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
            let updates = if self.phase == Phase::Installing {
                "INSTALLING".to_owned()
            } else if let Some(release) = &self.release {
                if release.tag == "latest" {
                    "CHECK FAILED".to_owned()
                } else if self.installed_version.is_none()
                    || github::is_newer(&release.tag, self.installed_version.as_deref())
                {
                    format!("{} AVAILABLE", release.tag)
                } else {
                    "UP TO DATE".to_owned()
                }
            } else if self.status_error {
                "CHECK FAILED".to_owned()
            } else {
                "CHECKING".to_owned()
            };
            let update_color = if updates == "UP TO DATE" {
                GREEN
            } else if updates == "CHECK FAILED" {
                RED
            } else {
                CYAN
            };
            status_row(ui, "Updates", &updates, update_color);
            if let Some(folder) = &self.game_dir {
                ui.add_space(5.0);
                ui.label(
                    RichText::new(folder.display().to_string())
                        .monospace()
                        .size(10.5)
                        .color(DIM),
                );
            }
        });
    }

    fn keybinds_card(&self, ui: &mut egui::Ui) {
        card(ui, "Keybinds", |ui| {
            egui::Grid::new("launcher-keybinds")
                .num_columns(2)
                .spacing([22.0, 7.0])
                .show(ui, |ui| {
                    keybind(ui, "F1 / F8", "Open / close menu");
                    keybind(ui, "F5", "God mode");
                    keybind(ui, "F6", "No-clip");
                    keybind(ui, "F7", "FPS overlay");
                    keybind(ui, "F9", "Memory scan");
                    keybind(ui, "F10", "Health probe");
                    keybind(ui, "F12", "Waypoint teleport");
                    keybind(ui, "F4", "Bring nearby vehicle");
                });
        });
    }

    fn actions(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let (label, enabled) = self.primary_label();
        ui.horizontal(|ui| {
            let button = egui::Button::new(
                RichText::new(label)
                    .size(21.0)
                    .strong()
                    .color(if enabled { BG } else { MUTED }),
            )
            .fill(if enabled { CYAN } else { CARD })
            .stroke(Stroke::new(1.0_f32, if enabled { CYAN } else { BORDER }))
            .min_size(egui::vec2(330.0, 54.0));
            if ui.add_enabled(enabled, button).clicked() {
                self.on_primary(ctx);
            }
            ui.add_space(8.0);
            if ui
                .add(
                    egui::Button::new(RichText::new("Change game folder").color(TEXT))
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .min_size(egui::vec2(165.0, 54.0)),
                )
                .clicked()
            {
                self.choose_game();
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("Open install folder").color(TEXT))
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .min_size(egui::vec2(165.0, 54.0)),
                )
                .clicked()
            {
                let _ = install::open_folder(&self.paths.root);
            }
        });
        let color = if self.status_error { RED } else { MUTED };
        ui.add(
            egui::Label::new(RichText::new(&self.status).color(color).size(13.0)).wrap(),
        );
        if let Some((label, fraction)) = &self.progress {
            ui.add_sized(
                [560.0, 18.0],
                egui::ProgressBar::new(*fraction).text(label.clone()),
            );
        }
    }

    fn footer(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "Launcher {}  ·  no GitHub account needed  ·  GPL-3.0-or-later",
                    env!("CARGO_PKG_VERSION")
                ))
                .size(10.5)
                .color(DIM),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.hyperlink_to(
                    RichText::new("Downloads & source").size(11.0).color(CYAN),
                    DOWNLOAD_PAGE,
                );
            });
        });
    }

    fn contents(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            ui.set_max_width(1040.0);
            self.banner(ui);
            ui.add_space(8.0);
            ui.label(RichText::new("LEONIDA BUNS MENU").size(30.0).strong().color(TEXT));
            ui.label(
                RichText::new("One-click launcher  ·  built on VIctory-Hydra")
                    .size(13.0)
                    .color(MUTED),
            );
            ui.add_space(12.0);
            ui.columns(2, |columns| {
                self.installation_card(&mut columns[0]);
                self.keybinds_card(&mut columns[1]);
            });
            ui.add_space(12.0);
            self.actions(ui, ctx);
            ui.add_space(6.0);
            self.footer(ui);
        });
    }
}

impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        let panel = egui::CentralPanel::default().frame(egui::Frame::default().fill(BG));
        panel.show(ctx, |ui| {
            self.contents(ui, ctx);
        });
    }
}

fn card(ui: &mut egui::Ui, title: &str, contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::group(ui.style())
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .inner_margin(14.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(15.0).strong().color(TEXT));
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);
            contents(ui);
        });
}

fn status_row(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.colored_label(color, "●");
        ui.label(RichText::new(label).color(MUTED).size(13.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).color(color).strong().size(12.0));
        });
    });
    ui.add_space(2.0);
}

fn keybind(ui: &mut egui::Ui, key: &str, action: &str) {
    ui.label(
        RichText::new(key)
            .monospace()
            .strong()
            .size(12.0)
            .color(CYAN),
    );
    ui.label(RichText::new(action).size(12.0).color(MUTED));
    ui.end_row();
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
        frames: vec![cc
            .egui_ctx
            .load_texture("launcher-banner", pixels, egui::TextureOptions::LINEAR)],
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
