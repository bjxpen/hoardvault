//! App config. Default inference adapters are `none`. Bind 127.0.0.1.
//! Parsed from a small TOML subset so the core does not depend on a TOML crate.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub bind: String,
    pub port: u16,
    pub data_dir: PathBuf,
    pub max_scrape_images: u32,
    pub shared_secret: String,
    pub llm_adapter: String,
    pub vlm_adapter: String,
    pub asr_adapter: String,
    pub openai_base_url: String,
    pub openai_api_key: String,
    pub openai_llm_model: String,
    pub openai_vlm_model: String,
    pub openai_asr_model: String,
    pub cli_llm_cmd: String,
    pub cli_vlm_cmd: String,
    pub cli_asr_cmd: String,
    pub yt_dlp: String,
    pub ffmpeg: String,
    pub playwright_sidecar: String,
    pub enable_enrichment: bool,
    pub fetch_max_bytes: u64,
    pub fetch_timeout_secs: u64,
    pub fetch_delay_ms: u64,
    pub fetch_max_redirects: u32,
    pub job_max_pages: u32,
    pub job_max_lookups: u32,
    pub job_timeout_secs: u64,
    pub store_analysis_frames: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1".into(),
            port: 8765,
            data_dir: PathBuf::from("data"),
            max_scrape_images: 5,
            shared_secret: String::new(),
            llm_adapter: "none".into(),
            vlm_adapter: "none".into(),
            asr_adapter: "none".into(),
            openai_base_url: "http://127.0.0.1:11434/v1".into(),
            openai_api_key: String::new(),
            openai_llm_model: "llama3.2".into(),
            openai_vlm_model: "llava".into(),
            openai_asr_model: String::new(),
            cli_llm_cmd: String::new(),
            cli_vlm_cmd: String::new(),
            cli_asr_cmd: String::new(),
            yt_dlp: String::new(),
            ffmpeg: String::new(),
            playwright_sidecar: String::new(),
            enable_enrichment: true,
            fetch_max_bytes: 5_000_000,
            fetch_timeout_secs: 30,
            fetch_delay_ms: 200,
            fetch_max_redirects: 5,
            job_max_pages: 8,
            job_max_lookups: 5,
            job_timeout_secs: 120,
            store_analysis_frames: false,
        }
    }
}

impl Config {
    pub fn from_env_and_file(path: Option<&Path>) -> Result<Self, String> {
        let mut cfg = Self::default();
        if let Some(p) = path {
            if p.exists() {
                let text = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
                apply_toml_subset(&mut cfg, &text)?;
            }
        } else {
            let default = PathBuf::from("config.toml");
            if default.exists() {
                let text = std::fs::read_to_string(&default).map_err(|e| e.to_string())?;
                apply_toml_subset(&mut cfg, &text)?;
            }
        }
        apply_env(&mut cfg);
        Ok(cfg)
    }

    pub fn listen_addr(&self) -> String {
        format!("{}:{}", self.bind, self.port)
    }

    pub fn images_dir(&self) -> PathBuf {
        self.data_dir.join("images")
    }
    pub fn thumbs_dir(&self) -> PathBuf {
        self.data_dir.join("thumbs")
    }
    pub fn sessions_dir(&self) -> PathBuf {
        self.data_dir.join("sessions")
    }
    pub fn temp_dir(&self) -> PathBuf {
        self.data_dir.join("temp")
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }
    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("hoardvault.db")
    }

    pub fn ensure_dirs(&self) -> Result<(), String> {
        for d in [
            self.data_dir.clone(),
            self.images_dir(),
            self.thumbs_dir(),
            self.sessions_dir(),
            self.temp_dir(),
            self.logs_dir(),
        ] {
            std::fs::create_dir_all(&d).map_err(|e| format!("mkdir {}: {e}", d.display()))?;
        }
        Ok(())
    }

    pub fn tool_path(value: &str) -> Option<PathBuf> {
        let t = value.trim();
        if t.is_empty() {
            None
        } else {
            Some(PathBuf::from(t))
        }
    }
}

fn apply_env(cfg: &mut Config) {
    if let Ok(v) = std::env::var("HOARDVAULT_BIND") {
        if !v.is_empty() {
            cfg.bind = v;
        }
    }
    if let Ok(v) = std::env::var("HOARDVAULT_PORT") {
        if let Ok(p) = v.parse() {
            cfg.port = p;
        }
    }
    if let Ok(v) = std::env::var("HOARDVAULT_DATA_DIR") {
        if !v.is_empty() {
            cfg.data_dir = PathBuf::from(v);
        }
    }
    if let Ok(v) = std::env::var("HOARDVAULT_SECRET") {
        cfg.shared_secret = v;
    }
    if let Ok(v) = std::env::var("HOARDVAULT_MAX_SCRAPE_IMAGES") {
        if let Ok(n) = v.parse() {
            cfg.max_scrape_images = n;
        }
    }
}

