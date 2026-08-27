//! In-memory fake adapters for tests. No network, no ML, no disk required
//! (ImagesFake writes under a provided temp directory).

use crate::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct CatInner {
    items: HashMap<ItemId, Item>,
    images: HashMap<ImageId, Image>,
    characters: HashMap<CharacterId, Character>,
    links: HashMap<LinkId, Link>,
    candidates: HashMap<ItemId, Vec<WorkCandidate>>,
}

#[derive(Clone, Default)]
pub struct MemoryCatalog {
    inner: Arc<Mutex<CatInner>>,
}

impl MemoryCatalog {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Catalog for MemoryCatalog {
    fn get_item(&self, id: ItemId) -> BoxFuture<'_, Result<Option<Item>, CatalogError>> {
        let g = self.inner.lock().unwrap();
        let v = g.items.get(&id).cloned();
        bf(async move { Ok(v) })
    }
    fn get_bundle(&self, id: ItemId) -> BoxFuture<'_, Result<Option<ItemBundle>, CatalogError>> {
        let g = self.inner.lock().unwrap();
        let Some(item) = g.items.get(&id).cloned() else {
            return bf(async { Ok(None) });
        };
        let images: Vec<_> = g.images.values().filter(|i| i.item_id == id).cloned().collect();
        let characters: Vec<_> = g
            .characters
            .values()
            .filter(|c| c.item_id == id)
            .cloned()
            .collect();
        let links: Vec<_> = g.links.values().filter(|l| l.item_id == id).cloned().collect();
        bf(async move {
            Ok(Some(ItemBundle {
                item,
                images,
                characters,
                links,
            }))
        })
    }
    fn find_by_canonical_url(
        &self,
        url: &str,
    ) -> BoxFuture<'_, Result<Option<Item>, CatalogError>> {
        let g = self.inner.lock().unwrap();
        let v = g
            .items
            .values()
            .find(|i| i.canonical_url.as_deref() == Some(url))
            .cloned();
        bf(async move { Ok(v) })
    }
    fn list_items(
        &self,
        query: Option<String>,
        status: Option<ItemStatus>,
        limit: u32,
        offset: u32,
    ) -> BoxFuture<'_, Result<Vec<Item>, CatalogError>> {
        let g = self.inner.lock().unwrap();
        let mut items: Vec<_> = g.items.values().cloned().collect();
        items.sort_by_key(|i| -i.updated_at);
        if let Some(st) = status {
            items.retain(|i| i.status == st);
        }
        if let Some(q) = query {
            let q = q.to_ascii_lowercase();
            items.retain(|i| {
                i.title.to_ascii_lowercase().contains(&q)
                    || i.work_title.to_ascii_lowercase().contains(&q)
                    || i.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
                    || i.canonical_url
                        .as_ref()
                        .map(|u| u.to_ascii_lowercase().contains(&q))
                        .unwrap_or(false)
            });
        }
        let skip = offset as usize;
        items = items.into_iter().skip(skip).take(limit as usize).collect();
        bf(async move { Ok(items) })
    }
    fn count_items(&self, query: Option<String>) -> BoxFuture<'_, Result<u32, CatalogError>> {
        let g = self.inner.lock().unwrap();
        let n = if let Some(q) = query {
            let q = q.to_ascii_lowercase();
            g.items
                .values()
                .filter(|i| {
                    i.title.to_ascii_lowercase().contains(&q)
                        || i.work_title.to_ascii_lowercase().contains(&q)
                })
                .count() as u32
        } else {
            g.items.len() as u32
        };
        bf(async move { Ok(n) })
    }
    fn upsert_item(&self, item: Item) -> BoxFuture<'_, Result<(), CatalogError>> {
        self.inner.lock().unwrap().items.insert(item.id, item);
        bf(async { Ok(()) })
    }
    fn delete_item(&self, id: ItemId) -> BoxFuture<'_, Result<(), CatalogError>> {
        let mut g = self.inner.lock().unwrap();
        g.items.remove(&id);
        g.images.retain(|_, i| i.item_id != id);
        g.characters.retain(|_, c| c.item_id != id);
        g.links.retain(|_, l| l.item_id != id);
        bf(async { Ok(()) })
    }
    fn list_images(&self, item_id: ItemId) -> BoxFuture<'_, Result<Vec<Image>, CatalogError>> {
        let g = self.inner.lock().unwrap();
        let mut v: Vec<_> = g
            .images
            .values()
            .filter(|i| i.item_id == item_id)
            .cloned()
            .collect();
        v.sort_by_key(|i| i.rank);
        bf(async move { Ok(v) })
    }
    fn upsert_image(&self, image: Image) -> BoxFuture<'_, Result<(), CatalogError>> {
        self.inner.lock().unwrap().images.insert(image.id, image);
        bf(async { Ok(()) })
    }
    fn delete_image(&self, id: ImageId) -> BoxFuture<'_, Result<(), CatalogError>> {
        self.inner.lock().unwrap().images.remove(&id);
        bf(async { Ok(()) })
    }
    fn list_characters(
        &self,
        item_id: ItemId,
    ) -> BoxFuture<'_, Result<Vec<Character>, CatalogError>> {
        let g = self.inner.lock().unwrap();
        let mut v: Vec<_> = g
            .characters
            .values()
            .filter(|c| c.item_id == item_id)
            .cloned()
            .collect();
        v.sort_by_key(|c| c.sort_order);
        bf(async move { Ok(v) })
    }
    fn upsert_character(&self, ch: Character) -> BoxFuture<'_, Result<(), CatalogError>> {
        self.inner.lock().unwrap().characters.insert(ch.id, ch);
        bf(async { Ok(()) })
    }
    fn delete_character(&self, id: CharacterId) -> BoxFuture<'_, Result<(), CatalogError>> {
        self.inner.lock().unwrap().characters.remove(&id);
        bf(async { Ok(()) })
    }
    fn list_links(&self, item_id: ItemId) -> BoxFuture<'_, Result<Vec<Link>, CatalogError>> {
        let v: Vec<_> = self
            .inner
            .lock()
            .unwrap()
            .links
            .values()
            .filter(|l| l.item_id == item_id)
            .cloned()
            .collect();
        bf(async move { Ok(v) })
    }
    fn upsert_link(&self, link: Link) -> BoxFuture<'_, Result<(), CatalogError>> {
        self.inner.lock().unwrap().links.insert(link.id, link);
        bf(async { Ok(()) })
    }
    fn delete_link(&self, id: LinkId) -> BoxFuture<'_, Result<(), CatalogError>> {
        self.inner.lock().unwrap().links.remove(&id);
        bf(async { Ok(()) })
    }
    fn save_work_candidates(
        &self,
        item_id: ItemId,
        cands: Vec<WorkCandidate>,
    ) -> BoxFuture<'_, Result<(), CatalogError>> {
        self.inner.lock().unwrap().candidates.insert(item_id, cands);
        bf(async { Ok(()) })
    }
    fn list_work_candidates(
        &self,
        item_id: ItemId,
    ) -> BoxFuture<'_, Result<Vec<WorkCandidate>, CatalogError>> {
        let v = self
            .inner
            .lock()
            .unwrap()
            .candidates
            .get(&item_id)
            .cloned()
            .unwrap_or_default();
        bf(async move { Ok(v) })
    }
}

