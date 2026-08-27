use crate::quoting::spawn_command;
use ports::*;
use std::path::PathBuf;
use std::time::Duration;

/// Polite HTTP GET via `curl` subprocess (Windows 10+ ships curl.exe).
/// Optional: if curl is missing, enabled() is false and the app still starts.
pub struct CurlFetcher {
    pub curl: PathBuf,
    pub user_agent: String,
    pub delay_ms: u64,
    pub max_redirects: u32,
}

impl CurlFetcher {
    pub fn detect(delay_ms: u64, max_redirects: u32) -> Option<Self> {
        let curl = which("curl").or_else(|| which("curl.exe"))?;
        Some(Self {
            curl,
            user_agent: "HoardVault/0.1 (local catalog; user-initiated)".into(),
            delay_ms,
            max_redirects,
        })
    }
}

fn which(name: &str) -> Option<PathBuf> {
    if let Ok(p) = std::env::var("HOARDVAULT_CURL") {
        let pb = PathBuf::from(p);
        if pb.exists() {
            return Some(pb);
        }
    }
    let path = std::env::var("PATH").unwrap_or_default();
    let sep = if cfg!(windows) { ';' } else { ':' };
    for dir in path.split(sep) {
        let p = PathBuf::from(dir).join(name);
        if p.exists() {
            return Some(p);
        }
        if cfg!(windows) {
            let p2 = PathBuf::from(dir).join(format!("{name}.exe"));
            if p2.exists() {
                return Some(p2);
            }
        }
    }
    None
}

impl Fetcher for CurlFetcher {
    fn enabled(&self) -> bool {
        true
    }
    fn get(&self, req: FetchRequest) -> BoxFuture<'_, Result<FetchResponse, String>> {
        let curl = self.curl.clone();
        let ua = self.user_agent.clone();
        let delay = self.delay_ms;
        let max_redirs = self.max_redirects;
        bf(async move {
            if delay > 0 {
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
            let args = vec![
                "-sS".to_string(),
                "-L".into(),
                "--max-redirs".into(),
                max_redirs.to_string(),
                "--max-time".into(),
                req.timeout_secs.to_string(),
                "--max-filesize".into(),
                req.max_bytes.to_string(),
                "-A".into(),
                ua,
                "-D".into(),
                "-".into(),
                "--output".into(),
                "-".into(),
                req.url.clone(),
            ];
            let out = tokio::task::spawn_blocking(move || {
                spawn_command(&curl, &args)
                    .output()
                    .map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| e.to_string())??;
            if !out.status.success() {
                return Err(format!(
                    "curl {}: {}",
                    out.status,
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
            // headers then body: curl -D - prints headers then body on stdout
            let (headers_raw, body) = split_headers_body(&out.stdout);
            let mut status = 200u16;
            let mut content_type = String::new();
            let mut headers = Vec::new();
            let mut final_url = req.url.clone();
            for line in headers_raw.lines() {
                let line = line.trim_end_matches('\r');
                if line.to_ascii_uppercase().starts_with("HTTP/") {
                    if let Some(code) = line.split_whitespace().nth(1) {
                        if let Ok(n) = code.parse() {
                            status = n;
                        }
                    }
                } else if let Some((k, v)) = line.split_once(':') {
                    let k = k.trim().to_ascii_lowercase();
                    let v = v.trim().to_string();
                    if k == "content-type" {
                        content_type = v.clone();
                    }
                    if k == "location" {
                        final_url = v.clone();
                    }
                    headers.push((k, v));
                }
            }
            Ok(FetchResponse {
                status,
                final_url,
                content_type,
                body,
                headers,
            })
        })
    }
}

fn split_headers_body(raw: &[u8]) -> (String, Vec<u8>) {
    // last header block before body
    if let Some(idx) = find_double_crlf(raw) {
        let headers = String::from_utf8_lossy(&raw[..idx]).into_owned();
        let body = raw[idx..].to_vec();
        let body = if body.starts_with(b"\r\n\r\n") {
            body[4..].to_vec()
        } else if body.starts_with(b"\n\n") {
            body[2..].to_vec()
        } else {
            body
        };
        (headers, body)
    } else {
        (String::new(), raw.to_vec())
    }
}

fn find_double_crlf(raw: &[u8]) -> Option<usize> {
    raw.windows(4)
        .rposition(|w| w == b"\r\n\r\n")
        .or_else(|| raw.windows(2).rposition(|w| w == b"\n\n"))
}
