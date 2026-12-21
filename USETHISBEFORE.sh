#!/usr/bin/env bash
set -euo pipefail

# Color definitions
GREEN="\033[0;32m"
RED="\033[0;31m"
YELLOW="\033[1;33m"
NC="\033[0m"

echo -e "${GREEN}========================================${NC}"
echo -e "${GREEN}      Linux For Everyone - Bootstrap    ${NC}"
echo -e "${GREEN}      (Arch Linux Edition)              ${NC}"
echo -e "${GREEN}========================================${NC}"
sudo pacman -S --noconfirm lolcat
cat << 'EOF' | lolcat
  ██████  ████████ ██████   █████  ██    ██ ██   ██ ██ ████████ ████████ ██    ██ ███████  █████  
 ██          ██    ██   ██ ██   ██  ██  ██  ██  ██  ██    ██       ██     ██  ██       ██ ██   ██ 
  █████      ██    ██████  ███████   ████   █████   ██    ██       ██      ████       ██   █████  
      ██     ██    ██   ██ ██   ██    ██    ██  ██  ██    ██       ██       ██       ██   ██   ██ 
 ██████      ██    ██   ██ ██   ██    ██    ██   ██ ██    ██       ██       ██       ██    █████  
EOF
echo -e "\e[0m"
echo "in 5 seconds the setup process will start. . ."
sleep 5


SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

# Strictly Arch Linux only
if [[ ! -f /etc/arch-release ]]; then
    echo -e "${RED}[!] Error: This script is intended for Arch Linux only.${NC}"
    exit 1
fi

# Check for root or sudo privileges
if [[ $EUID -ne 0 ]]; then
    if ! command -v sudo &>/dev/null; then
        echo -e "${RED}[!] Error: Root privileges or sudo required.${NC}"
        exit 1
    fi
    SUDO="sudo"
else
    SUDO=""
fi

echo -e "${YELLOW}[*] Updating system and installing Arch packages via pacman...${NC}"
$SUDO pacman -Syu --noconfirm --needed rust git base-devel

echo -e "${YELLOW}[*] Building Etherean and resolving Rust dependencies with Cargo...${NC}"
cargo build --release

echo -e "${GREEN}========================================${NC}"
echo -e "${GREEN}      Setup completed successfully!     ${NC}"
echo -e "${GREEN}  Run with:      cargo run --release${NC}"
echo -e "${GREEN}========================================${NC}"
