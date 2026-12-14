# Android build setup

Android is its own phase: the CI (the `android` job in `.github/workflows/release.yml`, built by
the reusable `android-build.yml`; see [release.md](release.md)) and the config
overlay (`crates/syllepsis-tauri/tauri.android.conf.json`) are in place, and the local
one-time setup below (source cfg-gating, `cargo tauri android init`, Gradle signing) is
**done and committed** — kept here as the record of how it was produced. What remains before
a release build ships is external: the `ANDROID_*` GitHub secrets and the Play Console app.

## What's already wired

- **`tauri.android.conf.json`** — overrides `beforeBuildCommand` to only build the frontend (no
  model staging or archiving) and sets `bundle.resources` to `null` for `bundled-model-archives`,
  so the APK packages no model files. Arm64 phones download the embedding model themselves
  (`model_provisioning_runner`; see "Local embedder on small phones" below); the local LLM stays
  desktop-only (likely ML Kit GenAI later), and cloud AI works with the user's own key.
- **`Cargo.toml` target split** — on Android aarch64, `syllepsis-core` is pulled with `onnx` +
  `loro` (no `extism`/wasmtime); other Android targets get `loro` only. `keyring` (no Android
  backend) is desktop-only. The prebuilt ORT links `libc++_shared.so`; tauri-cli sees that and
  symlinks the NDK's copy into `jniLibs/arm64-v8a` next to the Rust library. Never add a Gradle
  `Copy` into that folder: it writes through the symlink and truncates the NDK's own file.
- **CI** — `android-build.yml` (reusable): JDK 17 + Android SDK + NDK 28.2.13676358 + Rust
  1.94.1. On a release tag, `release.yml`'s `android` job builds a signed `--apk --aab` (signing
  from a `keystore.properties` written from the `ANDROID_*` secrets of the `release`
  environment), runs the 16 KB alignment check, and uploads both to the draft release.
  `android.yml` (workflow_dispatch only) builds a debug APK as a workflow artifact with no
  secrets. `ci.yml`'s `android-check` runs `cargo check --target aarch64-linux-android`, and
  core is clippy-checked with both Android feature sets.
- **Play compliance** — `minSdk` 31 (`bundle.android.minSdkVersion` in `tauri.conf.json`), 16 KB
  page alignment via the `aarch64-linux-android` linker flag in the repo-root `.cargo/config.toml`
  (NDK r28 aligns by default; the local r27 toolchain needs the flag), and `versionCode` derived
  from the release tag by `scripts/android-version-code.sh` (`v0.1.0-rc.1` → 10001,
  `v0.1.0` → 10099; Play requires the code to grow on every upload).
- **Backup** — `allowBackup="false"` plus `dataExtractionRules` (`res/xml/data_extraction_rules.xml`).
  On API 31+ device-to-device transfer ignores `allowBackup`, so the rules file is the real guard.
  `tests/android_manifest_backup.rs` asserts both.

## One-time local setup (done)

### 1. cfg-gate the Android-excluded features in source ✅

Because Android drops `extism` and `keyring` (and `onnx` off arm64), every `syllepsis-tauri`
code path that uses them is gated for `target_os = "android"`:

- **`src/secrets.rs`** — `KeyringVaultStore` keeps its name. On Android the vault is an encrypted
  store backed by the Android Keystore, so cloud tokens and LLM API keys persist across launches
  (see "Secret vault" below).
- **`src/commands/plugins.rs`** — `PluginRuntime.host` exists only off-Android; all callers go
  through `set_book_root`/`render_code_block` helpers so the gating lives in one file, and the
  two WASM-executing commands return "not supported" errors on Android.
- **`src/commands/llm/mod.rs`** — on Android `download_builtin_model` runs the RAM gate, then
  hands the embedder to the background provisioner and refuses the LLM; **`src/lib.rs`** —
  `model_bootstrap` (bundled archive) is desktop-only, `model_provisioning_runner` exists
  wherever ONNX does. On non-arm64 Android the `onnx` feature is off, so local selection fails
  and `local_model_availability` reports `onnx_compiled: false`.

To iterate on the Android target when touching these paths:

```sh
rustup target add aarch64-linux-android wasm32-wasip1
cd crates/syllepsis-tauri
cargo check --target aarch64-linux-android
```

A bare `cargo check` also needs the NDK compiler variables (`CC_aarch64_linux_android`,
`AR_aarch64_linux_android`, `CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER`); `cargo tauri android`
sets them itself. (`--config tauri.android.conf.json` is a tauri-cli flag; cargo's `--config`
takes TOML and rejects it.)

