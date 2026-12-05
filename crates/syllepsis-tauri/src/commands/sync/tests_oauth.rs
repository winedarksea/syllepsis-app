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
    let callback_url = read_oauth_callback_request(&mut stream).unwrap();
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
