// Commands the Kotlin plugins expose. The Rust side calls them via `run_mobile_plugin`, which
// bypasses the webview ACL; the list exists so tauri-plugin generates permission files and wires
// the Android library into gen/android.
const COMMANDS: &[&str] = &["authorize", "clear_token"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .build();
}
