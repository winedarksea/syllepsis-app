//! Embedded localhost HTTP server — REST + MCP endpoints for the Syllepsis search API.
//!
//! Started via `start()` after the Tauri setup hook. Stopped by awaiting `ServerHandle::stop()`,
//! which returns only once the old listener is gone, so a restart can rebind the same port.

pub mod api_search_hit;
pub(crate) mod api_visibility;
pub mod docs;
pub mod mcp;
pub(crate) mod mcp_catalogue;
pub mod rest;
mod semantic_tools;
pub(crate) mod unlocked_search;

#[cfg(test)]
mod privacy_tests;

use axum::{
    extract::{Request, State},
    http::{header::AUTHORIZATION, StatusCode},
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
    Router,
};
use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;
use tauri::{async_runtime::JoinHandle, AppHandle};
use tokio::sync::oneshot;

use crate::search_api_config::{SearchApiConfig, SEARCH_API_GRACEFUL_SHUTDOWN_TIMEOUT};

/// Shared state accessible by all axum handlers.
#[derive(Clone)]
pub struct ApiState {
    pub handle: Arc<AppHandle>,
    /// Constant-time-compared bearer token.
    pub token: Arc<String>,
}

/// Held by the caller to stop the server.
pub struct ServerHandle {
    shutdown_tx: oneshot::Sender<()>,
    server_task: JoinHandle<()>,
}

impl ServerHandle {
    /// Signal shutdown and wait until the server task has ended, aborting it after
    /// [`SEARCH_API_GRACEFUL_SHUTDOWN_TIMEOUT`]. Only then is the port free: rebinding right after
    /// a bare signal raced the old listener and failed with EADDRINUSE.
    pub async fn stop(self) {
        self.stop_with_timeout(SEARCH_API_GRACEFUL_SHUTDOWN_TIMEOUT)
            .await;
    }

    /// [`Self::stop`] with an explicit grace period for in-flight requests.
    pub async fn stop_with_timeout(self, graceful_shutdown_timeout: Duration) {
        let ServerHandle {
            shutdown_tx,
            mut server_task,
        } = self;
        let _ = shutdown_tx.send(());
        if tokio::time::timeout(graceful_shutdown_timeout, &mut server_task)
            .await
            .is_err()
        {
            tracing::warn!("search API: graceful shutdown timed out; aborting the server task");
            server_task.abort();
            // An aborted task resolves once its future (and with it the listener) is dropped.
            let _ = server_task.await;
        }
    }
}

/// Build and spawn the server. Returns a `ServerHandle`, or an error if the bearer token is
/// missing/empty or the port is in use.
pub fn start(app_handle: AppHandle, config: Arc<SearchApiConfig>) -> Result<ServerHandle, String> {
    // Resolve the token *before* binding: an absent or empty token used to collapse (via
    // `unwrap_or_default`) into an empty expected token, which `auth_middleware` would then match
    // against `Bearer ` — i.e. an unauthenticated HTTP surface over the user's whole book. Refuse
    // to start instead, so the failure is loud rather than silently open.
    let token = require_bearer_token(&config)?;

    let state = ApiState {
        handle: Arc::new(app_handle),
        token: Arc::new(token),
    };
    serve_router_on(&format!("127.0.0.1:{}", config.port), build_router(state))
}

