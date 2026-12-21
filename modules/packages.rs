use super::core::{command_exists, is_root, run_command, AppResult};
use std::{env, fs, process::Command};

pub fn install_pacman_packages(packages: &[String]) -> AppResult<()> {
    if packages.is_empty() {
        return Ok(());
    }

    println!("[*] Installing pacman packages: {}", packages.join(", "));
    let mut failures = Vec::new();
    for package in packages {
        let args = vec![
            "pacman".into(),
            "-S".into(),
            "--noconfirm".into(),
            "--needed".into(),
            package.clone(),
        ];
        if let Err(error) = run_command(&args, true) {
            eprintln!("[!] Warning: Could not install package '{package}': {error}");
            failures.push(package.as_str());
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!("Could not install: {}", failures.join(", ")).into())
    }
}

pub fn install_aur_packages(packages: &[String]) -> AppResult<()> {
    if packages.is_empty() {
        return Ok(());
    }

    let helper = "yay";
    if !command_exists(helper) {
        install_yay()?;
    }

    println!(
        "[*] Installing AUR packages via {helper}: {}",
        packages.join(", ")
    );
    let mut failures = Vec::new();
    for package in packages {
        let args = vec![
            helper.into(),
            "-S".into(),
            "--noconfirm".into(),
            "--needed".into(),
            package.clone(),
        ];
        if let Err(error) = run_command(&args, false) {
            eprintln!("[!] Warning: Could not install AUR package '{package}': {error}");
            failures.push(package.as_str());
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!("Could not install AUR packages: {}", failures.join(", ")).into())
    }
}

pub fn install_flatpak_packages(packages: &[String]) -> AppResult<()> {
    if packages.is_empty() {
        return Ok(());
    }

    run_command(
        &[
            "flatpak".into(),
            "--user".into(),
            "remote-add".into(),
            "--if-not-exists".into(),
            "flathub".into(),
            "https://flathub.org/repo/flathub.flatpakrepo".into(),
        ],
        false,
    )?;

    let mut failures = Vec::new();
    for package in packages {
        let args = vec![
            "flatpak".into(),
            "install".into(),
            "--user".into(),
            "--noninteractive".into(),
            "flathub".into(),
            package.clone(),
        ];
        if let Err(error) = run_command(&args, false) {
            eprintln!("[!] Warning: Could not install Flatpak '{package}': {error}");
            failures.push(package.as_str());
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!("Could not install Flatpaks: {}", failures.join(", ")).into())
    }
}

fn install_yay() -> AppResult<()> {
    if is_root() {
        return Err("Install yay as a regular user, then run this wizard again.".into());
    }

    println!("[*] Yay not found. Installing yay-bin...");
    let dependencies = vec![
        "pacman".into(),
        "-S".into(),
        "--noconfirm".into(),
        "--needed".into(),
        "git".into(),
        "base-devel".into(),
    ];
    run_command(&dependencies, true)?;

    let build_dir = env::temp_dir().join(format!("etherean-yay-{}", std::process::id()));
    if build_dir.exists() {
        return Err(format!(
            "Temporary build directory already exists: {}",
            build_dir.display()
        )
        .into());
    }

    let build_path = build_dir.to_string_lossy().into_owned();
    let clone_result = Command::new("git")
        .args([
            "clone",
            "https://aur.archlinux.org/yay-bin.git",
            build_path.as_str(),
        ])
        .status();
    let clone_status = match clone_result {
        Ok(status) => status,
        Err(error) => {
            let cleanup = remove_build_dir(&build_dir);
            return match cleanup {
                Ok(()) => Err(error.into()),
                Err(cleanup_error) => {
                    Err(format!("{error}; cleanup failed: {cleanup_error}").into())
                }
            };
        }
    };
    if !clone_status.success() {
        let cleanup = remove_build_dir(&build_dir);
        return match cleanup {
            Ok(()) => Err("Could not clone yay-bin from the AUR.".into()),
            Err(error) => Err(format!(
                "Could not clone yay-bin from the AUR; cleanup failed: {error}"
            )
            .into()),
        };
    }

    let build_result = Command::new("makepkg")
        .args(["-si", "--noconfirm"])
        .current_dir(&build_dir)
        .status();
    let cleanup_result = remove_build_dir(&build_dir);
    let status = match (build_result, cleanup_result) {
        (Ok(status), Ok(())) => status,
        (Err(build_error), Err(cleanup_error)) => {
            return Err(format!("{build_error}; cleanup failed: {cleanup_error}").into())
        }
        (Err(error), _) | (_, Err(error)) => return Err(error.into()),
    };
    if !status.success() {
        return Err("Could not build/install yay-bin.".into());
    }
    Ok(())
}

fn remove_build_dir(path: &std::path::Path) -> std::io::Result<()> {
    if path.exists() {
        fs::remove_dir_all(path)
    } else {
        Ok(())
    }
}
