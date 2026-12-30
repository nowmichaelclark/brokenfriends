#!/usr/bin/env bash
# The bear studio: the same pictures of the bear for some bodies, side by side.
#
#   tools/bear-studio.sh --look game --look stiff=limb_bend_deg:0 --out /tmp/bear
#   tools/bear-studio.sh --look wide.json --shots stand,face
#
# `game` is the bear of the game (the default). `NAME=VALUE:NUMBER,...` sets
# exported values of BfBearModel. `FILE.json` gives sizes of
# `bear_shape::Recipe`. Neither needs a new build. `--shots` makes only the
# shots whose name starts so.
# Output: OUT/<name>/<shot>.png and OUT/sheets/<shot>.jpg (one column for each
# body). In a cloud container, run it under xvfb-run (tools/cloud-setup.sh).
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
list=(); shots=""; out="/tmp/bear-studio"
while [ $# -gt 0 ]; do
  case "$1" in
    --look) list+=("$2"); shift 2 ;;
    --shots) shots="$2"; shift 2 ;;
    --out) out="$2"; shift 2 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
godot="${GODOT:-$here/tools/.cache/godot-4.7.1}"
[ -x "$godot" ] || godot="$(command -v godot)"
case "$(realpath -m "$out")" in "$here"/*) echo "the output must be outside the repo" >&2; exit 2 ;; esac
[ ${#list[@]} -gt 0 ] || list=(game)
name_of() { local n="${1%%=*}"; basename "$n" .json; }
for look in "${list[@]}"; do
  dir="$out/$(name_of "$look")"
  mkdir -p "$dir"
  args=(--bf-test=bear-studio "--bf-studio-out=$dir")
  case "$look" in
    *=*) args+=("--bf-bear=${look#*=}") ;;
    *.json) args+=("--bf-bear-sizes=$(realpath "$look")") ;;
  esac
  [ -z "$shots" ] || args+=("--bf-studio-shots=$shots")
  "$godot" --path "$here/game" --fixed-fps 60 -- "${args[@]}" > "$dir/godot.log" 2>&1 || true
  ls "$dir"/*.png >/dev/null 2>&1 || { echo "no picture: see $dir/godot.log" >&2; exit 1; }
done
mkdir -p "$out/sheets"
first="$out/$(name_of "${list[0]}")"
for f in "$first"/*.png; do
  files=()
  for look in "${list[@]}"; do
    name="$(name_of "$look")"
    [ -f "$out/$name/$(basename "$f")" ] && files+=(-label "$name" "$out/$name/$(basename "$f")")
  done
  montage "${files[@]}" -tile x1 -geometry 640x640+4+4 -pointsize 24 "$out/sheets/$(basename "$f" .png).jpg"
done
echo "sheets: $out/sheets"
