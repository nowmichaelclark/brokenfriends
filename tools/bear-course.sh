#!/usr/bin/env bash
# The bear course: the bear goes through every change between its movements
# with the same input each time. It scores each change and films it.
#
#   tools/bear-course.sh OUT                      scores only (about 1.5 min)
#   tools/bear-course.sh OUT --compare OLD_OUT    the same, beside an old run
#   tools/bear-course.sh OUT --film [--cases wall,jump_jog]   clips too
#   tools/bear-course.sh OUT --film --cases rope_    the rope, in a build that has it
#   options: --seeds 1,7,42 (a film: 1)  --cases NAME,NAME (the start of a name)
#            --script "wall|r|f+jog @climb; f 1"  one case of your own
#            --every 2 (film each 2nd step)  --jobs 3  --world (the zone
#            behind the stage)  --bear throw:2,rappel:0 (switches of the bear,
#            rust/game/src/bear_options.rs)  --near 3 (the side camera, 3 times
#            as far away)  --ahead 1.2 (the side camera stands ahead of the
#            bear, for a bear at a wall)
#
# OUT gets report.md (tools/bear_course_table.py explains the numbers),
# report.json, and clips/: the play camera beside a camera at the side, at
# normal speed and, in NAME-slow.mp4, 4 times slower.
# The cases and the script language: rust/game/src/playtest/course.rs.
# First: tools/cloud-setup.sh (or --build after a Rust change). Without a
# screen, --film starts xvfb-run itself. The stage takes about 8 min
# to film and the real places of one zone about 15 min.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
[ $# -ge 1 ] || { sed -n '2,27p' "$0"; exit 2; }
out="$1"; shift
seeds=""; cases=""; script=""; film=0; every=2; jobs=3; compare=""; extra=()
while [ $# -gt 0 ]; do
  case "$1" in
    --seeds) seeds="$2"; shift 2 ;;
    --cases) cases="$2"; shift 2 ;;
    --script) script="$2"; shift 2 ;;
    --film) film=1; shift ;;
    --every) every="$2"; shift 2 ;;
    --jobs) jobs="$2"; shift 2 ;;
    --compare) compare="$2"; shift 2 ;;
    --near) extra+=("--bf-course-near=$2"); shift 2 ;;
    --ahead) extra+=("--bf-course-ahead=$2"); shift 2 ;;
    --bear) extra+=("--bf-bear=$2"); shift 2 ;;
    --world) extra+=("--bf-course-world=1"); shift ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
godot="${GODOT:-$here/tools/.cache/godot-4.7.1}"
[ -x "$godot" ] || godot="$(command -v godot)"
# A film of a real zone is slow to draw, so it uses one zone.
if [ -z "$seeds" ]; then seeds="1,7,42"; [ "$film" = 0 ] || seeds=1; fi
mkdir -p "$out"
out="$(cd "$out" && pwd)"
first="${seeds%%,*}"
stage="walk,jog,shift,turn,weave,circle,stand jump,gap,drop hill,side,steps,steep,slick wall no_,one_ chain_circuit,chain_flat"
real="beach,swim_turn,jetty dive,chain_water,water real_hill,real_cliff real_edge,real_rough"

# One line for each part of the run: a name, a seed and the cases.
parts=()
if [ -n "$script" ]; then
  parts+=("script $seeds -")
elif [ -n "$cases" ]; then
  parts+=("some $seeds $cases")
elif [ "$film" = 1 ]; then
  n=0
  for c in $stage; do n=$((n + 1)); parts+=("stage$n $first $c"); done
  for s in ${seeds//,/ }; do
    n=0
    for c in $real; do n=$((n + 1)); parts+=("s$s-$n $s $c"); done
  done
else
  for s in ${seeds//,/ }; do
    if [ "$s" = "$first" ]; then parts+=("s$s $s -"); else parts+=("s$s $s ${real// /,}"); fi
  done
fi

run_part() {
  read -r name seed list <<<"$1"
  local dir="$out/$name" args=() window=(--headless)
  rm -rf -- "${dir:?}/play" "${dir:?}/side"
  mkdir -p "$dir"
  args=("--bf-test=bear-course" "--bf-touch=$dir/touch.tsv" "--bf-course-out=$dir" "--bf-course-seeds=$seed" "${extra[@]}")
  [ "$list" = - ] || args+=("--bf-course-cases=$list")
  [ -z "$script" ] || args+=("--bf-course-script=$script")
  local start=("$godot")
  if [ "$film" = 1 ]; then
    args+=("--bf-course-film=$every")
    window=(--windowed --resolution 640x400 --disable-vsync --audio-driver Dummy)
    [ -n "${DISPLAY:-}" ] || start=(xvfb-run -a -s "-screen 0 640x400x24" "$godot")
  fi
  "${start[@]}" --path "$here/game" "${window[@]}" --fixed-fps 60 -- "${args[@]}" \
    >"$dir/log.txt" 2>&1 || true
  if ! grep -q "BfBearCourse: done" "$dir/log.txt"; then
    echo "part $name failed:" >&2; tail -5 "$dir/log.txt" >&2; return 1
  fi
  grep "BfBearCourse: no place" "$dir/log.txt" || true
  [ "$film" = 1 ] || return 0
  mkdir -p "$out/clips"
  local shots rate=$((60 / every))
  for shots in "$dir"/play/*/; do
    local clip; clip="$(basename "$shots")"
    for speed in 1 4; do
      local file="$out/clips/$clip.mp4"
      [ "$speed" = 1 ] || file="$out/clips/$clip-slow.mp4"
      ffmpeg -loglevel error -y -framerate "$rate/$speed" -i "$dir/play/$clip/%04d.jpg" \
        -framerate "$rate/$speed" -i "$dir/side/$clip/%04d.jpg" \
        -filter_complex "[0]scale=640:400[a];[1]scale=640:400[b];[a][b]hstack" -r 30 -c:v libx264 -preset fast -crf 24 \
        -pix_fmt yuv420p -movflags +faststart "$file"
    done
  done
}

failed=0
for p in "${parts[@]}"; do
  while [ "$(jobs -rp | wc -l)" -ge "$jobs" ]; do wait -n || failed=1; done
  run_part "$p" &
done
while [ -n "$(jobs -rp)" ]; do wait -n || failed=1; done
table=("$here/tools/bear_course_table.py" "$out" --out "$out/report.md")
[ -z "$compare" ] || table+=(--compare "$compare")
python3 "${table[@]}"
exit "$failed"