/// Bind `addr` and serve `router` on the async runtime until the returned handle is stopped.
fn serve_router_on(addr: &str, router: Router) -> Result<ServerHandle, String> {
    let listener = TcpListener::bind(addr)
        .map_err(|e| format!("search API: could not bind to {addr}: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("search API: set_nonblocking: {e}"))?;

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let server_task = tauri::async_runtime::spawn(async move {
        let tokio_listener =
            tokio::net::TcpListener::from_std(listener).expect("convert TcpListener to tokio");
        axum::serve(tokio_listener, router)
            .with_graceful_shutdown(async {
                let _ = shutdown_rx.await;
            })
            .await
            .ok();
    });

    Ok(ServerHandle {
        shutdown_tx,
        server_task,
    })
}

/// The configured bearer token, or an error when the API has no usable token.
///
/// A whitespace-only token is treated as absent as well: it cannot be transmitted reliably in an
/// `Authorization` header, so accepting it would produce a server nobody can authenticate against
/// while looking configured.
fn require_bearer_token(config: &SearchApiConfig) -> Result<String, String> {
    match config.token.as_deref() {
        Some(token) if !token.trim().is_empty() => Ok(token.to_string()),
        _ => Err(
            "search API: refusing to start without a bearer token — regenerate the token before \
             enabling the API"
                .to_string(),
        ),
    }
}

/// Axum middleware that enforces the bearer token on `/api/*` and `/mcp`.
async fn auth_middleware(State(state): State<ApiState>, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let needs_auth = path.starts_with("/api") || path == "/mcp";
    if needs_auth {
        let bearer = req
            .headers()
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "));
        match bearer {
            Some(t) if constant_time_eq(t, &state.token) => {}
            _ => {
                return Response::builder()
                    .status(StatusCode::UNAUTHORIZED)
                    .header("content-type", "application/json")
                    .header("WWW-Authenticate", "Bearer realm=\"syllepsis-search\"")
                    .body(axum::body::Body::from(r#"{"error":"unauthorized"}"#))
                    .unwrap();
            }
        }
    }
    next.run(req).await
}

fn build_router(state: ApiState) -> Router {
    api_routes()
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
        .with_state(state)
}

/// Route table without state, so tests can build it without a live `AppHandle` (axum panics on
/// conflicting routes while the table is built).
fn api_routes() -> Router<ApiState> {
    Router::new()
        // Docs — open (no auth check in middleware, path doesn't start with /api or /mcp)
        .route("/", get(docs::index_handler))
        .route("/openapi.json", get(docs::openapi_handler))
        // REST API
        .route("/api/search", get(rest::search_handler))
        .route("/api/notes/recent", get(rest::recent_handler))
        .route("/api/notes/core", get(rest::core_handler))
        .route("/api/notes/unsorted", get(rest::unsorted_handler))
        .route("/api/outline", get(rest::outline_handler))
        .route("/api/duplicates", get(rest::duplicates_handler))
        .route("/api/notes/category/{cat}", get(rest::category_handler))
        .route("/api/notes/{id}", get(rest::note_handler))
        .route("/api/notes/{id}/related", get(rest::related_handler))
        .route("/api/notes/{id}/overlaps", get(rest::overlaps_handler))
        // MCP
        .route("/mcp", post(mcp::mcp_handler))
}

/// Constant-time string equality to mitigate timing attacks on the token.
fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    ab.iter()
        .zip(bb.iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config_with_token(token: Option<&str>) -> SearchApiConfig {
        SearchApiConfig {
            enabled: true,
            port: 57384,
            token: token.map(str::to_string),
        }
    }

    /// `start()` needs a live `AppHandle`, so the token gate is exercised directly — it is the
    /// first thing `start()` does, before the listener is bound.
    #[test]
    fn server_refuses_to_start_without_a_token() {
        assert!(require_bearer_token(&config_with_token(None)).is_err());
    }

    #[test]
    fn server_refuses_to_start_with_an_empty_token() {
        assert!(require_bearer_token(&config_with_token(Some(""))).is_err());
        assert!(require_bearer_token(&config_with_token(Some("   "))).is_err());
    }

    #[test]
    fn server_starts_with_a_generated_token() {
        let mut config = config_with_token(None);
        config.generate_token().unwrap();
        assert_eq!(
            require_bearer_token(&config).unwrap(),
            config.token.clone().unwrap()
        );
    }

    #[test]
    fn generated_tokens_are_random_and_full_length() {
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
        let mut first = config_with_token(None);
        first.generate_token().unwrap();
        let mut second = config_with_token(None);
        second.generate_token().unwrap();
        let first_token = first.token.unwrap();
        assert_ne!(first_token, second.token.unwrap());
        let decoded = URL_SAFE_NO_PAD.decode(&first_token).unwrap();
        assert_eq!(decoded.len(), 32);
        assert!(
            decoded.iter().any(|byte| *byte != 0),
            "an all-zero token means the entropy read was skipped"
        );
    }

    #[test]
    fn stopped_server_releases_its_port_for_an_immediate_rebind() {
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = probe.local_addr().unwrap().to_string();
        drop(probe);
        tauri::async_runtime::block_on(async {
            let first = serve_router_on(&addr, Router::new()).unwrap();
            first.stop().await;
            let second = serve_router_on(&addr, Router::new())
                .expect("the old listener must be gone once stop() returns");
            second.stop().await;
        });
    }

    #[test]
    fn stop_aborts_a_handler_that_never_resolves_and_frees_the_port() {
        use std::io::Write;
        /// Short, so the test is quick; far below the default so a fallback to it would show.
        const SHORT_GRACEFUL_SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(200);
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = probe.local_addr().unwrap().to_string();
        drop(probe);
        tauri::async_runtime::block_on(async {
            let (handler_entered_tx, handler_entered_rx) = oneshot::channel::<()>();
            let handler_entered_tx = Arc::new(std::sync::Mutex::new(Some(handler_entered_tx)));
            let hanging_router = Router::new().route(
                "/hang",
                get(move || {
                    let handler_entered_tx = Arc::clone(&handler_entered_tx);
                    async move {
                        if let Some(entered) = handler_entered_tx.lock().unwrap().take() {
                            let _ = entered.send(());
                        }
                        std::future::pending::<()>().await;
                    }
                }),
            );
            let server = serve_router_on(&addr, hanging_router).unwrap();
            let mut client = std::net::TcpStream::connect(&addr).unwrap();
            client
                .write_all(b"GET /hang HTTP/1.1\r\nHost: localhost\r\n\r\n")
                .unwrap();
            handler_entered_rx.await.unwrap();

            let stop_started = std::time::Instant::now();
            server
                .stop_with_timeout(SHORT_GRACEFUL_SHUTDOWN_TIMEOUT)
                .await;
            assert!(
                stop_started.elapsed() < SEARCH_API_GRACEFUL_SHUTDOWN_TIMEOUT,
                "stop waited {:?}",
                stop_started.elapsed()
            );
            let rebound = serve_router_on(&addr, Router::new())
                .expect("the aborted server's listener must be gone once stop returns");
            rebound.stop().await;
            drop(client);
        });
    }

    #[test]
    fn full_route_table_builds_without_conflicts() {
        let _router: Router<ApiState> = api_routes();
    }

    #[test]
    fn empty_bearer_header_never_matches_a_real_token() {
        // Guards the original bug's blast radius: even if an empty expected token were ever
        // reintroduced, it must not be equal to a real one.
        assert!(!constant_time_eq("", "real-token"));
        assert!(constant_time_eq("real-token", "real-token"));
    }
}
