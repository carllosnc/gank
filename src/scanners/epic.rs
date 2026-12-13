use crate::models::{Game, Platform};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

use std::collections::{HashMap, HashSet};
#[cfg(target_os = "windows")]
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
#[cfg(target_os = "windows")]
use winreg::RegKey;

#[derive(Debug, Deserialize)]
struct EpicManifest {
    #[serde(rename = "DisplayName")]
    display_name: Option<String>,
    #[serde(rename = "AppName")]
    app_name: Option<String>,
    #[serde(rename = "CatalogNamespace")]
    catalog_namespace: Option<String>,
    #[serde(rename = "CatalogItemId")]
    catalog_item_id: Option<String>,
    #[serde(rename = "InstallLocation")]
    install_location: Option<String>,
    #[serde(rename = "LaunchExecutable")]
    launch_executable: Option<String>,
    #[serde(rename = "MainGameAppName", default)]
    main_game_app_name: Option<String>,
    #[serde(rename = "bIsIncompleteInstall", default)]
    is_incomplete_install: Option<bool>,
    #[serde(rename = "InstallSize")]
    install_size: Option<u64>,
    #[serde(rename = "AppVersionString")]
    app_version_string: Option<String>,
}

#[derive(Debug, Deserialize)]
struct EglV2Installation {
    #[serde(default)]
    complete: Option<bool>,
    #[serde(default)]
    dir: Option<String>,
    #[serde(default)]
    namespace: Option<String>,
    #[serde(rename = "itemId", default)]
    item_id: Option<String>,
    #[serde(rename = "artifactId", default)]
    artifact_id: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(rename = "launchExecutable", default)]
    launch_executable: Option<String>,
}

#[derive(Debug, Deserialize)]
struct EglV2CatalogCache {
    #[serde(default)]
    items: HashMap<String, EglV2CatalogEntry>,
}

#[derive(Debug, Deserialize)]
struct EglV2CatalogEntry {
    item: Option<EglV2CatalogItem>,
}

#[derive(Debug, Deserialize)]
struct EglV2CatalogItem {
    #[serde(default)]
    title: Option<String>,
    #[serde(rename = "mainGameItem", default)]
    main_game_item: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct EglV2DiskSizeCache {
    #[serde(default)]
    entries: Vec<EglV2DiskSizeEntry>,
}

#[derive(Debug, Deserialize)]
struct EglV2DiskSizeEntry {
    app_id: Option<EglV2DiskSizeAppId>,
    bytes: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct EglV2DiskSizeAppId {
    #[serde(rename = "itemId", default)]
    item_id: Option<String>,
}

fn read_json_file<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let content = fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

pub struct EpicScanner;

impl EpicScanner {
    /// Detects the full path to `EpicGamesLauncher.exe` via Windows registry or standard locations.
    pub fn find_epic_launcher_exe() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        {
            use winreg::enums::{HKEY_CLASSES_ROOT, KEY_READ};
            let hkcr = RegKey::predef(HKEY_CLASSES_ROOT);
            if let Ok(key) =
                hkcr.open_subkey_with_flags(r"com.epicgames.launcher\shell\open\command", KEY_READ)
            {
                if let Ok(cmd_str) = key.get_value::<String, _>("") {
                    let exe_str = if let Some(first_quote) = cmd_str.find('"') {
                        if let Some(second_quote) = cmd_str[first_quote + 1..].find('"') {
                            &cmd_str[first_quote + 1..first_quote + 1 + second_quote]
                        } else {
                            &cmd_str
                        }
                    } else {
                        cmd_str.split_whitespace().next().unwrap_or(&cmd_str)
                    };

                    let path = PathBuf::from(exe_str);
                    if path.exists() {
                        return Some(path);
                    }
                }
            }
        }

        for fallback in [
            r"C:\Program Files (x86)\Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe",
            r"C:\Program Files\Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe",
            r"E:\Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe",
        ] {
            let p = PathBuf::from(fallback);
            if p.exists() {
                return Some(p);
            }
        }

        None
    }

    /// Checks if EpicGamesLauncher.exe is currently running in Windows.
    pub fn is_launcher_running() -> bool {
        crate::scanners::process::is_process_running("epicgameslauncher.exe")
    }

