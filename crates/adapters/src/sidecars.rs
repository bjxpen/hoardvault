use crate::quoting::spawn_command;
use ports::*;
use std::path::{Path, PathBuf};

pub struct YtDlp {
    pub exe: PathBuf,
}

impl YtDlp {
    pub fn from_config(s: &str) -> Option<Self> {
        let t = s.trim();
        if t.is_empty() {
            return None;
        }
        Some(Self {
            exe: PathBuf::from(t),
        })
    }

    pub fn dump_json(&self, url: &str) -> Result<serde_json::Value, String> {
        let args = ["-j", "--no-download", "--no-warnings", url];
        let out = spawn_command(&self.exe, &args)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
    }

    pub fn download_audio(&self, url: &str, dest: &Path) -> Result<PathBuf, String> {
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmpl = dest.to_string_lossy().into_owned();
        let args = [
            "-x",
            "--audio-format",
            "mp3",
            "-o",
            &tmpl,
            "--no-playlist",
            url,
        ];
        let out = spawn_command(&self.exe, &args)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        Ok(dest.to_path_buf())
    }

    pub fn comments_if_any(&self, url: &str) -> Result<Vec<String>, String> {
        // Best-effort: yt-dlp --write-comments is version-dependent; skip if unsupported.
        let args = ["-j", "--skip-download", "--write-comments", url];
        let out = spawn_command(&self.exe, &args)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err("comments unavailable".into());
        }
        let v: serde_json::Value =
            serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
        let mut comments = Vec::new();
        if let Some(arr) = v.get("comments").and_then(|c| c.as_array()) {
            for c in arr.iter().take(8) {
                if let Some(t) = c.get("text").and_then(|t| t.as_str()) {
                    comments.push(t.to_string());
                }
            }
        }
        Ok(comments)
    }
}

pub struct Ffmpeg {
    pub exe: PathBuf,
}

impl Ffmpeg {
    pub fn from_config(s: &str) -> Option<Self> {
        let t = s.trim();
        if t.is_empty() {
            return None;
        }
        Some(Self {
            exe: PathBuf::from(t),
        })
    }

    /// Sample 2–4 frames, end-biased, plus a thumbnail-ish early frame.
    pub fn sample_frames(&self, input: &Path, out_dir: &Path) -> Result<Vec<PathBuf>, String> {
        std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
        let mut frames = Vec::new();
        // thumbnail-ish
        let t0 = out_dir.join("frame_thumb.jpg");
        self.extract_at(input, &t0, "00:00:01")?;
        frames.push(t0);
        for (i, ts) in ["00:00:08", "00:00:20", "00:00:45"].iter().enumerate() {
            let p = out_dir.join(format!("frame_{i}.jpg"));
            if self.extract_at(input, &p, ts).is_ok() {
                frames.push(p);
            }
        }
        Ok(frames)
    }

    fn extract_at(&self, input: &Path, output: &Path, ts: &str) -> Result<(), String> {
        let in_s = input.to_string_lossy().into_owned();
        let out_s = output.to_string_lossy().into_owned();
        let args = ["-y", "-ss", ts, "-i", &in_s, "-frames:v", "1", "-q:v", "4", &out_s];
        let out = spawn_command(&self.exe, &args)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        Ok(())
    }
}

pub struct PlaywrightSidecar {
    pub script: PathBuf,
}

impl PlaywrightSidecar {
    pub fn from_config(s: &str) -> Option<Self> {
        let t = s.trim();
        if t.is_empty() {
            return None;
        }
        Some(Self {
            script: PathBuf::from(t),
        })
    }
}

impl Browser for PlaywrightSidecar {
    fn enabled(&self) -> bool {
        self.script.exists()
    }
    fn fetch(&self, req: BrowserFetch) -> BoxFuture<'_, Result<FetchResponse, String>> {
        let script = self.script.clone();
        bf(async move {
            std::fs::create_dir_all(&req.session_dir).map_err(|e| e.to_string())?;
            let headed = if req.headed { "1" } else { "0" };
            let args = [
                script.to_string_lossy().into_owned(),
                "fetch".into(),
                req.url.clone(),
                req.session_dir.to_string_lossy().into_owned(),
                headed.into(),
                req.timeout_secs.to_string(),
            ];
            let node = if cfg!(windows) { "node.exe" } else { "node" };
            let out = tokio::task::spawn_blocking(move || {
                spawn_command(node, &args).output().map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| e.to_string())??;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).into_owned());
            }
            Ok(FetchResponse {
                status: 200,
                final_url: req.url,
                content_type: "text/html".into(),
                body: out.stdout,
                headers: vec![],
            })
        })
    }
    fn open_challenge(&self, url: &str, session_dir: &Path) -> BoxFuture<'_, Result<(), String>> {
        let script = self.script.clone();
        let url = url.to_string();
        let session_dir = session_dir.to_path_buf();
        bf(async move {
            std::fs::create_dir_all(&session_dir).map_err(|e| e.to_string())?;
            let args = [
                script.to_string_lossy().into_owned(),
                "challenge".into(),
                url,
                session_dir.to_string_lossy().into_owned(),
            ];
            let node = if cfg!(windows) { "node.exe" } else { "node" };
            let out = tokio::task::spawn_blocking(move || {
                spawn_command(node, &args).output().map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| e.to_string())??;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).into_owned());
            }
            Ok(())
        })
    }
}
