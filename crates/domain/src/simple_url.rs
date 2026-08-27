//! Minimal URL helper. Avoids the `url` crate (and its ICU/idna tree).
//! Good enough for ingest, plugin routing, and canonicalization.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimpleUrl {
    pub scheme: String,
    pub host: String,
    pub port: Option<u16>,
    pub path: String,
    pub query: String,
    pub raw: String,
}

impl SimpleUrl {
    pub fn parse(input: &str) -> Result<Self, String> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err("empty url".into());
        }
        let (scheme, rest) = if let Some(i) = trimmed.find("://") {
            let s = trimmed[..i].to_ascii_lowercase();
            if s != "http" && s != "https" {
                return Err(format!("unsupported scheme {s}"));
            }
            (s, &trimmed[i + 3..])
        } else {
            return Err("url must include http:// or https://".into());
        };
        let (hostport, pathquery) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => match rest.find('?') {
                Some(i) => (&rest[..i], &rest[i..]),
                None => (rest, ""),
            },
        };
        if hostport.is_empty() {
            return Err("missing host".into());
        }
        let (host, port) = if let Some(stripped) = hostport.strip_prefix('[') {
            // IPv6 literal
            if let Some(end) = stripped.find(']') {
                let h = stripped[..end].to_string();
                let rest = &stripped[end + 1..];
                let p = rest.strip_prefix(':').and_then(|s| s.parse().ok());
                (h, p)
            } else {
                return Err("bad ipv6 host".into());
            }
        } else if let Some(i) = hostport.rfind(':') {
            let h = hostport[..i].to_ascii_lowercase();
            let p = hostport[i + 1..].parse().ok();
            (h, p)
        } else {
            (hostport.to_ascii_lowercase(), None)
        };
        let (path, query) = if let Some(i) = pathquery.find('?') {
            let p = &pathquery[..i];
            let q = pathquery[i + 1..].split('#').next().unwrap_or("");
            (if p.is_empty() { "/".into() } else { p.to_string() }, q.to_string())
        } else {
            let p = pathquery.split('#').next().unwrap_or("");
            (if p.is_empty() { "/".into() } else { p.to_string() }, String::new())
        };
        Ok(Self {
            scheme,
            host,
            port,
            path,
            query,
            raw: trimmed.split('#').next().unwrap_or(trimmed).to_string(),
        })
    }

    pub fn query_pairs(&self) -> Vec<(String, String)> {
        if self.query.is_empty() {
            return Vec::new();
        }
        self.query
            .split('&')
            .filter(|s| !s.is_empty())
            .map(|pair| match pair.split_once('=') {
                Some((k, v)) => (percent_decode(k), percent_decode(v)),
                None => (percent_decode(pair), String::new()),
            })
            .collect()
    }

    pub fn query_param(&self, key: &str) -> Option<String> {
        self.query_pairs()
            .into_iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    }

    pub fn host_without_www(&self) -> &str {
        self.host.strip_prefix("www.").unwrap_or(&self.host)
    }

    pub fn origin_host(&self) -> &str {
        &self.host
    }

    pub fn to_string_canonical(&self) -> String {
        let mut s = format!("{}://{}", self.scheme, self.host);
        if let Some(p) = self.port {
            s.push(':');
            s.push_str(&p.to_string());
        }
        s.push_str(&self.path);
        if !self.query.is_empty() {
            s.push('?');
            s.push_str(&self.query);
        }
        s
    }
}

impl std::fmt::Display for SimpleUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_string_canonical())
    }
}

pub fn percent_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (from_hex(b[i + 1]), from_hex(b[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        if b[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(b[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn from_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Tracking / junk query keys stripped during canonicalization.
pub fn is_tracking_param(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    matches!(
        k.as_str(),
        "utm_source"
            | "utm_medium"
            | "utm_campaign"
            | "utm_term"
            | "utm_content"
            | "fbclid"
            | "gclid"
            | "si"
            | "pp"
            | "feature"
            | "ab_channel"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_youtube() {
        let u = SimpleUrl::parse("https://www.youtube.com/watch?v=dQw4w9wgGcQ&si=abc").unwrap();
        assert_eq!(u.host, "www.youtube.com");
        assert_eq!(u.query_param("v").as_deref(), Some("dQw4w9wgGcQ"));
    }
}
