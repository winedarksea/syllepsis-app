//! Pack import commands read only pack files the user picked in a dialog.

use tempfile::tempdir;

use super::*;

#[test]
fn import_refuses_an_unpicked_pack_path_and_reads_a_picked_one() {
    let dir = tempdir().unwrap();
    let source = syllepsis_core::storage::Book::create(dir.path().join("src"), "Src").unwrap();
    let spec = ExportSpec {
        id: "garden-pack".into(),
        name: "Garden".into(),
        version: "1".into(),
        export_all: true,
        ..Default::default()
    };
    let pack_path = dir.path().join("garden.synpack.json");
    app::export_pack(&source, &spec, &pack_path).unwrap();
    let allowlist = PickedFileAllowlist::default();

    let error = read_picked_pack(&allowlist, pack_path.to_str().unwrap()).unwrap_err();
    assert!(error.contains("not chosen in a file dialog"), "{error}");

    allowlist.record_picked_path(&pack_path);
    let pack = read_picked_pack(&allowlist, pack_path.to_str().unwrap()).unwrap();
    assert_eq!(pack.manifest.id, "garden-pack");
}
