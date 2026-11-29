#!/usr/bin/env bash
# The look review, part 1 (S-216): compare a new look tour with the reference
# set (the pictures that Mikey approved) and list the views that changed.
# Part 2, the subagents that read the pictures, is in .claude/skills/fix/review.md.
#
#   tools/look-review.sh NEW_DIR [--ref DIR | --ref release] [--out DIR] [--limits FILE]
#   tools/look-review.sh --self-test TOUR_DIR
#
# NEW_DIR and the reference have <seed>/<kind>.png (the output of
# tools/look-tour.sh). "--ref release" gets look-reference.zip from the
# game-latest release with gh. The change of a view is the RMSE of the two
# pictures at 480x270 (0 to 1). The limit of each kind is data in
# tools/look-review-limits.txt. Output: a table on stdout and in
# OUT/review.md, and OUT/diff/<seed>-<kind>.jpg (reference | new | difference)
# for each changed view. Exit 0: no view changed. Exit 1: a view changed, is
# missing or has no reference. Exit 2: a usage error. Needs ImageMagick 7.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
limits="$here/tools/look-review-limits.txt"
new=""; ref=""; out=""; self_test=""
while [ $# -gt 0 ]; do
  case "$1" in
    --ref) ref="$2"; shift 2 ;;
    --out) out="$2"; shift 2 ;;
    --limits) limits="$2"; shift 2 ;;
    --self-test) self_test="$2"; shift 2 ;;
    -*) echo "unknown option $1" >&2; exit 2 ;;
    *) new="$1"; shift ;;
  esac
done

if [ -n "$self_test" ]; then
  # Compare the tour with itself (no change), then with a changed copy:
  # a box on one view, one view brighter, one view removed.
  tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
  "$0" "$self_test" --ref "$self_test" --out "$tmp/same" --limits "$limits" > /dev/null \
    || { echo "self-test: the tour against itself is not zero change" >&2; exit 1; }
  mkdir -p "$tmp/copy"
  for d in "$self_test"/[0-9]*/; do
    s="$(basename "$d")"; mkdir -p "$tmp/copy/$s"; cp "$d"*.png "$tmp/copy/$s/"
  done
  s="$(ls "$tmp/copy" | sort -n | head -1)"
  mapfile -t pngs < <(ls "$tmp/copy/$s"/*.png | sort)
  [ "${#pngs[@]}" -ge 3 ] || { echo "self-test: need 3 views on seed $s" >&2; exit 2; }
  magick "${pngs[0]}" -fill magenta -draw "rectangle 800,400 1100,700" "${pngs[0]}"
  magick "${pngs[1]}" -modulate 130 "${pngs[1]}"
  rm "${pngs[2]}"
  want="$(for p in "${pngs[0]}" "${pngs[1]}" "${pngs[2]}"; do echo "$s $(basename "$p" .png)"; done | sort)"
  "$0" "$tmp/copy" --ref "$self_test" --out "$tmp/changed" --limits "$limits" > /dev/null || true
  got="$(awk -F' \\| ' '/^\| / && ($5 ~ /changed|missing/) {gsub(/^\| /,"",$1); print $2, $1}' \
    "$tmp/changed/review.md" | sort)"
  if [ "$got" = "$want" ]; then
    echo "self-test ok: zero change against itself; the changed copy lists exactly:"
    grep -E '\| (changed|missing) \|$' "$tmp/changed/review.md"
  else
    echo "self-test FAILED. want:"; echo "$want"; echo "got:"; echo "$got"
    cat "$tmp/changed/review.md"; exit 1
  fi
  exit 0
fi

[ -n "$new" ] && [ -d "$new" ] || { echo "usage: $0 NEW_DIR --ref DIR|release" >&2; exit 2; }
[ -n "$ref" ] || { echo "give --ref DIR or --ref release" >&2; exit 2; }
out="${out:-$new/review}"
case "$out" in "$here"/*) echo "the output must be outside the repo" >&2; exit 2 ;; esac
mkdir -p "$out/diff"

if [ "$ref" = "release" ]; then
  # A new, empty folder for the download and one for the files in it.
  dl="$(mktemp -d)"; trap 'rm -rf "$dl"' EXIT; ref="$dl/ref"; mkdir -p "$ref"
  (cd "$here" && gh release download game-latest -p look-reference.zip -D "$dl") \
    || { echo "no look-reference.zip on game-latest" >&2; exit 2; }
  unzip -q "$dl/look-reference.zip" -d "$ref"
  # The zip can hold the seed folders at the top or in one folder.
  [ -n "$(ls -d "$ref"/[0-9]* 2>/dev/null)" ] || ref="$(dirname "$(ls -d "$ref"/*/[0-9]* | head -1)")"
fi
[ -d "$ref" ] || { echo "no reference folder $ref" >&2; exit 2; }

limit_of() {
  awk -v k="$1" '$1 == k { print $2; f = 1 } $1 == "default" { d = $2 } END { if (!f) print d }' \
    "$limits"
}

rows="$(mktemp)"; trap 'rm -rf "$rows" ${dl:+"$dl"}' EXIT
views="$( (cd "$new" && ls [0-9]*/*.png 2>/dev/null); (cd "$ref" && ls [0-9]*/*.png 2>/dev/null) )"
for v in $(echo "$views" | sort -u); do
  s="${v%%/*}"; f="${v#*/}"; k="${f%.png}"; lim="$(limit_of "$k")"
  if [ ! -f "$ref/$v" ]; then
    echo "$k|$s|-|$lim|no reference" >> "$rows"; continue
  fi
  if [ ! -f "$new/$v" ]; then
    echo "$k|$s|-|$lim|missing" >> "$rows"; continue
  fi
  d="$(magick "$ref/$v" "$new/$v" -resize '480x270!' -metric RMSE -compare \
    -format '%[distortion]' info: 2>/dev/null)"
  status="$(awk -v d="$d" -v l="$lim" 'BEGIN { print (d > l) ? "changed" : "ok" }')"
  if [ "$status" = changed ]; then
    magick "$ref/$v" "$new/$v" -resize '640x360!' \
      \( -clone 0 -clone 1 -compose difference -composite -auto-level \) \
      +append "$out/diff/$s-$k.jpg"
  fi
  printf '%s|%s|%.4f|%s|%s\n' "$k" "$s" "$d" "$lim" "$status" >> "$rows"
done

{
  echo "### Look review"
  echo
  echo "New: \`$new\`. Reference: \`$ref\`. Change: RMSE at 480x270 (0 to 1)."
  echo "Limits: \`$(basename "$limits")\`. Pictures of changed views: \`$out/diff/\`."
  echo
  echo "| kind | seed | change | limit | status |"
  echo "|---|---|---|---|---|"
  sort -t'|' -k1,1 -k2,2n "$rows" | awk -F'|' '{ printf "| %s | %s | %s | %s | %s |\n", $1, $2, $3, $4, $5 }'
} > "$out/review.md"
cat "$out/review.md"
bad="$(grep -cvE '\|ok$' "$rows" || true)"
echo
echo "$bad of $(wc -l < "$rows") views changed, are missing or have no reference."
[ "$bad" -eq 0 ]
