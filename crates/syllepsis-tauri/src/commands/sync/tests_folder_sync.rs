use super::*;

#[test]
fn provider_descriptors_mark_cloud_providers_this_shell_wires_as_implemented() {
    let descriptors = descriptors_marking_shell_wired_cloud_providers(app::provider_descriptors());
    let implemented = |id: &str| {
        descriptors
            .iter()
            .find(|descriptor| descriptor.id == id)
            .unwrap_or_else(|| panic!("{id} is advertised"))
            .implemented
    };

    assert!(implemented(syllepsis_core::sync::LOCAL_FOLDER_ID));
    assert!(implemented(syllepsis_core::sync::GOOGLE_DRIVE_ID));
    // No GitHub sync provider exists in this shell (git snapshots are a separate feature).
    assert!(!implemented(syllepsis_core::sync::GITHUB_ID));
}