### 2. Initialize and commit the Android project ✅

```sh
export ANDROID_HOME="$HOME/Library/Android/sdk"
export NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358"
cd crates/syllepsis-tauri
cargo tauri android init
```

`gen/android/app/build.gradle.kts` reads signing config from a gitignored
`keystore.properties` (the CI workflow writes this file from secrets). Release packaging
(`assemble*Release`, `bundle*Release`) fails fast when that file is missing rather than emitting
an unsigned artifact; debug builds do not need it. The snippet below is the original one-time
edit, kept as the record of how signing was wired; the current file is the source of truth and
the later edits are listed under "Manual edits to gen/android".

```kotlin
import java.util.Properties
import java.io.FileInputStream

val keystorePropertiesFile = rootProject.file("keystore.properties")
val keystoreProperties = Properties()
if (keystorePropertiesFile.exists()) {
    keystoreProperties.load(FileInputStream(keystorePropertiesFile))
}

android {
    signingConfigs {
        create("release") {
            if (keystorePropertiesFile.exists()) {
                storeFile = file(keystoreProperties["storeFile"] as String)
                storePassword = keystoreProperties["storePassword"] as String
                keyAlias = keystoreProperties["keyAlias"] as String
                keyPassword = keystoreProperties["keyPassword"] as String
            }
        }
    }
    buildTypes {
        getByName("release") {
            signingConfig = signingConfigs.getByName("release")
        }
    }
}
```

`gen/android` is committed (minus `keystore.properties`, which is gitignored).

### 3. Generate the upload keystore

```sh
keytool -genkey -v -keystore ~/syllepsis-upload.jks \
  -keyalg RSA -keysize 2048 -validity 10000 -alias upload
```

Keep a safe local copy. base64-encode it into the `ANDROID_KEYSTORE_BASE64` secret and set
`ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD`. In Play Console,
create the app, upload the first AAB manually, and enroll in Play App Signing.

## Manual edits to gen/android

`cargo tauri android init` regenerates `gen/android` from `tauri.conf.json` and the Tauri
templates, so a re-init silently drops every hand edit below. After any re-init, reapply them
and run `cargo test --test android_manifest_backup`, which guards the manifest entries.

1. **`AndroidManifest.xml` — `allowBackup="false"`** on `<application>`. Keeps legacy full backup
   off; the search API token is plaintext app data.
2. **`AndroidManifest.xml` — `dataExtractionRules`** attribute pointing at
   `@xml/data_extraction_rules`. On API 31+ device-to-device transfer ignores `allowBackup`, so
   this is the real guard.
3. **`res/xml/data_extraction_rules.xml`** (new file). Excludes `root`, `file`, `database`,
   `sharedpref`, `external` for cloud-backup, and the same plus `device_*` domains for
   device-transfer. `no-backup/` is excluded implicitly.
4. **`AndroidManifest.xml` — leanback removed.** The `android.software.leanback` feature and the
   `LEANBACK_LAUNCHER` launcher category are deleted. Syllepsis is phone/tablet only.
5. **`AndroidManifest.xml` — FileProvider narrowed.** Wry's generated `RustWebChromeClient`
   uses `${applicationId}.fileprovider` for camera captures from `<input type=file>`, so the
   provider stays. `res/xml/file_paths.xml` now exposes only `external-files-path Pictures/` (where
   `createImageFile` writes) instead of the template's `external-path "."` (all shared storage)
   and `cache-path "."`.
6. **`app/build.gradle.kts` — `minSdk = 31`.** Generated from `bundle.android.minSdkVersion` in
   `tauri.conf.json`; change the config and re-init rather than editing the Gradle file.
7. **`app/build.gradle.kts` — release signing guard.** A `gradle.taskGraph.whenReady` check fails
   `assemble*Release` / `bundle*Release` when `keystore.properties` is missing. Debug is unaffected.
8. **`app/build.gradle.kts` — release `ndk { debugSymbolLevel = "SYMBOL_TABLE" }`** keeps native
   symbols so Play can symbolicate Rust crashes.
9. **`app/build.gradle.kts` — release `isShrinkResources = true`** (requires the `isMinifyEnabled`
   already set). Resources referenced only by name at runtime would be dropped; check a release
   build on a device after changing these.
10. **`app/build.gradle.kts` — pinned verifier.** `rustls:rustls-platform-verifier` is pinned to
    `0.1.1` instead of `latest.release`. It must match the `rustls-platform-verifier-android`
    version in `Cargo.lock`.
