#!/usr/bin/env bash
# The Look tour (S-215): one clean picture of each kind of thing on each
# seed, with no overlay. Runs the game on the Intel GPU in a full-screen
# 1080p window, then makes one contact sheet for each kind.
#
#   tools/look-tour.sh [--seeds 1,7,42] [--kinds deep_chamber,wide] [--out DIR] [--gpu N]
#   tools/look-tour.sh --at seed,x,z,yaw,pitch[,height] [--bear x,z]   (one free view, S-245)
#   tools/look-tour.sh --mark PLAYTEST.zip,N                          (the view of mark N)
#   any of them with --hide fog,dust,Water   (parts off, to find the part that makes a fault)
#   any of them with --no-haze               (no cave haze: a clear view of the caves)
#   any of them with --no-cave-water         (no water in the caves: a before view)
#   any of them with --recipe seeded         (the seeded zones, plan/variety.md)
#   any of them with --leak                  (a magenta sky; counts sky that shows through rock)
#   any of them with --time 60               (also measures the render time of each still view,
#                                             to compare two builds: run them in turns)
#
# Yaw 0 looks to -Z, yaw 90 to -X; pitch up is positive; height is above the
# ground (default 1.5 m). A free view saves DIR/<seed>/free.png.
#
# Output (outside the repo): DIR/<seed>/<kind>.png (1080p), <kind>-burst/0..4.jpg,
# <kind>.txt (the caption), DIR/report.md (brightness and change numbers) and
# DIR/sheets/<kind>.jpg (the contact sheets). Default DIR:
# ~/.cache/broken-friends/look-tour/<time>.
# Needs a built game (`cargo build --release` in rust/, then copy
# rust/target/release/libbf_game.so to rust/target/debug/), a screen and ImageMagick.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
seeds="1,7,42"; kinds=""; out=""; gpu=0; at=""; bear=""; mark=""; hide=""; nohaze=""; nocavewater=""; recipe=""; leak=""; time=""
while [ $# -gt 0 ]; do
  case "$1" in
    --seeds) seeds="$2"; shift 2 ;;
    --kinds) kinds="$2"; shift 2 ;;
    --out) out="$2"; shift 2 ;;
    --gpu) gpu="$2"; shift 2 ;;
    --at) at="$2"; shift 2 ;;
    --bear) bear="$2"; shift 2 ;;
    --mark) mark="$2"; shift 2 ;;
    --hide) hide="$2"; shift 2 ;;
    --no-haze) nohaze=1; shift ;;
    --no-cave-water) nocavewater=1; shift ;;
    --recipe) recipe="$2"; shift 2 ;;
    --leak) leak=1; shift ;;
    --time) time="$2"; shift 2 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
godot="${GODOT:-$here/tools/.cache/godot-4.7.1}"
[ -x "$godot" ] || godot="$(command -v godot)"
out="${out:-$HOME/.cache/broken-friends/look-tour/$(date +%Y%m%d-%H%M%S)}"
case "$out" in "$here"/*) echo "the output must be outside the repo" >&2; exit 2 ;; esac
mkdir -p "$out"
args=(--bf-test=look-tour "--bf-look-seeds=$seeds" "--bf-look-out=$out")
[ -n "$kinds" ] && args+=("--bf-look-kinds=$kinds")
[ -n "$at" ] && args+=("--bf-look-at=$at")
[ -n "$bear" ] && args+=("--bf-look-bear=$bear")
[ -n "$hide" ] && args+=("--bf-look-hide=$hide")
[ -n "$nohaze" ] && args+=("--bf-cave-haze=off")
[ -n "$nocavewater" ] && args+=("--bf-cave-water=off")
[ -n "$leak" ] && args+=("--bf-look-leak")
[ -n "$time" ] && args+=("--bf-look-time=$time")
[ -n "$recipe" ] && args+=("--bf-recipe=$recipe")
if [ -n "$mark" ]; then
  src="${mark%,*}"; n="${mark##*,}"
  if [ -f "$src" ]; then
    rm -rf "$out/playtest"; mkdir -p "$out/playtest"
    unzip -q "$src" -d "$out/playtest"; src="$out/playtest"
  fi
  args+=("--bf-look-mark=$src,$n")
fi
echo "look tour -> $out"
"$godot" --path "$here/game" --gpu-index "$gpu" --fullscreen -- "${args[@]}" > "$out/godot.log" 2>&1 || true
[ -f "$out/report.md" ] || { echo "no report: see $out/godot.log" >&2; exit 1; }
mkdir -p "$out/sheets"
for f in $(ls "$out"/*/*.png 2>/dev/null | xargs -n1 basename | sort -u); do
  kind="${f%.png}"
  files=()
  for s in $(ls -d "$out"/[0-9]* | xargs -n1 basename | sort -n); do
    [ -f "$out/$s/$f" ] && files+=(-label "seed $s" "$out/$s/$f")
  done
  montage "${files[@]}" -tile 3x1 -geometry 640x360+4+4 -pointsize 18 "$out/sheets/$kind.jpg"
done
cat "$out/report.md"
echo "sheets: $out/sheets"
