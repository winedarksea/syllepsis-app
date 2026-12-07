# Android build setup

Android is its own phase: the CI workflow (`.github/workflows/android.yml`) and the config
overlay (`crates/syllepsis-tauri/tauri.android.conf.json`) are in place, and the local
one-time setup below (source cfg-gating, `cargo tauri android init`, Gradle signing) is
**done and committed** — kept here as the record of how it was produced. What remains before
a release build ships is external: the `ANDROID_*` GitHub secrets and the Play Console app.

## What's already wired

- **`tauri.android.conf.json`** — overrides `beforeBuildCommand` to skip model prep and ensure
  an empty `bundled-models` dir exists, so the APK stays small. No model reaches the phone at
  runtime either: `model_bootstrap.rs` (bundled install + Hugging Face download fallback) is
  desktop-only, and without `onnx` there is nothing to run a model. Local AI on Android is a
  later phase (likely ML Kit GenAI for the LLM, possibly a bundled embedder); the RAM gate in
  `syllepsis-core/src/onnx/device_memory.rs` is already compiled for Android and reported to the UI.
- **`Cargo.toml` target split** — on `target_os = "android"`, `syllepsis-core` is pulled with
  only the `loro` feature (no `extism`/wasmtime, no `onnx`/ort), and `keyring` (no Android
  backend) is desktop-only.
- **`android.yml`** — JDK 17 + Android SDK + NDK 27, builds `--apk --aab`, signs from a
  gitignored `keystore.properties`, uploads to the tag's draft release. iOS stub commented out.

## One-time local setup (done)

### 1. cfg-gate the Android-excluded features in source ✅

Because Android drops `extism`, `onnx`, and `keyring`, every `syllepsis-tauri` code path that
uses them is gated for `target_os = "android"`:

- **`src/secrets.rs`** — `KeyringVaultStore` keeps its name but is backed by an in-process
  static on Android (credentials are session-only until a real Android backend lands).
- **`src/commands/plugins.rs`** — `PluginRuntime.host` exists only off-Android; all callers go
  through `set_book_root`/`render_code_block` helpers so the gating lives in one file, and the
  two WASM-executing commands return "not supported" errors on Android.
- **`src/commands/llm/mod.rs`** — `download_builtin_model` runs the RAM gate, then refuses
  (no local-model runtime on Android); and **`src/lib.rs`** — `model_bootstrap` is desktop-only.
  Core needs no gating of its own here: the `onnx` feature is simply off, so local selection
  fails (the RAM gate first, then "compiled without ONNX") and `local_model_availability`
  reports `onnx_compiled: false`.

To iterate on the Android target when touching these paths:

```sh
rustup target add aarch64-linux-android wasm32-wasip1
cd crates/syllepsis-tauri
cargo check --target aarch64-linux-android --config tauri.android.conf.json
```

> The **open risk** is `ort`/onnxruntime linking on Android. If it can't be made to link, the
> fallback is desktop-only semantic search on Android initially — which the feature split above
> already assumes (no `onnx` on Android).

### 2. Initialize and commit the Android project ✅

```sh
export ANDROID_HOME="$HOME/Library/Android/sdk"
export NDK_HOME="$ANDROID_HOME/ndk/27.0.12077973"
cd crates/syllepsis-tauri
cargo tauri android init
```

`gen/android/app/build.gradle.kts` reads signing config from a gitignored
`keystore.properties` (the CI workflow writes this file from secrets); release builds without
that file are simply unsigned, so local builds keep working:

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

## Verify

```sh
cd crates/syllepsis-tauri
cargo tauri android build --apk --aab --target aarch64 --config tauri.android.conf.json
```

Install the APK on a device and confirm the app launches and (with a connected account) syncs.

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
- Avoid BACK (keyevent 4) in scripts: it backgrounds the app. `run-as kill` cannot signal the app,
  so use `am force-stop`.