    /// Detects the manifests directory of Epic Games Launcher.
    pub fn find_manifests_dir() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        {
            // 1. Try registry
            let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
            for key_path in [
                r"SOFTWARE\WOW6432Node\Epic Games\EpicGamesLauncher",
                r"SOFTWARE\Epic Games\EpicGamesLauncher",
            ] {
                if let Ok(key) = hklm.open_subkey_with_flags(key_path, KEY_READ) {
                    if let Ok(app_data_path) = key.get_value::<String, _>("AppDataPath") {
                        let manifests = PathBuf::from(app_data_path).join("Manifests");
                        if manifests.exists() {
                            return Some(manifests);
                        }
                    }
                }
            }

            // 2. Try ProgramData environment variable
            if let Ok(program_data) = std::env::var("ProgramData") {
                let manifests = PathBuf::from(program_data)
                    .join("Epic")
                    .join("EpicGamesLauncher")
                    .join("Data")
                    .join("Manifests");
                if manifests.exists() {
                    return Some(manifests);
                }
            }
        }

        // 3. Fallback to default path
        let default_path = PathBuf::from(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests");
        if default_path.exists() {
            Some(default_path)
        } else {
            None
        }
    }

    /// Detects the data directory of Epic Games Launcher v2 (`com.epicgames.eglv2`).
    pub fn find_eglv2_data_dir() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        {
            let hkcu = RegKey::predef(HKEY_CURRENT_USER);
            if let Ok(key) =
                hkcu.open_subkey_with_flags(r"SOFTWARE\Epic Games\EpicGamesLauncher", KEY_READ)
            {
                if let Ok(app_data_path) = key.get_value::<String, _>("AppDataPath") {
                    let dir = PathBuf::from(app_data_path);
                    if dir.join("installations.jsonl").exists() {
                        return Some(dir);
                    }
                }
            }

            if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
                let dir = PathBuf::from(local_app_data).join("com.epicgames.eglv2");
                if dir.join("installations.jsonl").exists() {
                    return Some(dir);
                }
            }
        }

