#!/usr/bin/env bash
# The bear studio: the same pictures of the bear for some bodies, side by side.
#
#   tools/bear-studio.sh --looks today,refined,mohair+bend --out /tmp/bear
#   tools/bear-studio.sh --shots stand,face     (only shots whose name starts so)
#
# The bodies are in rust/game/src/bear_looks.rs. `today` is the bear of the
# game. A file name (`my.json`) gives sizes to try with no new build.
# Output: OUT/<look>/<shot>.png and OUT/sheets/<shot>.jpg (one column for each
# look). In a cloud container, run it under xvfb-run (tools/cloud-setup.sh).
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
looks="today,refined,mohair,round"; shots=""; out="/tmp/bear-studio"
while [ $# -gt 0 ]; do
  case "$1" in
    --looks) looks="$2"; shift 2 ;;
    --shots) shots="$2"; shift 2 ;;
    --out) out="$2"; shift 2 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
godot="${GODOT:-$here/tools/.cache/godot-4.7.1}"
[ -x "$godot" ] || godot="$(command -v godot)"
case "$(realpath -m "$out")" in "$here"/*) echo "the output must be outside the repo" >&2; exit 2 ;; esac
IFS=, read -ra list <<< "$looks"
for look in "${list[@]}"; do
  dir="$out/$(basename "$look" .json)"
  mkdir -p "$dir"
  args=(--bf-test=bear-studio "--bf-studio-out=$dir")
  [ "$look" = today ] || args+=("--bf-bear-look=$look")
  [ -z "$shots" ] || args+=("--bf-studio-shots=$shots")
  "$godot" --path "$here/game" --fixed-fps 60 -- "${args[@]}" > "$dir/godot.log" 2>&1 || true
  ls "$dir"/*.png >/dev/null 2>&1 || { echo "no picture: see $dir/godot.log" >&2; exit 1; }
done
mkdir -p "$out/sheets"
first="$out/$(basename "${list[0]}" .json)"
for f in "$first"/*.png; do
  files=()
  for look in "${list[@]}"; do
    name="$(basename "$look" .json)"
    [ -f "$out/$name/$(basename "$f")" ] && files+=(-label "$name" "$out/$name/$(basename "$f")")
  done
  montage "${files[@]}" -tile x1 -geometry 640x640+4+4 -pointsize 24 "$out/sheets/$(basename "$f" .png).jpg"
done
echo "sheets: $out/sheets"
