#!/usr/bin/env bash
# Measures the GPU time of the water for many settings (S-182): the
# Water view once for each setting, each in a new process, with a run
# without water before each one.
#
#   tools/water-sweep.sh SETTING [SETTING...] [--repeats 3] [--gpu 0] [--out DIR]
#   tools/water-sweep.sh default ripple_layers=1 "shaded=off,specular=0"
#   tools/water-sweep.sh --table DIR      (only make the table again)
#
# A setting is a list of `name=value`, with a comma between them. Each
# one goes to the game as `--bf-water-<name>=<value>` (the names are in
# `BfWater::set_by_name`, rust/game/src/water.rs). `default` changes
# nothing. A name with `--` in front goes to the game as it is, for
# example `--bf-waterfalls=off`.
#
# Output (outside the repo): DIR/<setting number>-<repeat>-{off,on}.log
# and DIR/report.md. Default DIR: ~/.cache/broken-friends/water-sweep/<time>.
# The report has the GPU ms of the water: the run with the setting, less
# the run without water just before it, as the average of the 3 seeds.
#
# One run needs about 2 minutes [unverified: not run on a laptop yet], so
# 5 settings with 3 repeats need about 1 hour. Do not build and do not
# use the computer in that time. Needs a built game (as
# tools/look-tour.sh) and a screen. --headless is only to test this
# script: it gives 0 ms.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
repeats=3; gpu=0; out=""; table=""; headless=""; settings=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --repeats) repeats="$2"; shift 2 ;;
    --gpu) gpu="$2"; shift 2 ;;
    --out) out="$(realpath -m "$2")"; shift 2 ;;
    --table) table="$(realpath -m "$2")"; shift 2 ;;
    --headless) headless=1; shift ;;
    -h|--help) sed -n '2,/^set -euo/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 0 ;;
    --bf-*|[a-z]*) settings+=("$1"); shift ;;
    *) echo "Unknown option: $1" >&2; exit 2 ;;
  esac
done

make_table() {
  python3 "${root}/tools/water_sweep_table.py" "$1" | tee "$1/report.md"
}

if [[ -n "${table}" ]]; then
  make_table "${table}"
  exit
fi
[[ ${#settings[@]} -gt 0 ]] || { echo "Give at least one setting, for example: default ripple_layers=1" >&2; exit 2; }

godot="${GODOT:-${root}/tools/.cache/godot-4.7.1}"
[[ -x "${godot}" ]] || godot="$(command -v godot || true)"
[[ -n "${godot}" ]] || { echo "Godot was not found. Run tools/check.sh one time, or set GODOT." >&2; exit 2; }
out="${out:-${HOME}/.cache/broken-friends/water-sweep/$(date +%Y%m%d-%H%M%S)}"
case "${out}/" in "${root}"/*) echo "The output must be outside the repo." >&2; exit 2 ;; esac
mkdir -p "${out}"
if ls "${out}"/*.log >/dev/null 2>&1; then
  echo "${out} has the logs of another sweep. Name an empty folder." >&2
  exit 2
fi
screen=(--gpu-index "${gpu}" --fullscreen)
[[ -n "${headless}" ]] && screen=(--headless --fixed-fps 60)

# run LOG ARGS...: one process of the Water view.
run() {
  local log="$1"
  shift
  echo "$(date +%H:%M:%S) $(basename "${log}" .log)"
  timeout 900 "${godot}" --path "${root}/game" "${screen[@]}" -- \
    --bf-test=water-view "$@" >"${log}" 2>&1 || echo "  the run failed, see ${log}" >&2
}

echo "Water sweep: ${#settings[@]} settings, ${repeats} repeats, $((2 * repeats * ${#settings[@]})) runs -> ${out}"
printf '%s\n' "${settings[@]}" >"${out}/settings.txt"
for ((r = 1; r <= repeats; r++)); do
  for i in "${!settings[@]}"; do
    args=()
    IFS=',' read -ra parts <<<"${settings[$i]}"
    for p in "${parts[@]}"; do
      case "${p}" in
        default) ;;
        --*) args+=("${p}") ;;
        *) args+=("--bf-water-${p}") ;;
      esac
    done
    # A plain number names the file: a setting can hold any letter.
    run "${out}/$((i + 1))-${r}-off.log" --bf-water=off
    run "${out}/$((i + 1))-${r}-on.log" "${args[@]}"
  done
done
make_table "${out}"
echo "The logs and report.md are in ${out}."
