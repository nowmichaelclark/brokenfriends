#!/bin/bash
# Finds the seeds whose land is the nearest to a real place or a description.
#   tools/find-place.sh PLACE [FROM TO] [more, such as water=0.1 or kind=towers]
#   tools/find-place.sh list
# The places are in tools/places.txt, the numbers in rust/worldgen/src/measure.rs.
# 200 seeds take about a minute.
set -e
cd "$(dirname "$0")/.."
if [ "$1" = list ] || [ -z "$1" ]; then
    grep -v "^#" tools/places.txt | cut -d: -f1
    exit
fi
place="$1"
shift
from=0
to=200
if [[ "$1" =~ ^[0-9]+$ ]]; then
    from="$1"
    to="$2"
    shift 2
fi
line=$(grep "^$place:" tools/places.txt | cut -d: -f2-) || { echo "no such place: $place"; exit 1; }
cd rust
# shellcheck disable=SC2086
cargo run --quiet --release -p bf-worldgen --example find_place -- "$from" "$to" $line "$@"