#[derive(Default)]
struct JobInner {
    jobs: HashMap<JobId, Job>,
}

#[derive(Clone)]
pub struct MemoryJobQueue {
    inner: Arc<Mutex<JobInner>>,
    clock: Arc<dyn Clock>,
}

impl MemoryJobQueue {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(JobInner::default())),
            clock,
        }
    }
}

impl JobQueue for MemoryJobQueue {
    fn enqueue(&self, job: Job) -> BoxFuture<'_, Result<(), JobError>> {
        self.inner.lock().unwrap().jobs.insert(job.id, job);
        bf(async { Ok(()) })
    }
    fn get(&self, id: JobId) -> BoxFuture<'_, Result<Option<Job>, JobError>> {
        let v = self.inner.lock().unwrap().jobs.get(&id).cloned();
        bf(async move { Ok(v) })
    }
    fn list(&self, limit: u32) -> BoxFuture<'_, Result<Vec<Job>, JobError>> {
        let mut v: Vec<_> = self.inner.lock().unwrap().jobs.values().cloned().collect();
        v.sort_by_key(|j| -j.created_at);
        v.truncate(limit as usize);
        bf(async move { Ok(v) })
    }
    fn list_for_item(&self, item_id: ItemId) -> BoxFuture<'_, Result<Vec<Job>, JobError>> {
        let v: Vec<_> = self
            .inner
            .lock()
            .unwrap()
            .jobs
            .values()
            .filter(|j| j.item_id == Some(item_id))
            .cloned()
            .collect();
        bf(async move { Ok(v) })
    }
    fn lease_next(&self, _worker: &str, lease_secs: i64) -> BoxFuture<'_, Result<Option<Job>, JobError>> {
        let now = self.clock.now_secs();
        let mut g = self.inner.lock().unwrap();
        let mut chosen: Option<JobId> = None;
        for j in g.jobs.values() {
            let expired = j.lease_until.map(|t| t < now).unwrap_or(true);
            if j.state == JobState::Pending && expired {
                chosen = Some(j.id);
                break;
            }
            if j.state == JobState::Running && j.lease_until.map(|t| t < now).unwrap_or(true) {
                chosen = Some(j.id);
                break;
            }
        }
        if let Some(id) = chosen {
            if let Some(j) = g.jobs.get_mut(&id) {
                j.state = JobState::Running;
                j.attempts += 1;
                j.lease_until = Some(now + lease_secs);
                j.updated_at = now;
                let out = j.clone();
                return bf(async move { Ok(Some(out)) });
            }
        }
        bf(async { Ok(None) })
    }
    fn ack(
        &self,
        id: JobId,
        state: JobState,
        result: serde_json::Value,
    ) -> BoxFuture<'_, Result<(), JobError>> {
        let now = self.clock.now_secs();
        if let Some(j) = self.inner.lock().unwrap().jobs.get_mut(&id) {
            j.state = state;
            j.result = result;
            j.lease_until = None;
            j.updated_at = now;
        }
        bf(async { Ok(()) })
    }
    fn retry(&self, id: JobId, error: &str, backoff_secs: i64) -> BoxFuture<'_, Result<(), JobError>> {
        let now = self.clock.now_secs();
        let err = error.to_string();
        if let Some(j) = self.inner.lock().unwrap().jobs.get_mut(&id) {
            if j.attempts >= j.max_attempts {
                j.state = JobState::Failed;
                j.last_error = Some(err);
            } else {
                j.state = JobState::Pending;
                j.last_error = Some(err);
                j.lease_until = Some(now + backoff_secs);
            }
            j.updated_at = now;
        }
        bf(async { Ok(()) })
    }
    fn set_state(
        &self,
        id: JobId,
        state: JobState,
        error: Option<String>,
    ) -> BoxFuture<'_, Result<(), JobError>> {
        let now = self.clock.now_secs();
        if let Some(j) = self.inner.lock().unwrap().jobs.get_mut(&id) {
            j.state = state;
            if error.is_some() {
                j.last_error = error;
            }
            j.updated_at = now;
        }
        bf(async { Ok(()) })
    }
    fn count_open(&self) -> BoxFuture<'_, Result<u32, JobError>> {
        let n = self
            .inner
            .lock()
            .unwrap()
            .jobs
            .values()
            .filter(|j| {
                matches!(
                    j.state,
                    JobState::Pending | JobState::Running | JobState::NeedsChallenge
                )
            })
            .count() as u32;
        bf(async move { Ok(n) })
    }
}

