use super::*;
use syllepsis_core::sync::ManagedObjectListDepth;

fn sorted_listed_paths(
    store: &OpenDalManagedObjectStore,
    prefix: &str,
    depth: ManagedObjectListDepth,
) -> Vec<String> {
    let mut paths: Vec<String> = store
        .list(prefix, depth)
        .unwrap()
        .into_iter()
        .map(|entry| entry.path)
        .collect();
    paths.sort();
    paths
}

/// The in-memory double used by the delete/open tests mimics this mapping; this pins the real one,
/// since only `Recursive` makes a notebook delete reach `notes/{ulid}/patches/`.
#[test]
fn opendal_store_lists_immediate_children_or_the_whole_tree_by_depth() {
    let mut store =
        OpenDalManagedObjectStore::from_blocking_operator(in_memory_blocking_operator_for_tests());
    for path in [
        "syllepsis-sync/books/b1/manifest.json",
        "syllepsis-sync/books/b1/notes/n1/patches/1.loro_patch",
        "syllepsis-sync/books/b1/notes/n1/snapshot.loro",
        "syllepsis-sync/books/b2/manifest.json",
    ] {
        store.put(path, b"x").unwrap();
    }

    assert_eq!(
        sorted_listed_paths(
            &store,
            "syllepsis-sync/books/b1/",
            ManagedObjectListDepth::ImmediateChildren
        ),
        vec!["syllepsis-sync/books/b1/manifest.json"]
    );
    assert_eq!(
        sorted_listed_paths(
            &store,
            "syllepsis-sync/books/b1/",
            ManagedObjectListDepth::Recursive
        ),
        vec![
            "syllepsis-sync/books/b1/manifest.json",
            "syllepsis-sync/books/b1/notes/n1/patches/1.loro_patch",
            "syllepsis-sync/books/b1/notes/n1/snapshot.loro",
        ]
    );
}

/// Stands in for a half-open TCP connection: the request is sent and no response ever arrives.
struct NeverRespondingHttpFetcher;

impl opendal::raw::HttpFetch for NeverRespondingHttpFetcher {
    async fn fetch(
        &self,
        _request: tauri::http::Request<opendal::Buffer>,
    ) -> opendal::Result<tauri::http::Response<opendal::raw::HttpBody>> {
        std::future::pending().await
    }
}

#[test]
fn stalled_cloud_requests_fail_within_the_configured_timeouts_instead_of_hanging() {
    let builder = opendal::services::Dropbox::default()
        .root("/")
        .access_token("test-access-token");
    let op = opendal::Operator::new(builder)
        .unwrap()
        .layer(opendal::layers::HttpClientLayer::new(
            opendal::raw::HttpClient::with(NeverRespondingHttpFetcher),
        ))
        .finish();
    let short_timing = OpenDalNetworkTimingConfig {
        metadata_operation_timeout: Duration::from_millis(200),
        transfer_stall_timeout: Duration::from_millis(200),
    };
    let op = blocking_operator_with_network_timeouts(op, &short_timing).unwrap();

    let (results_sender, results) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let _ = results_sender.send(("read", op.read("_book.md").map(|_| ())));
        let _ = results_sender.send(("write", op.write("a.md", b"x".to_vec()).map(|_| ())));
        let _ = results_sender.send(("delete", op.delete("a.md")));
    });
    for _ in 0..3 {
        let (operation, result) = results
            .recv_timeout(Duration::from_secs(20))
            .expect("a stalled cloud request must time out, not hang the sync pass");
        assert!(result.is_err(), "{operation} against a dead connection");
    }
}
