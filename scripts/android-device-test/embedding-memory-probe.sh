#!/bin/bash
# usage: embedding-memory-probe.sh <label>
# Measures EmbeddingGemma 2's memory on the connected phone (debug build, app open, model
# installed): runs the `embedding_memory_probe` command (peak RSS per case and per ORT session
# tuning), records `dumpsys meminfo` around it, and saves everything under probes/<label>-*.
# The probe embeds synthetic text and a generated image only, never a note.
set -euo pipefail
LABEL=${1:?usage: embedding-memory-probe.sh <label>}
cd "$(dirname "$0")"; mkdir -p probes
PACKAGE=com.syllepsis.app
STAMP=$(date +%Y%m%d-%H%M%S)
OUT="probes/$LABEL-$STAMP"

adb shell getprop ro.product.model > "$OUT-device.txt"
adb shell cat /proc/meminfo | head -3 >> "$OUT-device.txt"
adb shell dumpsys meminfo "$PACKAGE" > "$OUT-meminfo-before.txt"
echo "== probing (several minutes on a small phone)"
node cdp.mjs setup > /dev/null
node cdp-raw-eval.mjs "window.__TAURI_INTERNALS__.invoke('embedding_memory_probe').then(JSON.stringify)" > "$OUT-probe.json"
adb shell dumpsys meminfo "$PACKAGE" > "$OUT-meminfo-after.txt"

grep -E "TOTAL PSS" "$OUT-meminfo-before.txt" "$OUT-meminfo-after.txt" || true
node -e '
const report = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"));
console.log(`device RAM ${report.device_total_ram_mb} MB, available before ${report.conditions_before.available_memory_mb} MB`);
for (const run of report.runs) {
  console.log(`-- ${run.tuning_label}: RSS before ${run.rss_before_load_mb} MB, load ${run.load_ms} ms, peak during load ${run.peak_rss_during_load_mb} MB${run.load_error ? `, error: ${run.load_error}` : ""}`);
  for (const probe of run.cases ?? []) {
    console.log(`   ${probe.name.padEnd(26)} peak ${String(probe.peak_rss_mb).padStart(5)} MB  ${String(probe.elapsed_ms).padStart(6)} ms${probe.error ? `  error: ${probe.error}` : ""}`);
  }
}' "$OUT-probe.json"
echo "saved $OUT-*"
