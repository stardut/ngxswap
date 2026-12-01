use std::{
    fs, io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

use crate::model::invalid;

pub fn install_cli(directory: Option<PathBuf>) -> io::Result<PathBuf> {
    let executable = std::env::current_exe()?;
    let source = executable
        .parent()
        .expect("executable has a directory")
        .join("ngxswap")
        .canonicalize()?;
    if source.starts_with("/Volumes")
        || source
            .components()
            .any(|part| part.as_os_str() == "AppTranslocation")
    {
        return Err(invalid(
            "Copy NgxSwap.app to Applications before installing the CLI",
        ));
    }

    let directory = match directory {
        Some(directory) => directory,
        None => dirs::home_dir()
            .ok_or_else(|| io::Error::other("Could not find the home directory"))?
            .join(".local/bin"),
    };
    install_link(&source, &directory)
}

fn install_link(source: &Path, directory: &Path) -> io::Result<PathBuf> {
    if !directory.is_absolute() {
        return Err(invalid("The CLI install directory must be absolute"));
    }
    fs::create_dir_all(directory)?;
    let target = directory.join("ngxswap");
    match symlink(source, &target) {
        Ok(()) => Ok(target),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            if fs::read_link(&target).ok().as_deref() == Some(source) {
                Ok(target)
            } else {
                Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("A different CLI already exists at {}", target.display()),
                ))
            }
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_overwrites_an_existing_cli() {
        let data = tempfile::tempdir().unwrap();
        let source = data.path().join("bundled-ngxswap");
        fs::write(&source, "bundled").unwrap();
        let destination = data.path().join("bin");
        fs::create_dir(&destination).unwrap();
        fs::write(destination.join("ngxswap"), "user").unwrap();
        assert_eq!(
            install_link(&source, &destination).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            fs::read_to_string(destination.join("ngxswap")).unwrap(),
            "user"
        );

        let empty = data.path().join("empty");
        let installed = install_link(&source, &empty).unwrap();
        assert_eq!(install_link(&source, &empty).unwrap(), installed);
        assert_eq!(fs::read_link(installed).unwrap(), source);
    }
}