11. **`app/build.gradle.kts` — `clearStaleBundledPluginAssets`.** Deletes
    `src/main/assets/plugins` before each `rustBuild*` task. The Tauri CLI copies bundled
    resources there and never removes plugins that were deleted from `plugins/dist`.
12. **`res/mipmap-anydpi-v26/ic_launcher.xml` — `<monochrome>` layer** pointing at
    `@mipmap/ic_launcher_monochrome` (bee silhouette, see item 15) for Android 13+ themed icons.
13. **`res/mipmap-hdpi/ic_launcher.png` and `ic_launcher_round.png` — 72 px.** `cargo tauri icon`
    emits 49 px for hdpi, which is below the 72 px density bucket. Regenerate with
    `sips -z 72 72 crates/syllepsis-tauri/icons/icon.png`.
14. **`res/drawable-v24/ic_launcher_foreground.xml` — deleted.** It is the Android Studio template
    robot vector, unused now that the adaptive icon references the mipmap PNG.
15. **`res/mipmap-*/ic_launcher_foreground.png` — art shrunk to 78% of the canvas** with the
    badge's outer rings painted cream, and **`res/values/ic_launcher_background.xml` — `#FFFAF1`**
    (the badge cream). At full size the launcher mask clipped the wing tips. The same script writes
    `res/mipmap-*/ic_launcher_monochrome.png`, the bee keyed out of the cream. Regenerate with
    `python3 scripts/android-launcher-icon.py` (needs Pillow + numpy).

16. **`AndroidManifest.xml` — `enableOnBackInvokedCallback="true"`** on `<application>`. Android 13
    reads this setting at the application level so edge Back reaches the note's save flow.
    Run `cargo test --test android_manifest_navigation` after regenerating the manifest.
17. **`MainActivity.kt` — lifecycle and memory hooks.** `onStart`/`onStop` call
    `nativeSetAppVisible` (constrained phones pause embedding and unload the model while hidden),
    `onTrimMemory` calls `nativeReleaseModelMemory` at `RUNNING_LOW`/`RUNNING_CRITICAL` and
    `nativeReleaseMemoryCaches` from `BACKGROUND` up (`src/android_memory_trim.rs`).

`cargo tauri icon` also rewrites the desktop and iOS icons under `icons/`. Those are not part of
this list; revert them with `git checkout -- crates/syllepsis-tauri/icons` after regenerating.

## Android Back (2026-12-13)

Tauri's `AppPlugin` sends system Back to JS only while a `back-button` listener is registered. With
none, the WebView goes back if it can, or the activity runs its default Back (the app leaves).
`frontend/src/lib/backLayers.ts` keeps **one** listener and registers it only while something can
take the press. Each press goes to exactly one layer:

1. **Overlays** (newest first): shared `Dialog` (Back runs its Cancel path, like Escape; a busy,
   non-dismissible dialog holds the press and stays open), `OverflowMenu` and editor toolbar menus,
   the category combobox popup, the World pin card, the phone drawer, and Notebox selection mode
   (clears the selection).
2. **The open note** (`editor/useNoteBackNavigation.ts`): saves, then follows the reading trail.
3. **View history** (`lib/viewHistory.ts`): a per-session list of plain views (at most
   `VIEW_HISTORY_MAX_ENTRIES`). Back restores the previous view with its query, scope and scroll.
   Opening a note is not recorded; the reading trail owns it. Entries for deleted categories are
   skipped.

With none of these, the listener is unregistered, so Back at the root sends the app to the
background. Components use `useBackLayer(active, onBack)`. The e2e harness mocks the channel:
`triggerAndroidBack()` fires it, or records "app exited" when nothing is registered
(`frontend/e2e-mock/scenarios/androidBack.mjs`).

Known gap: registration is async, so a press in the instant after the last layer closes reaches a
listener that finds no layer and does nothing. The next press leaves.

**Gesture navigation (verified on the A03s 2026-12-13, "Swipe from sides and bottom").** The edge
swipe takes the same native path as the Back key. androidx's dispatcher registers an
`OnBackInvokedCallback` (logcat: `CoreBackPreview ... TYPE_CALLBACK`, then `WindowOnBackDispatcher:
onBackInvoked`), and AppPlugin's callback runs once per swipe. One difference: the WebView first
gets the swipe's touch (`pointerdown` and a few `pointermove`s), then `pointercancel` when the
system claims it. Popovers must therefore not dismiss on a touch `pointerdown`, or one swipe closes
the popover and Back then closes the layer beneath. They use `lib/outsidePress.ts`, which dismisses
a touch only on `pointerup`. A Dialog backdrop and the drawer backdrop dismiss on `click`, which a
cancelled touch never fires. The `edge-swipe-over-menu` step in `androidBack.mjs` replays the touch.