/// Map of URL -> body for FakeFetcher.
#[derive(Clone, Default)]
pub struct FakeFetcher {
    pub pages: Arc<Mutex<HashMap<String, FetchResponse>>>,
    pub challenge_urls: Arc<Mutex<Vec<String>>>,
    pub hits: Arc<Mutex<Vec<String>>>,
}

impl FakeFetcher {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn add_text(&self, url: &str, body: &str) {
        self.pages.lock().unwrap().insert(
            url.to_string(),
            FetchResponse {
                status: 200,
                final_url: url.to_string(),
                content_type: "text/html".into(),
                body: body.as_bytes().to_vec(),
                headers: vec![],
            },
        );
    }
    pub fn add_json(&self, url: &str, body: &str) {
        self.pages.lock().unwrap().insert(
            url.to_string(),
            FetchResponse {
                status: 200,
                final_url: url.to_string(),
                content_type: "application/json".into(),
                body: body.as_bytes().to_vec(),
                headers: vec![],
            },
        );
    }
    pub fn add_bytes(&self, url: &str, mime: &str, body: Vec<u8>) {
        self.pages.lock().unwrap().insert(
            url.to_string(),
            FetchResponse {
                status: 200,
                final_url: url.to_string(),
                content_type: mime.into(),
                body,
                headers: vec![],
            },
        );
    }
    pub fn add_challenge(&self, url: &str) {
        self.pages.lock().unwrap().insert(
            url.to_string(),
            FetchResponse {
                status: 403,
                final_url: url.to_string(),
                content_type: "text/html".into(),
                body: b"<html>Just a moment... cf-challenge _cf_chl</html>".to_vec(),
                headers: vec![],
            },
        );
    }
}

