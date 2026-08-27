//! OpenAI-compatible local HTTP adapters (Ollama, LM Studio, llama.cpp server, vLLM).
//! Used for LLM, VLM, and optional ASR. Never links an ML runtime.

use crate::quoting::spawn_command;
use ports::*;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct OpenAiConf {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

fn chat_json(conf: &OpenAiConf, messages: serde_json::Value) -> Result<String, String> {
    let url = format!(
        "{}/chat/completions",
        conf.base_url.trim_end_matches('/')
    );
    let body = serde_json::json!({
        "model": conf.model,
        "messages": messages,
        "temperature": 0.1,
        "max_tokens": 800,
    });
    post_json(&url, &conf.api_key, &body)
}

fn post_json(url: &str, api_key: &str, body: &serde_json::Value) -> Result<String, String> {
    let curl = which_curl().ok_or_else(|| "curl not found for openai-http adapter".to_string())?;
    let mut args = vec![
        "-sS".into(),
        "--max-time".into(),
        "120".into(),
        "-X".into(),
        "POST".into(),
        "-H".into(),
        "Content-Type: application/json".into(),
    ];
    if !api_key.is_empty() {
        args.push("-H".into());
        args.push(format!("Authorization: Bearer {api_key}"));
    }
    args.push("-d".into());
    args.push(body.to_string());
    args.push(url.to_string());
    let out = spawn_command(&curl, &args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "openai-http curl failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

fn which_curl() -> Option<PathBuf> {
    crate::curl_fetch::CurlFetcher::detect(0, 3).map(|c| c.curl)
}

fn extract_content(resp: &str) -> Result<String, String> {
    let v: serde_json::Value = serde_json::from_str(resp).map_err(|e| e.to_string())?;
    if let Some(s) = v
        .pointer("/choices/0/message/content")
        .and_then(|x| x.as_str())
    {
        return Ok(s.to_string());
    }
    Err(format!("unexpected openai response: {}", truncate(resp, 300)))
}

fn truncate(s: &str, n: usize) -> String {
    if s.len() <= n {
        s.into()
    } else {
        s[..n].into()
    }
}

pub struct OpenAiHttpLlm {
    pub conf: OpenAiConf,
}
impl Llm for OpenAiHttpLlm {
    fn enabled(&self) -> bool {
        true
    }
    fn complete(&self, prompt: &str) -> BoxFuture<'_, Result<String, String>> {
        let conf = self.conf.clone();
        let prompt = prompt.to_string();
        bf(async move {
            let messages = serde_json::json!([{"role":"user","content": prompt}]);
            let raw = tokio::task::spawn_blocking(move || chat_json(&conf, messages))
                .await
                .map_err(|e| e.to_string())??;
            extract_content(&raw)
        })
    }
    fn complete_json(&self, prompt: &str) -> BoxFuture<'_, Result<serde_json::Value, String>> {
        let p = format!("{prompt}\n\nRespond with JSON only.");
        bf(async move {
            let s = self.complete(&p).await?;
            let s = s.trim();
            let s = s
                .strip_prefix("```json")
                .or_else(|| s.strip_prefix("```"))
                .unwrap_or(s)
                .trim_end_matches('`')
                .trim();
            serde_json::from_str(s).map_err(|e| format!("llm json: {e}; got {s}"))
        })
    }
}

pub struct OpenAiHttpVlm {
    pub conf: OpenAiConf,
}
impl Vlm for OpenAiHttpVlm {
    fn enabled(&self) -> bool {
        true
    }
    fn describe(&self, images: &[PathBuf], prompt: &str) -> BoxFuture<'_, Result<String, String>> {
        let conf = self.conf.clone();
        let prompt = prompt.to_string();
        let images = images.to_vec();
        bf(async move {
            let mut content = vec![serde_json::json!({"type":"text","text": prompt})];
            for p in images {
                let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
                let b64 = b64_encode(&bytes);
                let mime = if p.extension().and_then(|e| e.to_str()) == Some("png") {
                    "image/png"
                } else {
                    "image/jpeg"
                };
                content.push(serde_json::json!({
                    "type": "image_url",
                    "image_url": { "url": format!("data:{mime};base64,{b64}") }
                }));
            }
            let messages = serde_json::json!([{"role":"user","content": content}]);
            let raw = tokio::task::spawn_blocking(move || chat_json(&conf, messages))
                .await
                .map_err(|e| e.to_string())??;
            extract_content(&raw)
        })
    }
}

pub struct OpenAiHttpAsr {
    pub conf: OpenAiConf,
}
impl Asr for OpenAiHttpAsr {
    fn enabled(&self) -> bool {
        true
    }
    fn transcribe(&self, audio_path: &Path) -> BoxFuture<'_, Result<Transcript, String>> {
        let conf = self.conf.clone();
        let audio_path = audio_path.to_path_buf();
        bf(async move {
            let url = format!("{}/audio/transcriptions", conf.base_url.trim_end_matches('/'));
            let curl = which_curl().ok_or_else(|| "curl not found".to_string())?;
            let mut args = vec![
                "-sS".into(),
                "--max-time".into(),
                "180".into(),
                "-X".into(),
                "POST".into(),
                "-F".into(),
                format!("file=@{}", audio_path.display()),
                "-F".into(),
                format!("model={}", conf.model),
            ];
            if !conf.api_key.is_empty() {
                args.push("-H".into());
                args.push(format!("Authorization: Bearer {}", conf.api_key));
            }
            args.push(url);
            let out = tokio::task::spawn_blocking(move || {
                spawn_command(&curl, &args).output().map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| e.to_string())??;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).into_owned());
            }
            let v: serde_json::Value =
                serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
            let text = v
                .get("text")
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_string();
            Ok(Transcript {
                text,
                timestamps: vec![],
            })
        })
    }
}

fn b64_encode(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let a = chunk[0] as u32;
        let b = chunk.get(1).copied().unwrap_or(0) as u32;
        let c = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (a << 16) | (b << 8) | c;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(T[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(T[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_ar_12_openai_adapter_is_behind_llm_trait() {
        fn assert_llm<T: Llm>(_: &T) {}
        let a = OpenAiHttpLlm {
            conf: OpenAiConf {
                base_url: "http://127.0.0.1:11434/v1".into(),
                api_key: String::new(),
                model: "llama3.2".into(),
            },
        };
        assert_llm(&a);
        assert!(a.enabled());
    }
}
