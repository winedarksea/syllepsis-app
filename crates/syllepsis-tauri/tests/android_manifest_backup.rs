//! Guards the Android manifest against copying app data off the device. The search API token is
//! stored in plaintext in `search-api.json` under the app data dir, and notes are local-first, so
//! neither may reach Google's cloud backup or a phone-to-phone transfer. `allowBackup="false"`
//! covers only legacy full backup: on Android 12+ (API 31+) device-to-device transfer ignores it
//! and reads `dataExtractionRules` instead, so both guards must hold.

const ANDROID_MANIFEST: &str = include_str!("../gen/android/app/src/main/AndroidManifest.xml");
const DATA_EXTRACTION_RULES: &str =
    include_str!("../gen/android/app/src/main/res/xml/data_extraction_rules.xml");

/// Domains that hold app data in both cloud-backup and device-transfer.
const APP_DATA_DOMAINS: [&str; 5] = ["root", "file", "database", "sharedpref", "external"];
/// Device-protected storage. Only device-transfer can move it, so only that section names it.
const DEVICE_PROTECTED_DOMAINS: [&str; 4] = [
    "device_root",
    "device_file",
    "device_database",
    "device_sharedpref",
];
/// Leanback (Android TV) markers. The app is phone/tablet only.
const LEANBACK_MARKERS: [&str; 2] = ["android.software.leanback", "LEANBACK_LAUNCHER"];

fn application_start_tag(manifest: &str) -> &str {
    let start = manifest
        .find("<application")
        .expect("manifest has an <application> element");
    let end = manifest[start..]
        .find('>')
        .expect("<application> start tag is closed");
    &manifest[start..start + end]
}

/// Returns the text between `<element>` and `</element>`, panicking if the section is missing.
fn section_body<'a>(rules: &'a str, element: &str) -> &'a str {
    let open = format!("<{element}>");
    let close = format!("</{element}>");
    let start = rules
        .find(&open)
        .unwrap_or_else(|| panic!("data extraction rules have a <{element}> section"));
    let body_start = start + open.len();
    let body_end = rules[body_start..]
        .find(&close)
        .unwrap_or_else(|| panic!("<{element}> section is closed"));
    &rules[body_start..body_start + body_end]
}

fn assert_excludes_every_domain(section: &str, section_name: &str, domains: &[&str]) {
    for domain in domains {
        let exclusion = format!(r#"<exclude domain="{domain}" path=".""#);
        assert!(
            section.contains(&exclusion),
            "<{section_name}> must exclude the `{domain}` domain: missing `{exclusion}`"
        );
    }
}

#[test]
fn android_manifest_disables_auto_backup_of_app_data() {
    let tag = application_start_tag(ANDROID_MANIFEST);
    assert!(
        tag.contains(r#"android:allowBackup="false""#),
        "application tag must set android:allowBackup=\"false\" so the search API token is not backed up: {tag}"
    );
}

#[test]
fn android_manifest_points_at_data_extraction_rules() {
    let tag = application_start_tag(ANDROID_MANIFEST);
    assert!(
        tag.contains(r#"android:dataExtractionRules="@xml/data_extraction_rules""#),
        "application tag must set android:dataExtractionRules so API 31+ device transfer is governed: {tag}"
    );
}

#[test]
fn cloud_backup_rules_exclude_every_app_data_domain() {
    let section = section_body(DATA_EXTRACTION_RULES, "cloud-backup");
    assert_excludes_every_domain(section, "cloud-backup", &APP_DATA_DOMAINS);
}

#[test]
fn device_transfer_rules_exclude_every_app_data_domain() {
    let section = section_body(DATA_EXTRACTION_RULES, "device-transfer");
    assert_excludes_every_domain(section, "device-transfer", &APP_DATA_DOMAINS);
    assert_excludes_every_domain(section, "device-transfer", &DEVICE_PROTECTED_DOMAINS);
}

#[test]
fn android_manifest_has_no_leanback_launcher() {
    for marker in LEANBACK_MARKERS {
        assert!(
            !ANDROID_MANIFEST.contains(marker),
            "manifest must not declare Android TV support (found `{marker}`)"
        );
    }
}