impl Fetcher for FakeFetcher {
    fn get(&self, req: FetchRequest) -> BoxFuture<'_, Result<FetchResponse, String>> {
        self.hits.lock().unwrap().push(req.url.clone());
        let pages = self.pages.lock().unwrap();
        if let Some(r) = pages.get(&req.url).cloned() {
            return bf(async move { Ok(r) });
        }
        // prefix match (oembed urls with query)
        for (k, v) in pages.iter() {
            if req.url.starts_with(k) || k.starts_with(&req.url) || req.url.contains(k) {
                let r = v.clone();
                return bf(async move { Ok(r) });
            }
        }
        let url = req.url.clone();
        bf(async move { Err(format!("fake fetch miss: {url}")) })
    }
}

pub struct FakeLlm {
    pub enabled_flag: bool,
    pub scripted: Mutex<Vec<String>>,
    pub last_prompt: Mutex<Option<String>>,
}
impl FakeLlm {
    pub fn new(replies: Vec<String>) -> Self {
        Self {
            enabled_flag: true,
            scripted: Mutex::new(replies),
            last_prompt: Mutex::new(None),
        }
    }
}
impl Llm for FakeLlm {
    fn enabled(&self) -> bool {
        self.enabled_flag
    }
    fn complete(&self, prompt: &str) -> BoxFuture<'_, Result<String, String>> {
        *self.last_prompt.lock().unwrap() = Some(prompt.to_string());
        let mut g = self.scripted.lock().unwrap();
        let r = if g.is_empty() {
            "{}".into()
        } else {
            g.remove(0)
        };
        bf(async move { Ok(r) })
    }
    fn complete_json(&self, prompt: &str) -> BoxFuture<'_, Result<serde_json::Value, String>> {
        let p = prompt.to_string();
        bf(async move {
            let s = self.complete(&p).await?;
            serde_json::from_str(&s).map_err(|e| e.to_string())
        })
    }
}

pub struct FakeVlm {
    pub enabled_flag: bool,
    pub reply: String,
}
impl FakeVlm {
    pub fn new(reply: &str) -> Self {
        Self {
            enabled_flag: true,
            reply: reply.into(),
        }
    }
}
impl Vlm for FakeVlm {
    fn enabled(&self) -> bool {
        self.enabled_flag
    }
    fn describe(&self, _i: &[PathBuf], _p: &str) -> BoxFuture<'_, Result<String, String>> {
        let r = self.reply.clone();
        bf(async move { Ok(r) })
    }
}

pub struct FakeAsr {
    pub text: String,
}
impl Asr for FakeAsr {
    fn enabled(&self) -> bool {
        true
    }
    fn transcribe(&self, _p: &Path) -> BoxFuture<'_, Result<Transcript, String>> {
        let t = Transcript {
            text: self.text.clone(),
            timestamps: vec![(0.0, self.text.clone())],
        };
        bf(async move { Ok(t) })
    }
}

