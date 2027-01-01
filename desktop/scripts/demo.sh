#!/bin/bash
# Film a sentence being practised, for the README. Needs ffmpeg and a data folder with the lesson and the models.
# Usage: ECHOIC_DATA=<dir> ECHOIC_FAKE_MIC=<wav> demo.sh <lesson id> <sentence> <language> <out.gif>
set -euo pipefail
cd "$(dirname "$0")/.."
frames=$(mktemp -d)
trap 'rm -rf "$frames"' EXIT
cargo run --release --example demo -- "$1" "$2" "$3" > "$frames/rgba" 2> "$frames/log" || { cat "$frames/log" >&2; exit 1; }
size=$(grep -oE '^[0-9]+x[0-9]+$' "$frames/log")
ffmpeg -v error -y -f rawvideo -pix_fmt rgba -s "$size" -r 10 -i "$frames/rgba" -vf \
    "scale=1000:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128:stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" \
    "$4"
ls -lh "$4"
