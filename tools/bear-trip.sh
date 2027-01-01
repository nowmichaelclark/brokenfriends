#!/usr/bin/env bash
# Trips through the real worlds: a bot plays the bear like a curious player,
# with the real buttons and the play camera, and the table says how it felt.
#
#   tools/bear-trip.sh OUT --seeds 7,22 [--styles careful,reckless] [--nth 0]
#   tools/bear-trip.sh OUT --seeds 9 --cave 7      through the cave system 7
#   tools/bear-trip.sh OUT --seeds 9 --list        the caves and trips of a zone
#   options: --seconds 150  --jobs 2  --film (clips; --from 20 --to 40 only
#            this part)  --cost (processor time of the bear, camera and rope)
#            --fetch (the player goes back for a lost limb)
#            --bear throw:2,rappel:0 (switches of the bear)
#
# OUT gets report.md (tools/bear_trip_table.py explains the numbers) and a
# folder for each trip with its trace and film.mp4. First: tools/cloud-setup.sh.
# A trip takes about 1.5 min, a film of 60 s about 15 min on a cloud computer.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
[ $# -ge 1 ] || { sed -n '2,16p' "$0"; exit 2; }
out="$1"; shift
seeds=1; styles="reckless,careful"; jobs=2; film=0; args=(); name=trip
while [ $# -gt 0 ]; do
  case "$1" in
    --seeds) seeds="$2"; shift 2 ;;
    --styles) styles="$2"; shift 2 ;;
    --jobs) jobs="$2"; shift 2 ;;
    --cave) name="cave$2"; args+=("--bf-trip-cave=$2"); shift 2 ;;
    --nth) name="trip$2"; args+=("--bf-trip-nth=$2"); shift 2 ;;
    --seconds|--from|--to) args+=("--bf-trip-${1#--}=$2"); shift 2 ;;
    --film) film=1; args+=("--bf-trip-film=3"); shift ;;
    --bear) args+=("--bf-bear=$2"); shift 2 ;;
    --fetch) args+=("--bf-trip-fetch=1"); shift ;;
    --cost) args+=("--bf-trip-cost=1"); shift ;;
    --list) name=list; styles=careful; args+=("--bf-trip-list=1"); shift ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
godot="${GODOT:-$here/tools/.cache/godot-4.7.1}"
[ -x "$godot" ] || godot="$(command -v godot)"
mkdir -p "$out"
out="$(cd "$out" && pwd)"

run_one() {
  local seed="$1" style="$2" dir="$out/$name-s$1-$2" start=("$godot") window=(--headless)
  mkdir -p "$dir"
  rm -rf -- "${dir:?}/play"
  if [ "$film" = 1 ]; then
    window=(--windowed --resolution 768x480 --disable-vsync --audio-driver Dummy)
    [ -n "${DISPLAY:-}" ] || start=(xvfb-run -a -s "-screen 0 768x480x24" "$godot")
  fi
  "${start[@]}" --path "$here/game" "${window[@]}" --fixed-fps 60 -- --bf-test=bear-trip \
    --bf-recipe=seeded "--bf-first-seed=$seed" "--bf-trip-seed=$seed" \
    "--bf-trip-style=$style" "--bf-trip-out=$dir" "--bf-touch=$dir/touch.tsv" "${args[@]}" >"$dir/log.txt" 2>&1 || true
  if ! grep -q "BfBearTrip: done" "$dir/log.txt"; then
    echo "$dir failed:" >&2; tail -5 "$dir/log.txt" >&2; return 1
  fi
  [ "$film" = 1 ] || return 0
  local first; first="$(basename "$(find "$dir/play" -name '*.jpg' | sort | head -1)" .jpg)"
  ffmpeg -loglevel error -y -framerate 20 -start_number "$((10#$first))" -i "$dir/play/%05d.jpg" \
    -c:v libx264 -preset fast -crf 24 -pix_fmt yuv420p -movflags +faststart "$dir/film.mp4"
}

failed=0; dirs=()
for seed in ${seeds//,/ }; do
  for style in ${styles//,/ }; do
    while [ "$(jobs -rp | wc -l)" -ge "$jobs" ]; do wait -n || failed=1; done
    run_one "$seed" "$style" &
    dirs+=("$out/$name-s$seed-$style")
  done
done
while [ -n "$(jobs -rp)" ]; do wait -n || failed=1; done
if [ "$name" = list ]; then
  for d in "${dirs[@]}"; do grep -E "^(world|cave|trip)" "$d/trace.tsv"; done
else
  python3 "$here/tools/bear_trip_table.py" "${dirs[@]}" --out "$out/report.md"
fi
exit "$failed"
