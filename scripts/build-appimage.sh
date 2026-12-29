#!/usr/bin/env bash
set -euo pipefail

# Cross-distro Linux AppImage build helper for Hand Compiled (Tauri 2)
# Usage: ./scripts/build-appimage.sh

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "==> Installing frontend dependencies..."
npm ci || npm install

echo "==> Building TypeScript + Vite bundle..."
npm run build

echo "==> Packaging Tauri 2 AppImage..."
# NO_STRIP=true prevents linuxdeploy strip failures with newer RELR sections on Arch/Bazzite/Fedora
export NO_STRIP=true
# Allows AppImage creation inside containers without FUSE (e.g. Distrobox / GitHub Actions)
export APPIMAGE_EXTRACT_AND_RUN=1

npx tauri build --bundles appimage

echo "==> AppImage artifacts generated in src-tauri/target/release/bundle/appimage/"
ls -lh src-tauri/target/release/bundle/appimage/*.AppImage 2>/dev/null || true
