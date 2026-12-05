//! OAuth connect flow: authorization URL, PKCE, token exchange/refresh, loopback callback.

use super::*;

#[tauri::command]
pub fn connect_cloud_sync_provider(
    app: tauri::AppHandle,
    provider: String,
) -> Result<CloudSyncConnectStart, String> {
    descriptor_for(&provider)?;
    let oauth_client_config = oauth_client_config(provider.as_str())?;
    let listener = TcpListener::bind(("127.0.0.1", oauth_client_config.callback_port))
        .map_err(|error| format!("start OAuth callback listener: {error}"))?;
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
    thread::spawn(move || {
        let result = receive_oauth_callback(listener).and_then(|callback_url| {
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

    Ok(CloudSyncConnectStart {
        auth_url,
        redirect_uri,
        provider,
        state,
    })
}

fn complete_cloud_sync_oauth_callback(
    state: &AppState,
    provider: &str,
    callback_url: &str,
    redirect_uri: &str,
) -> Result<CloudSyncOAuthCompletion, String> {
    let params = parse_query_params(callback_url);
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

    let credentials =
        if let Some(token) = params.get("refresh_token").or_else(|| params.get("token")) {
            // Some providers (or manual testing) may deliver a token directly.
            write_sync_tokens_locked(
                state,
                provider,
                SyncTokens {
                    access_token: None,
                    refresh_token: Some(token.clone()),
                },
            )?;
            cloud_credentials_for_tokens(provider, None, None, Some(token.clone()))?
        } else if let Some(code) = params.get("code") {
            // Standard authorization-code + PKCE flow: exchange the code for tokens.
            let credentials =
                exchange_code_for_tokens(provider, code, &pending.verifier, redirect_uri)?;
            write_sync_tokens_locked(
                state,
                provider,
                SyncTokens {
                    access_token: credentials.access_token.clone(),
                    refresh_token: credentials.refresh_token.clone(),
                },
            )?;
            credentials
        } else {
            return Err("OAuth callback did not include a token or code".to_string());
        };
    // The handshake is finished; drop the in-memory PKCE state.
    state.pending_oauth.lock().unwrap().remove(provider);
    Ok(CloudSyncOAuthCompletion {
        status: CloudSyncProviderStatus {
            provider: descriptor.provider,
            display_name: descriptor.display_name,
            connected: true,
            requires_loro: true,
            active_for_current_book: false,
        },
        credentials,
    })
}

struct CloudSyncOAuthCompletion {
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
    let scope = match provider {
        "google_drive" => "https://www.googleapis.com/auth/drive.file",
        "dropbox" => "files.content.write files.content.read files.metadata.read",
        "onedrive" => "Files.ReadWrite offline_access",
        _ => "",
    };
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

/// Exchange an OAuth authorization code for access/refresh tokens using PKCE.
fn exchange_code_for_tokens(
    provider: &str,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<CloudCredentials, String> {
    let oauth_client_config = oauth_client_config(provider)?;
    let client_id = oauth_client_config.client_id.trim().to_string();
    let client_secret = oauth_client_config
        .client_secret
        .map(|secret| secret.trim().to_string())
        .filter(|secret| !secret.is_empty());
    let endpoint = token_endpoint(provider)?;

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
    let response = reqwest::blocking::Client::new()
        .post(endpoint)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .map_err(|e| format!("token exchange request failed: {e}"))?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().unwrap_or_default();
        return Err(token_exchange_error(provider, status, &body));
    }
    let json: serde_json::Value = response
        .json()
        .map_err(|e| format!("token exchange response parse failed: {e}"))?;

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
        return Err(format!(
            "token exchange succeeded but returned no token: {json}"
        ));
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
        message.push_str(
            "\n\nGoogle rejected the token exchange because this OAuth client requires a client_secret. Set SYLLEPSIS_GOOGLE_DRIVE_CLIENT_SECRET or add google_drive.client_secret to the ignored crates/syllepsis-tauri/oauth-client-ids.local.json file, then choose Reconnect.",
        );
    }
    message
}

pub(super) fn refresh_google_drive_access_token(
    client_id: &str,
    client_secret: Option<&str>,
    refresh_token: &str,
) -> Result<CloudAccessToken, String> {
    let mut body = format!(
        "grant_type=refresh_token&refresh_token={}&client_id={}",
        percent_encode(refresh_token),
        percent_encode(client_id),
    );
    if let Some(secret) = client_secret.filter(|secret| !secret.is_empty()) {
        body.push_str("&client_secret=");
        body.push_str(&percent_encode(secret));
    }
    let response = reqwest::blocking::Client::new()
        .post(token_endpoint("google_drive")?)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .map_err(|e| format!("refresh Google Drive access token request failed: {e}"))?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().unwrap_or_default();
        return Err(format!(
            "refresh Google Drive access token returned {status}: {body}"
        ));
    }

    let json: serde_json::Value = response
        .json()
        .map_err(|e| format!("refresh Google Drive token response parse failed: {e}"))?;
    let token = json
        .get("access_token")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| {
            format!("refresh Google Drive token response returned no access token: {json}")
        })?;
    Ok(CloudAccessToken {
        token,
        expires_at: access_token_expires_at_from_json(&json),
    })
}

fn access_token_expires_at_from_json(json: &serde_json::Value) -> Option<SystemTime> {
    json.get("expires_in")
        .and_then(serde_json::Value::as_u64)
        .and_then(|seconds| SystemTime::now().checked_add(Duration::from_secs(seconds)))
}

fn receive_oauth_callback(listener: TcpListener) -> Result<String, String> {
    listener
        .set_nonblocking(true)
        .map_err(|error| format!("configure OAuth callback listener: {error}"))?;
    let deadline = Instant::now() + OAUTH_CALLBACK_TIMEOUT;
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => return read_oauth_callback_request(&mut stream),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err(
                        "OAuth authorization timed out; choose Reconnect to try again".to_string(),
                    );
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(error) => return Err(format!("accept OAuth callback: {error}")),
        }
    }
}