To test a phone in gesture mode over adb:
`adb shell cmd overlay enable-exclusive --category com.android.internal.systemui.navbar.gestural`
(`navigation_mode` becomes 2). Swipe with `adb shell input swipe 715 1000 300 1000 150` (right edge)
or `input swipe 3 1000 420 1000 150` (left edge). Restore 3-button mode with
`...navbar.threebutton`. Samsung's "Swipe from bottom" is `...samsung.internal.systemui.navbar.sec_gestural`.

## Native Google Drive authorization (WU0 spike, 2026-12-09)

Verified on the Galaxy A03s (Android 13, Play Services) with a debug-SHA-1 Android OAuth client
in the same Cloud project as the desktop client. Plugin: `crates/tauri-plugin-syllepsis-android`.

- **Consent:** `AuthorizationClient.authorize(drive.file)` from a Tauri Kotlin plugin works.
  Silent (`interactive: false`) rejects with `ConsentRequired` and shows no UI. Interactive
  launches the consent `PendingIntent` through Tauri's own `Plugin.startIntentSenderForResult`;
  no `MainActivity` change is needed. The Google account must be a test user while the consent
  screen is in Testing, or consent comes back as a cancel.
- **Token:** scope is exactly `drive.file`, the audience is the Android client, and the lifetime is about 1 h.
  It works unchanged as OpenDAL gdrive's `access_token` (write, read, list under `/Syllepsis`).
- **Cross-client grant:** a file created with the Android token is visible to a desktop-client
  token for the same account. `drive.file` grants are per Cloud project, not per client, so
  books sync between desktop and Android.
- **Revoke:** `RevokeAccessRequest` needs an `Account`, which `AuthorizationResult` doesn't supply
  without extra identity scopes. Revoke is therefore a POST to `https://oauth2.googleapis.com/revoke` with
  the current access token (the same code path as desktop), followed by `clearToken`. Play
  Services caches the access token and keeps returning the dead one after a server-side revoke
  until `clearToken` runs. After that, a silent authorize correctly returns `ConsentRequired`.
- **Access removed elsewhere:** if the user removes access in their Google account, Play Services
  keeps returning the dead token. OpenDAL's gdrive backend reports the 401 as a generic
  `Unexpected` error, so the app doesn't parse errors. After any failed sync pass, cloud listing,
  cloud open or cloud delete, it posts the cached token to `https://oauth2.googleapis.com/tokeninfo`
  (`native_google_drive_token_recovery.rs`). A 400 means Google rejects the token: the app calls
  `clearToken`, drops its own cached copy, and runs one silent authorize. A new token is used by
  the next pass. `ConsentRequired` marks the provider as needing reconnect, which shows the
  reconnect notice. If the check can't reach Google, nothing changes.
- **Command names:** `run_mobile_plugin` dispatches on the exact Kotlin method name, with no case
  mapping (`PluginHandle.kt` looks up `commands[invoke.command]`). Rust must call `"clearToken"`,
  not `"clear_token"`; a mismatch fails at runtime with "No command ... found".
- **Clients needed:** one Android OAuth client per signing key (debug, upload, Play App Signing),
  package `com.syllepsis.app`. The debug-key client exists.

## Secret vault (Keystore-backed)

Sync tokens, cloud-LLM API keys and remembered PIN keys live in one JSON vault document (the
same `SecretsVault` the desktop keychain item holds). On Android `SecureVaultPlugin.kt` stores it:

- **Key:** AES-256-GCM in `AndroidKeyStore` (alias `syllepsis.secrets.vault.v1`), non-exportable,
  no user-authentication requirement, because background sync reads tokens with no user present.
- **File:** `noBackupFilesDir/secrets-vault.bin` = version byte + 12-byte IV + ciphertext/tag.
  It is never backed up or device-transferred; it would be undecryptable without the key anyway.
  Writes go to a temp file, fsync, then an atomic rename, so a crash leaves the old or new vault.
- **Unreadable vault** (key missing while the file exists, key invalidated, tag mismatch, unknown
  format): Kotlin rejects with `VaultUnreadable`; Rust logs a warning, starts from an empty vault,
  and the next save replaces the file. Providers whose tokens vanished then need reconnecting.
  Other failures (Keystore or IO errors) surface as errors and never overwrite the file.
