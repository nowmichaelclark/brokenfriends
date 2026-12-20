#!/usr/bin/env bash
# Plays a recorded run back (S-124): a playtest zip from Mikey, or a
# tape of the autoplay bot. The bear gets the same input, tick for
# tick, in the same zones. The report says how far the replay drifts
# from the recorded path.
#
#   tools/replay.sh playtests/playtest-....zip           headless, report on stdout
#   tools/replay.sh playtests/bot-tapes/seed-42.tape --out replay.md
#   tools/replay.sh FILE --watch                         a window, at normal speed
#   tools/replay.sh FILE --watch --from 95               fast up to 1:35, then normal
#   tools/replay.sh FILE --watch --game ~/Games/broken-friends-linux
#                                                        with a downloaded build
#
# Without --game it uses the Godot of tools/check.sh and builds the
# debug library, as tools/bot-run.sh does. A tape replays best in the
# build that recorded it: the report says if the builds differ.
set -euo pipefail

GODOT_VERSION="4.7.1"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
file=""
out=""
watch=0
from=""
game=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --out) out="$(realpath -m "$2")"; shift 2 ;;
    --watch) watch=1; shift ;;
    --from) from="$2"; shift 2 ;;
    --game) game="$(realpath -m "$2")"; shift 2 ;;
    -h|--help) sed -n '2,17p' "$0"; exit 0 ;;
    -*) echo "Unknown option: $1" >&2; exit 2 ;;
    *) file="$(realpath -m "$1")"; shift ;;
  esac
done
if [[ -z "${file}" || ! -f "${file}" ]]; then
  echo "Give a playtest zip or a .tape file. See tools/replay.sh --help." >&2
  exit 2
fi

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT
tape="${file}"
if [[ "${file}" == *.zip ]]; then
  tape="${work}/$(basename "${file}" .zip).tape"
  if ! unzip -p "${file}" replay.tape >"${tape}" 2>/dev/null \
     || [[ ! -s "${tape}" ]]; then
    echo "The zip has no replay.tape (a playtest from before S-124?)." >&2
    exit 2
  fi
fi

# The args of the recorded run that change the world (the "args" line).
read -r -a world_args <<<"$(sed -n 's/^args //p' "${tape}" | head -n 1)"

user_args=(--bf-replay="${tape}")
[[ -n "${out}" ]] && user_args+=(--bf-replay-out="${out}")
[[ "${watch}" == 1 ]] && user_args+=(--bf-replay-watch)
[[ -n "${from}" ]] && user_args+=(--bf-replay-from="${from}")
user_args+=("${world_args[@]}")

engine_args=(--fixed-fps 60)
[[ "${watch}" == 1 ]] || engine_args+=(--headless)

if [[ -n "${game}" ]]; then
  exe="${game}/BrokenFriends.x86_64"
  if [[ ! -x "${exe}" ]]; then
    echo "No game at ${exe}. Run tools/get-build.sh first." >&2
    exit 2
  fi
  "${exe}" "${engine_args[@]}" -- "${user_args[@]}"
  exit $?
fi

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
(cd "${root}/rust" && cargo build -p bf-game)
"${godot_bin}" "${engine_args[@]}" --path "${root}/game" -- "${user_args[@]}"