pub(super) fn read_oauth_callback_request(stream: &mut TcpStream) -> Result<String, String> {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|error| format!("configure OAuth callback connection: {error}"))?;
    let mut request_bytes = [0_u8; 8192];
    let bytes_read = stream
        .read(&mut request_bytes)
        .map_err(|error| format!("read OAuth callback: {error}"))?;
    let request = String::from_utf8_lossy(&request_bytes[..bytes_read]);
    let request_target = request
        .lines()
        .next()
        .and_then(|request_line| request_line.split_whitespace().nth(1))
        .ok_or_else(|| "OAuth callback did not contain a valid HTTP request".to_string())?;
    if !request_target.starts_with(OAUTH_CALLBACK_PATH) {
        return Err("OAuth callback used an unexpected path".to_string());
    }

    let response_body =
        "Authorization received. You can close this browser tab and return to Syllepsis.";
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response_body}",
        response_body.len()
    );
    stream
        .write_all(response.as_bytes())
        .map_err(|error| format!("write OAuth callback response: {error}"))?;

    let local_address = stream
        .local_addr()
        .map_err(|error| format!("read OAuth callback listener address: {error}"))?;
    Ok(format!("http://{local_address}{request_target}"))
}

fn parse_query_params(url: &str) -> std::collections::BTreeMap<String, String> {
    let query = url
        .split_once('?')
        .map(|(_, q)| q)
        .or_else(|| url.split_once('#').map(|(_, q)| q))
        .unwrap_or("");
    query
        .split('&')
        .filter_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            Some((percent_decode(key), percent_decode(value)))
        })
        .collect()
}

fn percent_encode(value: &str) -> String {
    value
        .bytes()
        .flat_map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                vec![byte as char]
            }
            _ => format!("%{byte:02X}").chars().collect(),
        })
        .collect()
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = u8::from_str_radix(&value[i + 1..i + 3], 16) {
                out.push(hex);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
