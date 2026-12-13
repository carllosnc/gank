use crate::models::{Game, Platform};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub struct EmulatorScanner;

#[derive(Debug, Clone)]
struct KnownEmulator {
    id: &'static str,
    name: &'static str,
    executable_names: &'static [&'static str],
    candidate_paths: &'static [&'static str],
    supported_extensions: &'static [&'static str],
}

const KNOWN_EMULATORS: &[KnownEmulator] = &[
    KnownEmulator {
        id: "retroarch",
        name: "RetroArch",
        executable_names: &["retroarch.exe"],
        candidate_paths: &[
            r"C:\RetroArch-Win64\retroarch.exe",
            r"C:\Program Files\RetroArch\retroarch.exe",
            r"C:\Program Files (x86)\Steam\steamapps\common\RetroArch\retroarch.exe",
            r"D:\SteamLibrary\steamapps\common\RetroArch\retroarch.exe",
            r"D:\RetroArch\retroarch.exe",
        ],
        supported_extensions: &["nes", "sfc", "smc", "gba", "gb", "gbc", "n64", "z64", "chd"],
    },
    KnownEmulator {
        id: "rpcs3",
        name: "RPCS3 (PlayStation 3)",
        executable_names: &["rpcs3.exe"],
        candidate_paths: &[
            r"C:\RPCS3\rpcs3.exe",
            r"C:\Program Files\RPCS3\rpcs3.exe",
            r"D:\RPCS3\rpcs3.exe",
            r"E:\RPCS3\rpcs3.exe",
        ],
        supported_extensions: &["pkg"],
    },
    KnownEmulator {
        id: "dolphin",
        name: "Dolphin (GameCube / Wii)",
        executable_names: &["Dolphin.exe", "DolphinWx.exe"],
        candidate_paths: &[
            r"C:\Program Files\Dolphin\Dolphin.exe",
            r"C:\Dolphin\Dolphin.exe",
            r"D:\Dolphin\Dolphin.exe",
        ],
        supported_extensions: &["rvz", "gcm", "wbfs", "cso"],
    },
    KnownEmulator {
        id: "pcsx2",
        name: "PCSX2 (PlayStation 2)",
        executable_names: &["pcsx2-qt.exe", "pcsx2-qtx64.exe", "pcsx2.exe"],
        candidate_paths: &[
            r"C:\Program Files\PCSX2\pcsx2-qt.exe",
            r"C:\Program Files (x86)\PCSX2\pcsx2.exe",
            r"C:\PCSX2\pcsx2-qt.exe",
            r"D:\PCSX2\pcsx2-qt.exe",
        ],
        supported_extensions: &["iso", "chd", "cso"],
    },
    KnownEmulator {
        id: "ppsspp",
        name: "PPSSPP (PSP)",
        executable_names: &["PPSSPPWindows64.exe", "PPSSPPWindows.exe"],
        candidate_paths: &[
            r"C:\Program Files\PPSSPP\PPSSPPWindows64.exe",
            r"C:\PPSSPP\PPSSPPWindows64.exe",
            r"D:\PPSSPP\PPSSPPWindows64.exe",
        ],
        supported_extensions: &["cso", "iso"],
    },
    KnownEmulator {
        id: "duckstation",
        name: "DuckStation (PlayStation 1)",
        executable_names: &[
            "duckstation-qt-x64-ReleaseLTCG.exe",
            "duckstation-nogui-x64-ReleaseLTCG.exe",
        ],
        candidate_paths: &[
            r"C:\DuckStation\duckstation-qt-x64-ReleaseLTCG.exe",
            r"C:\Program Files\DuckStation\duckstation-qt-x64-ReleaseLTCG.exe",
            r"D:\DuckStation\duckstation-qt-x64-ReleaseLTCG.exe",
        ],
        supported_extensions: &["chd", "cue", "iso"],
    },
    KnownEmulator {
        id: "cemu",
        name: "Cemu (Wii U)",
        executable_names: &["Cemu.exe"],
        candidate_paths: &[
            r"C:\Cemu\Cemu.exe",
            r"C:\Program Files\Cemu\Cemu.exe",
            r"D:\Cemu\Cemu.exe",
        ],
        supported_extensions: &["wua", "rpx"],
    },
    KnownEmulator {
        id: "ryujinx",
        name: "Ryujinx (Switch)",
        executable_names: &["Ryujinx.exe"],
        candidate_paths: &[r"C:\Ryujinx\Ryujinx.exe", r"D:\Ryujinx\Ryujinx.exe"],
        supported_extensions: &["nsp", "xci"],
    },
];

