use super::*;

fn pairwise_distances(count: usize) -> Vec<Vec<f32>> {
    (0..count)
        .map(|row| {
            (0..count)
                .map(|column| if row == column { 0.0 } else { 0.25 })
                .collect()
        })
        .collect()
}

#[test]
fn exact_knn_handles_zero_and_one_note_without_neighbors() {
    let (neighbors, distances) = exact_knn(&pairwise_distances(0), 8);
    assert!(neighbors.is_empty());
    assert!(distances.is_empty());

    let (neighbors, distances) = exact_knn(&pairwise_distances(1), 8);
    assert_eq!(neighbors, vec![Vec::<usize>::new()]);
    assert_eq!(distances, vec![Vec::<f32>::new()]);
}

#[test]
fn exact_knn_caps_two_notes_at_their_single_other_note() {
    // Regression: clamp(2, count - 1) panicked (min > max) for exactly two notes, which
    // Communities hits through louvain_labels.
    let (neighbors, distances) = exact_knn(&pairwise_distances(2), 8);
    assert_eq!(neighbors, vec![vec![1], vec![0]]);
    assert_eq!(distances, vec![vec![0.25], vec![0.25]]);
}

#[test]
fn exact_knn_caps_three_notes_at_two_neighbors_each() {
    let (neighbors, _) = exact_knn(&pairwise_distances(3), 8);
    assert_eq!(neighbors.len(), 3);
    assert!(neighbors.iter().all(|row| row.len() == 2));
}

#[test]
fn louvain_labels_accepts_exactly_two_notes() {
    let labels = louvain_labels(&pairwise_distances(2), 8, 1.0);
    assert_eq!(labels.len(), 2);
}
