//! [`parallel_map`]: split independent per-item work across cores with `std::thread::scope`.
//! Used by the overlap scan (CPU-bound per-note work over read-only data) and the note store's
//! whole-book scans (per-file read + YAML parse, which dominates on slow phones). Lives at the
//! crate root so storage need not depend on search. No lock may be held across a call.
//!
//! Thread creation can fail (process thread limit, low memory on a constrained phone). A worker
//! that cannot be spawned has its share computed on the calling thread instead, so the result is
//! identical and book open never fails or panics just because threads are scarce.

use std::thread::ScopedJoinHandle;

/// Workers [`parallel_map`] uses: the cores the OS reports as available, or 1 if unknown.
pub fn available_worker_count() -> usize {
    std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
}

/// `work(item)` for every item, in input order, across [`available_worker_count`] workers.
pub fn parallel_map<T, R>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R>
where
    T: Sync,
    R: Send,
{
    parallel_map_with_worker_count(items, available_worker_count(), work)
}

/// [`parallel_map`] with an explicit worker count (capped at the item count; 0 or 1 runs inline).
/// Items are dealt round-robin so long and short items spread evenly over the workers. A
/// panicking worker re-raises its panic here.
pub fn parallel_map_with_worker_count<T, R>(
    items: &[T],
    worker_count: usize,
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R>
where
    T: Sync,
    R: Send,
{
    let worker_count = worker_count.min(items.len());
    if worker_count <= 1 {
        return items.iter().map(work).collect();
    }
    let work = &work;
    let results_for_worker = |worker: usize| -> Vec<R> {
        items
            .iter()
            .skip(worker)
            .step_by(worker_count)
            .map(work)
            .collect()
    };
    let per_worker: Vec<Vec<R>> = std::thread::scope(|scope| {
        let spawned: Vec<Option<ScopedJoinHandle<Vec<R>>>> = (0..worker_count)
            .map(|worker| {
                std::thread::Builder::new()
                    .spawn_scoped(scope, move || results_for_worker(worker))
                    .ok()
            })
            .collect();
        spawned
            .into_iter()
            .enumerate()
            .map(|(worker, handle)| match handle {
                Some(handle) => match handle.join() {
                    Ok(results) => results,
                    Err(panic) => std::panic::resume_unwind(panic),
                },
                None => results_for_worker(worker),
            })
            .collect()
    });
    reassemble_round_robin(per_worker, items.len())
}

/// Undo the round-robin deal: worker `w` holds results for items `w, w + n, w + 2n, …` where `n`
/// is the worker count, so item `i` is the next unread result of worker `i % n`.
fn reassemble_round_robin<R>(per_worker: Vec<Vec<R>>, item_count: usize) -> Vec<R> {
    let worker_count = per_worker.len();
    let mut iterators: Vec<_> = per_worker.into_iter().map(Vec::into_iter).collect();
    (0..item_count)
        .map(|index| {
            iterators[index % worker_count]
                .next()
                .expect("each worker returns one result per dealt item")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reassembly_restores_input_order_from_dealt_shares() {
        // 7 items over 3 workers: worker 0 got items 0,3,6; worker 1 got 1,4; worker 2 got 2,5.
        let per_worker = vec![vec![0, 3, 6], vec![1, 4], vec![2, 5]];
        assert_eq!(
            reassemble_round_robin(per_worker, 7),
            (0..7).collect::<Vec<_>>()
        );
    }

    #[test]
    fn every_worker_count_matches_a_serial_map() {
        let items: Vec<usize> = (0..23).collect();
        let serial: Vec<usize> = items.iter().map(|item| item * 10).collect();
        for worker_count in [0, 1, 2, 3, 5, 8, 23, 40] {
            assert_eq!(
                parallel_map_with_worker_count(&items, worker_count, |item| item * 10),
                serial,
                "worker_count {worker_count}"
            );
        }
    }

    #[test]
    fn work_runs_on_several_threads_when_asked() {
        let items: Vec<usize> = (0..64).collect();
        let thread_ids = parallel_map_with_worker_count(&items, 4, |_| std::thread::current().id());
        let distinct: std::collections::HashSet<_> = thread_ids.into_iter().collect();
        assert!(distinct.len() > 1, "expected work spread over workers");
    }
}
