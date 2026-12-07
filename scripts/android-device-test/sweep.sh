#!/bin/bash
# usage: sweep.sh <prefix>  — visit each sidebar view, screenshot (device), record console errors + mem
P=$1; cd "$(dirname "$0")"; mkdir -p shots
for v in "Book View" "Notebox" "Search" "Graph" "Worlds" "Packs" "Note Import" "Style Cards" "Statistics" "Diagnostics" "Duplicate Review" "Trash"; do
  f=$(echo "$v" | tr ' ' '-' | tr A-Z a-z)
  echo "== $v"; node cdp.mjs nav "$v" 2500 2>&1 | tail -4
  adb exec-out screencap -p > shots/$P-$f.png
  node cdp.mjs mem 2>&1 | tail -1; node cdp.mjs overflow 2>&1 | sed "s/^/    OVF /"
done
adb shell dumpsys meminfo com.syllepsis.app | grep -E "TOTAL PSS"
