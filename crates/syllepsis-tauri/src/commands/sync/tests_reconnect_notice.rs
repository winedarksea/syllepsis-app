use super::*;

#[test]
fn failed_pass_with_a_recorded_lost_grant_produces_a_reconnect_notice() {
    let state = AppState::new();
    record_cloud_sync_provider_needs_reconnect(&state, "google_drive");
    let notice = reconnect_needed_notice_after_failed_pass(&state, "google_drive")
        .expect("a recorded lost grant should produce a notice");
    assert_eq!(notice.provider, "google_drive");
    assert_eq!(
        notice.display_name,
        descriptor_for("google_drive").unwrap().display_name
    );
}

#[test]
fn failed_pass_for_a_provider_whose_grant_is_intact_produces_no_notice() {
    let state = AppState::new();
    record_cloud_sync_provider_needs_reconnect(&state, "some_other_provider");
    assert_eq!(
        reconnect_needed_notice_after_failed_pass(&state, "google_drive"),
        None
    );
}

#[test]
fn reconnecting_clears_the_reconnect_notice() {
    let state = AppState::new();
    record_cloud_sync_provider_needs_reconnect(&state, "google_drive");
    clear_recorded_cloud_sync_provider_needs_reconnect(&state, "google_drive");
    assert_eq!(
        reconnect_needed_notice_after_failed_pass(&state, "google_drive"),
        None
    );
}