/// Tiny TOML subset: `key = "str"` / `key = 1` / `key = true`, dotted keys, `#` comments.
fn apply_toml_subset(cfg: &mut Config, text: &str) -> Result<(), String> {
    let mut section = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = if section.is_empty() {
            k.trim().to_string()
        } else {
            format!("{}.{}", section, k.trim())
        };
        let val = unquote(v.trim());
        set_key(cfg, &key, &val);
    }
    Ok(())
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    if (v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')) {
        v[1..v.len() - 1].to_string()
    } else {
        v.split('#').next().unwrap_or(v).trim().to_string()
    }
}

fn set_key(cfg: &mut Config, key: &str, val: &str) {
    let k = key.replace('_', "-");
    match k.as_str() {
        "bind" => cfg.bind = val.to_string(),
        "port" => {
            if let Ok(p) = val.parse() {
                cfg.port = p;
            }
        }
        "data-dir" | "data_dir" => cfg.data_dir = PathBuf::from(val),
        "max-scrape-images" | "max_scrape_images" => {
            if let Ok(n) = val.parse() {
                cfg.max_scrape_images = n;
            }
        }
        "shared-secret" | "shared_secret" => cfg.shared_secret = val.to_string(),
        "inference.llm" | "llm-adapter" | "llm_adapter" => cfg.llm_adapter = val.to_string(),
        "inference.vlm" | "vlm-adapter" | "vlm_adapter" => cfg.vlm_adapter = val.to_string(),
        "inference.asr" | "asr-adapter" | "asr_adapter" => cfg.asr_adapter = val.to_string(),
        "inference.openai_http.base_url" | "openai-base-url" => {
            cfg.openai_base_url = val.to_string()
        }
        "inference.openai_http.api_key" | "openai-api-key" => cfg.openai_api_key = val.to_string(),
        "inference.openai_http.llm_model" => cfg.openai_llm_model = val.to_string(),
        "inference.openai_http.vlm_model" => cfg.openai_vlm_model = val.to_string(),
        "inference.openai_http.asr_model" => cfg.openai_asr_model = val.to_string(),
        "inference.cli.llm_cmd" => cfg.cli_llm_cmd = val.to_string(),
        "inference.cli.vlm_cmd" => cfg.cli_vlm_cmd = val.to_string(),
        "inference.cli.asr_cmd" => cfg.cli_asr_cmd = val.to_string(),
        "tools.yt_dlp" | "yt-dlp" => cfg.yt_dlp = val.to_string(),
        "tools.ffmpeg" => cfg.ffmpeg = val.to_string(),
        "tools.playwright_sidecar" => cfg.playwright_sidecar = val.to_string(),
        "tools.enable_enrichment" | "enable-enrichment" => {
            cfg.enable_enrichment = val == "true" || val == "1"
        }
        "fetch.max_bytes" => {
            if let Ok(n) = val.parse() {
                cfg.fetch_max_bytes = n;
            }
        }
        "fetch.timeout_secs" => {
            if let Ok(n) = val.parse() {
                cfg.fetch_timeout_secs = n;
            }
        }
        "fetch.delay_ms" => {
            if let Ok(n) = val.parse() {
                cfg.fetch_delay_ms = n;
            }
        }
        "fetch.max_redirects" => {
            if let Ok(n) = val.parse() {
                cfg.fetch_max_redirects = n;
            }
        }
        "job.max_pages" => {
            if let Ok(n) = val.parse() {
                cfg.job_max_pages = n;
            }
        }
        "job.max_lookups" => {
            if let Ok(n) = val.parse() {
                cfg.job_max_lookups = n;
            }
        }
        "job.timeout_secs" => {
            if let Ok(n) = val.parse() {
                cfg.job_timeout_secs = n;
            }
        }
        "store-analysis-frames" => cfg.store_analysis_frames = val == "true" || val == "1",
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_win_02_default_bind_is_loopback() {
        let c = Config::default();
        assert_eq!(c.bind, "127.0.0.1");
        assert_ne!(c.bind, "0.0.0.0");
        assert_eq!(c.port, 8765);
        assert_eq!(c.max_scrape_images, 5);
        assert_eq!(c.llm_adapter, "none");
        assert_eq!(c.vlm_adapter, "none");
        assert_eq!(c.asr_adapter, "none");
    }

    #[test]
    fn t_im_07_cap_from_config_text() {
        let mut c = Config::default();
        apply_toml_subset(&mut c, "max_scrape_images = 3\n").unwrap();
        assert_eq!(c.max_scrape_images, 3);
    }
}
