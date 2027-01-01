#!/usr/bin/env bash
# The rope film and check (plan/rope.md): the bear and its rope, through the
# real controls and the real camera (rust/game/src/rope_film.rs has the script).
#
#   tools/rope-film.sh check --seed 7 --place cliff --script "plant 0.5!rope_plant;walk 4!rope_catch"
#   tools/rope-film.sh OUT.mp4 --seed 7 --place room --script "..."
#   options: --nth N  --back M  --heading DEG  --free M  --limbs LeftArm  --trace
#            --size 854x480  --fps 20  --keep DIR (keep the frames)  --recipe seeded|plain
#
# "check" needs no screen, takes 10 to 40 s and fails if an event of the script
# does not come. A film without a screen needs `xvfb-run -a -s "-screen 0 1920x1080x24"`.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
[ $# -ge 1 ] || { sed -n '2,13p' "$0"; exit 2; }
out="$1"; shift
size="854x480"; fps=20; keep=""; args=()
while [ $# -gt 0 ]; do
  case "$1" in
    # The zone of the film first: no other zone before it.
    --seed) args+=("--bf-rope-seed=$2" "--bf-first-seed=$2"); shift 2 ;;
    --place|--script|--limbs|--nth|--back|--heading|--free) args+=("--bf-rope-${1#--}=$2"); shift 2 ;;
    --bear) args+=("--bf-bear=$2"); shift 2 ;;
    --recipe) args+=("--bf-recipe=$2"); shift 2 ;;
    --trace) args+=("--bf-rope-trace"); shift ;;
    --size) size="$2"; shift 2 ;;
    --fps) fps="$2"; shift 2 ;;
    --keep) keep="$2"; shift 2 ;;
    # Saves each Nth frame: the same script gives the same run as in a check.
    --every) every="$2"; args+=("--bf-rope-every=$2"); shift 2 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
godot="${GODOT:-$here/tools/.cache/godot-4.7.1}"
[ -x "$godot" ] || godot="$(command -v godot)"
if [ "$out" = check ]; then
  log="$(mktemp)"
  code=0
  "$godot" --headless --path "$here/game" --fixed-fps 60 -- --bf-test=rope "${args[@]}" \
    >"$log" 2>&1 || code=$?
  grep -E "BfRopeFilm|^  [0-9.]+ s " "$log" || true
  # Each error once, with its count. A panic fails the check.
  grep -E "panic|^(SCRIPT )?ERROR" "$log" | sort | uniq -c | head -10 || true
  if grep -q "\[panic" "$log"; then code=1; fi
  rm -f -- "$log"
  exit "$code"
fi
frames="${keep:-$(mktemp -d)}"
mkdir -p "$frames" "$(dirname "$out")"
"$godot" --path "$here/game" --windowed --resolution "$size" --fixed-fps "$fps" \
  --disable-vsync -- --bf-test=rope "--bf-rope-out=$frames" "${args[@]}" \
  >"$frames/log.txt" 2>&1 || { grep BfRopeFilm "$frames/log.txt" >&2 || tail -5 "$frames/log.txt" >&2; }
grep "BfRopeFilm" "$frames/log.txt" || true
ffmpeg -loglevel error -y -framerate "$((fps / ${every:-1}))" -i "$frames/%04d.jpg" \
  -c:v libx264 -pix_fmt yuv420p -crf 21 -movflags +faststart "$out"
[ -n "$keep" ] || rm -rf -- "$frames"
echo "$out"