impl EmulatorScanner {
    /// Detects installed standalone emulators and discovered ROMs.
    pub fn scan_installed_games() -> Vec<Game> {
        let mut results = Vec::new();
        let mut detected_emulators: Vec<(KnownEmulator, PathBuf)> = Vec::new();
        let mut seen_ids = HashSet::new();

        // 1. Scan for installed emulator executables
        for emu in KNOWN_EMULATORS {
            if let Some(exe_path) = Self::find_emulator_binary(emu) {
                detected_emulators.push((emu.clone(), exe_path.clone()));

                let id = format!("emu_{}", emu.id);
                if !seen_ids.contains(&id) {
                    seen_ids.insert(id.clone());

                    let mut game = Game::new(
                        id,
                        emu.name,
                        Platform::Emulator,
                        exe_path.to_string_lossy().to_string(),
                    );
                    game.executable_path = Some(exe_path.clone());
                    game.install_dir = exe_path.parent().map(|p| p.to_path_buf());
                    results.push(game);
                }
            }
        }

        // 2. Scan standard ROM directories and emulator-configured game directories
        let mut scanned_dirs: HashSet<(PathBuf, bool)> = HashSet::new();
        for rom_dir in Self::get_standard_rom_dirs() {
            if rom_dir.exists() && rom_dir.is_dir() {
                scanned_dirs.insert((rom_dir, false));
            }
        }
        for (rom_dir, recursive) in Self::get_emulator_configured_rom_dirs(&detected_emulators) {
            if rom_dir.exists() && rom_dir.is_dir() {
                scanned_dirs.insert((rom_dir, recursive));
            }
        }

        for (rom_dir, recursive) in scanned_dirs {
            Self::scan_rom_directory(
                &rom_dir,
                recursive,
                &detected_emulators,
                &mut seen_ids,
                &mut results,
            );
        }

        results.sort_by_key(|a| a.title.to_lowercase());
        results
    }

    /// Finds candidate paths for a given emulator.
    fn find_emulator_binary(emu: &KnownEmulator) -> Option<PathBuf> {
        // 1. Check AppData
        if let Ok(app_data) = std::env::var("APPDATA") {
            let app_data_dir = PathBuf::from(app_data).join(emu.id);
            for exe_name in emu.executable_names {
                let p = app_data_dir.join(exe_name);
                if p.exists() {
                    return Some(p);
                }
            }
        }

        // 2. Check Candidate absolute paths
        for candidate in emu.candidate_paths {
            let p = PathBuf::from(candidate);
            if p.exists() {
                return Some(p);
            }
        }

        None
    }

    /// Returns the user's Documents directories (including OneDrive / Windows Shell Folders).
    fn get_documents_dirs() -> Vec<PathBuf> {
        let mut docs = Vec::new();

        #[cfg(target_os = "windows")]
        {
            use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
            use winreg::RegKey;
            let hkcu = RegKey::predef(HKEY_CURRENT_USER);
            if let Ok(key) = hkcu.open_subkey_with_flags(
                r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders",
                KEY_READ,
            ) {
                if let Ok(personal) = key.get_value::<String, _>("Personal") {
                    let p = PathBuf::from(personal);
                    if p.exists() && !docs.contains(&p) {
                        docs.push(p);
                    }
                }
            }
        }

        if let Ok(profile) = std::env::var("USERPROFILE") {
            let p = PathBuf::from(profile);
            for candidate in [p.join("Documents"), p.join("OneDrive").join("Documents")] {
                if candidate.exists() && !docs.contains(&candidate) {
                    docs.push(candidate);
                }
            }
        }

        docs
    }

