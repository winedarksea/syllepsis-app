//! Guards the Android manifest against Auto Backup. The search API token is stored in plaintext
//! in `search-api.json` under the app data dir, so Android must not copy app data to Google's
//! cloud backup or device-to-device transfer. Android 12+ (targetSdk 31+) reads
//! `allowBackup="false"` as disabling both, so this one attribute is the whole guard.

const ANDROID_MANIFEST: &str = include_str!("../gen/android/app/src/main/AndroidManifest.xml");

fn application_start_tag(manifest: &str) -> &str {
    let start = manifest
        .find("<application")
        .expect("manifest has an <application> element");
    let end = manifest[start..]
        .find('>')
        .expect("<application> start tag is closed");
    &manifest[start..start + end]
}

#[test]
fn android_manifest_disables_auto_backup_of_app_data() {
    let tag = application_start_tag(ANDROID_MANIFEST);
    assert!(
        tag.contains(r#"android:allowBackup="false""#),
        "application tag must set android:allowBackup=\"false\" so the search API token is not backed up: {tag}"
    );
}