- **Threading:** plugin calls block until Kotlin finishes on the main thread. App setup installs
  the backend (`src/android_secure_vault_backend.rs`) and warms the vault cache on a background
  thread, so sync commands don't wait on the Keystore and setup doesn't deadlock.

## Verify

```sh
cd crates/syllepsis-tauri
cargo tauri android build --apk --aab --target aarch64 --config tauri.android.conf.json
```

The release build needs `gen/android/keystore.properties` (see step 2). For an unsigned local
smoke test, add `--debug`. Check Play's 16 KB page requirement on the output (CI runs the same):
`scripts/check-android-16kb-alignment.sh crates/syllepsis-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`
(from the repo root; it finds the NDK and build-tools under `ANDROID_HOME`).

Install the APK on a device and confirm the app launches and (with a connected account) syncs.

## Local embedder on small phones

Arm64 phones run EmbeddingGemma 2 (int8) for semantic search and related notes. The local LLM
stays desktop-only.

**Tiers** (`DeviceMemoryTier`, from total RAM against the manifest): below `min_ram_mb`
(2560 MB) the model is unavailable; below `full_tier_min_ram_mb` (5120 MB) the device is
*constrained*; above that it runs as on desktop. A constrained phone
(`local_ai/runtime_profile.rs`):

- embeds text only: the 195 MB vision encoder is never downloaded;
- embeds notes only while charging, and Settings shows that toggle locked;
- pauses note jobs and unloads the model while the app is hidden. It unloads as soon as the
  note queue drains, but keeps the model for up to 60 s after a search (bounded by the policy's
  idle unload, 30 s by default), since searches come in bursts;
- loads only with at least 1000 MB free: below that, note jobs wait 2 minutes and searches use
  text matching;
- runs ORT with 4 intra-op threads, CPU arena off, memory pattern off;
- runs a full-note pass of up to 2048 tokens, which covers the default book budget.

Searches run on battery. While a cold model loads, the search view shows text-only matches
after 400 ms.

**Download** (`model_provisioning_runner.rs`): automatic only on unmetered network while
charging, and only with room for the files plus 512 MB. It pauses between 256 KiB chunks when any
of these stops holding, and resumes from the `.part` file. "Download model" in Stats skips the
charger wait. "Remove model" deletes the files and turns automatic download off.

**Vectors from other devices.** Drive sync carries `_embeddings/` (per-book
`sync.share_embeddings_via_cloud`, default on), so a phone uses the vectors a laptop made. A
phone writes partial sidecars: parts it does not produce, such as images, stay as another
device's fresh copy, and coverage counts those notes as "awaiting another device".

**Measurements** (`embedding-memory-probe.sh`, 2026-12-11, text-only model installed, worst
case a 2048-token full note).

Galaxy A03s (SM-A037F, 3.8 GB RAM, 8× Cortex-A53, Android 13; about 1.8 GB free before the
probe, app baseline RSS 379 MB). Load takes about 12.4 s with every tuning:

| ORT tuning | query | 8×220-word passages | 2048-token full note | 2048 time |
|---|---|---|---|---|
| defaults (auto threads, arena, mem pattern) | 1.4 s | 29 s | 1094 MB | 60 s |
| 4 threads, arena on | 1.4 s | 31 s | 1160 MB | 63 s |
| **4 threads, arena off, mem pattern off** | 1.7 s | 33 s | 1081 MB | 66 s |
| 2 threads, arena off, mem pattern off | 2.6 s | 57 s | 1102 MB | 108 s |

Only the first run starts from a clean heap: later runs start from 800 to 1000 MB because the
allocator keeps freed pages after five loads in a row, so their peaks compare poorly. The first
run peaked about 715 MB above baseline, inside the 1000 MB free-memory floor. Threads decide
speed: 2 threads take 1.7× as long as 4. In the app, memory returns after each unload (four
search cycles settled at 250 to 575 MB PSS, with no growth).

4 GB arm64 emulator (app baseline RSS 300 to 385 MB):

| ORT tuning | load peak | 8×220-word passages | 2048-token full note | 2048 time |
|---|---|---|---|---|
| defaults (auto threads, arena, mem pattern) | 828 MB | 1246 MB | 1454 MB | 6.4 s |
| 4 threads, arena on | 735 MB | 1148 MB | 1321 MB | 3.7 s |
| **4 threads, arena off, mem pattern off** | 831 MB | 1155 MB | **1218 MB** | 3.9 s |
| 2 threads, arena off, mem pattern off | 830 MB | 1162 MB | 1387 MB | 6.5 s |