    /// Reads configured game/ROM directories from installed emulators' config files.
    fn get_emulator_configured_rom_dirs(
        emulators: &[(KnownEmulator, PathBuf)],
    ) -> Vec<(PathBuf, bool)> {
        let mut dirs = Vec::new();
        let docs_dirs = Self::get_documents_dirs();
        let app_data = std::env::var("APPDATA").ok().map(PathBuf::from);

        for (emu, exe_path) in emulators {
            match emu.id {
                "pcsx2" => {
                    let mut ini_candidates = Vec::new();
                    for docs in &docs_dirs {
                        ini_candidates.push(docs.join("PCSX2").join("inis").join("PCSX2.ini"));
                    }
                    if let Some(ad) = &app_data {
                        ini_candidates.push(ad.join("PCSX2").join("inis").join("PCSX2.ini"));
                    }
                    if let Some(exe_dir) = exe_path.parent() {
                        ini_candidates.push(exe_dir.join("inis").join("PCSX2.ini"));
                    }
                    for ini in ini_candidates {
                        if ini.exists() {
                            dirs.extend(Self::parse_qt_gamelist_ini(&ini));
                        }
                    }
                }
                "duckstation" => {
                    let mut ini_candidates = Vec::new();
                    for docs in &docs_dirs {
                        ini_candidates.push(docs.join("DuckStation").join("settings.ini"));
                    }
                    if let Some(ad) = &app_data {
                        ini_candidates.push(ad.join("DuckStation").join("settings.ini"));
                    }
                    if let Some(exe_dir) = exe_path.parent() {
                        ini_candidates.push(exe_dir.join("settings.ini"));
                    }
                    for ini in ini_candidates {
                        if ini.exists() {
                            dirs.extend(Self::parse_qt_gamelist_ini(&ini));
                        }
                    }
                }
                "dolphin" => {
                    let mut ini_candidates = Vec::new();
                    for docs in &docs_dirs {
                        ini_candidates.push(
                            docs.join("Dolphin Emulator")
                                .join("Config")
                                .join("Dolphin.ini"),
                        );
                    }
                    if let Some(ad) = &app_data {
                        ini_candidates.push(
                            ad.join("Dolphin Emulator")
                                .join("Config")
                                .join("Dolphin.ini"),
                        );
                    }
                    for ini in ini_candidates {
                        if ini.exists() {
                            dirs.extend(Self::parse_dolphin_ini(&ini));
                        }
                    }
                }
                _ => {}
            }
        }

        dirs
    }