        None
    }

    /// Scans all `.item` files in Epic manifests directory and `eglv2` installations, returning installed games.
    pub fn scan_installed_games() -> Vec<Game> {
        let mut games = Vec::new();
        let mut seen_ids = HashSet::new();

        if let Some(manifests_dir) = Self::find_manifests_dir() {
            if let Ok(entries) = fs::read_dir(manifests_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|ext| ext.to_str()) == Some("item") {
                        if let Some(game) = Self::parse_item_file(&path) {
                            if seen_ids.insert(game.id.clone()) {
                                games.push(game);
                            }
                        }
                    }
                }
            }
        }

        if let Some(eglv2_dir) = Self::find_eglv2_data_dir() {
            for game in Self::scan_eglv2_games(&eglv2_dir) {
                if seen_ids.insert(game.id.clone()) {
                    games.push(game);
                }
            }
        }

        games.sort_by_key(|a| a.title.to_lowercase());
        games
    }

    fn scan_eglv2_games(data_dir: &Path) -> Vec<Game> {
        let mut games = Vec::new();
        let installations_path = data_dir.join("installations.jsonl");
        let content = match fs::read_to_string(&installations_path) {
            Ok(c) => c,
            Err(_) => return games,
        };

        let catalog_items: HashMap<String, EglV2CatalogItem> = read_json_file::<EglV2CatalogCache>(
            &data_dir
                .join("cache")
                .join("prod")
                .join("catalog-cache.json"),
        )
        .map(|c| {
            c.items
                .into_iter()
                .filter_map(|(k, v)| v.item.map(|item| (k, item)))
                .collect()
        })
        .unwrap_or_default();

        let disk_sizes: HashMap<String, u64> = read_json_file::<EglV2DiskSizeCache>(
            &data_dir.join("cache").join("disk-size-cache.json"),
        )
        .map(|c| {
            c.entries
                .into_iter()
                .filter_map(|e| {
                    let id = e.app_id?.item_id?;
                    let bytes = e.bytes?;
                    if bytes >= 0.0 {
                        Some((id, bytes as u64))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default();

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let inst: EglV2Installation = match serde_json::from_str(trimmed) {
                Ok(v) => v,
                Err(_) => continue,
            };

            if inst.complete != Some(true) {
                continue;
            }

            let app_name = match inst.artifact_id.as_deref().map(str::trim) {
                Some(s) if !s.is_empty() => s.to_string(),
                _ => continue,
            };
            let item_id = match inst.item_id.as_deref().map(str::trim) {
                Some(s) if !s.is_empty() => s.to_string(),
                _ => continue,
            };

            if app_name == "Launcher" {
                continue;
            }

            let catalog_item = catalog_items.get(&item_id);
            if let Some(ci) = catalog_item {
                if ci.main_game_item.is_some() {
                    continue;
                }
            }

            let title = catalog_item
                .and_then(|ci| ci.title.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .or_else(|| {
                    inst.dir.as_deref().and_then(|d| {
                        Path::new(d)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .map(ToString::to_string)
                    })
                });

            let title = match title {
                Some(t) if !t.is_empty() && !t.starts_with("Unreal Engine") => t,
                _ => continue,
            };

            let app_identifier = match inst.namespace.as_deref().map(str::trim) {
                Some(ns) if !ns.is_empty() => format!("{}%3A{}%3A{}", ns, item_id, app_name),
                _ => app_name.clone(),
            };

            let launch_uri = format!(
                "com.epicgames.launcher://apps/{}?action=launch&silent=true",
                app_identifier
            );
            let mut game = Game::new(&app_name, title, Platform::EpicGames, launch_uri);
            game.install_size = disk_sizes.get(&item_id).copied();
            game.version = inst.version;

            if let Some(cached_cover) = crate::artwork::get_cached_cover(&app_name) {
                game.cover_image_path = Some(cached_cover);
            }

            if let Some(install_dir) = inst.dir {
                let p = PathBuf::from(install_dir);
                if p.exists() {
                    if let Some(exe_name) = &inst.launch_executable {
                        let full_exe = p.join(exe_name);
                        if full_exe.exists() {
                            game.executable_path = Some(full_exe);
                        }
                    }
                    game.install_dir = Some(p);
                }
            }

            games.push(game);
        }

        games
    }

    fn parse_item_file(path: &Path) -> Option<Game> {
        let content = fs::read_to_string(path).ok()?;
        let manifest: EpicManifest = serde_json::from_str(&content).ok()?;

        // Skip incomplete installations
        if manifest.is_incomplete_install.unwrap_or(false) {
            return None;
        }

        // Skip DLCs / Addons where main game is different
        if let Some(main_app) = &manifest.main_game_app_name {
            if !main_app.trim().is_empty() {
                return None;
            }
        }

        let title = manifest.display_name?.trim().to_string();
        let app_name = manifest.app_name?.trim().to_string();

        if title.is_empty() || app_name.is_empty() {
            return None;
        }

        // Filter out non-game software like Unreal Engine editors
        if title.starts_with("Unreal Engine") || app_name == "Launcher" {
            return None;
        }

        // Epic URI format: com.epicgames.launcher://apps/<CatalogNamespace>%3A<CatalogItemId>%3A<AppName>?action=launch&silent=true
        let app_identifier = if let (Some(ns), Some(item_id)) =
            (&manifest.catalog_namespace, &manifest.catalog_item_id)
        {
            if !ns.is_empty() && !item_id.is_empty() {
                format!("{}%3A{}%3A{}", ns, item_id, app_name)
            } else {
                app_name.clone()
            }
        } else {
            app_name.clone()
        };

        let launch_uri = format!(
            "com.epicgames.launcher://apps/{}?action=launch&silent=true",
            app_identifier
        );
        let mut game = Game::new(&app_name, title, Platform::EpicGames, launch_uri);
        game.install_size = manifest.install_size;
        game.version = manifest.app_version_string;

        // Check if cover image is available in local cache
        if let Some(cached_cover) = crate::artwork::get_cached_cover(&app_name) {
            game.cover_image_path = Some(cached_cover);
        }

        if let Some(install_dir) = manifest.install_location {
            let p = PathBuf::from(install_dir);
            if p.exists() {
                if let Some(exe_name) = &manifest.launch_executable {
                    let full_exe = p.join(exe_name);
                    if full_exe.exists() {
                        game.executable_path = Some(full_exe);
                    }
                }
                game.install_dir = Some(p);
            }
        }

        Some(game)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scan_epic_games() {
        println!(
            "Epic launcher path: {:?}",
            EpicScanner::find_epic_launcher_exe()
        );
        println!("Epic is running: {}", EpicScanner::is_launcher_running());

        let games = EpicScanner::scan_installed_games();
        println!("Epic Games encontradas: {}", games.len());
        for game in &games {
            println!(
                "- {} (Size: {:?}, Cover: {:?}, Ver: {:?}, Exe: {:?})",
                game.title,
                game.formatted_size(),
                game.cover_image_path,
                game.version,
                game.executable_path
            );
        }
    }
}
