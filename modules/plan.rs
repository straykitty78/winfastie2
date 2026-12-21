use super::{
    core::{
        enable_multilib, run_command, AppResult, DotfileConfig, PackageSource, Settings,
        KEYMAP_SELECTION_KEY,
    },
    dotfile, packages, services,
};
use std::collections::{HashMap, HashSet};

#[derive(Debug)]
pub enum Action {
    Multilib,
    Sync,
    Pacman(Vec<String>),
    Aur(Vec<String>),
    Flatpak(Vec<String>),
    Dotfile(DotfileConfig),
    Service(String),
    Keymap(String),
    Upgrade,
}

#[derive(Debug)]
pub struct PlanStep {
    pub label: String,
    pub action: Action,
}

pub fn build_plan(
    settings: &Settings,
    selection: &HashMap<String, Vec<String>>,
) -> Vec<PlanStep> {
    let mut plan = vec![
        PlanStep {
            label: "Enabling the multilib repository".into(),
            action: Action::Multilib,
        },
        PlanStep {
            label: "Synchronizing package databases".into(),
            action: Action::Sync,
        },
    ];

    if !settings.pacman_packages.is_empty() {
        plan.push(PlanStep {
            label: "Installing base pacman packages".into(),
            action: Action::Pacman(settings.pacman_packages.clone()),
        });
    }
    if !settings.aur_packages.is_empty() {
        plan.push(PlanStep {
            label: "Installing base AUR packages".into(),
            action: Action::Aur(settings.aur_packages.clone()),
        });
    }

    let mut display_services = Vec::new();
    for category in &settings.categories {
        if category.key == KEYMAP_SELECTION_KEY {
            continue;
        }
        let selected: HashSet<&str> = selection
            .get(&category.key)
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
        let mut pacman = Vec::new();
        let mut aur = Vec::new();
        let mut flatpak = Vec::new();
        for package in &category.packages {
            if selected.contains(package.name.as_str()) {
                match package.source {
                    PackageSource::Pacman => pacman.push(package.name.clone()),
                    PackageSource::Aur => aur.push(package.name.clone()),
                    PackageSource::Flatpak => {
                        flatpak.push(package.name.clone());
                        if !settings.pacman_packages.iter().any(|name| name == "flatpak")
                            && !pacman.iter().any(|name| name == "flatpak")
                        {
                            pacman.push("flatpak".into());
                        }
                    }
                }
                if let Some(systemd) = &package.systemd {
                    for display_manager in &systemd.packages {
                        if !pacman.contains(display_manager) {
                            pacman.push(display_manager.clone());
                        }
                    }
                    if !display_services.contains(&systemd.service) {
                        display_services.push(systemd.service.clone());
                    }
                }
            }
        }
        if !pacman.is_empty() {
            plan.push(PlanStep {
                label: format!("Installing {}", category.title),
                action: Action::Pacman(pacman),
            });
        }
        if !aur.is_empty() {
            plan.push(PlanStep {
                label: format!("Installing {} (AUR)", category.title),
                action: Action::Aur(aur),
            });
        }
        if !flatpak.is_empty() {
            plan.push(PlanStep {
                label: format!("Installing {} (Flatpak)", category.title),
                action: Action::Flatpak(flatpak),
            });
        }
    }

    for dotfile in &settings.dotfiles {
        plan.push(PlanStep {
            label: format!("Creating dotfile link for {}", dotfile.destination),
            action: Action::Dotfile(dotfile.clone()),
        });
    }
    for service in display_services {
        plan.push(PlanStep {
            label: format!("Enabling display manager {service}"),
            action: Action::Service(service),
        });
    }
    let mut enabled_services = HashSet::new();
    for step in &plan {
        if let Action::Service(service) = &step.action {
            enabled_services.insert(service.clone());
        }
    }
    for service in &settings.services {
        if enabled_services.insert(service.clone()) {
            plan.push(PlanStep {
                label: format!("Enabling service {service}"),
                action: Action::Service(service.clone()),
            });
        }
    }
    if let Some(keymap) = selection
        .get(KEYMAP_SELECTION_KEY)
        .and_then(|keymaps| keymaps.first())
    {
        plan.push(PlanStep {
            label: format!("Setting keyboard keymap to {keymap}"),
            action: Action::Keymap(keymap.clone()),
        });
    }
    plan.push(PlanStep {
        label: "Performing final system upgrade".into(),
        action: Action::Upgrade,
    });
    plan
}

pub fn execute_plan(plan: &[PlanStep], dry_run: bool) -> Vec<String> {
    let mut failures = Vec::new();
    for step in plan {
        println!("\n[*] {}...", step.label);
        if dry_run {
            for command in describe_action(&step.action) {
                println!("    $ {command}");
            }
            continue;
        }

        if let Err(error) = execute_action(&step.action) {
            eprintln!("[!] Warning: {} failed: {error}", step.label);
            failures.push(step.label.clone());
        }
    }
    failures
}

