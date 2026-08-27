//! Hexagonal ports: Rust traits (not HTTP ports).
//! Plugins and the application depend only on these, never on axum.

use domain::*;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub fn bf<'a, T, F>(f: F) -> BoxFuture<'a, T>
where
    F: Future<Output = T> + Send + 'a,
{
    Box::pin(f)
}

#[derive(Debug, Clone)]
pub struct CatalogError(pub String);
impl std::fmt::Display for CatalogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for CatalogError {}

pub trait Catalog: Send + Sync {
    fn get_item(&self, id: ItemId) -> BoxFuture<'_, Result<Option<Item>, CatalogError>>;
    fn get_bundle(&self, id: ItemId) -> BoxFuture<'_, Result<Option<ItemBundle>, CatalogError>>;
    fn find_by_canonical_url(
        &self,
        url: &str,
    ) -> BoxFuture<'_, Result<Option<Item>, CatalogError>>;
    fn list_items(
        &self,
        query: Option<String>,
        status: Option<ItemStatus>,
        limit: u32,
        offset: u32,
    ) -> BoxFuture<'_, Result<Vec<Item>, CatalogError>>;
    fn count_items(&self, query: Option<String>) -> BoxFuture<'_, Result<u32, CatalogError>>;
    fn upsert_item(&self, item: Item) -> BoxFuture<'_, Result<(), CatalogError>>;
    fn delete_item(&self, id: ItemId) -> BoxFuture<'_, Result<(), CatalogError>>;

    fn list_images(&self, item_id: ItemId) -> BoxFuture<'_, Result<Vec<Image>, CatalogError>>;
    fn upsert_image(&self, image: Image) -> BoxFuture<'_, Result<(), CatalogError>>;
    fn delete_image(&self, id: ImageId) -> BoxFuture<'_, Result<(), CatalogError>>;

    fn list_characters(
        &self,
        item_id: ItemId,
    ) -> BoxFuture<'_, Result<Vec<Character>, CatalogError>>;
    fn upsert_character(&self, ch: Character) -> BoxFuture<'_, Result<(), CatalogError>>;
    fn delete_character(&self, id: CharacterId) -> BoxFuture<'_, Result<(), CatalogError>>;

    fn list_links(&self, item_id: ItemId) -> BoxFuture<'_, Result<Vec<Link>, CatalogError>>;
    fn upsert_link(&self, link: Link) -> BoxFuture<'_, Result<(), CatalogError>>;
    fn delete_link(&self, id: LinkId) -> BoxFuture<'_, Result<(), CatalogError>>;

    fn save_work_candidates(
        &self,
        item_id: ItemId,
        cands: Vec<WorkCandidate>,
    ) -> BoxFuture<'_, Result<(), CatalogError>>;
    fn list_work_candidates(
        &self,
        item_id: ItemId,
    ) -> BoxFuture<'_, Result<Vec<WorkCandidate>, CatalogError>>;
}

#[derive(Debug, Clone)]
pub struct JobError(pub String);
impl std::fmt::Display for JobError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for JobError {}

pub trait JobQueue: Send + Sync {
    fn enqueue(&self, job: Job) -> BoxFuture<'_, Result<(), JobError>>;
    fn get(&self, id: JobId) -> BoxFuture<'_, Result<Option<Job>, JobError>>;
    fn list(&self, limit: u32) -> BoxFuture<'_, Result<Vec<Job>, JobError>>;
    fn list_for_item(&self, item_id: ItemId) -> BoxFuture<'_, Result<Vec<Job>, JobError>>;
    /// Claim a pending/expired-lease job. Lease duration in seconds.
    fn lease_next(&self, worker: &str, lease_secs: i64) -> BoxFuture<'_, Result<Option<Job>, JobError>>;
    fn ack(&self, id: JobId, state: JobState, result: serde_json::Value) -> BoxFuture<'_, Result<(), JobError>>;
    fn retry(&self, id: JobId, error: &str, backoff_secs: i64) -> BoxFuture<'_, Result<(), JobError>>;
    fn set_state(&self, id: JobId, state: JobState, error: Option<String>) -> BoxFuture<'_, Result<(), JobError>>;
    fn count_open(&self) -> BoxFuture<'_, Result<u32, JobError>>;
}

pub trait Plugin: Send + Sync {
    fn name(&self) -> &str;
    fn version(&self) -> &str;
    fn matches(&self, url: &SimpleUrl) -> bool;
    fn extract<'a>(
        &'a self,
        url: &'a SimpleUrl,
        ctx: &'a PluginContext,
    ) -> BoxFuture<'a, Result<ExtractResult, ExtractError>>;
}

pub trait PluginRegistry: Send + Sync {
    fn select(&self, url: &SimpleUrl) -> Option<&dyn Plugin>;
    fn all(&self) -> Vec<&dyn Plugin>;
}

pub trait UrlNormalizer: Send + Sync {
    fn canonicalize(&self, raw: &str) -> Result<String, String>;
    fn parse(&self, raw: &str) -> Result<SimpleUrl, String> {
        SimpleUrl::parse(raw)
    }
}

#[derive(Debug, Clone)]
pub struct FetchRequest {
    pub url: String,
    pub max_bytes: u64,
    pub timeout_secs: u64,
    pub host_hint: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FetchResponse {
    pub status: u16,
    pub final_url: String,
    pub content_type: String,
    pub body: Vec<u8>,
    pub headers: Vec<(String, String)>,
}

impl FetchResponse {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn is_challenge(&self) -> bool {
        let t = self.text();
        let low = t.to_ascii_lowercase();
        self.status == 403
            || self.status == 503
            || low.contains("just a moment")
            || low.contains("cf-challenge")
            || low.contains("cf-browser-verification")
            || low.contains("_cf_chl")
            || low.contains("checking your browser")
            || low.contains("attention required") && low.contains("cloudflare")
    }
}

pub trait Fetcher: Send + Sync {
    fn get<'a>(&'a self, req: FetchRequest) -> BoxFuture<'a, Result<FetchResponse, String>>;
    fn enabled(&self) -> bool {
        true
    }
}

