#!/usr/bin/env bash
set -euo pipefail

SOURCE="${BASH_SOURCE[0]}"
while [[ -h "${SOURCE}" ]]; do
  SOURCE_DIR="$(cd -P "$(dirname "${SOURCE}")" && pwd)"
  SOURCE_TARGET="$(readlink "${SOURCE}")"
  if [[ "${SOURCE_TARGET}" != /* ]]; then
    SOURCE="${SOURCE_DIR}/${SOURCE_TARGET}"
  else
    SOURCE="${SOURCE_TARGET}"
  fi
done

SCRIPT_DIR="$(cd -P "$(dirname "${SOURCE}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

cd "${PROJECT_ROOT}"

if [[ "$#" -eq 0 ]]; then
  cargo run --quiet -- launch
elif [[ "$1" == "--no-open" ]]; then
  cargo run --quiet -- launch --no-open
else
  cargo run --quiet -- "$@"
fi
