use serde::Deserialize;
use std::{
    env,
    error::Error,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

pub type AppResult<T> = Result<T, Box<dyn Error>>;
pub const KEYMAP_SELECTION_KEY: &str = "keyboard_keymap";

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub pacman_packages: Vec<String>,
    pub aur_packages: Vec<String>,
    pub categories: Vec<Category>,
    pub dotfiles: Vec<DotfileConfig>,
    pub services: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct Category {
    pub key: String,
    pub title: String,
    #[serde(default)]
    pub selection: SelectionMode,
    pub packages: Vec<Package>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SelectionMode {
    Single,
    #[default]
    Multiple,
}

#[derive(Debug, Deserialize)]
pub struct Package {
    pub name: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub source: PackageSource,
    #[serde(default)]
    pub systemd: Option<SystemdServiceConfig>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SystemdServiceConfig {
    pub packages: Vec<String>,
    pub service: String,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PackageSource {
    #[default]
    Pacman,
    #[serde(alias = "yay", alias = "paru")]
    Aur,
    Flatpak,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DotfileConfig {
    pub source: String,
    pub destination: String,
}

#[derive(Debug)]
pub struct SystemInfo {
    pub name: String,
    pub id: String,
    pub privileges: String,
    pub is_arch: bool,
}

pub fn load_settings(path: &Path) -> AppResult<Settings> {
    let bytes = fs::read(path)
        .map_err(|error| format!("Cannot read {}: {error}", path.display()))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Invalid settings in {}: {error}", path.display()).into())
}

pub fn system_info() -> SystemInfo {
    let mut name = "Unknown Linux".to_owned();
    let mut id = "unknown".to_owned();
    if let Ok(contents) = fs::read_to_string("/etc/os-release") {
        for line in contents.lines() {
            if let Some(value) = line.strip_prefix("ID=") {
                id = value.trim_matches('"').to_lowercase();
            } else if let Some(value) = line.strip_prefix("NAME=") {
                name = value.trim_matches('"').to_owned();
            }
        }
    }

    let is_root = is_root();
    let has_sudo = command_exists("sudo");
    let privileges = if is_root {
        "root"
    } else if has_sudo {
        "sudo available"
    } else {
        "NONE - run as root or install sudo"
    };

    SystemInfo {
        name,
        id,
        privileges: privileges.to_owned(),
        is_arch: Path::new("/etc/arch-release").exists(),
    }
}

pub fn command_exists(command: &str) -> bool {
    env::var_os("PATH")
        .map(|paths| env::split_paths(&paths).any(|path| path.join(command).is_file()))
        .unwrap_or(false)
}

pub fn is_root() -> bool {
    Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map_or(false, |uid| uid.trim() == "0")
}

pub fn run_command(args: &[String], as_root: bool) -> AppResult<()> {
    let Some(program) = args.first() else {
        return Err("Cannot run an empty command.".into());
    };

    let (program, command_args) = if as_root && !is_root() {
        if !command_exists("sudo") {
            return Err("Root privileges required but sudo is not available.".into());
        }
        ("sudo".to_owned(), args.to_vec())
    } else {
        (program.clone(), args[1..].to_vec())
    };

    let status = Command::new(&program).args(&command_args).status()?;
    if !status.success() {
        return Err(format!(
            "Command failed: {} with exit code {}",
            std::iter::once(program)
                .chain(command_args)
                .collect::<Vec<_>>()
                .join(" "),
            status.code().unwrap_or(-1)
        )
        .into());
    }
    Ok(())
}

pub fn check_for_updates() {
    println!("[*] Checking for updates from GitHub...");
    if let Err(error) = run_command(&["git".into(), "pull".into()], false) {
        eprintln!("[!] Update check skipped or failed: {error}");
    }
}

pub fn enable_multilib() -> AppResult<()> {
    let config = Path::new("/etc/pacman.conf");
    if !config.exists() {
        return Ok(());
    }

    let original = fs::read_to_string(config)?;
    let mut lines: Vec<String> = original.lines().map(str::to_owned).collect();
    let mut in_multilib = false;
    let mut section_index = None;
    let mut include_found = false;

    for (index, line) in lines.iter_mut().enumerate() {
        let trimmed = line.trim();
        if trimmed == "#[multilib]" {
            *line = "[multilib]".to_owned();
            in_multilib = true;
            section_index = Some(index);
        } else if trimmed == "[multilib]" {
            in_multilib = true;
            section_index = Some(index);
        } else if trimmed.starts_with('[') {
            in_multilib = false;
        }

        if in_multilib {
            if line.trim() == "Include = /etc/pacman.d/mirrorlist" {
                include_found = true;
            } else if line.trim() == "#Include = /etc/pacman.d/mirrorlist" {
                *line = "Include = /etc/pacman.d/mirrorlist".to_owned();
                include_found = true;
            }
        }
    }

    let mut modified = original.lines().map(str::to_owned).collect::<Vec<_>>() != lines;
    if section_index.is_none() {
        lines.extend([
            String::new(),
            "[multilib]".to_owned(),
            "Include = /etc/pacman.d/mirrorlist".to_owned(),
        ]);
        modified = true;
    } else if !include_found {
        let section = section_index.expect("multilib section index was checked");
        lines.insert(section + 1, "Include = /etc/pacman.d/mirrorlist".to_owned());
        modified = true;
    }
    if !modified {
        return Ok(());
    }

    let temp_path: PathBuf =
        env::temp_dir().join(format!("etherean-pacman-{}.conf", std::process::id()));
    let mut temp_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp_path)?;
    temp_file.write_all(format!("{}\n", lines.join("\n")).as_bytes())?;
    drop(temp_file);

    let result = run_command(
        &[
            "cp".into(),
            temp_path.to_string_lossy().into_owned(),
            config.display().to_string(),
        ],
        true,
    );
    let cleanup = fs::remove_file(&temp_path);
    match (result, cleanup) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(command_error), Err(cleanup_error)) => {
            Err(format!("{command_error}; cleanup failed: {cleanup_error}").into())
        }
        (Err(error), Ok(())) => Err(error),
        (Ok(()), Err(error)) => Err(error.into()),
    }
}

pub fn print_credits() {
    println!("========================================");
    println!("        Etherean Arch Setup Wizard      ");
    println!("      Author: straykitty78 (GitHub)     ");
    println!("========================================");
}

pub fn ask_reboot() {
    use std::io::{self, Write};

    loop {
        print!("\n[?] Do you want to reboot your system now? (y/n): ");
        if io::stdout().flush().is_err() {
            return;
        }
        let mut choice = String::new();
        if io::stdin().read_line(&mut choice).is_err() {
            return;
        }
        match choice.trim().to_lowercase().as_str() {
            "y" | "yes" => {
                println!("[*] Rebooting system...");
                if let Err(error) = run_command(&["reboot".into()], true) {
                    eprintln!("[!] Could not reboot automatically: {error}");
                }
                return;
            }
            "n" | "no" => {
                println!("[*] Skipping reboot. Remember to restart later!");
                return;
            }
            _ => println!("[!] Invalid choice. Please enter 'y' or 'n'."),
        }
    }
}
