use crate::policy::{Domain, NetworkPolicy};
use millet_sandbox::Limits;
use std::io::{Read, Write};
use std::net::TcpStream;

const MAX_REDIRECTS: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchResponse {
    pub url: String,
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

#[derive(Debug)]
pub enum FetchError {
    Disabled,
    Denied { host: String },
    BadUrl,
    UnsupportedScheme,
    RedirectDenied { host: String },
    Http(String),
    TooLarge,
    Timeout,
    Io(std::io::Error),
}

impl From<std::io::Error> for FetchError {
    fn from(value: std::io::Error) -> Self {
        if value.kind() == std::io::ErrorKind::TimedOut {
            Self::Timeout
        } else {
            Self::Io(value)
        }
    }
}

struct UrlParts {
    scheme: Scheme,
    host: String,
    port: u16,
    path_query: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scheme {
    Http,
    Https,
}

// Invariant: network I/O runs only after NetworkPolicy::allows for the request host.
pub fn fetch(policy: &NetworkPolicy, url: &str, limits: Limits) -> Result<FetchResponse, FetchError> {
    if matches!(policy, NetworkPolicy::Disabled) {
        return Err(FetchError::Disabled);
    }
    let mut current = url.trim().to_owned();
    if current.is_empty() {
        return Err(FetchError::BadUrl);
    }
    for _ in 0..=MAX_REDIRECTS {
        let parts = parse_url(&current)?;
        let domain = Domain::new(&parts.host).ok_or(FetchError::BadUrl)?;
        if !policy.allows(&domain) {
            return Err(FetchError::Denied {
                host: parts.host.clone(),
            });
        }
        let response = match parts.scheme {
            Scheme::Http => fetch_http(&parts, &current, limits)?,
            Scheme::Https => fetch_https(&parts, &current, limits)?,
        };
        if (300..400).contains(&response.status) {
            let Some(loc) = header_value(&response.headers, "location") else {
                return Ok(response.into_public(current));
            };
            current = validate_redirect(&parts, &current, &loc, policy)?;
            continue;
        }
        return Ok(response.into_public(current));
    }
    Err(FetchError::Http("too many redirects".into()))
}

struct RawResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl RawResponse {
    fn into_public(self, url: String) -> FetchResponse {
        FetchResponse {
            url,
            status: self.status,
            content_type: header_value(&self.headers, "content-type"),
            body: self.body,
        }
    }
}

fn fetch_http(parts: &UrlParts, url: &str, limits: Limits) -> Result<RawResponse, FetchError> {
    let addr = format!("{}:{}", parts.host, parts.port);
    let mut stream = TcpStream::connect(addr)?;
    stream.set_read_timeout(Some(limits.timeout))?;
    stream.set_write_timeout(Some(limits.timeout))?;
    let request = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: millet.ai/0.1\r\nAccept: */*\r\nConnection: close\r\n\r\n",
        parts.path_query, parts.host
    );
    stream.write_all(request.as_bytes())?;
    read_http_response(&mut stream, limits.max_output, url)
}

fn fetch_https(parts: &UrlParts, url: &str, limits: Limits) -> Result<RawResponse, FetchError> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(limits.timeout)
        .timeout_read(limits.timeout)
        .redirects(0)
        .build();
    let response = agent.get(url).call().map_err(|e| FetchError::Http(e.to_string()))?;
    let status = response.status();
    let content_type = response.header("content-type").map(str::to_owned);
    let mut headers = Vec::new();
    if let Some(ct) = content_type.clone() {
        headers.push(("content-type".into(), ct));
    }
    if let Some(loc) = response.header("location") {
        headers.push(("location".into(), loc.to_owned()));
    }
    let mut body = Vec::new();
    response
        .into_reader()
        .take(limits.max_output as u64 + 1)
        .read_to_end(&mut body)
        .map_err(FetchError::from)?;
    if body.len() > limits.max_output {
        return Err(FetchError::TooLarge);
    }
    let _ = parts;
    Ok(RawResponse {
        status,
        headers,
        body,
    })
}

fn read_http_response(
    stream: &mut impl Read,
    max_output: usize,
    _url: &str,
) -> Result<RawResponse, FetchError> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.len() > max_output + 8192 {
                    return Err(FetchError::TooLarge);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {
                if buf.is_empty() {
                    return Err(FetchError::Timeout);
                }
                break;
            }
            Err(e) => return Err(e.into()),
        }
    }
    let split = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| FetchError::Http("missing header terminator".into()))?;
    let header_bytes = &buf[..split];
    let body = buf[split + 4..].to_vec();
    if body.len() > max_output {
        return Err(FetchError::TooLarge);
    }
    let header_text = String::from_utf8_lossy(header_bytes);
    let mut lines = header_text.split("\r\n");
    let status_line = lines.next().ok_or_else(|| FetchError::Http("empty status".into()))?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| FetchError::Http(format!("bad status line: {status_line}")))?;
    let mut headers = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_owned()));
        }
    }
    Ok(RawResponse {
        status,
        headers,
        body,
    })
}

fn header_value(headers: &[(String, String)], name: &str) -> Option<String> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.clone())
}

fn parse_url(url: &str) -> Result<UrlParts, FetchError> {
    let (scheme, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (Scheme::Https, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (Scheme::Http, rest)
    } else {
        return Err(FetchError::UnsupportedScheme);
    };
    if rest.is_empty() || rest.contains(' ') {
        return Err(FetchError::BadUrl);
    }
    let (authority, path) = match rest.split_once('/') {
        Some((auth, path)) => (auth, format!("/{path}")),
        None => (rest, "/".to_owned()),
    };
    let (authority, query_path) = match path.split_once('#') {
        Some((p, _)) => (authority, p.to_owned()),
        None => (authority, path),
    };
    if authority.contains('@') {
        return Err(FetchError::BadUrl);
    }
    let (host, port) = if let Some(host) = authority.strip_prefix('[') {
        let end = host.find(']').ok_or(FetchError::BadUrl)?;
        let host_name = host[..end].to_owned();
        let rest = &host[end + 1..];
        let port = if let Some(p) = rest.strip_prefix(':') {
            p.parse().map_err(|_| FetchError::BadUrl)?
        } else if rest.is_empty() {
            default_port(scheme)
        } else {
            return Err(FetchError::BadUrl);
        };
        (host_name, port)
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        if host.contains(':') {
            return Err(FetchError::BadUrl);
        }
        (
            host.to_ascii_lowercase(),
            port.parse().map_err(|_| FetchError::BadUrl)?,
        )
    } else {
        (authority.to_ascii_lowercase(), default_port(scheme))
    };
    if host.is_empty() {
        return Err(FetchError::BadUrl);
    }
    Ok(UrlParts {
        scheme,
        host,
        port,
        path_query: query_path,
    })
}

fn default_port(scheme: Scheme) -> u16 {
    match scheme {
        Scheme::Http => 80,
        Scheme::Https => 443,
    }
}

fn resolve_redirect(current: &str, parts: &UrlParts, location: &str) -> Result<String, FetchError> {
    let loc = location.trim();
    if loc.starts_with("http://") || loc.starts_with("https://") {
        return Ok(loc.to_owned());
    }
    if loc.starts_with("//") {
        let scheme = match parts.scheme {
            Scheme::Http => "http:",
            Scheme::Https => "https:",
        };
        return Ok(format!("{scheme}{loc}"));
    }
    if loc.starts_with('/') {
        let scheme = match parts.scheme {
            Scheme::Http => "http",
            Scheme::Https => "https",
        };
        return Ok(format!("{scheme}://{}{}", parts.host, loc));
    }
    let base = current
        .rsplit_once('/')
        .map(|(b, _)| b)
        .unwrap_or(current);
    Ok(format!("{base}/{loc}"))
}

fn validate_redirect(
    from: &UrlParts,
    current: &str,
    location: &str,
    policy: &NetworkPolicy,
) -> Result<String, FetchError> {
    let next = resolve_redirect(current, from, location)?;
    let next_parts = parse_url(&next)?;
    if from.scheme == Scheme::Https && next_parts.scheme == Scheme::Http {
        return Err(FetchError::RedirectDenied {
            host: next_parts.host,
        });
    }
    let next_domain = Domain::new(&next_parts.host).ok_or(FetchError::BadUrl)?;
    if !policy.allows(&next_domain) {
        return Err(FetchError::RedirectDenied {
            host: next_parts.host,
        });
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;
    use std::thread;

    fn policy_allow(host: &str) -> NetworkPolicy {
        NetworkPolicy::ExplicitAllow(vec![Domain::new(host).unwrap()])
    }

    #[test]
    fn disabled_blocks_all_fetches() {
        let err = fetch(
            &NetworkPolicy::Disabled,
            "http://example.com/",
            Limits::default(),
        )
        .unwrap_err();
        assert!(matches!(err, FetchError::Disabled));
    }

    #[test]
    fn denied_host_is_blocked() {
        let err = fetch(
            &policy_allow("docs.rs"),
            "http://example.com/",
            Limits::default(),
        )
        .unwrap_err();
        assert!(matches!(err, FetchError::Denied { .. }));
    }

    #[test]
    fn local_http_allow_returns_body() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let body = b"ok-millet";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(resp.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
        });
        let url = format!("http://127.0.0.1:{}/ping", addr.port());
        let got = fetch(&policy_allow("127.0.0.1"), &url, Limits::default()).unwrap();
        assert_eq!(got.status, 200);
        assert_eq!(got.body, b"ok-millet");
        assert_eq!(got.content_type.as_deref(), Some("text/plain"));
    }

    #[test]
    fn redirect_to_denied_host_fails() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let resp = "HTTP/1.1 302 Found\r\nLocation: http://evil.example/\r\nConnection: close\r\n\r\n";
            stream.write_all(resp.as_bytes()).unwrap();
        });
        let url = format!("http://127.0.0.1:{}/go", addr.port());
        let err = fetch(&policy_allow("127.0.0.1"), &url, Limits::default()).unwrap_err();
        assert!(matches!(err, FetchError::RedirectDenied { .. }));
    }

    #[test]
    fn https_to_http_redirect_is_denied() {
        let from = parse_url("https://docs.rs/crate").unwrap();
        let err = validate_redirect(
            &from,
            "https://docs.rs/crate",
            "http://docs.rs/crate",
            &policy_allow("docs.rs"),
        )
        .unwrap_err();
        assert!(matches!(err, FetchError::RedirectDenied { .. }));
    }

    #[test]
    fn redirect_to_allowed_subdomain_is_permitted() {
        let from = parse_url("https://docs.rs/").unwrap();
        let next = validate_redirect(
            &from,
            "https://docs.rs/",
            "https://static.docs.rs/pkg",
            &policy_allow("docs.rs"),
        )
        .unwrap();
        assert_eq!(next, "https://static.docs.rs/pkg");
    }
}
