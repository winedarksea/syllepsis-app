# Release runbook

How to cut a Syllepsis release. `release.yml` runs the CI gate, builds installers for every
desktop platform into a **draft** GitHub Release, and writes the updater's `latest.json` once all
platforms are in. After a human publishes the draft, `website.yml` deploys the landing page.
Android is built separately by `android.yml`.

## One-time setup

Configure these before the first tagged release. None require workflow edits later.

### `release` environment

Tag builds in `release.yml` run in a GitHub environment named `release`; branch dry runs get no
environment and no secrets. Create it under Settings → Environments → New environment →
`release`, then:

- **Deployment branches and tags** → "Selected branches and tags" → add a **tag** rule `v*`, so
  only release tags can enter the environment (and read its secrets).
- Optionally add **Required reviewers** to approve each release build before it starts.
- Add the `release.yml` secrets below as **environment secrets** of `release`, not repository
  secrets: repository secrets are readable by any workflow on any branch.

The workflow also gates every secret-bearing step on a `refs/tags/v*` ref, so a dispatch on a
branch never sees a secret even if one is left at repository level.

### GitHub secrets

| Secret | Used by | Notes |
| --- | --- | --- |
| `GDRIVE_CLIENT_SECRET` | `release.yml` | Google Drive OAuth client secret, baked in via `option_env!`. |
| `TAURI_SIGNING_PRIVATE_KEY` | `release.yml` | From `cargo tauri signer generate`. **Required**: `createUpdaterArtifacts` signs every updater bundle, so builds fail without it. |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | `release.yml` | Password for the key above. |
| `CLOUDFLARE_API_TOKEN` | `website.yml` | Scoped `Cloudflare Pages: Edit`. |
| `CLOUDFLARE_ACCOUNT_ID` | `website.yml` | Cloudflare account ID. |
| `ANDROID_KEYSTORE_BASE64` | `android.yml` | base64 of the upload keystore. |
| `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD` | `android.yml` | |
| `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` | `release.yml` | Optional, all six or none. With none set macOS builds unsigned; setting all six enables signing and notarization with **no workflow change**. A partial set fails the macOS build. They are exposed only to the macOS build steps that need them. |

### Updater signing key

The updater public key is already committed in `crates/syllepsis-tauri/tauri.conf.json`
(`plugins.updater.pubkey`, key id `9D52A4AB128A4BAC`). Put the matching **private** key and its
password into the `TAURI_SIGNING_*` secrets, and keep a backup: installed apps only accept
updates signed by this key, so losing it strands every existing install.

Only if starting over with a new key:

```sh
cargo tauri signer generate -w ~/.tauri/syllepsis.key
```

then replace `plugins.updater.pubkey` with the new public key.

### Cloudflare Pages

Create a Pages project named `syllepsis` (Direct Upload), add custom domain `syllepsis.org`
(plus a `www` redirect), and mint an API token scoped to `Cloudflare Pages: Edit`.

## Cutting a release

1. **Bump versions** — keep these three in lockstep:
   - `crates/syllepsis-tauri/tauri.conf.json` → `version`
   - `crates/syllepsis-tauri/Cargo.toml` → `version`
   - `crates/syllepsis-core/Cargo.toml` → `version`
2. **Commit** the bump and merge to `main`.
3. **Tag and push** (`vX.Y.Z`, or `vX.Y.Z-rc.N` for a prerelease):
   ```sh
   git tag vX.Y.Z
   git push origin vX.Y.Z
   ```
   This runs `release.yml`:
   - the full CI gate (`ci.yml`) runs first; nothing is built if it fails;
   - the tag must match `tauri.conf.json`'s `version` (`v` + version), or the run stops before
     creating a release;
   - a **draft** release is created and every platform uploads its installers and updater
     signatures into it;
   - once every platform succeeded, `publish-updater-manifest` writes `latest.json` from those
     signatures. If any platform failed, no `latest.json` is written; re-run the failed jobs.
