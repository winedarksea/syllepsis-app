//! Which OpenAI-compatible endpoints may receive the API key and note text.
//!
//! Plain `http://` is allowed only for hosts that never leave this machine or the local network
//! (self-hosted model servers); anything else must use `https://` so the bearer key and the note
//! text are not sent in cleartext across the internet. Enforced at save time, at request time,
//! and on every redirect hop.

use std::net::{Ipv4Addr, Ipv6Addr};

use reqwest::blocking::Client;
use reqwest::redirect::{Attempt, Policy};
use reqwest::Url;

use super::config::MAX_REDIRECT_HOPS;

/// Reject a base URL that would send credentials over plain http to a non-local host.
pub(super) fn validate_openai_compatible_base_url(base_url: &str) -> Result<(), String> {
    let parsed = Url::parse(base_url.trim())
        .map_err(|e| format!("OpenAI-compatible base URL is not a valid URL: {e}"))?;
    if url_is_https_or_local_network_http(&parsed) {
        return Ok(());
    }
    match parsed.scheme() {
        "http" => Err(format!(
            "OpenAI-compatible base URL must use https:// for {}: plain http:// is allowed only \
             for this computer or the local network (localhost, 127.x, private 10.x / 172.16-31.x \
             / 192.168.x, link-local, .local names, IPv6 fc00::/7)",
            parsed.host_str().unwrap_or("this host")
        )),
        scheme => Err(format!(
            "OpenAI-compatible base URL must use https:// (got {scheme}://)"
        )),
    }
}

pub(super) fn url_is_https_or_local_network_http(url: &Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => url
            .host_str()
            .is_some_and(host_is_loopback_or_local_network),
        _ => false,
    }
}

/// `host` as `Url::host_str` returns it: IPv6 literals are bracketed, IPv4 literals are already
/// normalized to dotted decimal, domain names are lowercased.
fn host_is_loopback_or_local_network(host: &str) -> bool {
    if let Some(ipv6_literal) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        return ipv6_literal
            .parse::<Ipv6Addr>()
            .is_ok_and(ipv6_is_loopback_or_local_network);
    }
    if let Ok(ipv4) = host.parse::<Ipv4Addr>() {
        return ipv4_is_loopback_or_local_network(ipv4);
    }
    let domain = host.trim_end_matches('.').to_ascii_lowercase();
    domain == "localhost" || domain.ends_with(".local")
}

fn ipv4_is_loopback_or_local_network(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_private() || ip.is_link_local()
}

fn ipv6_is_loopback_or_local_network(ip: Ipv6Addr) -> bool {
    if let Some(mapped_ipv4) = ip.to_ipv4_mapped() {
        return ipv4_is_loopback_or_local_network(mapped_ipv4);
    }
    let first_segment = ip.segments()[0];
    let is_unique_local = first_segment & 0xfe00 == 0xfc00; // fc00::/7
    let is_link_local = first_segment & 0xffc0 == 0xfe80; // fe80::/10
    ip.is_loopback() || is_unique_local || is_link_local
}

/// Follow a redirect only to an endpoint the same policy would accept as a base URL, so an https
/// server cannot bounce the key or the note text to a plain-http public host.
fn redirect_policy_refusing_plaintext_public_hosts() -> Policy {
    Policy::custom(|attempt: Attempt| {
        if attempt.previous().len() >= MAX_REDIRECT_HOPS {
            return attempt.error("too many redirects");
        }
        if url_is_https_or_local_network_http(attempt.url()) {
            attempt.follow()
        } else {
            attempt.error("refused a redirect to a plain-http host outside the local network")
        }
    })
}

/// HTTP client for every cloud LLM request: bounded by `timeout` and redirect-policed.
pub(super) fn build_cloud_llm_http_client(
    timeout: std::time::Duration,
    purpose: &str,
) -> Result<Client, String> {
    Client::builder()
        .timeout(timeout)
        .redirect(redirect_policy_refusing_plaintext_public_hosts())
        .build()
        .map_err(|e| format!("create {purpose} HTTP client: {e}"))
}
