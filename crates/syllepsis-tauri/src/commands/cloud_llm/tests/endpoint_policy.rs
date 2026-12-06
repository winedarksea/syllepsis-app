//! Which base URLs may receive the bearer key and note text.

use std::time::Duration;

use crate::commands::cloud_llm::endpoint_policy::{
    build_cloud_llm_http_client, validate_openai_compatible_base_url,
};

#[test]
fn https_is_required_except_for_loopback_and_local_network_hosts() {
    let allowed = [
        "https://api.example.com/v1",
        "https://8.8.8.8/v1",
        "http://localhost:8080/v1",
        "http://LOCALHOST:8080/v1",
        "http://localhost.:8080/v1",
        "http://127.0.0.1:11434/v1",
        "http://127.5.6.7/v1",
        "http://[::1]:8080/v1",
        "http://10.0.0.5/v1",
        "http://172.16.0.1/v1",
        "http://172.31.255.254/v1",
        "http://192.168.1.20:1234/v1",
        "http://169.254.10.10/v1",
        "http://[fe80::1]/v1",
        "http://[fc00::1]/v1",
        "http://[fd12:3456::1]/v1",
        "http://[::ffff:192.168.1.2]/v1",
        "http://gpu-box.local:8000/v1",
    ];
    let refused = [
        "http://api.example.com/v1",
        "http://8.8.8.8/v1",
        "http://172.32.0.1/v1",
        "http://172.15.255.255/v1",
        "http://192.169.0.1/v1",
        "http://0.0.0.0/v1",
        "http://[2001:db8::1]/v1",
        "http://[::ffff:8.8.8.8]/v1",
        "http://localhost.example.com/v1",
        "http://evil.local.example.com/v1",
        "ftp://localhost/v1",
        "not a url",
    ];

    for base_url in allowed {
        assert!(
            validate_openai_compatible_base_url(base_url).is_ok(),
            "{base_url} should be allowed"
        );
    }
    for base_url in refused {
        assert!(
            validate_openai_compatible_base_url(base_url).is_err(),
            "{base_url} should be refused"
        );
    }
}

/// A loopback server that answers every request with a 302 to `location`.
fn spawn_loopback_redirect_server(location: &str) -> String {
    super::spawn_loopback_server_with_fixed_response(format!(
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\n\
         Connection: close\r\n\r\n"
    ))
}

fn error_chain_text(error: &(dyn std::error::Error + 'static)) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(" | ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

#[test]
fn redirect_to_plain_http_public_host_is_refused_before_the_bearer_key_is_resent() {
    // 203.0.113.0/24 is a public (documentation) range: not loopback, private or link-local.
    let redirecting_base_url = spawn_loopback_redirect_server("http://203.0.113.10/v1/models");
    let client = build_cloud_llm_http_client(Duration::from_secs(5), "redirect test").unwrap();

    let error = client
        .get(format!("{redirecting_base_url}/models"))
        .bearer_auth("sk-must-not-leak")
        .send()
        .unwrap_err();

    assert!(
        error.is_redirect(),
        "expected a redirect refusal, got {error:?}"
    );
    assert!(
        error_chain_text(&error).contains("refused a redirect to a plain-http host"),
        "unexpected error: {}",
        error_chain_text(&error)
    );
}

#[test]
fn redirect_to_a_loopback_http_host_is_still_followed() {
    let model_list_base_url = super::spawn_loopback_model_list_server();
    let redirecting_base_url =
        spawn_loopback_redirect_server(&format!("{model_list_base_url}/models"));
    let client = build_cloud_llm_http_client(Duration::from_secs(5), "redirect test").unwrap();

    let response = client
        .get(format!("{redirecting_base_url}/models"))
        .send()
        .unwrap();

    assert!(response.status().is_success());
    assert!(response.text().unwrap().contains("loopback-model"));
}
