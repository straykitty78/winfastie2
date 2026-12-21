use super::core::{AppResult, DotfileConfig};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub fn create_symlink(config: &DotfileConfig) -> AppResult<()> {
    let source = resolve_path(&config.source)?;
    let destination = resolve_path(&config.destination)?;
    let source = fs::canonicalize(&source)?;

    if let Some(parent) = destination.parent().filter(|path| !path.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    remove_existing_file(&destination)?;
    create_platform_symlink(&source, &destination)?;
    Ok(())
}

fn resolve_path(value: &str) -> AppResult<PathBuf> {
    if value == "~" || value.starts_with("~/") {
        let home = env::var_os("HOME").ok_or("HOME is not set")?;
        let mut path = PathBuf::from(home);
        if value.len() > 2 {
            path.push(&value[2..]);
        }
        Ok(path)
    } else {
        Ok(PathBuf::from(value))
    }
}

fn remove_existing_file(destination: &Path) -> AppResult<()> {
    match fs::symlink_metadata(destination) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            fs::remove_file(destination)?;
        }
        Ok(metadata) if metadata.is_file() => {
            return Err(format!(
                "Destination already exists; move it before creating the symlink: {}",
                destination.display()
            )
            .into());
        }
        Ok(_) => {
            return Err(format!(
                "Destination exists and is not a file or symlink: {}",
                destination.display()
            )
            .into());
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

#[cfg(unix)]
fn create_platform_symlink(source: &Path, destination: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(source, destination)
}

#[cfg(windows)]
fn create_platform_symlink(source: &Path, destination: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_file(source, destination)
}