#[derive(Debug, Clone)]
pub struct BrowserFetch {
    pub url: String,
    pub session_dir: PathBuf,
    pub headed: bool,
    pub timeout_secs: u64,
}

pub trait Browser: Send + Sync {
    fn enabled(&self) -> bool;
    fn fetch<'a>(&'a self, req: BrowserFetch) -> BoxFuture<'a, Result<FetchResponse, String>>;
    fn open_challenge<'a>(
        &'a self,
        url: &'a str,
        session_dir: &'a Path,
    ) -> BoxFuture<'a, Result<(), String>>;
}

pub trait HostSessions: Send + Sync {
    fn dir_for_host(&self, host: &str) -> PathBuf;
    fn has_session(&self, host: &str) -> bool;
    fn clear(&self, host: &str) -> Result<(), String>;
}

#[derive(Debug, Clone)]
pub struct StoreImage {
    pub item_id: ItemId,
    pub url: Option<String>,
    pub bytes: Option<Vec<u8>>,
    pub role: ImageRole,
    pub character_name: Option<String>,
    pub rank: i32,
    pub why: String,
    pub store: bool,
    pub is_user_upload: bool,
    pub filename_hint: Option<String>,
}

pub trait Images: Send + Sync {
    fn store<'a>(&'a self, req: StoreImage) -> BoxFuture<'a, Result<Image, String>>;
    fn delete_file(&self, stored_path: &str) -> Result<(), String>;
    fn abs_path(&self, stored_path: &str) -> PathBuf;
    fn scrape_cap(&self) -> u32;
}

#[derive(Debug, Clone)]
pub struct Transcript {
    pub text: String,
    pub timestamps: Vec<(f32, String)>,
}

pub trait Asr: Send + Sync {
    fn enabled(&self) -> bool;
    fn transcribe<'a>(&'a self, audio_path: &'a Path) -> BoxFuture<'a, Result<Transcript, String>>;
}

pub trait Llm: Send + Sync {
    fn enabled(&self) -> bool;
    fn complete<'a>(&'a self, prompt: &'a str) -> BoxFuture<'a, Result<String, String>>;
    fn complete_json<'a>(
        &'a self,
        prompt: &'a str,
    ) -> BoxFuture<'a, Result<serde_json::Value, String>>;
}

pub trait Vlm: Send + Sync {
    fn enabled(&self) -> bool;
    fn describe<'a>(
        &'a self,
        images: &'a [PathBuf],
        prompt: &'a str,
    ) -> BoxFuture<'a, Result<String, String>>;
}

pub trait WorkLookup: Send + Sync {
    fn enabled(&self) -> bool;
    fn lookup<'a>(
        &'a self,
        title: &'a str,
        hints: &'a [String],
    ) -> BoxFuture<'a, Result<Vec<WorkCandidate>, String>>;
}

pub trait CharacterLookup: Send + Sync {
    fn enabled(&self) -> bool;
    fn lookup<'a>(
        &'a self,
        work_id_or_url: &'a str,
    ) -> BoxFuture<'a, Result<Vec<CharacterHit>, String>>;
}

pub trait Clock: Send + Sync {
    fn now_secs(&self) -> i64;
}

pub trait Logger: Send + Sync {
    fn info(&self, msg: &str);
    fn warn(&self, msg: &str);
    fn error(&self, msg: &str);
    fn debug(&self, msg: &str);
}

/// Sidecar / optional-tool handles passed into plugins.
pub struct PluginContext {
    pub fetcher: std::sync::Arc<dyn Fetcher>,
    pub browser: std::sync::Arc<dyn Browser>,
    pub sessions: std::sync::Arc<dyn HostSessions>,
    pub asr: std::sync::Arc<dyn Asr>,
    pub llm: std::sync::Arc<dyn Llm>,
    pub vlm: std::sync::Arc<dyn Vlm>,
    pub work_lookup: std::sync::Arc<dyn WorkLookup>,
    pub character_lookup: std::sync::Arc<dyn CharacterLookup>,
    pub clock: std::sync::Arc<dyn Clock>,
    pub logger: std::sync::Arc<dyn Logger>,
    pub max_scrape_images: u32,
    pub enable_enrichment: bool,
    pub yt_dlp: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
    pub data_dir: PathBuf,
    pub job_max_pages: u32,
    pub job_max_lookups: u32,
    pub job_timeout_secs: u64,
}

impl Clone for PluginContext {
    fn clone(&self) -> Self {
        Self {
            fetcher: self.fetcher.clone(),
            browser: self.browser.clone(),
            sessions: self.sessions.clone(),
            asr: self.asr.clone(),
            llm: self.llm.clone(),
            vlm: self.vlm.clone(),
            work_lookup: self.work_lookup.clone(),
            character_lookup: self.character_lookup.clone(),
            clock: self.clock.clone(),
            logger: self.logger.clone(),
            max_scrape_images: self.max_scrape_images,
            enable_enrichment: self.enable_enrichment,
            yt_dlp: self.yt_dlp.clone(),
            ffmpeg: self.ffmpeg.clone(),
            data_dir: self.data_dir.clone(),
            job_max_pages: self.job_max_pages,
            job_max_lookups: self.job_max_lookups,
            job_timeout_secs: self.job_timeout_secs,
        }
    }
}

pub mod fakes;
pub mod none;
