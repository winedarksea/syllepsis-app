#!/usr/bin/env node
// Cross-platform entry point for preparing the bundled ONNX models. Tauri runs
// `beforeBuildCommand` through the platform shell (cmd.exe on Windows), so this Node
// wrapper keeps the download step identical on Windows, macOS, and Linux.
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import { BUNDLED_MODEL_IDS } from "./bundled-model-ids.mjs";

const repositoryRoot = join(dirname(fileURLToPath(import.meta.url)), "..");
const bundleCache = join(
  repositoryRoot,
  "crates",
  "syllepsis-tauri",
  "bundled-models",
);

const result = spawnSync(
  "cargo",
  [
    "run",
    "--manifest-path",
    join(repositoryRoot, "Cargo.toml"),
    "-p",
    "syllepsis-core",
    "--features",
    "onnx",
    "--example",
    "download_builtin_models",
    "--",
    bundleCache,
    ...BUNDLED_MODEL_IDS,
  ],
  { stdio: "inherit", shell: false },
);

if (result.error) {
  console.error(result.error);
  process.exit(1);
}
process.exit(result.status ?? 1);
