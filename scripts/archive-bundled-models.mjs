#!/usr/bin/env node
// Gemma's Q2 external data is small enough after xz compression to fit below GitHub Releases'
// 2 GiB asset cap. The desktop app extracts this archive into its normal model cache at startup.
// Only BUNDLED_MODEL_IDS are archived: a retired model folder (e.g. a leftover embeddinggemma-300m)
// in the staging directory must never ship.
import { existsSync, mkdirSync, statSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import { BUNDLED_MODEL_IDS } from "./bundled-model-ids.mjs";

const repositoryRoot = join(dirname(fileURLToPath(import.meta.url)), "..");
const bundledModelsDirectory = join(
  repositoryRoot,
  "crates",
  "syllepsis-tauri",
  "bundled-models",
);
const archiveDirectory = join(
  repositoryRoot,
  "crates",
  "syllepsis-tauri",
  "bundled-model-archives",
);
const archivePath = join(archiveDirectory, "models.tar.xz");

// Fail before writing anything: silently skipping a model would produce an installer that
// cannot provision that model on first launch.
for (const modelId of BUNDLED_MODEL_IDS) {
  const modelDirectory = join(bundledModelsDirectory, modelId);
  if (!existsSync(modelDirectory) || !statSync(modelDirectory).isDirectory()) {
    console.error(
      `bundled model directory is missing: ${modelDirectory}. Run scripts/prepare-bundled-models.mjs first.`,
    );
    process.exit(1);
  }
}

mkdirSync(archiveDirectory, { recursive: true });
const result = spawnSync(
  "tar",
  ["-cJf", archivePath, "-C", bundledModelsDirectory, ...BUNDLED_MODEL_IDS],
  { stdio: "inherit", shell: false },
);

if (result.error) {
  console.error(result.error);
  process.exit(1);
}
process.exit(result.status ?? 1);
