//! OAuth loopback callback listener and the query-string codec it (and the auth URL) uses.
//!
//! The callback port is fixed per provider (registered redirect URI), so the listener must
//! (a) release the port promptly when a newer connect attempt supersedes it, and (b) ignore
//! anything that is not the expected redirect, since any local process or browser prefetch can
//! connect to it.

use super::*;

pub(super) enum OAuthCallbackWaitOutcome {
    /// The full callback URL of the expected redirect (path and `state` matched).
    Received(String),
    /// A newer connect attempt (or a disconnect) superseded this one; exit without reporting.
    Superseded,
}

/// Bind the provider's fixed callback port, retrying briefly while a superseded attempt's
/// listener notices its cancellation and unbinds.
pub(super) fn bind_oauth_callback_listener(port: u16) -> Result<TcpListener, String> {
    let deadline = Instant::now() + OAUTH_NETWORK_TIMING.callback_port_rebind_wait;
    loop {
        match TcpListener::bind(("127.0.0.1", port)) {
            Ok(listener) => return Ok(listener),
            Err(error)
                if error.kind() == std::io::ErrorKind::AddrInUse && Instant::now() < deadline =>
            {
                thread::sleep(OAUTH_NETWORK_TIMING.callback_listener_poll_interval);
            }
            Err(error) => return Err(format!("start OAuth callback listener: {error}")),
        }
    }
}

/// Wait for the expected callback until `timeout`, or until `attempt_is_still_current` turns
/// false. Stray or malformed requests are answered and ignored; they never end the flow.
pub(super) fn receive_oauth_callback(
    listener: TcpListener,
    expected_state: &str,
    timeout: Duration,
    mut attempt_is_still_current: impl FnMut() -> bool,
) -> Result<OAuthCallbackWaitOutcome, String> {
    listener
        .set_nonblocking(true)
        .map_err(|error| format!("configure OAuth callback listener: {error}"))?;
    let deadline = Instant::now() + timeout;
    loop {
        if !attempt_is_still_current() {
            return Ok(OAuthCallbackWaitOutcome::Superseded);
        }
        if Instant::now() >= deadline {
            return Err("OAuth authorization timed out; choose Reconnect to try again".to_string());
        }
        match listener.accept() {
            Ok((mut stream, _)) => match read_oauth_callback_request(&mut stream, expected_state) {
                Ok(Some(callback_url)) => {
                    return Ok(OAuthCallbackWaitOutcome::Received(callback_url))
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::debug!(error = %error, "ignored unreadable OAuth callback connection");
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(OAUTH_NETWORK_TIMING.callback_listener_poll_interval);
            }
            Err(error) => return Err(format!("accept OAuth callback: {error}")),
        }
    }
}

/// Read one request. `Ok(Some(url))` only for `GET {OAUTH_CALLBACK_PATH}?...state=<expected>`;
/// anything else gets a 404 and `Ok(None)`.
pub(super) fn read_oauth_callback_request(
    stream: &mut TcpStream,
    expected_state: &str,
) -> Result<Option<String>, String> {
    // Accepted sockets inherit O_NONBLOCK from the listener on macOS/BSD; without this the read
    // below fails immediately with WouldBlock instead of honouring the read timeout.
    stream
        .set_nonblocking(false)
        .map_err(|error| format!("configure OAuth callback connection: {error}"))?;
    stream
        .set_read_timeout(Some(OAUTH_NETWORK_TIMING.callback_connection_read_timeout))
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
        .unwrap_or("");

    if !is_expected_oauth_callback_target(request_target, expected_state) {
        write_http_response(stream, "404 Not Found", "Not found.")?;
        return Ok(None);
    }
    // Read before replying: a socket the browser has already reset may not report it afterwards.
    let local_address = stream
        .local_addr()
        .map_err(|error| format!("read OAuth callback listener address: {error}"))?;
    // The state matched, so the auth code is ours: a browser that closed the socket before reading
    // the confirmation page must not cost the user the authorization (it would be discarded and
    // the flow would only end at the timeout).
    if let Err(error) = write_http_response(
        stream,
        "200 OK",
        "Authorization received. You can close this browser tab and return to Syllepsis.",
    ) {
        tracing::debug!(error = %error, "OAuth callback received; confirmation page not delivered");
    }
    Ok(Some(format!("http://{local_address}{request_target}")))
}

fn is_expected_oauth_callback_target(request_target: &str, expected_state: &str) -> bool {
    let Some((path, query)) = request_target.split_once('?') else {
        return false;
    };
    if path != OAUTH_CALLBACK_PATH {
        return false;
    }
    match parse_query_params(&format!("?{query}")) {
        Ok(params) => params.get("state").map(String::as_str) == Some(expected_state),
        Err(_) => false,
    }
}

fn write_http_response(stream: &mut TcpStream, status: &str, body: &str) -> Result<(), String> {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(response.as_bytes())
        .map_err(|error| format!("write OAuth callback response: {error}"))
}

pub(super) fn parse_query_params(
    url: &str,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let query = url
        .split_once('?')
        .map(|(_, q)| q)
        .or_else(|| url.split_once('#').map(|(_, q)| q))
        .unwrap_or("");
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(key, value)| Ok((percent_decode(key)?, percent_decode(value)?)))
        .collect()
}

pub(super) fn percent_encode(value: &str) -> String {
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

/// Decode `application/x-www-form-urlencoded` text byte-wise. A `%` not followed by two hex
/// digits, or a result that is not UTF-8, is an error (never a panic on a char boundary).
pub(super) fn percent_decode(value: &str) -> Result<String, String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                let high = bytes.get(index + 1).copied().and_then(hex_digit_value);
                let low = bytes.get(index + 2).copied().and_then(hex_digit_value);
                let (Some(high), Some(low)) = (high, low) else {
                    return Err(format!("invalid percent-encoding at byte {index}"));
                };
                decoded.push((high << 4) | low);
                index += 3;
            }
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(decoded).map_err(|_| "percent-decoded value is not valid UTF-8".to_string())
}

fn hex_digit_value(byte: u8) -> Option<u8> {
    (byte as char).to_digit(16).map(|digit| digit as u8)
}
