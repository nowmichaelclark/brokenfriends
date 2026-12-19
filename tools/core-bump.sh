#!/usr/bin/env bash
# Moves the git dependencies of the game to the newest commit of their
# repos: Ballad Falls' audio core (dlcore) and Bent Fables' scene player.
#
#   tools/core-bump.sh           change rust/Cargo.toml and Cargo.lock
#   tools/core-bump.sh --check   only print what would change
#
# It prints one line for each dependency that moves, "name old new repo",
# and nothing when all are up to date. The workflow core-bump.yml runs it
# each day and opens a pull request with the change.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
toml="${root}/rust/Cargo.toml"
check="${1:-}"

# name  repo
deps=(
  "dlcore nowmichaelclark/balladfalls"
  "bentfables nowmichaelclark/bentfables"
)

for dep in "${deps[@]}"; do
  read -r name repo <<<"${dep}"
  line="$(grep -E "^${name} = \{ git = \"https://github.com/${repo}\"" "${toml}" || true)"
  [[ -z "${line}" ]] && continue
  old="$(sed -E 's/.*rev = "([0-9a-f]{40})".*/\1/' <<<"${line}")"
  new="$(git ls-remote "https://github.com/${repo}" HEAD | cut -f1)"
  if [[ ! "${new}" =~ ^[0-9a-f]{40}$ ]]; then
    echo "core-bump: no HEAD for ${repo}" >&2
    exit 1
  fi
  [[ "${old}" == "${new}" ]] && continue
  echo "${name} ${old} ${new} ${repo}"
  if [[ "${check}" != "--check" ]]; then
    sed -i -E "/^${name} = \{ git = /s/rev = \"${old}\"/rev = \"${new}\"/" "${toml}"
    (cd "${root}/rust" && cargo update -p "${name}" --quiet)
  fi
done
