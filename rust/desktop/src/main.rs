#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod custom_eq;
mod desk;
mod draft;
mod eq_curve;
mod matching;
mod pages;
mod remote;
mod studio;
mod theme;
mod wallpaper;

use eframe::egui;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
const LEGACY_APP_ID: &str = "FIIO Control Studio";
const APP_ID: &str = concat!("FIIO Control Studio ", env!("CARGO_PKG_VERSION"));

/// One-time migration for a side-by-side version. Never overwrite the older
/// profile or a new profile that already exists.
fn migrate_profile(old: &Path, new: &Path) -> std::io::Result<()> {
    if new.exists() || !old.is_file() {
        return Ok(());
    }
    let bytes = fs::read(old)?;
    if let Some(parent) = new.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(new)
    {
        Ok(mut f) => f.write_all(&bytes),
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(err) => Err(err),
    }
}
fn profile_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("FIIO_STUDIO_PROFILE").map(PathBuf::from) {
        if p.is_absolute() {
            return Some(p);
        }
    }
    let next = eframe::storage_dir(APP_ID)?.join("app.ron");
    for id in [
        "FIIO Control Studio 2.4.0",
        "FIIO Control Studio 2.3.1",
        "FIIO Control Studio 2.3.0",
        "FIIO Control Studio 2.2.2",
        "FIIO Control Studio 2.2.1",
        LEGACY_APP_ID,
    ] {
        if next.exists() {
            break;
        }
        if let Some(prev) = eframe::storage_dir(id) {
            if let Err(error) = migrate_profile(&prev.join("app.ron"), &next) {
                eprintln!("Profile migration failed; older profile is untouched: {error}");
            }
        }
    }
    Some(next)
}

fn load_icon() -> Option<std::sync::Arc<egui::IconData>> {
    let img = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .ok()?
        .to_rgba8();
    let (width, height) = (img.width(), img.height());
    Some(std::sync::Arc::new(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }))
}

fn main() -> eframe::Result<()> {
    let size = if cfg!(feature = "review") && std::env::var_os("FIIO_SMALL").is_some() {
        [940., 650.]
    } else {
        [1360., 900.]
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(size)
        .with_min_inner_size([940.0, 650.0])
        .with_title(APP_ID)
        .with_app_id(APP_ID);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        persistence_path: profile_path(),
        ..Default::default()
    };
    eframe::run_native(
        "FIIO Control Studio",
        options,
        Box::new(|cc| Ok(Box::new(app::StudioApp::new(cc)))),
    )
}

#[cfg(test)]
mod profile_tests {
    use super::*;
    #[test]
    fn migrate_once_and_keep_previous() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "fiio-profile-test-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        fs::create_dir_all(&root).unwrap();
        let old = root.join("old.ron");
        let new = root.join("new").join("app.ron");
        fs::write(&old, b"old names and settings").unwrap();
        migrate_profile(&old, &new).unwrap();
        assert_eq!(fs::read(&new).unwrap(), b"old names and settings");
        fs::write(&new, b"new settings").unwrap();
        migrate_profile(&old, &new).unwrap();
        assert_eq!(fs::read(&old).unwrap(), b"old names and settings");
        assert_eq!(fs::read(&new).unwrap(), b"new settings");
        fs::remove_file(&old).unwrap();
        fs::remove_file(&new).unwrap();
        fs::remove_dir(new.parent().unwrap()).unwrap();
        fs::remove_dir(&root).unwrap();
    }
}
