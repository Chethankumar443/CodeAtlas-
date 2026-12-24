#!/usr/bin/env sh
# CodeAtlas CLI one-step installer for macOS and Linux (requires GitHub CLI `gh`).
# Usage:
#   sh install.sh
#   CODEATLAS_VERSION=v2.1.0 sh install.sh
#   CODEATLAS_DESKTOP=1 sh install.sh
set -eu

REPO="Chethankumar443/CodeAtlas-"
VERSION="${CODEATLAS_VERSION:-v2.1.0}"
INSTALL_DIR="${CODEATLAS_INSTALL_DIR:-$HOME/.local/bin}"

if ! command -v gh >/dev/null 2>&1; then
  echo "Error: GitHub CLI (gh) is required to download release assets." >&2
  echo "Install gh, then re-run this script, or download directly from the Releases tab of ${REPO}." >&2
  exit 1
fi

OS="$(uname -s)"
case "$OS" in
  Darwin)
    ARCH="$(uname -m)"
    case "$ARCH" in
      arm64|aarch64) CLI_ASSET="codeatlas-cli-macos-arm64" ;;
      *)             CLI_ASSET="codeatlas-cli-macos-x64" ;;
    esac
    DESKTOP_PATTERN="*.dmg"
    ;;
  Linux)
    CLI_ASSET="codeatlas-cli-linux-x64"
    DESKTOP_PATTERN="*.AppImage"
    ;;
  *)
    echo "Unsupported OS: $OS. Use install.ps1 on Windows." >&2
    exit 1
    ;;
esac

mkdir -p "$INSTALL_DIR"

echo "Downloading ${CLI_ASSET} (${VERSION}) from ${REPO}..."
gh release download "$VERSION" --repo "$REPO" --pattern "$CLI_ASSET" --dir "$INSTALL_DIR" --clobber
mv -f "${INSTALL_DIR}/${CLI_ASSET}" "${INSTALL_DIR}/codeatlas"
chmod +x "${INSTALL_DIR}/codeatlas"
echo "Installed CodeAtlas CLI to ${INSTALL_DIR}/codeatlas"
"${INSTALL_DIR}/codeatlas" --version || true

if [ "${CODEATLAS_DESKTOP:-0}" = "1" ]; then
  DESKTOP_DIR="${CODEATLAS_DESKTOP_DIR:-$HOME/Downloads}"
  mkdir -p "$DESKTOP_DIR"
  echo "Downloading Desktop asset (${DESKTOP_PATTERN}) to ${DESKTOP_DIR}..."
  gh release download "$VERSION" --repo "$REPO" --pattern "$DESKTOP_PATTERN" --dir "$DESKTOP_DIR" --clobber
  if [ "$OS" = "Linux" ]; then
    chmod +x "${DESKTOP_DIR}"/*.AppImage
  fi
fi

case ":${PATH}:" in
  *":${INSTALL_DIR}:"*) ;;
  *)
    echo "Add ${INSTALL_DIR} to your PATH:"
    echo "  export PATH=\"${INSTALL_DIR}:\$PATH\""
    ;;
esac