    /// Parses `[GameList]` `Paths` and `RecursivePaths` from PCSX2 / DuckStation INI files.
    fn parse_qt_gamelist_ini(path: &Path) -> Vec<(PathBuf, bool)> {
        let Ok(content) = std::fs::read_to_string(path) else {
            return Vec::new();
        };
        let mut result = Vec::new();
        let mut in_gamelist = false;

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                in_gamelist = trimmed.eq_ignore_ascii_case("[GameList]");
                continue;
            }
            if !in_gamelist {
                continue;
            }
            if let Some((key, val)) = trimmed.split_once('=') {
                let key = key.trim();
                let val = val.trim();
                if val.is_empty() {
                    continue;
                }
                if key.eq_ignore_ascii_case("RecursivePaths") {
                    result.push((PathBuf::from(val), true));
                } else if key.eq_ignore_ascii_case("Paths") {
                    result.push((PathBuf::from(val), false));
                }
            }
        }

        result
    }

    /// Parses `[General]` `ISOPathN` and `RecursiveISOPaths` from Dolphin.ini.
    fn parse_dolphin_ini(path: &Path) -> Vec<(PathBuf, bool)> {
        let Ok(content) = std::fs::read_to_string(path) else {
            return Vec::new();
        };
        let mut paths = Vec::new();
        let mut recursive = false;
        let mut in_general = false;

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                in_general = trimmed.eq_ignore_ascii_case("[General]");
                continue;
            }
            if !in_general {
                continue;
            }
            if let Some((key, val)) = trimmed.split_once('=') {
                let key = key.trim();
                let val = val.trim();
                if key.eq_ignore_ascii_case("RecursiveISOPaths") {
                    recursive = val.eq_ignore_ascii_case("True");
                } else if key.starts_with("ISOPath")
                    && !key.eq_ignore_ascii_case("ISOPaths")
                    && !val.is_empty()
                {
                    paths.push(PathBuf::from(val));
                }
            }
        }

        paths.into_iter().map(|p| (p, recursive)).collect()
    }

    /// Returns standard folders where users typically store ROMs on Windows.
    fn get_standard_rom_dirs() -> Vec<PathBuf> {
        let mut dirs = Vec::new();

        for docs in Self::get_documents_dirs() {
            dirs.push(docs.join("Roms"));
        }

        if let Ok(profile) = std::env::var("USERPROFILE") {
            let p = PathBuf::from(profile);
            dirs.push(p.join("Roms"));
            dirs.push(p.join("Games").join("Roms"));
            dirs.push(p.join("Emulators").join("Roms"));
        }

        for drive in ["C:\\", "D:\\", "E:\\", "F:\\"] {
            dirs.push(PathBuf::from(drive).join("Roms"));
            dirs.push(PathBuf::from(drive).join("Games").join("Roms"));
        }

        dirs
    }

    /// Scans a directory for ROM files and matches them with available emulators.
    fn scan_rom_directory(
        dir: &Path,
        recursive: bool,
        emulators: &[(KnownEmulator, PathBuf)],
        seen_ids: &mut HashSet<String>,
        results: &mut Vec<Game>,
    ) {
        let max_depth = if recursive { 5 } else { 1 };
        Self::scan_rom_directory_depth(dir, 0, max_depth, emulators, seen_ids, results);
    }

    fn scan_rom_directory_depth(
        dir: &Path,
        depth: usize,
        max_depth: usize,
        emulators: &[(KnownEmulator, PathBuf)],
        seen_ids: &mut HashSet<String>,
        results: &mut Vec<Game>,
    ) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                Self::try_add_rom_file(&path, emulators, seen_ids, results);
            } else if path.is_dir() && depth < max_depth {
                Self::scan_rom_directory_depth(
                    &path,
                    depth + 1,
                    max_depth,
                    emulators,
                    seen_ids,
                    results,
                );
            }
        }
    }

    fn try_add_rom_file(
        path: &Path,
        emulators: &[(KnownEmulator, PathBuf)],
        seen_ids: &mut HashSet<String>,
        results: &mut Vec<Game>,
    ) {
        let Some(ext_lower) = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
        else {
            return;
        };
        if !Self::is_rom_extension(&ext_lower) {
            return;
        }

        let file_stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let title = Self::clean_rom_title(file_stem);
        let id = format!(
            "rom_{}_{}",
            ext_lower,
            title.to_lowercase().replace(' ', "_")
        );

        if seen_ids.contains(&id) || title.is_empty() {
            return;
        }
        seen_ids.insert(id.clone());

        // Find best matching emulator for this extension
        let matching_emu = emulators
            .iter()
            .find(|(emu, _)| emu.supported_extensions.contains(&ext_lower.as_str()));

        let launch_uri = if let Some((_, exe_path)) = matching_emu {
            format!(
                "\"{}\" \"{}\"",
                exe_path.to_string_lossy(),
                path.to_string_lossy()
            )
        } else {
            path.to_string_lossy().to_string()
        };

        let mut game = Game::new(id, title, Platform::Emulator, launch_uri);
        game.install_dir = path.parent().map(|p| p.to_path_buf());
        game.install_size = path.metadata().ok().map(|m| m.len());
        results.push(game);
    }

    fn is_rom_extension(ext: &str) -> bool {
        matches!(
            ext,
            "iso"
                | "chd"
                | "rvz"
                | "cso"
                | "wbfs"
                | "nes"
                | "sfc"
                | "smc"
                | "gba"
                | "gb"
                | "gbc"
                | "n64"
                | "z64"
                | "pkg"
                | "nsp"
                | "xci"
                | "wua"
        )
    }

    /// Cleans standard dump tags from ROM titles (e.g. "Super Mario World (USA) [!].sfc" -> "Super Mario World")
    fn clean_rom_title(raw: &str) -> String {
        let mut clean = String::new();
        let mut in_paren = false;
        let mut in_bracket = false;

        for c in raw.chars() {
            if c == '(' {
                in_paren = true;
            } else if c == ')' {
                in_paren = false;
            } else if c == '[' {
                in_bracket = true;
            } else if c == ']' {
                in_bracket = false;
            } else if !in_paren && !in_bracket {
                clean.push(c);
            }
        }

        clean.trim().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_emulator_scanner_runs_without_panic() {
        let games = EmulatorScanner::scan_installed_games();
        println!("Discovered {} emulator/ROM items", games.len());
        for g in &games {
            println!(
                "- {} (Size: {:?}, Launch: {})",
                g.title,
                g.formatted_size(),
                g.launch_uri
            );
        }
    }

    #[test]
    fn test_clean_rom_title() {
        assert_eq!(
            EmulatorScanner::clean_rom_title("Super Mario World (USA) [!]"),
            "Super Mario World"
        );
        assert_eq!(
            EmulatorScanner::clean_rom_title(
                "The Legend of Zelda - Ocarina of Time (Europe) (En,Fr,De)"
            ),
            "The Legend of Zelda - Ocarina of Time"
        );
    }

    #[test]
    fn test_is_rom_extension() {
        assert!(EmulatorScanner::is_rom_extension("iso"));
        assert!(EmulatorScanner::is_rom_extension("chd"));
        assert!(EmulatorScanner::is_rom_extension("rvz"));
        assert!(!EmulatorScanner::is_rom_extension("txt"));
        assert!(!EmulatorScanner::is_rom_extension("exe"));
    }
}
