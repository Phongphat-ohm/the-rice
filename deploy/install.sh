#!/usr/bin/env bash
# =============================================================================
# The Rice — One-Stop Linux Installer (VPS / Ubuntu / Debian / Rocky)
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/Phongphat-ohm/the-rice/main/deploy/install.sh | bash
# =============================================================================
set -euo pipefail

REPO_URL="${THE_RICE_REPO:-https://github.com/Phongphat-ohm/the-rice.git}"
INSTALL_DIR="${THE_RICE_DIR:-$HOME/the-rice}"

echo "============================================================"
echo "  The Rice — One-Stop Docker Server & Web Installer (Linux)"
echo "============================================================"

SUDO=""
SUDO_E=""
if [ "$(id -u)" -ne 0 ] && command -v sudo >/dev/null 2>&1; then
  SUDO="sudo"
  SUDO_E="sudo -E"
fi

# 1. Ensure git & curl
if ! command -v git >/dev/null 2>&1 || ! command -v curl >/dev/null 2>&1; then
  echo "[1/5] Installing git and curl..."
  if command -v apt-get >/dev/null 2>&1; then
    $SUDO apt-get update -qq
    $SUDO apt-get install -y -qq git curl ca-certificates
  elif command -v dnf >/dev/null 2>&1; then
    $SUDO dnf install -y -q git curl ca-certificates
  elif command -v yum >/dev/null 2>&1; then
    $SUDO yum install -y -q git curl ca-certificates
  else
    echo "ERROR: Please install git and curl manually." >&2
    exit 1
  fi
fi

# 2. Ensure Docker Engine + Compose v2
if ! command -v docker >/dev/null 2>&1; then
  echo "[2/5] Installing Docker Engine & Compose plugin..."
  if command -v apt-get >/dev/null 2>&1 && [ -f /etc/apt/sources.list.d/docker.list ]; then
    $SUDO apt-get update -qq
    $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq \
      docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin \
      || $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq docker.io docker-compose-v2
  elif ! curl -fsSL https://get.docker.com | $SUDO sh; then
    echo "      get.docker.com failed — installing core Docker packages..."
    if command -v apt-get >/dev/null 2>&1; then
      $SUDO apt-get update -qq
      $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq \
        docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin \
        || $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq docker.io docker-compose-v2
    else
      echo "ERROR: Docker installation failed. Please install Docker Engine manually." >&2
      exit 1
    fi
  fi
  if command -v systemctl >/dev/null 2>&1; then
    $SUDO systemctl enable --now docker || true
  fi
  if [ "$(id -u)" -ne 0 ]; then
    $SUDO usermod -aG docker "$USER" || true
  fi
else
  echo "[2/5] Docker already installed: $(docker --version)"
  if command -v systemctl >/dev/null 2>&1; then
    $SUDO systemctl start docker >/dev/null 2>&1 || true
  fi
fi

# 3. Ensure Node.js 22 LTS (fallback 20 LTS) & pnpm
NEED_NODE=0
if ! command -v node >/dev/null 2>&1; then
  NEED_NODE=1
else
  NODE_MAJOR="$(node -v | sed 's/^v//' | cut -d. -f1)"
  if [ "${NODE_MAJOR:-0}" -lt 18 ]; then
    NEED_NODE=1
  fi
fi

if [ "$NEED_NODE" -eq 1 ]; then
  echo "[3/5] Installing Node.js LTS..."
  if command -v apt-get >/dev/null 2>&1; then
    (curl -fsSL https://deb.nodesource.com/setup_22.x | $SUDO_E bash - \
      || curl -fsSL https://deb.nodesource.com/setup_20.x | $SUDO_E bash -)
    $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq nodejs
  elif command -v dnf >/dev/null 2>&1; then
    (curl -fsSL https://rpm.nodesource.com/setup_22.x | $SUDO_E bash - \
      || curl -fsSL https://rpm.nodesource.com/setup_20.x | $SUDO_E bash -)
    $SUDO dnf install -y -q nodejs
  else
    echo "ERROR: Please install Node.js 20+ manually." >&2
    exit 1
  fi
else
  echo "[3/5] Node.js already installed: $(node -v)"
fi

if ! command -v pnpm >/dev/null 2>&1; then
  echo "      Enabling pnpm via corepack..."
  $SUDO corepack enable >/dev/null 2>&1 || npm install -g pnpm
  corepack prepare pnpm@10 --activate >/dev/null 2>&1 || true
fi

# 4. Clone or update repository
if [ -d "$INSTALL_DIR/.git" ]; then
  echo "[4/5] Updating existing repository at $INSTALL_DIR..."
  git -C "$INSTALL_DIR" pull --ff-only || true
else
  echo "[4/5] Cloning repository into $INSTALL_DIR..."
  git clone --depth 1 "$REPO_URL" "$INSTALL_DIR"
fi

cd "$INSTALL_DIR"
echo "[5/5] Installing CLI dependencies..."
pnpm install --frozen-lockfile || pnpm install

echo ""
echo "Ready! Launching The Rice Host Manager..."
echo "(Note: If Docker permissions were just added to your user, run 'newgrp docker' or 'sudo pnpm host'.)"
echo ""

if docker info >/dev/null 2>&1; then
  exec pnpm host < /dev/tty
else
  exec $SUDO pnpm host < /dev/tty
fi
