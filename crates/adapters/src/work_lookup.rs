use crate::quoting::spawn_command;
use domain::{CharacterHit, WorkCandidate};
use ports::*;
use std::path::PathBuf;

fn curl_bin() -> Option<PathBuf> {
    crate::curl_fetch::CurlFetcher::detect(0, 3).map(|c| c.curl)
}

fn curl_get(url: &str) -> Result<String, String> {
    let curl = curl_bin().ok_or_else(|| "curl missing".to_string())?;
    let args = ["-sS", "--max-time", "20", "-A", "HoardVault/0.1", url];
    let out = spawn_command(&curl, &args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

fn curl_post_json(url: &str, body: &str) -> Result<String, String> {
    let curl = curl_bin().ok_or_else(|| "curl missing".to_string())?;
    let args = [
        "-sS".to_string(),
        "--max-time".into(),
        "20".into(),
        "-A".into(),
        "HoardVault/0.1".into(),
        "-H".into(),
        "Content-Type: application/json".into(),
        "-d".into(),
        body.to_string(),
        url.to_string(),
    ];
    let out = spawn_command(&curl, &args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

pub struct VndbSteamWorkLookup {
    pub enabled_flag: bool,
}

impl Default for VndbSteamWorkLookup {
    fn default() -> Self {
        Self {
            enabled_flag: curl_bin().is_some(),
        }
    }
}

impl WorkLookup for VndbSteamWorkLookup {
    fn enabled(&self) -> bool {
        self.enabled_flag
    }
    fn lookup(&self, title: &str, _hints: &[String]) -> BoxFuture<'_, Result<Vec<WorkCandidate>, String>> {
        let title = title.to_string();
        let enabled = self.enabled_flag;
        bf(async move {
            if !enabled {
                return Ok(Vec::new());
            }
            tokio::task::spawn_blocking(move || lookup_sync(&title))
                .await
                .map_err(|e| e.to_string())?
        })
    }
}

fn lookup_sync(title: &str) -> Result<Vec<WorkCandidate>, String> {
    let mut out = Vec::new();
    // VNDB kana API
    let body = serde_json::json!({
        "filters": ["search", "=", title],
        "fields": "id, title, alttitle",
        "results": 5
    });
    if let Ok(raw) = curl_post_json("https://api.vndb.org/kana/vn", &body.to_string()) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(arr) = v.get("results").and_then(|r| r.as_array()) {
                for r in arr.iter().take(5) {
                    let id = r.get("id").and_then(|x| x.as_str()).unwrap_or("");
                    let t = r
                        .get("title")
                        .and_then(|x| x.as_str())
                        .unwrap_or(title)
                        .to_string();
                    out.push(WorkCandidate {
                        title: t,
                        product_url: Some(format!("https://vndb.org/{id}")),
                        source: "vndb".into(),
                        confidence: 0.6,
                        extra_id: Some(id.to_string()),
                    });
                }
            }
        }
    }
    if out.len() < 5 {
        let q = domain::percent_encode(title);
        let url = format!("https://store.steampowered.com/api/storesearch/?term={q}&l=en&cc=US");
        if let Ok(raw) = curl_get(&url) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(arr) = v.get("items").and_then(|r| r.as_array()) {
                    for r in arr.iter().take(3) {
                        let id = r.get("id").and_then(|x| x.as_u64()).unwrap_or(0);
                        let t = r
                            .get("name")
                            .and_then(|x| x.as_str())
                            .unwrap_or(title)
                            .to_string();
                        out.push(WorkCandidate {
                            title: t,
                            product_url: Some(format!("https://store.steampowered.com/app/{id}")),
                            source: "steam".into(),
                            confidence: 0.5,
                            extra_id: Some(id.to_string()),
                        });
                    }
                }
            }
        }
    }
    out.truncate(5);
    Ok(out)
}

pub struct VndbCharacterLookup {
    pub enabled_flag: bool,
}

impl Default for VndbCharacterLookup {
    fn default() -> Self {
        Self {
            enabled_flag: curl_bin().is_some(),
        }
    }
}

impl CharacterLookup for VndbCharacterLookup {
    fn enabled(&self) -> bool {
        self.enabled_flag
    }
    fn lookup(&self, work_id_or_url: &str) -> BoxFuture<'_, Result<Vec<CharacterHit>, String>> {
        let key = work_id_or_url.to_string();
        let enabled = self.enabled_flag;
        bf(async move {
            if !enabled {
                return Ok(Vec::new());
            }
            tokio::task::spawn_blocking(move || chars_sync(&key))
                .await
                .map_err(|e| e.to_string())?
        })
    }
}

fn chars_sync(work: &str) -> Result<Vec<CharacterHit>, String> {
    let id = work
        .rsplit('/')
        .next()
        .unwrap_or(work)
        .trim()
        .to_string();
    if !id.starts_with('v') {
        return Ok(Vec::new());
    }
    let body = serde_json::json!({
        "filters": ["vn", "=", ["id", "=", id]],
        "fields": "id, name, original, role, image.url",
        "results": 12
    });
    let raw = curl_post_json("https://api.vndb.org/kana/character", &body.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    if let Some(arr) = v.get("results").and_then(|r| r.as_array()) {
        for r in arr.iter().take(8) {
            out.push(CharacterHit {
                name: r
                    .get("name")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                name_original: r
                    .get("original")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                role: r
                    .get("role")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                portrait_url: r
                    .pointer("/image/url")
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string()),
                source: "vndb".into(),
                confidence: 0.7,
                look_notes: String::new(),
            });
        }
    }
    Ok(out)
}
