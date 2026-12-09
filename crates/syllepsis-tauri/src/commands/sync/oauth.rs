//! OAuth connect flow: authorization URL, PKCE, token exchange/refresh, loopback callback.

use super::*;
use crate::book_lock::run_on_worker;

/// Runs on a worker: binding the callback port may wait briefly, and on Android the Play Services
/// authorization blocks until the user answers the consent screen.
#[tauri::command]
pub async fn connect_cloud_sync_provider(
    app_handle: tauri::AppHandle,
    provider: String,
) -> Result<CloudSyncConnectStart, String> {
    run_on_worker(app_handle, move |app, state| {
        if provider_uses_native_authorization(&provider) {
            let status = connect_native_google_drive_with(
                state,
                installed_native_google_drive()?.authorizer.as_ref(),
                &cloud_sync_connection_markers_path(app)?,
                SystemTime::now(),
            )?;
            return Ok(CloudSyncConnectStart::Completed { status });
        }
        start_browser_oauth_connect(app.clone(), provider)
    })
    .await
}

fn start_browser_oauth_connect(
    app: tauri::AppHandle,
    provider: String,
) -> Result<CloudSyncConnectStart, String> {
    descriptor_for(&provider)?;
    let oauth_client_config = oauth_client_config(provider.as_str())?;
    // Supersede any earlier attempt for this provider: its listener polls `pending_oauth`, sees
    // its state is gone, and unbinds the fixed port, which the bind below waits briefly for.
    app.state::<AppState>()
        .pending_oauth
        .lock()
        .unwrap()
        .remove(&provider);
    let listener = bind_oauth_callback_listener(oauth_client_config.callback_port)?;
    let callback_address = listener
        .local_addr()
        .map_err(|error| format!("read OAuth callback address: {error}"))?;
    let redirect_uri = format!(
        "http://127.0.0.1:{}{OAUTH_CALLBACK_PATH}",
        callback_address.port()
    );
    let state = ulid::Ulid::new().to_string();
    let verifier = pkce_verifier();
    let challenge = pkce_challenge(&verifier);
    let auth_url = oauth_url(&provider, &state, &challenge, &redirect_uri)?;
    // The CSRF state and PKCE verifier only need to survive the seconds-long handshake within this
    // session, so they live in memory instead of creating their own keychain items.
    app.state::<AppState>()
        .pending_oauth
        .lock()
        .unwrap()
        .insert(
            provider.clone(),
            PendingOAuth {
                state: state.clone(),
                verifier,
            },
        );

    let callback_provider = provider.clone();
    let callback_redirect_uri = redirect_uri.clone();
    let expected_state = state.clone();
    thread::spawn(move || {
        let attempt_is_still_current = || {
            pending_oauth_state_matches(
                &app.state::<AppState>(),
                &callback_provider,
                &expected_state,
            )
        };
        let callback_url = match receive_oauth_callback(
            listener,
            &expected_state,
            OAUTH_CALLBACK_TIMEOUT,
            attempt_is_still_current,
        ) {
            Ok(OAuthCallbackWaitOutcome::Received(callback_url)) => Ok(callback_url),
            Ok(OAuthCallbackWaitOutcome::Superseded) => {
                tracing::debug!(provider = %callback_provider, "OAuth attempt superseded");
                return;
            }
            Err(error) => {
                // Drop our handshake state on timeout, unless a newer attempt already replaced it.
                let app_state = app.state::<AppState>();
                let mut pending = app_state.pending_oauth.lock().unwrap();
                if pending
                    .get(&callback_provider)
                    .is_some_and(|attempt| attempt.state == expected_state)
                {
                    pending.remove(&callback_provider);
                }
                Err(error)
            }
        };
        let result = callback_url.and_then(|callback_url| {
            let app_state = app.state::<AppState>();
            complete_cloud_sync_oauth_callback(
                &app_state,
                &callback_provider,
                &callback_url,
                &callback_redirect_uri,
            )
            .and_then(|completion| {
                mark_cloud_sync_provider_connected(&app, &completion.status.provider, true)?;
                cache_sync_credentials(
                    &app_state,
                    &completion.status.provider,
                    &completion.credentials,
                );
                Ok(completion.status)
            })
        });
        match result {
            Ok(status) => {
                let _ = app.emit("cloud-sync://oauth-completed", status);
            }
            Err(error) => {
                let _ = app.emit("cloud-sync://oauth-failed", error);
            }
        }
    });

    Ok(CloudSyncConnectStart::BrowserAuthorization {
        auth_url,
        redirect_uri,
        provider,
        state,
    })
}

fn pending_oauth_state_matches(state: &AppState, provider: &str, expected_state: &str) -> bool {
    state
        .pending_oauth
        .lock()
        .unwrap()
        .get(provider)
        .is_some_and(|attempt| attempt.state == expected_state)
}

