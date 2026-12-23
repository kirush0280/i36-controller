#!/usr/bin/env bash
set -euo pipefail

REPO_URL="${I36_REPO:-https://github.com/kirush0280/i36-controller.git}"
BIND_ADDR="${I36_BIND:-0.0.0.0:8090}"

if [ "$(id -u)" -eq 0 ]; then
  INSTALL_DIR="${I36_DIR:-/opt/i36-controller}"
  BIN_DIR="/usr/local/bin"
else
  INSTALL_DIR="${I36_DIR:-$HOME/.local/share/i36-controller}"
  BIN_DIR="$HOME/.local/bin"
fi

echo "==> Installing Tenda i36 Controller..."
echo "    Directory : $INSTALL_DIR"
echo "    Binary    : $BIN_DIR/i36-controller"

# 1. Check git
if ! command -v git >/dev/null 2>&1; then
  echo "Error: git is required. Please install git first." >&2
  exit 1
fi

# 2. Check / install Rust toolchain
if ! command -v cargo >/dev/null 2>&1; then
  if [ -f "$HOME/.cargo/env" ]; then
    # shellcheck disable=SC1091
    source "$HOME/.cargo/env"
  fi
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "==> Rust (cargo) not found. Installing via rustup..."
  if ! command -v curl >/dev/null 2>&1; then
    echo "Error: curl is required to install Rust." >&2
    exit 1
  fi
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  # shellcheck disable=SC1091
  source "$HOME/.cargo/env"
fi

# 3. Clone or update repository
if [ -d "$INSTALL_DIR/.git" ]; then
  echo "==> Updating existing repository in $INSTALL_DIR..."
  git -C "$INSTALL_DIR" pull --ff-only
else
  echo "==> Cloning $REPO_URL..."
  mkdir -p "$(dirname "$INSTALL_DIR")"
  git clone "$REPO_URL" "$INSTALL_DIR"
fi

# 4. Build release binary
echo "==> Building release binary (this may take ~30–60s on first run)..."
cd "$INSTALL_DIR"
cargo build --release

# 5. Install binary
mkdir -p "$BIN_DIR"
cp "$INSTALL_DIR/target/release/i36-controller" "$BIN_DIR/i36-controller"
chmod +x "$BIN_DIR/i36-controller"

# 6. Optional systemd service setup on Linux when running as root
if [ "$(uname -s)" = "Linux" ] && [ "$(id -u)" -eq 0 ] && command -v systemctl >/dev/null 2>&1; then
  SERVICE_FILE="/etc/systemd/system/i36-controller.service"
  echo "==> Creating systemd service ($SERVICE_FILE)..."
  cat > "$SERVICE_FILE" <<EOF
[Unit]
Description=Tenda i36 Wi-Fi 7 Controller
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
WorkingDirectory=$INSTALL_DIR
Environment=I36_BIND=$BIND_ADDR
Environment=I36_DB_PATH=$INSTALL_DIR/i36_controller.db
ExecStart=$BIN_DIR/i36-controller
Restart=on-failure
RestartSec=5

[Install]
WantedBy=multi-user.target
EOF
  systemctl daemon-reload
  systemctl enable --now i36-controller
  echo ""
  echo "✅ Installed and running as systemd service!"
  echo "   Web UI: http://<server-ip>:8090"
  echo "   Logs  : journalctl -u i36-controller -f"
  exit 0
fi

echo ""
echo "✅ Tenda i36 Controller installed!"
echo ""
echo "Run it with:"
echo "  cd \"$INSTALL_DIR\" && I36_BIND=$BIND_ADDR \"$BIN_DIR/i36-controller\""
echo ""
echo "Then open http://127.0.0.1:8090 (or http://<your-ip>:8090) in your browser."