4. **QA the draft** — from the draft release page, download and smoke-test at least one
   installer per OS (`.dmg`, NSIS `.exe`, `.AppImage`). Confirm:
   - the app launches,
   - Google Drive connect completes (proves `GDRIVE_CLIENT_SECRET` was baked),
   - `latest.json` is present, its `version` matches the tag, and it has `darwin-aarch64`,
     `windows-x86_64` and `linux-x86_64` entries (plus the `-app` / `-nsis` / `-appimage`
     variants), each with a signature and a `releases/download/<tag>/...` URL.
5. **Publish** the release in the GitHub UI. Publishing fires `website.yml`, which regenerates
   `website/downloads.json` from the release assets and deploys syllepsis.org.

## Dry runs

Run `release.yml` via **workflow_dispatch** (Actions tab → Release → Run workflow) on any
branch. It runs the CI gate, then builds every platform and uploads the bundles as **workflow
artifacts**. No release is touched and no `latest.json` is written. Use this to validate build
changes before tagging.

Dry runs read no secrets: the installers are unsigned, have no updater artifacts
(`createUpdaterArtifacts` is switched off for the build), and have no Google Drive client
secret, so Google Drive connect will not complete in them. Dispatching on a **tag** instead runs
the real release path (draft release, secrets, no workflow artifacts).

## Pre-release rehearsal

The updater endpoint is `releases/latest/download/latest.json`, and GitHub's `releases/latest`
never resolves to a prerelease. So a published `-rc` release is invisible to installed apps: an
installed `rc.1` will **not** be offered `rc.2` just because `rc.2` is published as a prerelease.
`website.yml` also reads `releases/latest`, so prereleases don't change the site's download links.

1. Bump to `0.1.0-rc.1`, tag `v0.1.0-rc.1`. The `-` makes the release a prerelease. Check the
   draft's installers and `latest.json` as in step 4 above, publish it as a prerelease, and
   install `rc.1`.
2. Bump to `0.1.0-rc.2`, tag `v0.1.0-rc.2`, and let it build.
3. To exercise the update flow, `rc.2` has to become what `releases/latest` returns. Publish it
   with **"Set as a pre-release" unchecked** and **"Set as the latest release"** checked. Launch
   the installed `rc.1` and confirm it offers, downloads, verifies and applies `rc.2`.
   - This makes `rc.2` the latest release for **everyone**: every installed app whose version is
     lower gets offered it, and `website.yml` points the download links at it. That's harmless
     before the first real release (nobody has it installed). After that, only do it if
     shipping the rc to all users is acceptable. Otherwise stop after step 1 and rely on the
     `latest.json` inspection.
4. Delete the rc releases **and** their tags (`git push origin :refs/tags/v0.1.0-rc.1`, same for
   `rc.2`). If step 3 was done, re-run `website.yml` (workflow_dispatch) so the download links
   return to the previous release or the committed fallback.
5. Bump to `0.1.0` and tag the real `v0.1.0`.

## Notes

- `releases/latest/download/latest.json` (the updater endpoint) only resolves once a release is
  **published** and not marked prerelease. That is why builds go to a draft and a human
  publishes atomically.
- `latest.json` has a single writer (`publish-updater-manifest`). The matrix runs tauri-action
  with `includeUpdaterJson: false`, because legs that each merge their own platform into the
  shared file race and can drop each other's entries.
- Third-party actions in `release.yml` and `ci.yml` are pinned to commit SHAs with the tag in a
  trailing comment. Update both when bumping an action.
- Both workflows pin the Rust toolchain (`toolchain:` on `dtolnay/rust-toolchain`) since the
  repo has no `rust-toolchain.toml`. Bump it in `ci.yml` and `release.yml` together.
- The updater platform keys come from `EXPECTED_UPDATER_PLATFORM_KEYS` in `release.yml`, one per
  build matrix leg (each leg's `updater_platform_key`), not from asset names: the macOS updater
  bundle `<App>.app.tar.gz` carries no arch. Adding a platform means updating both.
- The committed `website/downloads.json` fallback keeps the site's download links valid until
  the first release is published.
