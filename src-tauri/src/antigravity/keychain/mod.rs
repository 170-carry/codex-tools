#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as platform;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;

use super::credentials::{decode, Credentials};
use std::{fs, path::PathBuf};

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Snapshot {
    system: Option<Vec<u8>>,
    file: Option<Vec<u8>>,
}

pub fn snapshot() -> Result<Snapshot, String> {
    let system = platform::read()?;
    let file = match fs::read(fallback_path()?) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    Ok(Snapshot { system, file })
}

pub fn restore(snapshot: &Snapshot) -> Result<(), String> {
    match &snapshot.system {
        Some(bytes) => platform::write(bytes)?,
        None => platform::delete()?,
    }
    let path = fallback_path()?;
    match &snapshot.file {
        Some(bytes) => crate::auth::write_auth_file_atomically(&path, bytes),
        None => match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        },
    }
}

pub fn fallback_path() -> Result<PathBuf, String> {
    Ok(dirs::home_dir()
        .ok_or("无法读取用户目录")?
        .join(".gemini/antigravity/antigravity-oauth-token"))
}

pub fn read() -> Result<Option<Credentials>, String> {
    if let Some(bytes) = platform::read()? {
        return decode(&bytes).map(Some);
    }
    match fs::read(fallback_path()?) {
        Ok(bytes) => decode(&bytes).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn write(credentials: &Credentials) -> Result<(), String> {
    let bytes = serde_json::to_vec(credentials).map_err(|e| e.to_string())?;
    platform::write(&bytes)?;
    super::store::write_json(&fallback_path()?, credentials)
}
