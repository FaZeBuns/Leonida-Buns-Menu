//! The menu contract every runtime shares.
//!
//! Hydra and the three fork runtimes all link this crate and build their menu
//! from it, so these checks run in all four. They pin the structure that makes
//! the builds the same menu: one page per name, every submenu resolving (the
//! `Hydra` page excepted: Hydra's renderer adds it at runtime and the forks
//! remove its dead row), every choice registered, and the Overlay page's FPS
//! box rows with the corner and size options the overlay draws.
//!
//! A unit test so it runs with the crate in every workspace (Hydra and each
//! fork), where `install_default` has the test-mode scan stubs.

use std::collections::BTreeSet;

use crate::menu::{self, Entry};

static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// One test at a time: the menu is process-wide, and `install_default` takes
/// the same lock the guard holds.
fn menu() -> (
    std::sync::MutexGuard<'static, ()>,
    std::sync::MutexGuard<'static, menu::Menu>,
) {
    let lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    menu::install_default();
    (lock, menu::global())
}

#[test]
fn every_page_is_named_once_and_reachable_from_the_root() {
    let (_lock, menu) = menu();
    let mut names = BTreeSet::new();
    for page in &menu.pages {
        assert!(names.insert(page.name), "{} appears twice", page.name);
    }
    assert_eq!(menu.pages.first().map(|page| page.name), Some("Home"));

    let mut seen = BTreeSet::new();
    let mut stack = vec![0usize];
    while let Some(index) = stack.pop() {
        if !seen.insert(index) {
            continue;
        }
        for entry in &menu.pages[index].entries {
            if let Entry::Submenu(name) = entry {
                match menu.pages.iter().position(|page| page.name == *name) {
                    Some(next) => stack.push(next),
                    // Hydra's renderer owns this page; the forks drop the row.
                    None => assert_eq!(*name, "Hydra", "submenu {name} has no page"),
                }
            }
        }
    }
    let orphans: Vec<&str> = menu
        .pages
        .iter()
        .enumerate()
        .filter(|(index, _)| !seen.contains(index))
        .map(|(_, page)| page.name)
        .collect();
    assert_eq!(
        seen.len(),
        menu.pages.len(),
        "every page is reachable from the root; orphans: {orphans:?}"
    );
}

#[test]
fn every_choice_row_has_its_options() {
    let (_lock, menu) = menu();
    let mut checked = 0;
    for page in &menu.pages {
        for entry in &page.entries {
            if let Entry::Choice(key) = entry {
                assert!(
                    menu.choice(key).is_some() || menu.is_file_picker(key),
                    "{}: the {key} row has no choice registered",
                    page.name
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 50, "the menu keeps its choice rows: {checked}");
}

#[test]
fn every_submenu_row_points_at_a_page() {
    let (_lock, menu) = menu();
    for page in &menu.pages {
        for entry in &page.entries {
            if let Entry::Submenu(name) = entry {
                assert!(
                    *name == "Hydra" || menu.pages.iter().any(|page| page.name == *name),
                    "{}: the {name} row opens nothing",
                    page.name
                );
            }
        }
    }
}

#[test]
fn the_overlay_page_exposes_the_fps_box_and_its_settings() {
    {
        let (_lock, menu) = menu();
        let overlay = menu
            .pages
            .iter()
            .find(|page| page.name == "Overlay")
            .expect("the Overlay page");
        for key in [
            "overlay.fps",
            "overlay.frame",
            "overlay.corner",
            "overlay.size",
            "overlay.toast.scale",
            "overlay.toast.seconds",
        ] {
            assert!(
                overlay.entries.iter().any(|entry| match entry {
                    Entry::Toggle(name) | Entry::Choice(name) => *name == key,
                    _ => false,
                }),
                "the Overlay page has no {key} row"
            );
        }
        assert!(menu.toggle("overlay.fps"), "the FPS box is on by default");
        assert!(menu.toggle("overlay.frame"), "its frame line too");
        assert!(
            ["top left", "top right", "bottom left", "bottom right"]
                .contains(&menu.choice("overlay.corner").unwrap_or("")),
            "the four corners the overlay draws"
        );
        assert!(
            ["small", "normal", "large", "extra large"]
                .contains(&menu.choice("overlay.size").unwrap_or("")),
            "the four sizes the overlay draws"
        );
    }
}

/// The three fork runtimes strip Hydra's renderer page; this is the one
/// allowed difference, and it must be the only row they take out.
#[test]
fn hydras_row_is_the_only_renderer_specific_entry() {
    let (_lock, menu) = menu();
    let root = &menu.pages[0];
    let hydra_rows = root
        .entries
        .iter()
        .filter(|entry| matches!(entry, Entry::Submenu("Hydra")))
        .count();
    assert!(hydra_rows <= 1, "one Hydra row, not {hydra_rows}");
    let hydra_pages = menu.pages.iter().filter(|page| page.name == "Hydra").count();
    assert!(hydra_pages <= 1, "one Hydra page at most");
    if hydra_pages == 1 {
        assert_eq!(hydra_rows, 1, "a Hydra page needs its root row");
    }
}
