use crate::context::AppContext;
use crate::merge::{apply_patch, merge_extract};
use domain::*;
use ports::*;
use std::path::Path;

pub struct IngestService {
    pub ctx: AppContext,
}

impl IngestService {
    pub fn new(ctx: AppContext) -> Self {
        Self { ctx }
    }

    pub async fn ingest_urls(&self, req: IngestRequest) -> Result<Vec<IngestOutcome>, String> {
        let mut out = Vec::new();
        for raw in &req.urls {
            let raw = raw.trim();
            if raw.is_empty() || raw.starts_with('#') {
                continue;
            }
            out.push(self.ingest_one(raw, &req).await?);
        }
        Ok(out)
    }

    pub fn parse_txt(text: &str) -> Vec<String> {
        text.lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| l.to_string())
            .collect()
    }

    pub async fn ingest_txt(
        &self,
        text: &str,
        cap: Option<u32>,
        force: bool,
    ) -> Result<Vec<IngestOutcome>, String> {
        self.ingest_urls(IngestRequest {
            urls: Self::parse_txt(text),
            source: "txt".into(),
            scrape_image_cap: cap,
            force,
        })
        .await
    }

    async fn ingest_one(&self, raw: &str, req: &IngestRequest) -> Result<IngestOutcome, String> {
        let canonical = self
            .ctx
            .normalizer
            .canonicalize(raw)
            .unwrap_or_else(|_| raw.trim().to_string());
        let now = self.ctx.clock.now_secs();
        let cap = req.scrape_image_cap.unwrap_or(self.ctx.config.max_scrape_images);

        if !req.force {
            if let Some(existing) = self
                .ctx
                .catalog
                .find_by_canonical_url(&canonical)
                .await
                .map_err(|e| e.0)?
            {
                // duplicate: enqueue optional rescrape only if force
                return Ok(IngestOutcome {
                    item_id: existing.id,
                    job_id: JobId::new(),
                    url: raw.to_string(),
                    canonical_url: canonical,
                    duplicate: true,
                    stub: false,
                });
            }
        } else if let Some(existing) = self
            .ctx
            .catalog
            .find_by_canonical_url(&canonical)
            .await
            .map_err(|e| e.0)?
        {
            let mut job = Job::new(JobKind::Rescrape, canonical.clone(), Some(existing.id), now);
            job.payload = serde_json::json!({
                "scrape_image_cap": cap,
                "force": true,
                "source": req.source,
            });
            let jid = job.id;
            self.ctx.jobs.enqueue(job).await.map_err(|e| e.0)?;
            return Ok(IngestOutcome {
                item_id: existing.id,
                job_id: jid,
                url: raw.to_string(),
                canonical_url: canonical,
                duplicate: true,
                stub: false,
            });
        }

        let parsed = SimpleUrl::parse(&canonical).ok();
        let plugin = parsed.as_ref().and_then(|u| self.ctx.plugins.select(u));
        let stub = plugin.is_none();

        let mut item = Item::stub(Some(canonical.clone()), now, cap);
        if let Some(p) = plugin {
            item.plugin_name = Some(p.name().into());
            item.plugin_version = Some(p.version().into());
            item.warnings.clear();
            item.status = ItemStatus::Draft;
            item.low_confidence_fields.clear();
        }
        item.scrape_image_cap = cap;
        if stub {
            item.title = canonical.clone();
        }
        let item_id = item.id;
        self.ctx.catalog.upsert_item(item).await.map_err(|e| e.0)?;

        let mut job = Job::new(JobKind::Ingest, canonical.clone(), Some(item_id), now);
        job.payload = serde_json::json!({
            "scrape_image_cap": cap,
            "force": req.force,
            "source": req.source,
            "stub": stub,
        });
        if stub {
            job.state = JobState::Succeeded;
            job.result = serde_json::json!({"stub": true, "reason": "no_plugin"});
        }
        let job_id = job.id;
        self.ctx.jobs.enqueue(job).await.map_err(|e| e.0)?;
        Ok(IngestOutcome {
            item_id,
            job_id,
            url: raw.to_string(),
            canonical_url: canonical,
            duplicate: false,
            stub,
        })
    }

    pub async fn create_manual(
        &self,
        title: String,
        work_title: String,
        item_type: ItemType,
        description: String,
        notes: String,
        product_urls: Vec<String>,
    ) -> Result<ItemId, String> {
        let now = self.ctx.clock.now_secs();
        let mut item = Item::stub(None, now, self.ctx.config.max_scrape_images);
        item.title = title;
        item.work_title = work_title;
        item.item_type = item_type;
        item.description = description;
        item.notes = notes;
        item.status = ItemStatus::Draft;
        item.warnings.clear();
        item.low_confidence_fields.clear();
        item.plugin_name = Some("manual".into());
        item.plugin_version = Some("1".into());
        item.mark_user_modified("title");
        if !item.work_title.is_empty() {
            item.mark_user_modified("work_title");
        }
        if !item.notes.is_empty() {
            item.mark_user_modified("notes");
        }
        let id = item.id;
        self.ctx.catalog.upsert_item(item).await.map_err(|e| e.0)?;
        for (i, u) in product_urls.into_iter().filter(|u| !u.trim().is_empty()).enumerate() {
            let kind = classify_link(&u);
            self.ctx
                .catalog
                .upsert_link(Link {
                    id: LinkId::new(),
                    item_id: id,
                    kind,
                    url: u.trim().to_string(),
                    label: format!("product {}", i + 1),
                })
                .await
                .map_err(|e| e.0)?;
        }
        Ok(id)
    }

    pub async fn patch_item(&self, id: ItemId, patch: ItemPatch) -> Result<Item, String> {
        let mut item = self
            .ctx
            .catalog
            .get_item(id)
            .await
            .map_err(|e| e.0)?
            .ok_or_else(|| "item not found".to_string())?;
        apply_patch(&mut item, patch);
        item.updated_at = self.ctx.clock.now_secs();
        self.ctx
            .catalog
            .upsert_item(item.clone())
            .await
            .map_err(|e| e.0)?;
        Ok(item)
    }

    pub async fn persist_extract(
        &self,
        item_id: ItemId,
        extract: ExtractResult,
        overwrite: bool,
        cap: u32,
    ) -> Result<Item, String> {
        let existing = self
            .ctx
            .catalog
            .get_item(item_id)
            .await
            .map_err(|e| e.0)?
            .ok_or_else(|| "item not found".to_string())?;
        let mut merged = merge_extract(&existing, &extract, overwrite);
        merged.updated_at = self.ctx.clock.now_secs();
        if merged.title.is_empty() {
            merged.title = extract.title.clone();
        }
        if merged.title.is_empty() {
            merged.title = merged
                .canonical_url
                .clone()
                .unwrap_or_else(|| "untitled".into());
        }

        // links
        let existing_links = self.ctx.catalog.list_links(item_id).await.map_err(|e| e.0)?;
        for l in extract.links {
            if existing_links.iter().any(|e| e.url == l.url) {
                continue;
            }
            self.ctx
                .catalog
                .upsert_link(Link {
                    id: LinkId::new(),
                    item_id,
                    kind: l.kind,
                    url: l.url,
                    label: l.label,
                })
                .await
                .map_err(|e| e.0)?;
        }

        // characters — never resurrect user-deleted; never clobber user-edited
        let existing_chars = self
            .ctx
            .catalog
            .list_characters(item_id)
            .await
            .map_err(|e| e.0)?;
        if overwrite || !existing.is_user_modified("characters") {
            for (i, c) in extract.characters.iter().enumerate() {
                if existing_chars
                    .iter()
                    .any(|e| e.user_deleted && e.name.eq_ignore_ascii_case(&c.name))
                {
                    continue;
                }
                if let Some(old) = existing_chars
                    .iter()
                    .find(|e| e.name.eq_ignore_ascii_case(&c.name))
                {
                    if old.user_created {
                        continue;
                    }
                } else {
                    self.ctx
                        .catalog
                        .upsert_character(Character {
                            id: CharacterId::new(),
                            item_id,
                            name: c.name.clone(),
                            name_original: c.name_original.clone(),
                            role: c.role.clone(),
                            look_notes: c.look_notes.clone(),
                            portrait_image_id: None,
                            source: c.source.clone(),
                            confidence: c.confidence,
                            sort_order: i as i32,
                            user_created: false,
                            user_deleted: false,
                        })
                        .await
                        .map_err(|e| e.0)?;
                }
            }
        }

        // images: download store:true in rank order until cap (cover first)
        let mut ranked = extract.images.clone();
        ranked.sort_by_key(|i| {
            let cover_boost = if i.role == ImageRole::Cover { -1000 } else { 0 };
            cover_boost + i.rank
        });
        let existing_imgs = self.ctx.catalog.list_images(item_id).await.map_err(|e| e.0)?;
        let user_cover = existing.is_user_modified("cover")
            || existing_imgs.iter().any(|i| i.is_cover && i.is_user_upload);
        let mut stored_scrape = existing_imgs
            .iter()
            .filter(|i| !i.is_user_upload && !i.analysis_only)
            .count() as u32;

        for img in ranked {
            if img.store {
                if stored_scrape >= cap {
                    continue;
                }
                if existing_imgs
                    .iter()
                    .any(|e| e.original_url.as_deref() == Some(img.url.as_str()))
                {
                    continue;
                }
                match self
                    .download_and_store(item_id, &img, stored_scrape as i32)
                    .await
                {
                    Ok(stored) => {
                        let mut stored = stored;
                        if stored.role == ImageRole::Cover && !user_cover {
                            stored.is_cover = true;
                            merged.cover_image_id = Some(stored.id);
                            // unset other covers
                            for old in &existing_imgs {
                                if old.is_cover && !old.is_user_upload {
                                    let mut o = old.clone();
                                    o.is_cover = false;
                                    self.ctx.catalog.upsert_image(o).await.map_err(|e| e.0)?;
                                }
                            }
                        }
                        self.ctx.catalog.upsert_image(stored).await.map_err(|e| e.0)?;
                        stored_scrape += 1;
                    }
                    Err(e) => merged.warnings.push(format!("image download failed: {e}")),
                }
            } else {
                // analysis frame: store then caller may delete
                match self.download_and_store(item_id, &img, 999).await {
                    Ok(stored) => {
                        self.ctx
                            .catalog
                            .upsert_image(stored.clone())
                            .await
                            .map_err(|e| e.0)?;
                        if !self.ctx.config.store_analysis_frames {
                            let _ = self.ctx.images.delete_file(&stored.stored_path);
                            self.ctx
                                .catalog
                                .delete_image(stored.id)
                                .await
                                .map_err(|e| e.0)?;
                        }
                    }
                    Err(e) => self.ctx.logger.warn(&format!("analysis frame: {e}")),
                }
            }
        }

        self.ctx
            .catalog
            .upsert_item(merged.clone())
            .await
            .map_err(|e| e.0)?;
        Ok(merged)
    }

    async fn download_and_store(
        &self,
        item_id: ItemId,
        img: &ExtractImage,
        rank: i32,
    ) -> Result<Image, String> {
        let bytes = if img.url.starts_with("data:") {
            None
        } else if Path::new(&img.url).exists() {
            Some(std::fs::read(&img.url).map_err(|e| e.to_string())?)
        } else {
            let resp = self
                .ctx
                .fetcher
                .get(FetchRequest {
                    url: img.url.clone(),
                    max_bytes: self.ctx.config.fetch_max_bytes,
                    timeout_secs: self.ctx.config.fetch_timeout_secs,
                    host_hint: None,
                })
                .await?;
            Some(resp.body)
        };
        self.ctx
            .images
            .store(StoreImage {
                item_id,
                url: Some(img.url.clone()),
                bytes,
                role: img.role,
                character_name: img.character_name.clone(),
                rank,
                why: img.why.clone(),
                store: img.store,
                is_user_upload: false,
                filename_hint: None,
            })
            .await
    }

    pub async fn upload_image(
        &self,
        item_id: ItemId,
        bytes: Vec<u8>,
        filename: String,
        role: ImageRole,
    ) -> Result<Image, String> {
        let img = self
            .ctx
            .images
            .store(StoreImage {
                item_id,
                url: None,
                bytes: Some(bytes),
                role,
                character_name: None,
                rank: 0,
                why: "user upload".into(),
                store: true,
                is_user_upload: true,
                filename_hint: Some(filename),
            })
            .await?;
        let mut img = img;
        if role == ImageRole::Cover {
            img.is_cover = true;
            if let Some(mut item) = self.ctx.catalog.get_item(item_id).await.map_err(|e| e.0)? {
                item.cover_image_id = Some(img.id);
                item.mark_user_modified("cover");
                item.updated_at = self.ctx.clock.now_secs();
                self.ctx.catalog.upsert_item(item).await.map_err(|e| e.0)?;
            }
        }
        self.ctx
            .catalog
            .upsert_image(img.clone())
            .await
            .map_err(|e| e.0)?;
        Ok(img)
    }
}

pub fn classify_link(url: &str) -> LinkKind {
    let u = url.to_ascii_lowercase();
    if u.contains("vndb.org") {
        LinkKind::Vndb
    } else if u.contains("steampowered.com") || u.contains("store.steam") {
        LinkKind::Steam
    } else if u.contains("dlsite.com") {
        LinkKind::Dlsite
    } else if u.contains("youtube.com") || u.contains("youtu.be") {
        LinkKind::Source
    } else {
        LinkKind::Other
    }
}
