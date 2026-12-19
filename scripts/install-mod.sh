#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MOD_SRC="$REPO_ROOT/mods/touchline"
MODS_DIR="${HERDR_APP_HOME:-$HOME/.config/herdr-app}/mods"
MOD_DEST="$MODS_DIR/touchline"

mkdir -p "$MODS_DIR"

if [ -L "$MOD_DEST" ]; then
  rm "$MOD_DEST"
elif [ -e "$MOD_DEST" ]; then
  echo "Error: $MOD_DEST already exists and is not a symlink." >&2
  exit 1
fi

ln -s "$MOD_SRC" "$MOD_DEST"
echo "Linked $MOD_SRC -> $MOD_DEST"
