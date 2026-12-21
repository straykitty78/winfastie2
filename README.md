# 🚀 Etherean - Configuration Wizards (Arch Edition)

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](https://www.gnu.org/licenses/gpl-3.0)
[![OS: Arch Linux](https://img.shields.io/badge/OS-Arch%20Linux-blueviolet.svg?logo=arch-linux&logoColor=white)](https://archlinux.org)
[![Author: straykitty78](https://img.shields.io/badge/Author-straykitty78-orange.svg?logo=github)](https://github.com/straykitty78)
[![Co-Worker: Luca16009](https://img.shields.io/badge/Author-Luca16009-purple.svg?logo=github)](https://github.com/Luca161009)

The mission of **Etherean** is to break down the barriers of entry to the Linux world, eliminating terminal intimidation and hours spent on tedious post-installation setups. This repository contains the official interactive configuration tools designed to transform a clean Arch Linux installation into a fully featured, secure, and sleek system with just a single command.

This project is born from the intersection of Operating System development (OS Dev), automation, and Cybersecurity studies.

---

## 🌟 Project Philosophy

Many users avoid or abandon Arch Linux because they are intimidated by manual configuration, setting up multilib repositories, installing AUR helpers, configuring GPU drivers, or managing dependencies for gaming and productivity.

**Etherean** solves this problem by automating the entire post-installation workflow through interactive prompts and a modular setup wizard.

The project is **100% Open Source (GPL v3 License)** to guarantee complete transparency, security, and full code auditability by the community.

---

## 🛠️ What is Automated on Arch Linux?

* **Intelligent Repository Setup**: Silently configures and enables the `[multilib]` repository in `/etc/pacman.conf` for 32-bit applications and gaming compatibility.
* **AUR Helper Bootstrapping**: Automatically installs `base-devel`, `git`, and manages AUR helpers like `yay` or `paru`.
* **Hardware & Drivers**: Seamlessly handles selection and installation for NVIDIA, AMD, or Intel graphics drivers.
* **Gaming Ready**: One-click selection for `steam`, `lutris`, `heroic-games-launcher-bin`, and gaming runtimes.
* **Interactive Package Selection**: Choice-driven menus with an **"Install All" (A)** option across browsers, shells, programming tools, multimedia apps, utilities, and fonts.
* **System Maintenance & Reboots**: Handles initial database synchronization (`pacman -Sy`), checks for GitHub repo updates (`git pull`), performs a final full upgrade (`pacman -Syu`), and offers an automatic reboot prompt upon completion.

---

## 📂 Project Architecture

```text
ArchForEveryone-AFE-/
├── USETHISBEFORE.sh      # Installs Rust and builds the application on Arch
├── Cargo.toml            # Rust dependencies
├── main.rs               # Application entry point
├── modules/
│   ├── core.rs           # Settings, system information and shared commands
│   ├── dotfile.rs        # Dotfile symlinks
│   ├── packages.rs       # Pacman and AUR installation
│   ├── plan.rs           # Installation plan and execution
│   ├── services.rs       # Systemd service management
│   └── ui.rs             # Interactive terminal wizard
└── settings/
    └── settings.json     # Modular software & package mappings
```

The terminal UI uses a black and dark-purple theme with a large `STRAYKITTY78`
ASCII heading. Use Up/Down to move, Space to select, `a` to select or clear all
in a multiple-choice category, Enter to continue, `b` to go back, and `q` to exit.
The palette, heading, layout, and selection behavior are marked with comments in
`modules/ui.rs`.

The application is written in Rust. On Arch Linux, use the bootstrap script:
```
git clone [https://github.com/straykitty78/ArchForEveryone-AFE-.git](https://github.com/straykitty78/ArchForEveryone-AFE-.git)
cd ArchForEveryone-AFE
chmod +x USETHISBEFORE.sh
./USETHISBEFORE.sh
```

The script installs the `rust` package and builds the project and its crates with Cargo. To run it later:
```
cargo run --release
```

To build the complete Hyprland ecosystem from source, select `hyprland-meta-git`
in the desktop-environment step. The AUR recipe handles its Hyprland components
and their build order; the regular `hyprland` option installs the Arch package.
The Hyprland project recommends distro packages for most users because manually
building the interdependent libraries can cause ABI/version mismatches.

Selecting a desktop with a `systemd` mapping in `settings/settings.json`
automatically adds its display-manager package and enables its service after
installation. GNOME uses GDM, Plasma/LXQt use SDDM, and Cinnamon/Xfce/MATE/Budgie
use LightDM. Selecting either Hyprland package also installs and enables SDDM;
choose the Hyprland session from SDDM's session menu after boot.

Preview the installation plan without changing the system:
```
cargo run --release -- --dry-run
```

Edit `settings/settings.json` to add or remove packages without changing Rust code. Each
entry in `categories` defines its display name, whether it allows one or many
choices, and its packages. Set a package's `source` to `pacman`, `aur`, or
`flatpak`.
Optional dotfile links can be added to the `dotfiles` array with `source` and
`destination` paths. Existing regular files at a dotfile destination are left
untouched; move them first if you want to create a link there.

The wizard also lists the keymaps available through `localectl list-keymaps`.
In the keymap step, type to filter the list, use Up/Down to choose an entry, and
press Enter to apply it with `localectl set-keymap`. Leave "Keep current keymap"
selected to keep the current keymap.

Desktop packages can include a `systemd` object with a `packages` list and a
`service` unit. When that desktop is selected, the wizard installs those
packages and enables the service automatically.