fn execute_action(action: &Action) -> AppResult<()> {
    match action {
        Action::Multilib => enable_multilib(),
        Action::Sync => run_command(
            &["pacman".into(), "-Sy".into(), "--noconfirm".into()],
            true,
        ),
        Action::Pacman(packages) => packages::install_pacman_packages(packages),
        Action::Aur(packages) => packages::install_aur_packages(packages),
        Action::Flatpak(packages) => packages::install_flatpak_packages(packages),
        Action::Dotfile(config) => dotfile::create_symlink(config),
        Action::Service(service) => services::enable_service(service),
        Action::Keymap(keymap) => run_command(
            &["localectl".into(), "set-keymap".into(), keymap.clone()],
            true,
        ),
        Action::Upgrade => run_command(
            &["pacman".into(), "-Syu".into(), "--noconfirm".into()],
            true,
        ),
    }
}

pub fn describe_action(action: &Action) -> Vec<String> {
    match action {
        Action::Multilib => vec!["uncomment [multilib] in /etc/pacman.conf".into()],
        Action::Sync => vec!["pacman -Sy --noconfirm".into()],
        Action::Pacman(packages) => packages
            .iter()
            .map(|package| format!("pacman -S --noconfirm --needed {package}"))
            .collect(),
        Action::Aur(packages) => std::iter::once("(install yay first if missing)".into())
            .chain(
                packages
                    .iter()
                    .map(|package| format!("yay -S --noconfirm --needed {package}")),
            )
            .collect(),
        Action::Flatpak(packages) => std::iter::once(
            "flatpak --user remote-add --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo".into(),
        )
        .chain(packages.iter().map(|package| {
            format!("flatpak install --user --noninteractive flathub {package}")
        }))
        .collect(),
        Action::Dotfile(config) => vec![format!(
            "create symlink {} -> {}",
            config.source, config.destination
        )],
        Action::Service(service) => vec![format!("systemctl enable --now {service}")],
        Action::Keymap(keymap) => vec![format!("localectl set-keymap {keymap}")],
        Action::Upgrade => vec!["pacman -Syu --noconfirm".into()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        serde_json::from_str(include_str!("../settings/settings.json"))
            .expect("project settings should deserialize")
    }

    #[test]
    fn selecting_gnome_installs_and_enables_its_display_manager() {
        let selection = HashMap::from([(
            "desktop_enviroments".to_owned(),
            vec!["gnome".to_owned()],
        )]);
        let plan = build_plan(&settings(), &selection);
        let install = plan.iter().position(|step| {
            matches!(&step.action, Action::Pacman(names) if names.iter().any(|name| name.as_str() == "gdm"))
        });
        let enable = plan.iter().position(|step| {
            matches!(&step.action, Action::Service(service) if service.as_str() == "gdm.service")
        });

        match (install, enable) {
            (Some(install), Some(enable)) => assert!(install < enable),
            _ => panic!("selecting GNOME should add and enable GDM"),
        }
    }

    #[test]
    fn selecting_hyprland_installs_and_enables_sddm() {
        for package in ["hyprland", "hyprland-meta-git"] {
            let selection = HashMap::from([(
                "desktop_enviroments".to_owned(),
                vec![package.to_owned()],
            )]);
            let plan = build_plan(&settings(), &selection);
            let install = plan.iter().position(|step| {
                matches!(
                    &step.action,
                    Action::Pacman(names)
                        if names.iter().any(|name| name.as_str() == "sddm")
                )
            });
            let enable = plan.iter().position(|step| {
                matches!(
                    &step.action,
                    Action::Service(service) if service.as_str() == "sddm.service"
                )
            });

            match (install, enable) {
                (Some(install), Some(enable)) => assert!(install < enable),
                _ => panic!("{package} should add and enable SDDM"),
            }
        }
    }

    #[test]
    fn flatpak_desktop_entries_are_added_to_the_install_plan() {
        let selection = HashMap::from([(
            "game launchers".to_owned(),
            vec!["com.valvesoftware.Steam".to_owned()],
        )]);
        let plan = build_plan(&settings(), &selection);

        assert!(plan.iter().any(|step| {
            matches!(
                &step.action,
                Action::Flatpak(packages)
                    if packages.iter().any(|name| name.as_str() == "com.valvesoftware.Steam")
            )
        }));
    }

    #[test]
    fn selected_keymap_is_applied_with_localectl() {
        let selection = HashMap::from([(
            KEYMAP_SELECTION_KEY.to_owned(),
            vec!["it".to_owned()],
        )]);
        let plan = build_plan(&settings(), &selection);
        let keymap = plan.iter().find(|step| {
            matches!(&step.action, Action::Keymap(name) if name == "it")
        });

        assert!(keymap.is_some());
        assert_eq!(
            describe_action(&keymap.unwrap().action),
            vec!["localectl set-keymap it".to_owned()]
        );
        assert!(!plan.iter().any(|step| {
            matches!(
                &step.action,
                Action::Pacman(packages) if packages.iter().any(|package| package == "it")
            )
        }));
    }
}
