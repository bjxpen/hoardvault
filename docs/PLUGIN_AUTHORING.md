# Plugin authoring guide

Plugins are **Rust modules in this workspace**, compiled in. There is no `.dll` ABI in v1 and plugins **must not** call the HTTP API.

See `crates/plugins/src/youtube.rs` and `tiangal.rs`.

## Contract

Implement `ports::Plugin`:

```rust
fn name(&self) -> &str;
fn version(&self) -> &str;
fn matches(&self, url: &SimpleUrl) -> bool;
fn extract(&self, url: &SimpleUrl, ctx: &PluginContext)
    -> BoxFuture<'_, Result<ExtractResult, ExtractError>>;
```

Register in `InProcessRegistry::v1()`.

`ExtractResult` (stable, `domain::ExtractResult`):

- `title` (raw), `work_title` (resolved; separate)
- `suggested_type`, `creators`, capped `description`, `art_style` (grounded or empty), `tags`
- `images[]`: url, `role` = `cover|character|screenshot|gallery|frame|other`, optional `character_name`, `rank`, `why`, `store` bool
- `characters[]`, `links[]` with kinds `source|official|steam|vndb|dlsite|jp_site|store|thread|other`
- `extra` (transcript, comments, vlm_notes, durations, lookup traces)
- `metadata` (vndb_id, steam_appid, language, dates)
- `extracted_work` { aliases, confidence, evidence[{source,quote,weight}], summary, product_urls }
- `warnings`, `low_confidence_fields`, plugin name/version
- `challenge_needed`, `geo_locked_sources[]`

Failures: `blocked_challenge`, `geo_locked`, `not_a_post`, `not_found`, `ambiguous_work`, …

Core persists the result, downloads **storable** images in rank order until `MAX_SCRAPE_IMAGES`, persists characters/links, updates the job.

## Ports you may use (`PluginContext`)

Fetcher, Browser, HostSessions, Asr, Llm, Vlm, WorkLookup, CharacterLookup, Clock, Logger, yt-dlp/ffmpeg paths, enrichment flag, job budgets.

You will **not** be given axum types. T-AR-11 is a compile-time/module-boundary test: `crates/plugins/Cargo.toml` has no `axum`.

## Image roles and the cap

Rank so the core can pick **cover first**, then portraits, then a few true art screenshots. Set `store: false` for VLM analysis frames — they do not count toward the gallery and are deleted unless the user opted in.

Never store site chrome (favicons, ads, avatars, sprites).

## Enrichment budgets

`job_max_pages`, `job_max_lookups`, `job_timeout_secs`. Over budget → partial success + warning. No search-engine scraping. No recursive crawl. WorkLookup returns ≤ 5 candidates; if ambiguous, `ambiguous_work` and **stop** (do not attach the wrong characters).

## Cloudflare / geo

- Detect challenge HTML (`just a moment`, `cf-challenge`, 403/503). **Do not retry-storm.** Return `blocked_challenge`.
- UI: “Open browser to complete check”. Headed Playwright persistent context under `data/sessions/{host}/`.
- Geo-lock: mark `geo_locked_sources`, skip that source, keep VNDB/Steam/others. No VPN/proxy code.

## Future sites (documentation-only mapping)

Do **not** implement a generic scraper. These are mappings for a later plugin, not v1 code.

### 2dfan

- Host: `2dfan.com` (confirm current domain at implementation time).
- Match **work/subject pages** only, not user profiles or tag indexes.
- Extract: title, aliases, tags, cover, staff/creators if present, outbound VNDB/Steam/official.
- Prefer on-page product URLs; else WorkLookup with the canonical title.
- Character portraits: only after a confident work id; cap portraits under `MAX_SCRAPE_IMAGES`.
- Many images are user-uploaded screenshots — rank cover > official art > user shots; drop avatars.

### anime-sharing.com

- Forum/board. Match **thread pages** (`/threads/…` or equivalent), not listing/search.
- Extract thread title as `title`; first-post excerpt as description (capped).
- Outbound product links in the first post only (no crawl of every reply).
- Magnet/torrent/archive links: **do not store as downloads**; you may record a `thread` link to the page itself, never the payload.
- If the page is CF-gated → `needs_challenge`.

### wenku8

- Novel index. Match **book info pages**, not chapter readers.
- Store metadata (title, author, tags, cover) only. **Never** ingest chapter text (that would be a full novel).
- `suggested_type = novel`. Cover only by default (1 image).
- Description/blurb capped. No recursive chapter walk.

## Adding a plugin checklist

1. New file under `crates/plugins/src/`.
2. `matches` on host + path (reject listings).
3. Fixtures under `fixtures/<site>/` — CI must not hit the network.
4. Register in `InProcessRegistry::v1`.
5. Tests for not-a-post, challenge, geo-lock skip, image ranking.
6. No axum, no reqwest types, no `unwrap` on user HTML.
