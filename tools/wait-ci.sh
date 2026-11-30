#!/usr/bin/env bash
# Wait until the GitHub runs of a pushed commit end, then exit.
#
# Run it as a background command (Claude Code: Bash with
# run_in_background), so that the session wakes when CI ends. A session
# that ends its turn with no background command still running does not
# wake again by itself.
#
# Usage: tools/wait-ci.sh [commit] [minutes]   (default: HEAD, 60 min)
# Exit:  0 green, 1 red or cancelled, 2 time limit.
#
# It waits for every run of the commit: CI, and the game build when the
# push changes rust/, game/ or tools/. Needs gh.
set -u
sha=$(git rev-parse "${1:-HEAD}") || exit 1
limit=${2:-60}
end=$(( $(date +%s) + limit * 60 ))
sleep 20 # GitHub needs a few seconds to start the runs of a push.
rows=
while :; do
  rows=$(gh run list --commit "$sha" --event push --json workflowName,status,conclusion \
    --jq '.[] | "\(.status)\t\(.conclusion)\t\(.workflowName)"' 2>/dev/null) || true
  # CI runs on every push to main. Until it shows, nothing has started.
  if grep -q $'\tCI$' <<<"$rows" && ! grep -qv '^completed' <<<"$rows"; then
    break
  fi
  if (( $(date +%s) >= end )); then
    echo "Commit ${sha:0:7}: still running after $limit min:"
    printf '%s\n' "$rows" | sort
    exit 2
  fi
  sleep 30
done
printf '%s\n' "$rows" | sort
if grep -qvE $'^completed\t(success|skipped)\t' <<<"$rows"; then
  echo "Commit ${sha:0:7}: RED. Fix it before you stop."
  exit 1
fi
echo "Commit ${sha:0:7}: green."
