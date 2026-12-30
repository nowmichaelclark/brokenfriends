#!/usr/bin/env bash
# The swim film (S-170): a short clip of the bear in the water, through the
# real controls and the real camera (rust/game/src/swim_film.rs).
#
#   tools/swim-film.sh OUT.mp4 --seed 1 --place lake --script "float 1;paddle 3;dive 2;up 2"
#   options: --limbs LeftArm,LeftLeg  --shore 6 (metres from the shore)  --heading DEG
#            --size 854x480  --fps 20  --keep DIR (keep the frames)  --recipe seeded|plain
#
# Without a screen, run it with `xvfb-run -a -s "-screen 0 1920x1080x24"`.
# In a cloud container one second of film takes about 10 s to draw.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
[ $# -ge 1 ] || { sed -n '2,12p' "$0"; exit 2; }
out="$1"; shift
size="854x480"; fps=20; keep=""; args=()
while [ $# -gt 0 ]; do
  case "$1" in
    --seed|--place|--script|--limbs|--shore|--heading) args+=("--bf-film-${1#--}=$2"); shift 2 ;;
    --recipe) args+=("--bf-recipe=$2"); shift 2 ;;
    --size) size="$2"; shift 2 ;;
    --fps) fps="$2"; shift 2 ;;
    --keep) keep="$2"; shift 2 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
godot="${GODOT:-$here/tools/.cache/godot-4.7.1}"
[ -x "$godot" ] || godot="$(command -v godot)"
frames="${keep:-$(mktemp -d)}"
mkdir -p "$frames" "$(dirname "$out")"
"$godot" --path "$here/game" --windowed --resolution "$size" --fixed-fps "$fps" \
  --disable-vsync -- --bf-test=swim-film "--bf-film-out=$frames" "${args[@]}" \
  >"$frames/log.txt" 2>&1 || { tail -5 "$frames/log.txt" >&2; exit 1; }
grep "BfSwimFilm" "$frames/log.txt" || true
ffmpeg -loglevel error -y -framerate "$fps" -i "$frames/%04d.jpg" \
  -c:v libx264 -pix_fmt yuv420p -crf 21 -movflags +faststart "$out"
[ -n "$keep" ] || rm -rf -- "$frames"
echo "$out"