pub(super) fn complete_cloud_sync_oauth_callback(
    state: &AppState,
    provider: &str,
    callback_url: &str,
    redirect_uri: &str,
) -> Result<CloudSyncOAuthCompletion, String> {
    let params = parse_query_params(callback_url)?;
    let descriptor = descriptor_for(provider)?;

    let pending = state
        .pending_oauth
        .lock()
        .unwrap()
        .get(provider)
        .cloned()
        .ok_or_else(|| "no pending OAuth request for this provider".to_string())?;
    let callback_state = params
        .get("state")
        .ok_or_else(|| "OAuth callback did not include state".to_string())?;
    if callback_state != &pending.state {
        return Err("OAuth callback state did not match the pending request".to_string());
    }

    if let Some(error) = params.get("error") {
        let description = params
            .get("error_description")
            .map(String::as_str)
            .unwrap_or("authorization was not completed");
        return Err(format!("{error}: {description}"));
    }

    // Only the authorization-code + PKCE flow is accepted. A token handed over directly in the
    // query string skips the exchange that binds it to our verifier, so anything that could reach
    // the loopback port could plant credentials.
    let code = params
        .get("code")
        .ok_or_else(|| "OAuth callback did not include an authorization code".to_string())?;
    let credentials = exchange_code_for_tokens(provider, code, &pending.verifier, redirect_uri)?;
    write_sync_tokens_locked(state, provider, sync_tokens_for_credentials(&credentials))?;
    // The handshake is finished; drop the in-memory PKCE state.
    state.pending_oauth.lock().unwrap().remove(provider);
    Ok(CloudSyncOAuthCompletion {
        status: CloudSyncProviderStatus {
            provider: descriptor.provider,
            display_name: descriptor.display_name,
            connected: true,
            needs_reconnect: false,
            requires_loro: true,
            active_for_current_book: false,
        },
        credentials,
    })
}

pub(super) struct CloudSyncOAuthCompletion {
    status: CloudSyncProviderStatus,
    credentials: CloudCredentials,
}

fn oauth_url(
    provider: &str,
    state: &str,
    pkce_challenge: &str,
    redirect_uri: &str,
) -> Result<String, String> {
    let descriptor = descriptor_for(provider)?;
    let client_id = require_oauth_client_id(provider)?;
    let scope = oauth_scope_for_provider(provider);
    // Provider-specific extras appended after the shared parameters.
    let extras = match provider {
        "google_drive" => "&access_type=offline&prompt=consent",
        "dropbox" => "&token_access_type=offline",
        _ => "",
    };
    Ok(format!(
        "{}?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&code_challenge={}&code_challenge_method=S256{}",
        descriptor.auth_url_base,
        percent_encode(&client_id),
        percent_encode(redirect_uri),
        percent_encode(scope),
        percent_encode(state),
        percent_encode(pkce_challenge),
        extras,
    ))
}

/// `drive.file` limits Syllepsis to files it created or the user opened with it, never the whole
/// Drive; widening it would also trigger Google's restricted-scope verification.
pub(super) const GOOGLE_DRIVE_OAUTH_SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
const DROPBOX_OAUTH_SCOPE: &str = "files.content.write files.content.read files.metadata.read";
const ONEDRIVE_OAUTH_SCOPE: &str = "Files.ReadWrite offline_access";

pub(super) fn oauth_scope_for_provider(provider: &str) -> &'static str {
    match provider {
        "google_drive" => GOOGLE_DRIVE_OAUTH_SCOPE,
        "dropbox" => DROPBOX_OAUTH_SCOPE,
        "onedrive" => ONEDRIVE_OAUTH_SCOPE,
        _ => "",
    }
}

/// Generate a PKCE code verifier: two concatenated ULIDs give 52 unreserved-alphabet chars,
/// within the 43-128 range required by RFC 7636.
fn pkce_verifier() -> String {
    format!("{}{}", ulid::Ulid::new(), ulid::Ulid::new())
}

/// Compute the PKCE S256 code challenge: BASE64URL(SHA-256(verifier)), no padding.
fn pkce_challenge(verifier: &str) -> String {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(hash)
}

fn token_endpoint(provider: &str) -> Result<&'static str, String> {
    match provider {
        "google_drive" => Ok("https://oauth2.googleapis.com/token"),
        "dropbox" => Ok("https://api.dropboxapi.com/oauth2/token"),
        "onedrive" => Ok("https://login.microsoftonline.com/common/oauth2/v2.0/token"),
        other => Err(format!("unknown cloud sync provider: {other}")),
    }
}

/// HTTP client for token exchange/refresh. Bounded timeouts: refresh runs under `sync_lock`, so a
/// stalled connection must fail the pass rather than block every later sync.
pub(super) fn oauth_token_http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .connect_timeout(OAUTH_NETWORK_TIMING.token_http_connect_timeout)
        .timeout(OAUTH_NETWORK_TIMING.token_http_total_timeout)
        .build()
        .map_err(|error| format!("build OAuth HTTP client: {error}"))
}

