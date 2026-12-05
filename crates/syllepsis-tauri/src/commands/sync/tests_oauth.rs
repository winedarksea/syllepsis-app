use super::*;

#[test]
fn oauth_callback_listener_reads_loopback_request() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let client = thread::spawn(move || {
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .write_all(
                b"GET /oauth-callback?code=code-123&state=state-123 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
            )
            .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    });

    let (mut stream, _) = listener.accept().unwrap();
    let callback_url = read_oauth_callback_request(&mut stream, "state-123")
        .unwrap()
        .expect("the expected callback is accepted");
    assert!(callback_url.ends_with("/oauth-callback?code=code-123&state=state-123"));
    drop(stream);
    assert!(client.join().unwrap().contains("Authorization received"));
}

#[test]
fn bundled_oauth_callback_ports_are_distinct() {
    let configured: CloudSyncOAuthClientIds =
        serde_json::from_str(include_str!("../../../oauth-client-ids.json")).unwrap();
    let ports = [
        configured.google_drive.callback_port,
        configured.dropbox.callback_port,
        configured.onedrive.callback_port,
    ];
    assert!(ports.iter().all(|port| *port >= 1024));
    assert_ne!(ports[0], ports[1]);
    assert_ne!(ports[0], ports[2]);
    assert_ne!(ports[1], ports[2]);
}

#[test]
fn google_token_exchange_secret_error_names_config_field() {
    let message = token_exchange_error(
        "google_drive",
        reqwest::StatusCode::BAD_REQUEST,
        r#"{"error":"invalid_request","error_description":"client_secret is missing."}"#,
    );

    assert!(message.contains("google_drive.client_secret"));
    assert!(message.contains(GOOGLE_DRIVE_CLIENT_SECRET_ENV_VAR));
    assert!(message.contains(OAUTH_CLIENT_IDS_LOCAL_FILE));
}

/// Send one raw HTTP request to `address` and return the response text.
fn send_raw_http_request(address: std::net::SocketAddr, request: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

#[test]
fn oauth_listener_ignores_stray_requests_and_waits_for_matching_state() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let client = thread::spawn(move || {
        let favicon = send_raw_http_request(address, "GET /favicon.ico HTTP/1.1\r\n\r\n");
        let wrong_state = send_raw_http_request(
            address,
            "GET /oauth-callback?code=c&state=forged HTTP/1.1\r\n\r\n",
        );
        let prefix_path = send_raw_http_request(
            address,
            "GET /oauth-callbackX?code=c&state=expected HTTP/1.1\r\n\r\n",
        );
        // An idle connection that never sends a request must not end the flow either.
        drop(TcpStream::connect(address).unwrap());
        let matching = send_raw_http_request(
            address,
            "GET /oauth-callback?code=c&state=expected HTTP/1.1\r\n\r\n",
        );
        (favicon, wrong_state, prefix_path, matching)
    });

    let outcome =
        receive_oauth_callback(listener, "expected", Duration::from_secs(20), || true).unwrap();
    let OAuthCallbackWaitOutcome::Received(callback_url) = outcome else {
        panic!("expected the matching callback to be received");
    };
    assert!(callback_url.ends_with("/oauth-callback?code=c&state=expected"));
    let (favicon, wrong_state, prefix_path, matching) = client.join().unwrap();
    assert!(favicon.starts_with("HTTP/1.1 404"));
    assert!(wrong_state.starts_with("HTTP/1.1 404"));
    assert!(prefix_path.starts_with("HTTP/1.1 404"));
    assert!(matching.contains("Authorization received"));
}

#[test]
fn superseded_oauth_listener_releases_its_port_for_the_next_attempt() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let attempt_is_current = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let listener_flag = Arc::clone(&attempt_is_current);
    let waiter = thread::spawn(move || {
        receive_oauth_callback(listener, "old", Duration::from_secs(20), || {
            listener_flag.load(std::sync::atomic::Ordering::SeqCst)
        })
    });

    attempt_is_current.store(false, std::sync::atomic::Ordering::SeqCst);
    let rebound = bind_oauth_callback_listener(port).expect("port is released for a reconnect");
    assert_eq!(rebound.local_addr().unwrap().port(), port);
    assert!(matches!(
        waiter.join().unwrap(),
        Ok(OAuthCallbackWaitOutcome::Superseded)
    ));
}

#[test]
fn percent_decode_handles_utf8_plus_and_rejects_malformed_escapes() {
    assert_eq!(percent_decode("a%20b+c").unwrap(), "a b c");
    assert_eq!(percent_decode("caf%C3%A9").unwrap(), "café");
    assert_eq!(percent_decode("é").unwrap(), "é");
    // A multi-byte character right after `%` used to panic slicing a str off a char boundary.
    assert!(percent_decode("%é").is_err());
    assert!(percent_decode("%4é").is_err());
    assert!(percent_decode("%").is_err());
    assert!(percent_decode("%4").is_err());
    assert!(percent_decode("%zz").is_err());
    // Valid escapes that decode to invalid UTF-8 are rejected, not lossily replaced.
    assert!(percent_decode("%FF").is_err());
}

#[test]
fn malformed_callback_query_is_an_error_not_a_panic() {
    assert!(parse_query_params("http://127.0.0.1/oauth-callback?state=%é").is_err());
    let params = parse_query_params("http://127.0.0.1/oauth-callback?code=a%2Fb&state=s").unwrap();
    assert_eq!(params.get("code").map(String::as_str), Some("a/b"));
}
