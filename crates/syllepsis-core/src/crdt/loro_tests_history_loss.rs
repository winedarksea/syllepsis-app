//! A device that loses its Loro sidecar reseeds from the markdown body while peers still hold the
//! lost history. The reseed must not reuse the device's old (peer, counter) op ids for different
//! text, or peers silently skip the new ops and the replicas diverge for good.

use super::loro_backend::LoroBackend;
use super::{ActorId, CrdtBackend, NoteCrdt};

fn exchange_snapshots(left: &mut dyn NoteCrdt, right: &mut dyn NoteCrdt) {
    let left_snapshot = left.snapshot().unwrap();
    let right_snapshot = right.snapshot().unwrap();
    left.merge(&right_snapshot).unwrap();
    right.merge(&left_snapshot).unwrap();
}

/// A's replica is dropped and reseeded from its current text; both sides then edit and merge.
/// Returns A's reseeded replica.
fn lose_a_replica_then_edit_on_both(
    replica_a: Box<dyn NoteCrdt>,
    replica_b: &mut dyn NoteCrdt,
    device_a: &ActorId,
    round: &str,
) -> Box<dyn NoteCrdt> {
    let body_on_disk = replica_a.text();
    drop(replica_a);
    let mut replica_a = LoroBackend.new_document(device_a, &body_on_disk);
    let a_edit = format!("A-after-loss-{round}");
    let b_edit = format!("B-concurrent-{round}");
    replica_a.set_text(&format!("{body_on_disk} {a_edit}"));
    replica_b.set_text(&format!("{b_edit} {}", replica_b.text()));

    exchange_snapshots(replica_a.as_mut(), replica_b);
    assert_eq!(replica_a.text(), replica_b.text(), "replicas diverged");
    assert!(
        replica_b.text().contains(&a_edit),
        "B dropped A's edit: {:?}",
        replica_b.text()
    );
    assert!(
        replica_a.text().contains(&b_edit),
        "A dropped B's edit: {:?}",
        replica_a.text()
    );

    let merged = replica_a.text();
    replica_a.set_text(&format!("{merged} A-later-{round}"));
    replica_b.set_text(&format!("B-later-{round} {merged}"));
    exchange_snapshots(replica_a.as_mut(), replica_b);
    assert_eq!(replica_a.text(), replica_b.text(), "later edits diverged");
    assert!(replica_b.text().contains(&format!("A-later-{round}")));
    replica_a
}

/// A and B share a history in which A has written more ops than its seed, so a reseed under a
/// reused peer id would hand different text to op ids B already holds.
fn shared_history_with_a_edits() -> (ActorId, Box<dyn NoteCrdt>, Box<dyn NoteCrdt>) {
    let device_a = ActorId::new("device-a");
    let mut replica_a = LoroBackend.new_document(&device_a, "base.");
    let mut replica_b = LoroBackend
        .load_document(&ActorId::new("device-b"), &replica_a.snapshot().unwrap())
        .unwrap();
    replica_a.set_text("A-before-loss prepended, so reseeded op ids land on other chars: base");
    exchange_snapshots(replica_a.as_mut(), replica_b.as_mut());
    (device_a, replica_a, replica_b)
}

#[test]
fn replicas_converge_after_a_device_loses_and_reseeds_its_history() {
    let (device_a, replica_a, mut replica_b) = shared_history_with_a_edits();
    lose_a_replica_then_edit_on_both(replica_a, replica_b.as_mut(), &device_a, "first");
}

#[test]
fn replicas_converge_after_a_device_loses_its_history_twice() {
    let (device_a, replica_a, mut replica_b) = shared_history_with_a_edits();
    let replica_a =
        lose_a_replica_then_edit_on_both(replica_a, replica_b.as_mut(), &device_a, "first");
    lose_a_replica_then_edit_on_both(replica_a, replica_b.as_mut(), &device_a, "second");
}
