//! [`parallel_map`]: split independent per-item work across cores with `std::thread::scope`.
//! Used by the overlap scan (CPU-bound per-note work over read-only data) and the note store's
//! whole-book scans (per-file read + YAML parse, which dominates on slow phones). Lives at the
//! crate root so storage need not depend on search. No lock may be held across a call.

/// `work(item)` for every item, in input order. Items are dealt round-robin so long and short
/// items spread evenly over the workers. A panicking worker re-raises its panic here.
pub fn parallel_map<T, R>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R>
where
    T: Sync,
    R: Send,
{
    let worker_count = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .min(items.len());
    if worker_count <= 1 {
        return items.iter().map(work).collect();
    }
    let work = &work;
    let per_worker: Vec<Vec<R>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..worker_count)
            .map(|worker| {
                scope.spawn(move || {
                    items
                        .iter()
                        .skip(worker)
                        .step_by(worker_count)
                        .map(work)
                        .collect::<Vec<R>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| match worker.join() {
                Ok(results) => results,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });
    // Undo the round-robin deal so results line up with `items`.
    let mut iterators: Vec<_> = per_worker.into_iter().map(Vec::into_iter).collect();
    (0..items.len())
        .map(|index| {
            iterators[index % worker_count]
                .next()
                .expect("each worker returns one result per dealt item")
        })
        .collect()
}