**In the app on the A03s** (debug build, 6-note synthetic book):

- The text-only model (330 MB) downloaded by itself on Wi-Fi with USB power, in under a minute.
- Six notes embedded in about 4 minutes: the long note (about 8,000 tokens) alone took 3.7 min.
- A cold search takes about 14 s (load plus query); follow-up searches within the window take
  1.3 to 1.9 s; text-only matches take about 60 ms.
- On battery, an edited note waits with "Waiting for a charger" while search still works; back on
  power it re-embeds within about 30 s.
- Home unloads the model at once, even inside the post-search window, and holds note jobs; back
  in the foreground the held job finishes within about 15 s.
- `RUNNING_CRITICAL` unloads the model. `BACKGROUND`, sent while hidden, also releases the search
  and graph caches, and the next search rebuilds them in 150 ms. Android 13 refuses a background
  trim level for a foreground app.
- `logcat -b crash` stayed empty.

`cdp-raw-eval.mjs` evaluates over raw CDP where Playwright's `connectOverCDP` fails (API 35
emulator images).

## Device test on a low-resource phone

Last run 2026-12-07 on a Galaxy A03s (SM-A037F, Android 13, 3.8 GB RAM, 384×853 CSS px,
WebView 157). Results and open items are in TODO.md under "Test on a lower resource phone".

**Content.** Only use synthetic books, never real notes. Monkey runs go on a throwaway copy.
Push a book into app storage with `run-as` (debug builds only):

```sh
adb push book.tgz /data/local/tmp/ && adb shell "run-as com.syllepsis.app sh -c \
  'mkdir -p files/books && tar -xzf /data/local/tmp/book.tgz -C files/books'"
```

Build the tarball with `COPYFILE_DISABLE=1 tar -czf …`, or macOS adds `._*` AppleDouble files.

**Builds.** Debug (`--debug`) is about 512 MB because of symbols and exposes WebView DevTools.
Release is about 63 MB and has no DevTools. Sign a local release APK with the debug keystore:
`zipalign -f 4 in.apk out.apk && apksigner sign --ks ~/.android/debug.keystore --ks-pass pass:android out.apk`.

**Harness** (`scripts/android-device-test`, run `npm install` there first):

- `node cdp.mjs setup` forwards the DevTools socket for the running app (debug builds only).
- `node cdp.mjs nav "Search"` clicks a sidebar item; `shot`, `eval` and `click` are listed in the
  file's header.
- `node cdp.mjs overflow` lists buttons cut off at the screen edge or under the status bar.
- `node cdp.mjs switch [A|B|C|all] [reps] [--json]` measures note-switch latency (Next in read mode,
  Notebox open/back, edit-then-Next). Scenario C leaves the typed text `cdp` in each note it visits.
  `--dom` times to the content appearing in the DOM rather than the frontend's paint marks, for
  builds that predate the marks. Open a note from Book View for A and C: Notebox notes are unsorted,
  so Next is disabled.
- `./sweep.sh <prefix>` visits every view and records screenshots, JS heap and overflow, then
  total PSS.
- `python3 ua.py tap|wait "<text>"` drives release builds through UI Automator. `wait` doubles
  as a stopwatch for open times.

**Checks worth repeating:**

- Cold start: `am force-stop` then `am start -W`.
- Memory: `dumpsys meminfo com.syllepsis.app`.
- Background save: type, press Home, `am kill`, reopen.
- Memory pressure: `am send-trim-memory com.syllepsis.app RUNNING_CRITICAL`.
- Rotation.
- Monkey: `monkey -p com.syllepsis.app --throttle 200 --pct-syskeys 0 -v 5000`.
- Afterwards, `logcat -b crash` should be empty.

**Android gotchas found on device:**

- `window.confirm` and `window.prompt` return at once while the native dialog shows. Use
  `requestConfirmation` and `requestTextInput`; ESLint bans the browser versions.
- The dialog plugin has no folder picker on mobile. Books live in app storage
  (`platform_books_folder`). File picks return `content://` URIs, not paths.
- inotify reports reads as `Access` events. The watcher ignores them; before that, the app's
  own reads caused a reload about once a second.
- The WebView reports safe-area insets even without `viewport-fit=cover`. `#root` pads by them.
- System Back (keyevent 4) can background the app outside the note editor. Use `am force-stop`
  for cold starts since `run-as kill` cannot signal the app.
