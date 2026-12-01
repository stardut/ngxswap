use std::{
    fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

use serde::Serialize;

use crate::{model::invalid, workspace::Workspace};

#[cfg(target_arch = "aarch64")]
const HOMEBREW: &str = "/opt/homebrew/bin/brew";
#[cfg(not(target_arch = "aarch64"))]
const HOMEBREW: &str = "/usr/local/bin/brew";
#[cfg(target_arch = "aarch64")]
pub const EXECUTABLE: &str = "/opt/homebrew/bin/nginx";
#[cfg(not(target_arch = "aarch64"))]
pub const EXECUTABLE: &str = "/usr/local/bin/nginx";

#[derive(Serialize)]
pub struct DetectedFile {
    pub path: PathBuf,
    pub found: bool,
}

#[derive(Serialize)]
pub struct Installation {
    pub executable: DetectedFile,
    pub homebrew: DetectedFile,
    pub model: DetectedFile,
    pub main_config: DetectedFile,
}

pub fn detect_installation() -> io::Result<Installation> {
    let workspace = Workspace::local()?;
    let executable = workspace.nginx_executable()?;

    Ok(Installation {
        executable: DetectedFile {
            found: is_executable(&executable)?,
            path: executable,
        },
        homebrew: DetectedFile {
            found: is_executable(Path::new(HOMEBREW))?,
            path: HOMEBREW.into(),
        },
        model: detect_file(workspace.model_path())?,
        main_config: detect_file(workspace.nginx_path())?,
    })
}

pub fn verify_executable(path: &Path) -> io::Result<()> {
    if !path.is_absolute() || !is_executable(path)? {
        return Err(invalid(
            "Choose an absolute path to an executable Nginx binary",
        ));
    }
    let result = Command::new(path).arg("-v").output()?;
    if !result.status.success()
        || !String::from_utf8_lossy(&result.stderr)
            .trim_start()
            .starts_with("nginx version: nginx/")
    {
        return Err(invalid(format!(
            "The executable did not report an Nginx version: {}",
            path.display()
        )));
    }
    Ok(())
}

pub fn install_homebrew_nginx() -> io::Result<PathBuf> {
    let path = PathBuf::from(EXECUTABLE);
    if is_executable(&path)? {
        verify_executable(&path)?;
        return Ok(path);
    }
    if !is_executable(Path::new(HOMEBREW))? {
        return Err(invalid(
            "Install Homebrew or choose an existing Nginx executable",
        ));
    }
    let result = Command::new(HOMEBREW)
        .args(["install", "nginx"])
        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
        .output()?;
    if !result.status.success() {
        return Err(io::Error::other(format!(
            "Homebrew could not install Nginx ({}):\n{}{}",
            result.status,
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        )));
    }
    verify_executable(&path)?;
    Ok(path)
}

fn is_executable(path: &Path) -> io::Result<bool> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(metadata.is_file() && metadata.permissions().mode() & 0o111 != 0),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn detect_file(path: PathBuf) -> io::Result<DetectedFile> {
    let found = match fs::metadata(&path) {
        Ok(metadata) => metadata.is_file(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => {
            return Err(io::Error::new(
                error.kind(),
                format!("{}: {error}", path.display()),
            ))
        }
    };
    Ok(DetectedFile { path, found })
}
