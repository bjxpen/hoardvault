use domain::*;
use ports::*;
use std::path::PathBuf;

pub struct YoutubePlugin;

impl YoutubePlugin {
    pub fn video_id(url: &SimpleUrl) -> Option<String> {
        let host = url.host_without_www();
        if host == "youtu.be" {
            let id = url.path.trim_matches('/');
            if !id.is_empty() {
                return Some(id.split('/').next().unwrap_or(id).to_string());
            }
        }
        if host.contains("youtube.com") {
            if let Some(v) = url.query_param("v") {
                if !v.is_empty() {
                    return Some(v);
                }
            }
            for prefix in ["/shorts/", "/embed/", "/live/", "/v/"] {
                if let Some(rest) = url.path.strip_prefix(prefix) {
                    let id = rest.split('/').next().unwrap_or(rest);
                    if !id.is_empty() {
                        return Some(id.to_string());
                    }
                }
            }
        }
        None
    }

    pub fn is_host(host: &str) -> bool {
        let h = host.strip_prefix("www.").unwrap_or(host);
        matches!(
            h,
            "youtube.com" | "youtu.be" | "m.youtube.com" | "music.youtube.com"
        )
    }
}

impl Plugin for YoutubePlugin {
    fn name(&self) -> &str {
        "youtube"
    }
    fn version(&self) -> &str {
        "1.0.0"
    }
    fn matches(&self, url: &SimpleUrl) -> bool {
        Self::is_host(&url.host)
    }
    fn extract<'a>(
        &'a self,
        url: &'a SimpleUrl,
        ctx: &'a PluginContext,
    ) -> BoxFuture<'a, Result<ExtractResult, ExtractError>> {
        bf(async move { extract_youtube(url, ctx).await })
    }
}

