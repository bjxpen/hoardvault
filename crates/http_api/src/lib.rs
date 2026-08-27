//! Axum HTTP API + server-rendered UI. No adapter imports.

use application::{worker, AppContext, IngestService};
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use domain::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;
use web_ui::*;

#[derive(Clone)]
pub struct HttpState {
    pub app: AppContext,
    pub static_dir: PathBuf,
}

pub fn router(state: HttpState) -> Router {
    Router::new()
        .route("/", get(home))
        .route("/ingest", get(ingest_get).post(ingest_post))
        .route("/jobs", get(jobs_page))
        .route("/jobs/frag", get(jobs_frag))
        .route("/jobs/{id}/challenge", post(job_challenge))
        .route("/status", get(status_page))
        .route("/items/{id}", get(item_get).post(item_post))
        .route("/items/{id}/images", post(item_images))
        .route("/items/{id}/images/{img}", post(item_image_action))
        .route("/items/{id}/links", post(item_link))
        .route("/items/{id}/characters", post(item_character_add))
        .route("/items/{id}/characters/{cid}", post(item_character_edit))
        .route("/items/{id}/rescrape", post(item_rescrape))
        .route("/items/{id}/challenge", post(item_challenge))
        .route("/media/{*path}", get(media))
        .route("/static/{*path}", get(static_file))
        .route("/api/health", get(api_health))
        .route("/api/ingest", post(api_ingest))
        .route("/api/items", get(api_items))
        .route("/api/items/{id}", get(api_item))
        .route("/api/jobs", get(api_jobs))
        .layer(DefaultBodyLimit::max(32 * 1024 * 1024))
        .with_state(state)
}

