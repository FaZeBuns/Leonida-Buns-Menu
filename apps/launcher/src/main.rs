#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod builds;
mod github;
mod install;
mod library;
mod paths;
mod selfupdate;

use std::io::Write as _;

use app::LauncherApp;
use paths::Paths;

/// The build number a person reads; the runtime's menu shows the same one.
pub const VERSION: &str = "0.5.5.16";

fn main() -> eframe::Result<()> {
    if std::env::args().any(|arg| arg == "--version" || arg == "-V") {
        write_diagnostic(&format!("leonida-launcher {}\n", VERSION));
        return Ok(());
    }
    if std::env::args().any(|arg| arg == "--diagnose") {
        let paths = Paths::discover();
        let game = paths.configured_game_dir();
        let build = paths.selected_build();
        let report = format!(
            "version={}\nbuild={}\nroot={}\nsave_dir={}\nsave_library={}\nruntime={}\nruntime_ready={}\nd3d12={}\nd3d12_ready={}\ngame_dir={}\ngame_ready={}\ninstalled_version={}\n",
            VERSION,
            build.id(),
            paths.root.display(),
            paths.save_root().display(),
            paths.library_dir().display(),
            paths.build_exe(build).display(),
            paths.build_ready(build),
            paths.build_d3d12(build).display(),
            paths.build_d3d12(build).is_file(),
            game.as_ref()
                .map_or_else(|| "(not set)".to_owned(), |p| p.display().to_string()),
            game.as_deref().is_some_and(Paths::is_game_dir),
            paths
                .installed_version_for(build)
                .unwrap_or_else(|| "(none)".to_owned()),
        );
        write_diagnostic(&report);
        return Ok(());
    }

    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size([1020.0, 640.0])
        .with_min_inner_size([960.0, 610.0])
        .with_title("Leonida Buns Menu");
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Leonida Buns Menu",
        options,
        Box::new(|cc| Ok(Box::new(LauncherApp::new(cc)) as Box<dyn eframe::App>)),
    )
}

fn load_icon() -> Option<eframe::egui::IconData> {
    let image = image::load_from_memory(include_bytes!("../assets/buns-icon.png"))
        .ok()?
        .to_rgba8();
    Some(eframe::egui::IconData {
        rgba: image.as_raw().clone(),
        width: image.width(),
        height: image.height(),
    })
}

/// GUI-subsystem processes have nowhere to print when double-clicked. Keep the
/// diagnostic available in a predictable file for support and CI smoke tests.
fn write_diagnostic(text: &str) {
    let path = std::env::temp_dir().join("leonida-buns-launcher-diagnostics.txt");
    if let Ok(mut file) = std::fs::File::create(&path) {
        let _ = file.write_all(text.as_bytes());
    }
}
