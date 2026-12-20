#!/usr/bin/env bash
# Overhead world maps for planning: ground height and contours, water,
# falls, cave mouths, caves and their depth, obstacles and rocks.
# No Godot. About 4 s for each seed.
#
# Run: tools/world-map.sh [--seeds 1,3,7] [--out DIR] [--px 2] [--seeded]
# Default: seeds 1,3,7,12,42,99 into world-maps/.
# It writes for each seed seed_N_world_map.png (labelled), the two base
# images and seed_N_features.json, and contact_sheet.png and summary.md.
# The labels need Python 3 with Pillow.
set -euo pipefail
cd "$(dirname "$0")/.."
seeds="1,3,7,12,42,99"
out="world-maps"
px="2"
seeded=()
while [ $# -gt 0 ]; do
  case "$1" in
    --seeds) seeds="$2"; shift 2 ;;
    --out) out="$2"; shift 2 ;;
    --px) px="$2"; shift 2 ;;
    --seeded) seeded=(--seeded); shift ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
out="$(mkdir -p "$out" && cd "$out" && pwd)"
(cd rust && cargo run --release -q -p bf-worldgen --example world_map -- \
  --seeds "$seeds" --px "$px" --out "$out" "${seeded[@]}")
python3 tools/world_map_sheet.py "$out"
