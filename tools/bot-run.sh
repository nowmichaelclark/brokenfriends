#!/usr/bin/env bash
# Runs the autoplay bot headless on some seeds, with one Godot process
# for each seed, and joins the reports into one file.
#
#   tools/bot-run.sh                       wander, seeds 1,7,42, 2 min each, 3 at a time
#   tools/bot-run.sh --mode tour --seeds 7
#   tools/bot-run.sh --seeds 1,2,3,5,7,11,42,99 --minutes 4 --jobs 4 --out playtests/bot-report.md
#   tools/bot-run.sh --recipe seeded     (the seeded worlds, plan/variety.md)
#   tools/bot-run.sh --mode tour --tasks swim,cave,fall   (only these tasks)
#   tools/bot-run.sh --menu              (also random actions of the dev menu)
#
# It needs the Godot of tools/check.sh (run that one time first) and
# builds the debug library. The report has "Stuck spots and broken
# physics" (physics_check.rs) and the camera clips of each seed. The
# exit code is 1 if a run failed (a fall through the ground, NaN, a
# crash, or an error line in the log). The tape of each seed goes to
# bot-tapes/ next to the report: tools/replay.sh plays it back (S-124).
set -euo pipefail

GODOT_VERSION="4.7.1"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mode="wander"
seeds="1,7,42"
minutes="2"
jobs="3"
out="${root}/playtests/bot-report.md"
recipe="plain"
tasks=""
menu=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --mode) mode="$2"; shift 2 ;;
    --seeds) seeds="$2"; shift 2 ;;
    --minutes) minutes="$2"; shift 2 ;;
    --jobs) jobs="$2"; shift 2 ;;
    --out) out="$(realpath -m "$2")"; shift 2 ;;
    --recipe) recipe="$2"; shift 2 ;;
    --tasks) tasks="$2"; shift 2 ;;
    --menu) menu="--bf-autoplay-menu"; shift ;;
    *) echo "Unknown option: $1" >&2; exit 2 ;;
  esac
done

godot_bin="${GODOT:-}"
if [[ -z "${godot_bin}" && -x "${root}/tools/.cache/godot-${GODOT_VERSION}" ]]; then
  godot_bin="${root}/tools/.cache/godot-${GODOT_VERSION}"
fi
if [[ -z "${godot_bin}" ]] && command -v godot >/dev/null; then
  godot_bin="$(command -v godot)"
fi
if [[ -z "${godot_bin}" ]] || ! "${godot_bin}" --version | grep -q "^${GODOT_VERSION}\.stable"; then
  echo "Godot ${GODOT_VERSION} was not found. Run tools/check.sh one time, or set GODOT." >&2
  exit 2
fi
if [[ ! -f "${root}/game/addons/terrain_3d/terrain.gdextension" ]]; then
  echo "Terrain3D is not installed. Run tools/check.sh one time." >&2
  exit 2
fi

mkdir -p "$(dirname "${out}")"
(cd "${root}/rust" && cargo build -p bf-game)

work="$(mktemp -d)"
echo "Logs and reports of each seed: ${work}"

# One run: one seed. Writes <seed>.md, <seed>.json, <seed>.log and <seed>.code.
run_one() {
  local seed="$1"
  set +e
  timeout 3600 "${godot_bin}" --headless --path "${root}/game" --fixed-fps 60 -- \
    --bf-autoplay="${mode}" --bf-autoplay-seeds="${seed}" --bf-autoplay-minutes="${minutes}" \
    --bf-autoplay-tasks="${tasks}" \
    --bf-autoplay-out="${work}/${seed}.md" --bf-tape="${work}/${seed}.tape" \
    --bf-recipe="${recipe}" ${menu:+"${menu}"} \
    >"${work}/${seed}.log" 2>&1
  echo $? >"${work}/${seed}.code"
  set -e
  echo "seed ${seed}: exit code $(cat "${work}/${seed}.code")"
}
export -f run_one
export godot_bin root mode minutes work recipe tasks menu

start=$(date +%s)
tr ',' '\n' <<<"${seeds}" | xargs -P "${jobs}" -I{} bash -c 'run_one "$@"' _ {}
wall=$(( $(date +%s) - start ))

failed=0
{
  echo "# Autoplay bot: ${mode}"
  echo
  echo "Seeds ${seeds}, $( [[ ${mode} == wander ]] && echo "${minutes} min each, " )${jobs} at a time, ${wall} s real time, Godot ${GODOT_VERSION} headless."
  echo
  for seed in ${seeds//,/ }; do
    code="$(cat "${work}/${seed}.code" 2>/dev/null || echo none)"
    errors=$(grep -cE "^(ERROR|SCRIPT ERROR|USER ERROR)" "${work}/${seed}.log" || true)
    echo "## Seed ${seed}"
    echo
    echo "Exit code ${code}. Error lines in the log: ${errors}."
    echo
    if [[ "${code}" != "0" || "${errors}" != "0" ]]; then failed=1; fi
    if [[ -f "${work}/${seed}.md" ]]; then
      cat "${work}/${seed}.md"
    else
      echo "The run wrote no report (crash or timeout). The end of the log:"
      echo
      echo '```'
      tail -n 20 "${work}/${seed}.log"
      echo '```'
    fi
    if [[ "${errors}" != "0" ]]; then
      echo '```'
      grep -E "^(ERROR|SCRIPT ERROR|USER ERROR)" "${work}/${seed}.log" | head -20
      echo '```'
    fi
    echo
  done
} >"${out}"

tapes="$(dirname "${out}")/bot-tapes"
mkdir -p "${tapes}"
for seed in ${seeds//,/ }; do
  [[ -s "${work}/${seed}.tape" ]] && cp "${work}/${seed}.tape" "${tapes}/seed-${seed}.tape"
done
echo "The report is in ${out}. Tapes: ${tapes}/seed-<seed>.tape (tools/replay.sh)."
exit "${failed}"