/// Exchange an OAuth authorization code for access/refresh tokens using PKCE.
fn exchange_code_for_tokens(
    provider: &str,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<CloudCredentials, OAuthTokenRequestError> {
    let oauth_client_config =
        oauth_client_config(provider).map_err(OAuthTokenRequestError::transient)?;
    let client_id = oauth_client_config.client_id.trim().to_string();
    let client_secret = oauth_client_config
        .client_secret
        .map(|secret| secret.trim().to_string())
        .filter(|secret| !secret.is_empty());
    let endpoint = token_endpoint(provider).map_err(OAuthTokenRequestError::transient)?;

    // Build an application/x-www-form-urlencoded body without the `form` reqwest feature.
    let mut body = format!(
        "grant_type=authorization_code&code={}&redirect_uri={}&client_id={}&code_verifier={}",
        percent_encode(code),
        percent_encode(redirect_uri),
        percent_encode(&client_id),
        percent_encode(verifier),
    );
    if let Some(secret) = client_secret.as_deref() {
        body.push_str("&client_secret=");
        body.push_str(&percent_encode(secret));
    }
    let response = oauth_token_http_client()
        .map_err(OAuthTokenRequestError::transient)?
        .post(endpoint)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .map_err(|e| {
            OAuthTokenRequestError::transient(format!("token exchange request failed: {e}"))
        })?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().unwrap_or_default();
        return Err(classify_oauth_token_http_failure(
            status.as_u16(),
            &body,
            token_exchange_error(provider, status, &body),
        ));
    }
    let json: serde_json::Value = response.json().map_err(|e| {
        OAuthTokenRequestError::transient(format!("token exchange response parse failed: {e}"))
    })?;

    let access_token = json
        .get("access_token")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let access_token_expires_at = access_token_expires_at_from_json(&json);
    let refresh_token = json
        .get("refresh_token")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);

    if access_token.is_none() && refresh_token.is_none() {
        // The body holds no token here, so echoing it cannot leak one.
        return Err(OAuthTokenRequestError::transient(format!(
            "token exchange succeeded but returned no token: {json}"
        )));
    }
    Ok(CloudCredentials {
        client_id,
        client_secret,
        access_token,
        access_token_expires_at,
        refresh_token,
    })
}

pub(super) fn token_exchange_error(
    provider: &str,
    status: reqwest::StatusCode,
    body: &str,
) -> String {
    let mut message = format!("token exchange returned {status}: {body}");
    if provider == "google_drive" && body.contains("client_secret is missing") {
        message.push_str(&format!(
            "\n\nGoogle rejected the token exchange because this OAuth client requires a client_secret. Set {GOOGLE_DRIVE_CLIENT_SECRET_ENV_VAR} or (development builds) add google_drive.client_secret to the ignored crates/syllepsis-tauri/{OAUTH_CLIENT_IDS_LOCAL_FILE} file, then choose Reconnect.",
        ));
    }
    message
}

pub(super) fn refresh_google_drive_access_token(
    client_id: &str,
    client_secret: Option<&str>,
    refresh_token: &str,
) -> Result<CloudAccessToken, OAuthTokenRequestError> {
    let mut body = format!(
        "grant_type=refresh_token&refresh_token={}&client_id={}",
        percent_encode(refresh_token),
        percent_encode(client_id),
    );
    if let Some(secret) = client_secret.filter(|secret| !secret.is_empty()) {
        body.push_str("&client_secret=");
        body.push_str(&percent_encode(secret));
    }
    let endpoint = token_endpoint("google_drive").map_err(OAuthTokenRequestError::transient)?;
    let response = oauth_token_http_client()
        .map_err(OAuthTokenRequestError::transient)?
        .post(endpoint)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .map_err(|e| {
            OAuthTokenRequestError::transient(format!(
                "refresh Google Drive access token request failed: {e}"
            ))
        })?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().unwrap_or_default();
        return Err(classify_oauth_token_http_failure(
            status.as_u16(),
            &body,
            format!("refresh Google Drive access token returned {status}: {body}"),
        ));
    }

    let json: serde_json::Value = response.json().map_err(|e| {
        OAuthTokenRequestError::transient(format!(
            "refresh Google Drive token response parse failed: {e}"
        ))
    })?;
    let token = json
        .get("access_token")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| {
            OAuthTokenRequestError::transient(
                "refresh Google Drive token response returned no access token",
            )
        })?;
    Ok(CloudAccessToken {
        token,
        expires_at: access_token_expires_at_from_json(&json),
        // Google normally keeps the refresh token, but may rotate it; a rotated one replaces ours.
        rotated_refresh_token: json
            .get("refresh_token")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .map(str::to_string),
    })
}

fn access_token_expires_at_from_json(json: &serde_json::Value) -> Option<SystemTime> {
    json.get("expires_in")
        .and_then(serde_json::Value::as_u64)
        .and_then(|seconds| SystemTime::now().checked_add(Duration::from_secs(seconds)))
}