pub struct FakeWorkLookup {
    pub hits: Vec<WorkCandidate>,
}
impl WorkLookup for FakeWorkLookup {
    fn enabled(&self) -> bool {
        true
    }
    fn lookup(&self, _t: &str, _h: &[String]) -> BoxFuture<'_, Result<Vec<WorkCandidate>, String>> {
        let h = self.hits.clone();
        bf(async move { Ok(h) })
    }
}

pub struct FakeCharacterLookup {
    pub hits: Vec<CharacterHit>,
}
impl CharacterLookup for FakeCharacterLookup {
    fn enabled(&self) -> bool {
        true
    }
    fn lookup(&self, _id: &str) -> BoxFuture<'_, Result<Vec<CharacterHit>, String>> {
        let h = self.hits.clone();
        bf(async move { Ok(h) })
    }
}

pub struct FakeBrowser {
    pub enabled_flag: bool,
    pub opened: Mutex<Vec<String>>,
}
impl FakeBrowser {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled_flag: enabled,
            opened: Mutex::new(Vec::new()),
        }
    }
}
impl Browser for FakeBrowser {
    fn enabled(&self) -> bool {
        self.enabled_flag
    }
    fn fetch(&self, req: BrowserFetch) -> BoxFuture<'_, Result<FetchResponse, String>> {
        bf(async move {
            Ok(FetchResponse {
                status: 200,
                final_url: req.url,
                content_type: "text/html".into(),
                body: b"<html>ok after challenge</html>".to_vec(),
                headers: vec![],
            })
        })
    }
    fn open_challenge(&self, url: &str, _dir: &Path) -> BoxFuture<'_, Result<(), String>> {
        self.opened.lock().unwrap().push(url.to_string());
        bf(async { Ok(()) })
    }
}

pub struct FakeSessions {
    pub root: PathBuf,
}
impl HostSessions for FakeSessions {
    fn dir_for_host(&self, host: &str) -> PathBuf {
        self.root.join(host)
    }
    fn has_session(&self, host: &str) -> bool {
        self.root.join(host).join("storage_state.json").exists()
    }
    fn clear(&self, host: &str) -> Result<(), String> {
        let p = self.root.join(host);
        if p.exists() {
            std::fs::remove_dir_all(&p).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

pub struct FakeImages {
    pub root: PathBuf,
    pub cap: u32,
}
impl FakeImages {
    pub fn new(root: PathBuf, cap: u32) -> Self {
        std::fs::create_dir_all(root.join("images")).ok();
        Self { root, cap }
    }
}
impl Images for FakeImages {
    fn store(&self, req: StoreImage) -> BoxFuture<'_, Result<Image, String>> {
        let root = self.root.clone();
        bf(async move {
            let id = ImageId::new();
            let bytes = req.bytes.unwrap_or_else(|| b"fake-img".to_vec());
            let rel = format!("images/{id}.bin");
            let path = root.join(&rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
            Ok(Image {
                id,
                item_id: req.item_id,
                role: req.role,
                character_name: req.character_name,
                rank: req.rank,
                why: req.why,
                stored_path: rel,
                original_url: req.url,
                is_user_upload: req.is_user_upload,
                is_cover: req.role == ImageRole::Cover,
                width: None,
                height: None,
                mime: "application/octet-stream".into(),
                analysis_only: !req.store,
            })
        })
    }
    fn delete_file(&self, stored_path: &str) -> Result<(), String> {
        let p = self.root.join(stored_path);
        if p.exists() {
            std::fs::remove_file(p).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    fn abs_path(&self, stored_path: &str) -> PathBuf {
        self.root.join(stored_path)
    }
    fn scrape_cap(&self) -> u32 {
        self.cap
    }
}

pub struct StaticRegistry {
    pub plugins: Vec<Arc<dyn Plugin>>,
}
impl PluginRegistry for StaticRegistry {
    fn select(&self, url: &SimpleUrl) -> Option<&dyn Plugin> {
        self.plugins
            .iter()
            .find(|p| p.matches(url))
            .map(|p| p.as_ref())
    }
    fn all(&self) -> Vec<&dyn Plugin> {
        self.plugins.iter().map(|p| p.as_ref()).collect()
    }
}
