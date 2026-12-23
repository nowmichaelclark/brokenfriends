#!/usr/bin/env bash
# Makes a cloud container ready to render the game (no GPU needed).
#
#   tools/cloud-setup.sh          first run: about 5 min on 4 cores
#   tools/cloud-setup.sh --build  only build the library again (after a Rust change)
#
# Then make pictures with the software Vulkan driver, two seeds at a time:
#   xvfb-run -a -s "-screen 0 1920x1080x24" tools/look-tour.sh --recipe seeded \
#     --seeds 3 --kinds cave_mouth,rapids --out /tmp/tour-a
# The pictures use the Mobile renderer. The speed numbers mean nothing.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
version="4.7.1"
godot="$root/tools/.cache/godot-$version"

build() {
  (cd "$root/rust" && cargo build --release -p bf-game)
  mkdir -p "$root/rust/target/debug"
  # Remove first: a running game keeps its old library.
  rm -f "$root/rust/target/debug/libbf_game.so"
  cp "$root/rust/target/release/libbf_game.so" "$root/rust/target/debug/"
}
if [ "${1:-}" = "--build" ]; then build; exit 0; fi

if ! command -v xvfb-run >/dev/null || ! command -v montage >/dev/null \
   || ! ls /usr/share/vulkan/icd.d/lvp_icd*.json >/dev/null 2>&1; then
  apt-get update -qq || true
  apt-get install -y -qq mesa-vulkan-drivers xvfb imagemagick unzip >/dev/null
fi
[ -f "$root/game/addons/terrain_3d/terrain.gdextension" ] || "$root/tools/install-terrain3d.sh"
if [ ! -x "$godot" ]; then
  tmp="$(mktemp -d)"
  name="Godot_v$version-stable_linux.x86_64"
  curl -fsSL -o "$tmp/g.zip" \
    "https://github.com/godotengine/godot/releases/download/$version-stable/$name.zip"
  unzip -q "$tmp/g.zip" -d "$tmp"
  mkdir -p "$(dirname "$godot")"
  mv "$tmp/$name" "$godot"; chmod +x "$godot"; rm -rf "$tmp"
fi
build
# Godot 4.7.1 can crash when it quits after an import. The import is complete.
timeout 300 "$godot" --headless --path "$root/game" --import >/dev/null 2>&1 || true
echo "Ready: $godot"
