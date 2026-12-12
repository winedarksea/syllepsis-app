// Commands the Kotlin plugins expose. The Rust side calls them via `run_mobile_plugin`, which
// bypasses the webview ACL; the list exists so tauri-plugin generates permission files and wires
// the Android library into gen/android.
const COMMANDS: &[&str] = &[
    "authorize",
    "clear_token",
    "read_vault",
    "write_vault",
    "get_device_conditions",
    "get_display_name",
];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .build();
}
