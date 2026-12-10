#!/bin/bash
# AppImage build script for dng-code on Linux
set -e

APP_NAME="dng-code"
APP_VERSION="1.0.0-beta"
APPIMAGE_DIR="packaging/linux/output"
APP_DIR="packaging/linux/AppDir"
ICON_SRC="packaging/linux/dng-code.png"
DESKTOP_FILE="packaging/linux/dng-code.desktop"

mkdir -p "$APPIMAGE_DIR"
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/usr/bin"
mkdir -p "$APP_DIR/usr/share/applications"
mkdir -p "$APP_DIR/usr/share/icons/hicolor/256x256/apps"

# Copy binary
cp target/release/dng-code "$APP_DIR/usr/bin/dng-code"

# Copy desktop file
cp "$DESKTOP_FILE" "$APP_DIR/usr/share/applications/"

# Copy icon
cp "$ICON_SRC" "$APP_DIR/usr/share/icons/hicolor/256x256/apps/"

# AppRun script
cat > "$APP_DIR/AppRun" << 'EOF'
#!/bin/bash
SELF=$(readlink -f "$0")
HERE=${SELF%/*}
export APPDIR="$HERE"
exec "$HERE/usr/bin/dng-code" "$@"
EOF
chmod +x "$APP_DIR/AppRun"

# Desktop entry
cat > "$APP_DIR/dng-code.desktop" << EOF
[Desktop Entry]
Name=dng-code
GenericName=Code Editor
Comment=Lightweight code editor
Exec=dng-code
Icon=dng-code
Type=Application
Categories=Development;TextEditor;
EOF

# Build AppImage using appimagetool
if command -v appimagetool &> /dev/null; then
  appimagetool "$APP_DIR" "$APPIMAGE_DIR/$APP_NAME-$APP_VERSION-x86_64.AppImage"
else
  echo "appimagetool not found. Install it first."
  exit 1
fi

echo "AppImage built: $APPIMAGE_DIR/$APP_NAME-$APP_VERSION-x86_64.AppImage"