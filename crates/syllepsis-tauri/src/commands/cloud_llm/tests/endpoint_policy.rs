//! Which base URLs may receive the bearer key and note text.

use crate::commands::cloud_llm::endpoint_policy::validate_openai_compatible_base_url;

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
