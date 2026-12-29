#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

if command -v mise >/dev/null; then
    mise trust -q mise.toml
    mise install -q
    mise exec -- cargo build --release --locked
else
    cargo build --release --locked
fi

bin="$HOME/.local/bin"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 "${CARGO_TARGET_DIR:-target}/release/mike" "$bin/mike"
install -Dm644 assets/icons/p-library.svg "$data/icons/hicolor/scalable/apps/mike.svg"
mkdir -p "$data/applications"
cat > "$data/applications/mike.desktop" <<END
[Desktop Entry]
Type=Application
Name=Mike
Comment=Markdown notes in your own files
Exec="$bin/mike" %u
Icon=mike
Categories=Office;TextEditor;
MimeType=x-scheme-handler/mike;
StartupWMClass=mike
END
if command -v update-desktop-database >/dev/null; then
    update-desktop-database -q "$data/applications"
fi
echo "Installed $bin/mike. Open Mike from your app menu, or run: mike ~/path/to/vault"
