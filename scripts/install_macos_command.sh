#!/usr/bin/env bash
set -euo pipefail

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "This installer is for macOS only."
  exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
START_SCRIPT="${PROJECT_ROOT}/scripts/start_penguin.sh"
LOCAL_BIN="${HOME}/.local/bin"
TARGET="${LOCAL_BIN}/penguin"
SHELL_RC="${HOME}/.zshrc"
PATH_LINE='export PATH="$HOME/.local/bin:$PATH"'

if ! command -v cargo >/dev/null 2>&1; then
  echo "Rust toolchain is required. Install Rust first: https://rustup.rs"
  exit 1
fi

mkdir -p "${LOCAL_BIN}"
chmod +x "${START_SCRIPT}"
ln -sf "${START_SCRIPT}" "${TARGET}"

touch "${SHELL_RC}"
if ! grep -Fqx "${PATH_LINE}" "${SHELL_RC}"; then
  {
    echo ""
    echo "# Penguin CLI"
    echo "${PATH_LINE}"
  } >> "${SHELL_RC}"
  echo "Updated ${SHELL_RC} with ~/.local/bin."
fi

echo "Installed global command: ${TARGET}"
echo "Open a new terminal, or run: source ${SHELL_RC}"
echo "Then start Penguin from any directory with: penguin"
