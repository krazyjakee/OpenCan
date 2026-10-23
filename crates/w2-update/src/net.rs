//! HTTPS through rustls, trusting the operating system's certificates.
use std::io::Read;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

fn agent(agent: &str, redirects: u32) -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::Rustls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .user_agent(agent)
        .http_status_as_error(false)
        .max_redirects(redirects)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        // A stalled transfer fails instead of hanging the dialog forever.
        .timeout_recv_body(Some(Duration::from_secs(600)))
        .build()
        .into()
}

fn failed(url: &str, error: impl std::fmt::Display) -> String {
    let host = url.split('/').nth(2).unwrap_or(url);
    format!("Could not reach {host}: {error}")
}

/// Where `url` redirects to, or `None` when it answers without a redirect.
pub(crate) fn redirect(url: &str, agent_name: &str) -> Result<Option<String>, String> {
    let response = agent(agent_name, 0)
        .get(url)
        .call()
        .map_err(|error| failed(url, error))?;
    let status = response.status().as_u16();
    if !(300..400).contains(&status) {
        // A private repository answers 404 to everyone without a login.
        return match status {
            200 | 404 => Ok(None),
            _ => Err(failed(url, format!("HTTP {status}"))),
        };
    }
    response
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .map(|value| Some(value.to_owned()))
        .ok_or_else(|| failed(url, "a redirect without a location"))
}

/// The body of `url`, following redirects, refusing more than `limit` bytes.
pub(crate) fn get(
    url: &str,
    agent_name: &str,
    limit: u64,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<Vec<u8>, String> {
    let mut response = agent(agent_name, 10)
        .get(url)
        .call()
        .map_err(|error| failed(url, error))?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(failed(url, format!("HTTP {status}")));
    }
    let total = response.body().content_length();
    if total.is_some_and(|total| total > limit) {
        return Err(failed(url, "the file is larger than expected"));
    }
    let mut reader = response.body_mut().with_config().limit(limit).reader();
    let mut bytes = Vec::with_capacity(total.unwrap_or(0) as usize);
    let mut chunk = vec![0; 64 * 1024];
    loop {
        let read = reader
            .read(&mut chunk)
            .map_err(|error| failed(url, error))?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
        progress(bytes.len() as u64, total);
    }
    if total.is_some_and(|total| total != bytes.len() as u64) {
        return Err(failed(url, "the download ended early"));
    }
    Ok(bytes)
}
