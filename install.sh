#!/bin/sh
# Installs the latest mcr release binary. Usage:
#   curl -fsSL https://raw.githubusercontent.com/SmilingBytes/merge-conflict-resolver/main/install.sh | sh
# Env: MCR_INSTALL_DIR (default ~/.local/bin), MCR_VERSION (tag like v0.1.0, default latest)
set -eu

REPO="SmilingBytes/merge-conflict-resolver"
DIR="${MCR_INSTALL_DIR:-$HOME/.local/bin}"

case "$(uname -s)" in
  Linux) os=unknown-linux-musl ;;
  Darwin) os=apple-darwin ;;
  *) echo "mcr: unsupported OS $(uname -s); on Windows use install.ps1" >&2; exit 1 ;;
esac
case "$(uname -m)" in
  x86_64 | amd64) arch=x86_64 ;;
  aarch64 | arm64) arch=aarch64 ;;
  *) echo "mcr: unsupported CPU $(uname -m)" >&2; exit 1 ;;
esac

if [ -n "${MCR_VERSION:-}" ]; then
  url="https://github.com/$REPO/releases/download/$MCR_VERSION/mcr-$arch-$os.tar.gz"
else
  url="https://github.com/$REPO/releases/latest/download/mcr-$arch-$os.tar.gz"
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
echo "Downloading $url"
if command -v curl >/dev/null 2>&1; then
  curl -fsSL "$url" -o "$tmp/mcr.tar.gz"
else
  wget -qO "$tmp/mcr.tar.gz" "$url"
fi
tar xzf "$tmp/mcr.tar.gz" -C "$tmp"
mkdir -p "$DIR"
mv "$tmp/mcr" "$DIR/mcr"
chmod +x "$DIR/mcr"
echo "Installed mcr to $DIR/mcr"

case ":$PATH:" in
  *":$DIR:"*) ;;
  *) echo "Add $DIR to your PATH, e.g.: echo 'export PATH=\"$DIR:\$PATH\"' >> ~/.profile" ;;
esac
command -v git >/dev/null 2>&1 || echo "Note: mcr needs git on PATH at runtime."