async fn extract_youtube(
    url: &SimpleUrl,
    ctx: &PluginContext,
) -> Result<ExtractResult, ExtractError> {
    let Some(id) = YoutubePlugin::video_id(url) else {
        return Err(ExtractError::NotFound);
    };
    let watch = format!("https://www.youtube.com/watch?v={id}");
    let oembed_url = format!(
        "https://www.youtube.com/oembed?url={}&format=json",
        percent_encode(&watch)
    );

    let mut warnings = Vec::new();
    let mut extra = serde_json::json!({});
    extra["video_id"] = serde_json::json!(id);

    let oembed = ctx
        .fetcher
        .get(FetchRequest {
            url: oembed_url,
            max_bytes: 200_000,
            timeout_secs: 20,
            host_hint: Some("youtube.com".into()),
        })
        .await
        .map_err(ExtractError::Fetch)?;

    if oembed.is_challenge() {
        return Err(ExtractError::BlockedChallenge {
            host: "youtube.com".into(),
            detail: "oembed challenge".into(),
        });
    }
    let v: serde_json::Value =
        serde_json::from_slice(&oembed.body).map_err(|e| ExtractError::Other(e.to_string()))?;
    let title = v
        .get("title")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string();
    let author = v
        .get("author_name")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string();
    let thumb = v
        .get("thumbnail_url")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string();

    extra["author"] = serde_json::json!(author);

    let mut images = Vec::new();
    if !thumb.is_empty() {
        images.push(ExtractImage {
            url: thumb,
            role: ImageRole::Cover,
            character_name: None,
            rank: 0,
            why: "oembed thumbnail".into(),
            store: true,
        });
    }

    let mut description = String::new();
    let mut comments: Vec<String> = Vec::new();
    let mut transcript = String::new();

    if let Some(yt) = &ctx.yt_dlp {
        match dump_ytdlp(yt, &watch) {
            Ok(meta) => {
                if let Some(d) = meta.get("description").and_then(|d| d.as_str()) {
                    description = cap_description(d);
                    extra["description_full_len"] = serde_json::json!(d.len());
                }
                extra["yt_dlp"] = serde_json::json!(true);
                if let Some(dur) = meta.get("duration") {
                    extra["duration"] = dur.clone();
                }
            }
            Err(e) => warnings.push(format!("yt-dlp metadata failed: {e}")),
        }
        if ctx.asr.enabled() {
            let tmp = ctx.data_dir.join("temp").join(format!("{id}.mp3"));
            match download_audio(yt, &watch, &tmp) {
                Ok(audio) => match ctx.asr.transcribe(&audio).await {
                    Ok(t) => {
                        transcript = transcript_head_tail(&t.text);
                        extra["transcript"] = serde_json::json!(transcript);
                        extra["asr"] = serde_json::json!(true);
                    }
                    Err(e) => warnings.push(format!("asr failed: {e}")),
                },
                Err(e) => warnings.push(format!("audio download skipped: {e}")),
            }
            let _ = std::fs::remove_file(&tmp);
        }
        match comments_ytdlp(yt, &watch) {
            Ok(c) => {
                comments = c;
                extra["comments"] = serde_json::json!(comments);
            }
            Err(e) => warnings.push(format!("comments skipped: {e}")),
        }
    } else {
        warnings.push("yt-dlp not configured; using oEmbed title+thumbnail only".into());
    }

    // VLM last-resort bitmap text (not OCR) when signals are weak.
    let mut vlm_notes = String::new();
    let weak = description.len() < 40 && transcript.len() < 40;
    if weak && ctx.vlm.enabled() {
        if let (Some(yt), Some(ff)) = (&ctx.yt_dlp, &ctx.ffmpeg) {
            match sample_frames(yt, ff, &watch, &ctx.data_dir.join("temp").join(&id)) {
                Ok(frames) => {
                    match ctx.vlm.describe(&frames, VLM_SAUCE_PROMPT).await {
                        Ok(note) => {
                            vlm_notes = note;
                            extra["vlm_notes"] = serde_json::json!(vlm_notes);
                        }
                        Err(e) => warnings.push(format!("vlm skipped: {e}")),
                    }
                    for f in frames {
                        let _ = std::fs::remove_file(f);
                    }
                }
                Err(e) => warnings.push(format!("frame sample skipped: {e}")),
            }
        } else {
            warnings.push("VLM last-resort skipped: yt-dlp/ffmpeg not configured".into());
        }
    } else if weak && !ctx.vlm.enabled() {
        warnings.push("weak signals and VLM unavailable; needs_review if empty".into());
    }

    let mut work_title = String::new();
    let mut extracted_work = None;
    if ctx.llm.enabled() {
        let prompt = format!(
            "Extract the work (visual novel/manga/game/etc) mentioned in this YouTube video.\n\
             Title: {title}\nDescription: {description}\nComments: {}\nTranscript head/tail: {transcript}\nVLM notes: {vlm_notes}\n\
             Return JSON: {{\"work_title\":\"\",\"confidence\":0-1,\"summary\":\"\",\"product_urls\":[],\"evidence\":[{{\"source\":\"\",\"quote\":\"\",\"weight\":0}}]}}\n\
             If none, work_title empty. Do not guess.",
            comments.join(" | ")
        );
        match ctx.llm.complete_json(&prompt).await {
            Ok(j) => {
                work_title = j
                    .get("work_title")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                extracted_work = Some(ExtractedWork {
                    aliases: vec![],
                    confidence: j.get("confidence").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                    evidence: j
                        .get("evidence")
                        .and_then(|e| e.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|e| {
                                    Some(Evidence {
                                        source: e.get("source")?.as_str()?.to_string(),
                                        quote: e.get("quote")?.as_str()?.to_string(),
                                        weight: e.get("weight")?.as_f64().unwrap_or(0.0) as f32,
                                    })
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    summary: j
                        .get("summary")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    product_urls: j
                        .get("product_urls")
                        .and_then(|x| x.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                                .collect()
                        })
                        .unwrap_or_default(),
                });
            }
            Err(e) => warnings.push(format!("llm work extract skipped: {e}")),
        }
    }

    let mut low = Vec::new();
    if work_title.is_empty() {
        low.push("work_title".into());
    }
    if title.is_empty() {
        low.push("title".into());
    }

    let suggested = if url.path.contains("/shorts/") {
        ItemType::ShortVideo
    } else {
        ItemType::ShortVideo
    };

    Ok(ExtractResult {
        title,
        work_title,
        suggested_type: suggested,
        creators: if author.is_empty() {
            vec![]
        } else {
            vec![author]
        },
        description,
        art_style: String::new(),
        tags: vec!["youtube".into()],
        images,
        characters: vec![], // do not call CharacterLookup by default
        links: vec![ExtractLink {
            kind: LinkKind::Source,
            url: watch,
            label: "YouTube".into(),
        }],
        extra,
        metadata: serde_json::json!({"youtube_id": id, "language": ""}),
        extracted_work,
        warnings,
        low_confidence_fields: low,
        plugin_name: "youtube".into(),
        plugin_version: "1.0.0".into(),
        challenge_needed: false,
        geo_locked_sources: vec![],
    })
}

fn percent_encode(s: &str) -> String {
    domain::percent_encode(s)
}

fn dump_ytdlp(exe: &PathBuf, url: &str) -> Result<serde_json::Value, String> {
    let out = std::process::Command::new(exe)
        .arg("-j")
        .arg("--no-download")
        .arg("--no-warnings")
        .arg(url)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
}

fn download_audio(exe: &PathBuf, url: &str, dest: &PathBuf) -> Result<PathBuf, String> {
    if let Some(p) = dest.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let dest_s = dest.to_string_lossy().into_owned();
    let out = std::process::Command::new(exe)
        .args(["-x", "--audio-format", "mp3", "-o", &dest_s, "--no-playlist", url])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    Ok(dest.clone())
}

fn comments_ytdlp(exe: &PathBuf, url: &str) -> Result<Vec<String>, String> {
    let out = std::process::Command::new(exe)
        .args(["-j", "--skip-download", url])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("no comments".into());
    }
    Ok(vec![])
}

fn sample_frames(
    yt: &PathBuf,
    ff: &PathBuf,
    url: &str,
    dir: &PathBuf,
) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let vid = dir.join("clip.mp4");
    let vid_s = vid.to_string_lossy().into_owned();
    let out = std::process::Command::new(yt)
        .args([
            "-f",
            "worst[ext=mp4]/worst",
            "-o",
            &vid_s,
            "--no-playlist",
            url,
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() || !vid.exists() {
        return Err("yt-dlp video for frames failed".into());
    }
    let mut frames = Vec::new();
    for (i, ts) in ["00:00:01", "00:00:08", "00:00:20"].iter().enumerate() {
        let fp = dir.join(format!("f{i}.jpg"));
        let fps = fp.to_string_lossy().into_owned();
        let _ = std::process::Command::new(ff)
            .args(["-y", "-ss", ts, "-i", &vid_s, "-frames:v", "1", &fps])
            .output();
        if fp.exists() {
            frames.push(fp);
        }
    }
    let _ = std::fs::remove_file(vid);
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_yt_06_07_shorts_and_youtu_be() {
        let a = SimpleUrl::parse("https://youtu.be/abcdefghijk").unwrap();
        let b = SimpleUrl::parse("https://www.youtube.com/shorts/abcdefghijk").unwrap();
        assert_eq!(YoutubePlugin::video_id(&a).as_deref(), Some("abcdefghijk"));
        assert_eq!(YoutubePlugin::video_id(&b).as_deref(), Some("abcdefghijk"));
        assert!(YoutubePlugin.matches(&a));
    }
}
