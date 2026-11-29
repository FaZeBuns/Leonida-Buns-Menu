#!/bin/bash
# Watches scan.log for "money: test N writing ..." and captures the screen two
# seconds later, so each candidate write has a picture of the cash HUD.
LOG="$LOCALAPPDATA/VIctory/scan.log"
OUT="${1:-evidence}"
HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$OUT"
pattern='money: test [0-9]\+ writing'
seen=$(grep -ac "$pattern" "$LOG")
deadline=$((SECONDS + 600))
while [ $SECONDS -lt $deadline ]; do
    n=$(grep -ac "$pattern" "$LOG")
    while [ "$n" -gt "$seen" ]; do
        sleep 2
        powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$HERE/capture_hud.ps1" -Out "$OUT/cand_$seen.png" >/dev/null 2>&1
        echo "captured $OUT/cand_$seen.png"
        seen=$((seen + 1))
    done
    sleep 1
done
