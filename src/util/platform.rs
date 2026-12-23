//! Platform specific paths and shell integration.

use std::path::{Path, PathBuf};
use std::process::Command;

fn home() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf())
}

/// Folders where the game keeps `GorgonSettings.txt` (and usually `ChatLogs`), in search order.
pub fn gorgon_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    let Some(h) = home() else { return v };
    let proton = "pfx/drive_c/users/steamuser/AppData/LocalLow/Elder Game/Project Gorgon";
    if cfg!(windows) {
        v.push(h.join("AppData").join("LocalLow").join("Elder Game").join("Project Gorgon"));
    } else if cfg!(target_os = "macos") {
        v.push(h.join("Library/Application Support/Elder Game/Project Gorgon"));
        v.push(h.join("Library/Application Support/unity.Elder Game.Project Gorgon"));
    } else {
        v.push(h.join(".config/unity3d/Elder Game/Project Gorgon"));
        v.push(h.join(".local/share/Steam/steamapps/compatdata/342940").join(proton));
        v.push(h.join(".var/app/com.valvesoftware.Steam/.config/unity3d/Elder Game/Project Gorgon"));
        v.push(h.join(".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/compatdata/342940").join(proton));
        v.push(h.join("snap/steam/common/.config/unity3d/Elder Game/Project Gorgon"));
        v.push(h.join("snap/steam/common/.local/share/Steam/steamapps/compatdata/342940").join(proton));
        v.push(h.join(".steam/debian-installation/steamapps/compatdata/342940").join(proton));
        v.push(h.join(".steam/steam/steamapps/compatdata/342940").join(proton));
    }
    v
}

pub fn find_gorgon_settings() -> Option<PathBuf> {
    gorgon_dirs().into_iter().map(|d| d.join("GorgonSettings.txt")).find(|p| p.is_file())
}

/// Default chat log folder: next to the settings file if known, else the first candidate
/// game folder that has a `ChatLogs` directory.
pub fn find_chat_logs_dir(settings: Option<&Path>) -> Option<PathBuf> {
    if let Some(s) = settings {
        if let Some(parent) = s.parent() {
            let d = parent.join("ChatLogs");
            if d.is_dir() {
                return Some(d);
            }
        }
    }
    gorgon_dirs().into_iter().map(|d| d.join("ChatLogs")).find(|p| p.is_dir())
}

/// A file or folder beside the program (e.g. the `ui-themes` folder).
pub fn beside_exe(name: &str) -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
        .join(name)
}

pub fn config_dir() -> PathBuf {
    directories::ProjectDirs::from("", "", "PG Chat Log Viewer")
        .map(|p| p.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Where downloaded game data is kept (safe to delete: it is downloaded again when needed).
pub fn game_data_dir() -> PathBuf {
    directories::ProjectDirs::from("", "", "PG Chat Log Viewer")
        .map(|p| p.cache_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("cache"))
        .join("game-data")
}

/// Open the OS file manager with `path` selected.
pub fn show_in_file_manager(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg("-R").arg(path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dir = path.parent().unwrap_or(path);
        let _ = Command::new("xdg-open").arg(dir).spawn();
    }
}

/// Open `path` with the configured external editor, or the OS default application.
pub fn open_external(editor: Option<&str>, path: &Path) -> Result<(), String> {
    if let Some(ed) = editor.map(str::trim).filter(|e| !e.is_empty()) {
        return Command::new(ed).arg(path).spawn().map(|_| ()).map_err(|e| format!("Could not start {ed}: {e}"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        Command::new("cmd")
            .raw_arg(format!("/C start \"\" \"{}\"", path.display()))
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

/// Write an egui image as a 32-bit BMP (developer screenshots).
pub fn write_bmp(path: &Path, img: &egui::ColorImage) -> std::io::Result<()> {
    let (w, h) = (img.size[0] as u32, img.size[1] as u32);
    let data_len = w * h * 4;
    let mut out = Vec::with_capacity(54 + data_len as usize);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(54 + data_len).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(-(h as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);
    for p in &img.pixels {
        out.extend_from_slice(&[p.b(), p.g(), p.r(), 255]);
    }
    std::fs::write(path, out)
}