fn html<T: Template>(t: T) -> Response {
    match t.render() {
        Ok(s) => Html(s).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

fn check_secret(state: &HttpState, headers: &HeaderMap) -> bool {
    if state.app.config.shared_secret.is_empty() {
        return true;
    }
    let got = headers
        .get("x-hoardvault-secret")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    got == state.app.config.shared_secret
}

#[derive(Deserialize)]
struct Q {
    q: Option<String>,
}

async fn home(State(st): State<HttpState>, Query(q): Query<Q>) -> Response {
    let query = q.q.unwrap_or_default();
    let items = st
        .app
        .catalog
        .list_items(if query.is_empty() { None } else { Some(query.clone()) }, None, 60, 0)
        .await
        .unwrap_or_default();
    let total = st.app.catalog.count_items(None).await.unwrap_or(0);
    let job_count = st.app.jobs.count_open().await.unwrap_or(0);
    let mut cards = Vec::new();
    for it in items {
        let cover = match it.cover_image_id {
            Some(id) => st
                .app
                .catalog
                .list_images(it.id)
                .await
                .ok()
                .and_then(|imgs| {
                    imgs.into_iter()
                        .find(|i| i.id == id)
                        .map(|i| image_url(&i.stored_path))
                }),
            None => st
                .app
                .catalog
                .list_images(it.id)
                .await
                .ok()
                .and_then(|imgs| imgs.into_iter().next().map(|i| image_url(&i.stored_path))),
        };
        cards.push(item_card(&it, cover));
    }
    html(HomeTemplate {
        items: cards,
        query,
        job_count,
        total,
        cap: st.app.config.max_scrape_images,
        bind_note: st.app.config.listen_addr(),
    })
}

async fn ingest_get(State(st): State<HttpState>) -> Response {
    let job_count = st.app.jobs.count_open().await.unwrap_or(0);
    html(IngestTemplate {
        job_count,
        cap: st.app.config.max_scrape_images,
        flash: String::new(),
        query: String::new(),
    })
}

async fn ingest_post(State(st): State<HttpState>, headers: HeaderMap, mut multipart: Multipart) -> Response {
    // Try multipart first; if no file, the form may still be multipart from the file field page.
    // Also support urlencoded via a fallback: we always use multipart=false forms except txt.
    let _ = headers;
    let mut fields: HashMap<String, String> = HashMap::new();
    let mut file_bytes: Option<Vec<u8>> = None;
    while let Ok(Some(field)) = multipart.next_field().await {
        let name = field.name().unwrap_or("").to_string();
        if name == "file" {
            if let Ok(b) = field.bytes().await {
                if !b.is_empty() {
                    file_bytes = Some(b.to_vec());
                }
            }
        } else if let Ok(t) = field.text().await {
            fields.insert(name, t);
        }
    }
    ingest_from_fields(&st, fields, file_bytes).await
}

async fn ingest_from_fields(
    st: &HttpState,
    fields: HashMap<String, String>,
    file: Option<Vec<u8>>,
) -> Response {
    let svc = IngestService::new(st.app.clone());
    let mode = fields.get("mode").cloned().unwrap_or_else(|| "urls".into());
    let cap = fields.get("cap").and_then(|s| s.parse().ok());
    let force = fields.get("force").map(|s| s == "1" || s == "on").unwrap_or(false);
    let flash = match mode.as_str() {
        "manual" => {
            let id = svc
                .create_manual(
                    fields.get("title").cloned().unwrap_or_default(),
                    fields.get("work_title").cloned().unwrap_or_default(),
                    ItemType::parse(fields.get("item_type").map(|s| s.as_str()).unwrap_or("")),
                    fields.get("description").cloned().unwrap_or_default(),
                    fields.get("notes").cloned().unwrap_or_default(),
                    fields
                        .get("product_urls")
                        .map(|s| s.lines().map(|l| l.to_string()).collect())
                        .unwrap_or_default(),
                )
                .await;
            match id {
                Ok(id) => return Redirect::to(&format!("/items/{id}")).into_response(),
                Err(e) => e,
            }
        }
        "txt" => {
            let text = file
                .and_then(|b| String::from_utf8(b).ok())
                .or_else(|| fields.get("text").cloned())
                .unwrap_or_default();
            match svc.ingest_txt(&text, cap, force).await {
                Ok(o) => format!("Imported {} URL(s).", o.len()),
                Err(e) => e,
            }
        }
        _ => {
            let text = fields.get("text").cloned().unwrap_or_default();
            let urls: Vec<String> = text.lines().map(|l| l.trim().to_string()).collect();
            match svc
                .ingest_urls(IngestRequest {
                    urls,
                    source: "ui".into(),
                    scrape_image_cap: cap,
                    force,
                })
                .await
            {
                Ok(o) => format!("Queued {} URL(s).", o.len()),
                Err(e) => e,
            }
        }
    };
    let job_count = st.app.jobs.count_open().await.unwrap_or(0);
    html(IngestTemplate {
        job_count,
        cap: st.app.config.max_scrape_images,
        flash,
        query: String::new(),
    })
}

fn job_vm(j: &Job) -> JobVm {
    JobVm {
        id: j.id.to_string(),
        kind: j.kind.as_str().into(),
        url: j.url.clone(),
        state: j.state.as_str().into(),
        error: j.last_error.clone().unwrap_or_default(),
        item_id: j.item_id.map(|i| i.to_string()).unwrap_or_default(),
        challenge: j.state == JobState::NeedsChallenge,
    }
}

async fn jobs_page(State(st): State<HttpState>) -> Response {
    let jobs = st.app.jobs.list(50).await.unwrap_or_default();
    let job_count = st.app.jobs.count_open().await.unwrap_or(0);
    html(JobsTemplate {
        jobs: jobs.iter().map(job_vm).collect(),
        job_count,
        query: String::new(),
    })
}

async fn jobs_frag(State(st): State<HttpState>) -> Response {
    let jobs = st.app.jobs.list(50).await.unwrap_or_default();
    html(FragJobs {
        jobs: jobs.iter().map(job_vm).collect(),
    })
}

async fn item_get(State(st): State<HttpState>, Path(id): Path<String>) -> Response {
    let Some(iid) = ItemId::from_str_lossy(&id) else {
        return (StatusCode::NOT_FOUND, "bad id").into_response();
    };
    let Some(b) = st.app.catalog.get_bundle(iid).await.ok().flatten() else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let job_count = st.app.jobs.count_open().await.unwrap_or(0);
    let scrape_count = b.images.iter().filter(|i| !i.is_user_upload && !i.analysis_only).count() as u32;
    let user_image_count = b.images.iter().filter(|i| i.is_user_upload).count() as u32;
    let images = b
        .gallery_images()
        .into_iter()
        .map(|i| ImageVm {
            id: i.id.to_string(),
            url: image_url(&i.stored_path),
            role: i.role.as_str().into(),
            is_cover: i.is_cover,
            is_user: i.is_user_upload,
            why: i.why.clone(),
            character_name: i.character_name.clone().unwrap_or_default(),
        })
        .collect();
    let characters = b
        .live_characters()
        .into_iter()
        .map(|c| {
            let portrait_url = c
                .portrait_image_id
                .and_then(|pid| b.images.iter().find(|i| i.id == pid))
                .map(|i| image_url(&i.stored_path))
                .unwrap_or_default();
            CharVm {
                id: c.id.to_string(),
                name: c.name.clone(),
                name_original: c.name_original.clone(),
                role: c.role.clone(),
                look_notes: c.look_notes.clone(),
                portrait_url,
            }
        })
        .collect();
    let links = b
        .links
        .iter()
        .map(|l| LinkVm {
            id: l.id.to_string(),
            kind: l.kind.as_str().into(),
            url: l.url.clone(),
            label: l.label.clone(),
        })
        .collect();
    html(ItemTemplate {
        id: b.item.id.to_string(),
        title: b.item.title.clone(),
        work_title: b.item.work_title.clone(),
        description: b.item.description.clone(),
        art_style: b.item.art_style.clone(),
        notes: b.item.notes.clone(),
        transcript: b.item.transcript.clone(),
        vlm_notes: b.item.vlm_notes.clone(),
        tags_csv: b.item.tags.join(", "),
        type_str: b.item.item_type.as_str().to_string(),
        status_str: b.item.status.as_str().to_string(),
        canonical: b.item.canonical_url.clone().unwrap_or_else(|| "(no url)".into()),
        plugin_label: b.item.plugin_name.clone().unwrap_or_else(|| "manual".into()),
        verified: b.item.verified,
        challenge_needed: b.item.challenge_needed,
        warnings: b.item.warnings.clone(),
        item: b.item,
        images,
        characters,
        links,
        types: types(),
        statuses: statuses(),
        job_count,
        cap: st.app.config.max_scrape_images,
        scrape_count,
        user_image_count,
        candidates: vec![],
        query: String::new(),
    })
}

#[derive(Deserialize)]
struct ItemForm {
    title: Option<String>,
    work_title: Option<String>,
    item_type: Option<String>,
    status: Option<String>,
    description: Option<String>,
    art_style: Option<String>,
    tags: Option<String>,
    notes: Option<String>,
    transcript: Option<String>,
    vlm_notes: Option<String>,
    verified: Option<String>,
}

async fn item_post(
    State(st): State<HttpState>,
    Path(id): Path<String>,
    Form(form): Form<ItemForm>,
) -> Response {
    let Some(iid) = ItemId::from_str_lossy(&id) else {
        return Redirect::to("/").into_response();
    };
    let svc = IngestService::new(st.app.clone());
    let tags = form.tags.map(|s| {
        s.split(',')
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect()
    });
    let _ = svc
        .patch_item(
            iid,
            ItemPatch {
                title: form.title,
                work_title: form.work_title,
                item_type: form.item_type.map(|s| ItemType::parse(&s)),
                description: form.description,
                art_style: form.art_style,
                tags,
                notes: form.notes,
                status: form.status.map(|s| ItemStatus::parse(&s)),
                transcript: form.transcript,
                vlm_notes: form.vlm_notes,
                verified: Some(form.verified.as_deref() == Some("1")),
                extra: None,
            },
        )
        .await;
    Redirect::to(&format!("/items/{id}")).into_response()
}

async fn item_images(
    State(st): State<HttpState>,
    Path(id): Path<String>,
    mut multipart: Multipart,
) -> Response {
    let Some(iid) = ItemId::from_str_lossy(&id) else {
        return Redirect::to("/").into_response();
    };
    let svc = IngestService::new(st.app.clone());
    let mut url = String::new();
    while let Ok(Some(field)) = multipart.next_field().await {
        let name = field.name().unwrap_or("").to_string();
        if name == "file" {
            let fname = field.file_name().unwrap_or("upload.bin").to_string();
            if let Ok(b) = field.bytes().await {
                if !b.is_empty() {
                    let _ = svc
                        .upload_image(iid, b.to_vec(), fname, ImageRole::Gallery)
                        .await;
                }
            }
        } else if name == "url" {
            url = field.text().await.unwrap_or_default();
        }
    }
    if !url.is_empty() {
        if let Ok(resp) = st
            .app
            .fetcher
            .get(ports::FetchRequest {
                url: url.clone(),
                max_bytes: st.app.config.fetch_max_bytes,
                timeout_secs: st.app.config.fetch_timeout_secs,
                host_hint: None,
            })
            .await
        {
            let _ = svc
                .upload_image(iid, resp.body, "remote".into(), ImageRole::Gallery)
                .await;
        }
    }
    Redirect::to(&format!("/items/{id}")).into_response()
}

#[derive(Deserialize)]
struct ActionForm {
    action: Option<String>,
    name: Option<String>,
    role: Option<String>,
    url: Option<String>,
    overwrite: Option<String>,
}

async fn item_image_action(
    State(st): State<HttpState>,
    Path((id, img)): Path<(String, String)>,
    Form(f): Form<ActionForm>,
) -> Response {
    let Some(iid) = ItemId::from_str_lossy(&id) else {
        return Redirect::to("/").into_response();
    };
    let Some(imid) = ImageId::from_str_lossy(&img) else {
        return Redirect::to(&format!("/items/{id}")).into_response();
    };
    if f.action.as_deref() == Some("delete") {
        if let Ok(imgs) = st.app.catalog.list_images(iid).await {
            if let Some(im) = imgs.into_iter().find(|i| i.id == imid) {
                let _ = st.app.images.delete_file(&im.stored_path);
            }
        }
        let _ = st.app.catalog.delete_image(imid).await;
    }
    if f.action.as_deref() == Some("cover") {
        if let Ok(Some(mut item)) = st.app.catalog.get_item(iid).await {
            item.cover_image_id = Some(imid);
            item.mark_user_modified("cover");
            let _ = st.app.catalog.upsert_item(item).await;
        }
        if let Ok(imgs) = st.app.catalog.list_images(iid).await {
            for mut im in imgs {
                im.is_cover = im.id == imid;
                let _ = st.app.catalog.upsert_image(im).await;
            }
        }
    }
    Redirect::to(&format!("/items/{id}")).into_response()
}

async fn item_link(
    State(st): State<HttpState>,
    Path(id): Path<String>,
    Form(f): Form<ActionForm>,
) -> Response {
    if let (Some(iid), Some(url)) = (ItemId::from_str_lossy(&id), f.url) {
        let _ = st
            .app
            .catalog
            .upsert_link(Link {
                id: LinkId::new(),
                item_id: iid,
                kind: application::ingest::classify_link(&url),
                url,
                label: "link".into(),
            })
            .await;
    }
    Redirect::to(&format!("/items/{id}")).into_response()
}

async fn item_character_add(
    State(st): State<HttpState>,
    Path(id): Path<String>,
    Form(f): Form<ActionForm>,
) -> Response {
    if let (Some(iid), Some(name)) = (ItemId::from_str_lossy(&id), f.name) {
        let _ = st
            .app
            .catalog
            .upsert_character(Character {
                id: CharacterId::new(),
                item_id: iid,
                name,
                name_original: String::new(),
                role: f.role.unwrap_or_default(),
                look_notes: String::new(),
                portrait_image_id: None,
                source: "user".into(),
                confidence: 1.0,
                sort_order: 99,
                user_created: true,
                user_deleted: false,
            })
            .await;
        if let Ok(Some(mut item)) = st.app.catalog.get_item(iid).await {
            item.mark_user_modified("characters");
            let _ = st.app.catalog.upsert_item(item).await;
        }
    }
    Redirect::to(&format!("/items/{id}")).into_response()
}

async fn item_character_edit(
    State(st): State<HttpState>,
    Path((id, cid)): Path<(String, String)>,
    Form(f): Form<ActionForm>,
) -> Response {
    if let (Some(iid), Some(chid)) = (ItemId::from_str_lossy(&id), CharacterId::from_str_lossy(&cid)) {
        if f.action.as_deref() == Some("delete") {
            if let Ok(chars) = st.app.catalog.list_characters(iid).await {
                if let Some(mut c) = chars.into_iter().find(|c| c.id == chid) {
                    c.user_deleted = true;
                    let _ = st.app.catalog.upsert_character(c).await;
                }
            }
        } else if let Ok(chars) = st.app.catalog.list_characters(iid).await {
            if let Some(mut c) = chars.into_iter().find(|c| c.id == chid) {
                if let Some(n) = f.name {
                    c.name = n;
                }
                if let Some(r) = f.role {
                    c.role = r;
                }
                let _ = st.app.catalog.upsert_character(c).await;
            }
        }
        if let Ok(Some(mut item)) = st.app.catalog.get_item(iid).await {
            item.mark_user_modified("characters");
            let _ = st.app.catalog.upsert_item(item).await;
        }
    }
    Redirect::to(&format!("/items/{id}")).into_response()
}

async fn item_rescrape(
    State(st): State<HttpState>,
    Path(id): Path<String>,
    Form(f): Form<ActionForm>,
) -> Response {
    if let Some(iid) = ItemId::from_str_lossy(&id) {
        if let Ok(Some(item)) = st.app.catalog.get_item(iid).await {
            let url = item.canonical_url.clone().unwrap_or_default();
            if !url.is_empty() {
                let mut job = Job::new(
                    JobKind::Rescrape,
                    url,
                    Some(iid),
                    st.app.clock.now_secs(),
                );
                job.payload = serde_json::json!({
                    "overwrite": f.overwrite.as_deref() == Some("1"),
                    "scrape_image_cap": item.scrape_image_cap,
                });
                let _ = st.app.jobs.enqueue(job).await;
            }
        }
    }
    Redirect::to(&format!("/items/{id}")).into_response()
}

async fn item_challenge(State(st): State<HttpState>, Path(id): Path<String>) -> Response {
    start_challenge(&st, ItemId::from_str_lossy(&id)).await;
    Redirect::to(&format!("/items/{id}")).into_response()
}

async fn job_challenge(State(st): State<HttpState>, Path(id): Path<String>) -> Response {
    if let Some(jid) = JobId::from_str_lossy(&id) {
        if let Ok(Some(job)) = st.app.jobs.get(jid).await {
            start_challenge(&st, job.item_id).await;
        }
    }
    Redirect::to("/jobs").into_response()
}

async fn start_challenge(st: &HttpState, item_id: Option<ItemId>) {
    let Some(iid) = item_id else { return };
    let Ok(Some(item)) = st.app.catalog.get_item(iid).await else {
        return;
    };
    let Some(url) = item.canonical_url.clone() else { return };
    let host = SimpleUrl::parse(&url)
        .map(|u| u.host)
        .unwrap_or_else(|_| "unknown".into());
    let dir = st.app.sessions.dir_for_host(&host);
    if !st.app.browser.enabled() {
        st.app.logger.warn("browser adapter disabled; cannot open challenge window");
        return;
    }
    match st.app.browser.open_challenge(&url, &dir).await {
        Ok(()) => {
            if let Ok(Some(mut item)) = st.app.catalog.get_item(iid).await {
                item.challenge_needed = false;
                item.warnings
                    .push("challenge completed; re-scrape to continue".into());
                let _ = st.app.catalog.upsert_item(item).await;
            }
            let job = Job::new(
                JobKind::Rescrape,
                url,
                Some(iid),
                st.app.clock.now_secs(),
            );
            let _ = st.app.jobs.enqueue(job).await;
        }
        Err(e) => st.app.logger.error(&format!("challenge: {e}")),
    }
}

async fn status_page(State(st): State<HttpState>) -> Response {
    let job_count = st.app.jobs.count_open().await.unwrap_or(0);
    html(StatusTemplate {
        job_count,
        query: String::new(),
        bind: st.app.config.listen_addr(),
        data_dir: st.app.config.data_dir.display().to_string(),
        cap: st.app.config.max_scrape_images,
        llm: format!(
            "{} ({})",
            st.app.config.llm_adapter,
            if st.app.llm.enabled() { "on" } else { "off" }
        ),
        vlm: format!(
            "{} ({})",
            st.app.config.vlm_adapter,
            if st.app.vlm.enabled() { "on" } else { "off" }
        ),
        asr: format!(
            "{} ({})",
            st.app.config.asr_adapter,
            if st.app.asr.enabled() { "on" } else { "off" }
        ),
        yt_dlp: if st.app.config.yt_dlp.is_empty() {
            "not configured".into()
        } else {
            st.app.config.yt_dlp.clone()
        },
        ffmpeg: if st.app.config.ffmpeg.is_empty() {
            "not configured".into()
        } else {
            st.app.config.ffmpeg.clone()
        },
        playwright: if st.app.browser.enabled() {
            "enabled".into()
        } else {
            "disabled".into()
        },
        curl: if st.app.fetcher.enabled() {
            "enabled".into()
        } else {
            "disabled".into()
        },
    })
}

async fn media(State(st): State<HttpState>, Path(path): Path<String>) -> Response {
    let p = st.app.images.abs_path(&path);
    serve_file(p).await
}

const HTMX: &str = include_str!("../../web_ui/static/htmx.min.js");
const APP_CSS: &str = include_str!("../../web_ui/static/app.css");

async fn static_file(State(st): State<HttpState>, Path(path): Path<String>) -> Response {
    if path.contains("..") {
        return StatusCode::FORBIDDEN.into_response();
    }
    match path.as_str() {
        "htmx.min.js" => {
            return Response::builder()
                .status(200)
                .header(header::CONTENT_TYPE, "application/javascript; charset=utf-8")
                .body(Body::from(HTMX))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
        "app.css" => {
            return Response::builder()
                .status(200)
                .header(header::CONTENT_TYPE, "text/css; charset=utf-8")
                .body(Body::from(APP_CSS))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
        _ => serve_file(st.static_dir.join(path)).await,
    }
}

async fn serve_file(p: PathBuf) -> Response {
    match tokio::fs::read(&p).await {
        Ok(bytes) => {
            let mime = match p.extension().and_then(|e| e.to_str()) {
                Some("css") => "text/css; charset=utf-8",
                Some("js") => "application/javascript; charset=utf-8",
                Some("png") => "image/png",
                Some("jpg") | Some("jpeg") => "image/jpeg",
                Some("webp") => "image/webp",
                Some("gif") => "image/gif",
                Some("html") => "text/html; charset=utf-8",
                _ => "application/octet-stream",
            };
            Response::builder()
                .status(200)
                .header(header::CONTENT_TYPE, mime)
                .body(Body::from(bytes))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn api_health(State(st): State<HttpState>) -> impl IntoResponse {
    Json(serde_json::json!({
        "ok": true,
        "bind": st.app.config.listen_addr(),
        "llm": st.app.llm.enabled(),
        "vlm": st.app.vlm.enabled(),
        "asr": st.app.asr.enabled(),
        "browser": st.app.browser.enabled(),
        "fetcher": st.app.fetcher.enabled(),
    }))
}

#[derive(Deserialize)]
pub struct ApiIngest {
    pub urls: Vec<String>,
    pub source: Option<String>,
    pub scrape_image_cap: Option<u32>,
    pub force: Option<bool>,
}

async fn api_ingest(
    State(st): State<HttpState>,
    headers: HeaderMap,
    Json(body): Json<ApiIngest>,
) -> Response {
    if !check_secret(&st, &headers) {
        return (StatusCode::UNAUTHORIZED, "bad secret").into_response();
    }
    let svc = IngestService::new(st.app.clone());
    match svc
        .ingest_urls(IngestRequest {
            urls: body.urls,
            source: body.source.unwrap_or_else(|| "extension".into()),
            scrape_image_cap: body.scrape_image_cap,
            force: body.force.unwrap_or(false),
        })
        .await
    {
        Ok(o) => Json(o).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e).into_response(),
    }
}

async fn api_items(State(st): State<HttpState>, Query(q): Query<Q>) -> Response {
    let items = st
        .app
        .catalog
        .list_items(q.q, None, 50, 0)
        .await
        .unwrap_or_default();
    Json(items).into_response()
}

async fn api_item(State(st): State<HttpState>, Path(id): Path<String>) -> Response {
    let Some(iid) = ItemId::from_str_lossy(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match st.app.catalog.get_bundle(iid).await {
        Ok(Some(b)) => Json(b).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn api_jobs(State(st): State<HttpState>) -> Response {
    let jobs = st.app.jobs.list(50).await.unwrap_or_default();
    Json(jobs).into_response()
}

/// Default bind used by tests (T-WIN-02).
pub fn default_bind() -> &'static str {
    "127.0.0.1"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_win_02_api_default_bind() {
        assert_eq!(default_bind(), "127.0.0.1");
        let c = application::Config::default();
        assert_eq!(c.bind, "127.0.0.1");
        assert!(c.listen_addr().starts_with("127.0.0.1:"));
    }

    #[test]
    fn t_win_02_extension_points_at_loopback() {
        let bg = include_str!("../../../extension/background.js");
        let opt = include_str!("../../../extension/options.js");
        let man = include_str!("../../../extension/manifest.json");
        assert!(bg.contains("http://127.0.0.1:8765"));
        assert!(!bg.contains("http://localhost"));
        assert!(opt.contains("http://127.0.0.1:8765"));
        assert!(man.contains("http://127.0.0.1/*"));
    }
}

// keep worker referenced so http_api can spawn it from the binary via application
#[allow(dead_code)]
fn _w() {
    let _ = worker::process_one_job;
}
