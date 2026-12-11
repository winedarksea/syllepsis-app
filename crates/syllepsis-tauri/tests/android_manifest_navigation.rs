const ANDROID_MANIFEST: &str = include_str!("../gen/android/app/src/main/AndroidManifest.xml");

#[test]
fn android_back_gestures_are_enabled_at_the_application_level() {
    let (application_tag, _) = ANDROID_MANIFEST
        .split_once("<application")
        .and_then(|(_, application)| application.split_once('>'))
        .expect("manifest must have an application start tag");

    assert!(
        application_tag.contains(r#"android:enableOnBackInvokedCallback="true""#),
        "Android 13 reads the Back gesture opt-in from the application tag"
    );
}
