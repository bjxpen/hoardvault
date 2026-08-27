//! Server-rendered UI. No plugin imports.
//!
//! Templates live in `templates/` (authoring source). Rendering is implemented
//! here so the crate does not need askama_derive/winnow at compile time; the
//! `Template` trait matches askama's `render()` contract used by `http_api`.

use domain::*;

pub trait Template {
    fn render(&self) -> Result<String, String>;
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn shell(job_count: u32, query: &str, body: &str) -> String {
    format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>HoardVault</title>
  <link rel="stylesheet" href="/static/app.css">
  <script src="/static/htmx.min.js" defer></script>
</head>
<body>
  <header class="top">
    <a class="brand" href="/">HoardVault<small>local catalog</small></a>
    <nav>
      <a href="/">Shelf</a>
      <a href="/ingest">Ingest</a>
      <a href="/jobs">Jobs{jobs}</a>
      <a href="/status">Status</a>
    </nav>
    <form class="search" action="/" method="get">
      <input type="search" name="q" value="{q}" placeholder="Search the vault…">
    </form>
  </header>
  <main class="wrap">
    {body}
  </main>
  <footer class="site">USER-INITIATED URLS · LOCAL FILES ONLY · NO GENERIC SCRAPE</footer>
</body>
</html>
"##,
        jobs = if job_count > 0 {
            format!(" ({job_count})")
        } else {
            String::new()
        },
        q = esc(query),
        body = body
    )
}

#[derive(Clone)]
pub struct ItemCard {
    pub id: String,
    pub title: String,
    pub work_title: String,
    pub item_type: String,
    pub status: String,
    pub cover_url: String,
    pub tags: Vec<String>,
    pub warning: bool,
}

pub struct HomeTemplate {
    pub items: Vec<ItemCard>,
    pub query: String,
    pub job_count: u32,
    pub total: u32,
    pub cap: u32,
    pub bind_note: String,
}

impl Template for HomeTemplate {
    fn render(&self) -> Result<String, String> {
        let mut cards = String::new();
        if self.items.is_empty() {
            cards.push_str(r#"<div class="flash">The shelf is empty. <a href="/ingest">Paste URLs</a>, import a list, or create an item by hand.</div>"#);
        }
        cards.push_str(r#"<div class="grid">"#);
        for it in &self.items {
            let cover = if it.cover_url.is_empty() {
                String::new()
            } else {
                format!(" style=\"background-image:url('{}')\"", esc(&it.cover_url))
            };
            let warn = if it.warning { " · review" } else { "" };
            let wt = if it.work_title.is_empty() {
                String::new()
            } else {
                format!("<div class=\"note\">{}</div>", esc(&it.work_title))
            };
            cards.push_str(&format!(
                r#"<a class="card" href="/items/{id}">
    <div class="cover"{cover}></div>
    <div class="body">
      <p class="meta">{ty} · {st}{warn}</p>
      <h3 class="title">{title}</h3>
      {wt}
    </div>
  </a>"#,
                id = esc(&it.id),
                cover = cover,
                ty = esc(&it.item_type),
                st = esc(&it.status),
                warn = warn,
                title = esc(&it.title),
                wt = wt
            ));
        }
        cards.push_str("</div>");
        let body = format!(
            r#"<p class="lede">A single-user catalog for the tabs you meant to keep. After ingest, close the tab. Everything here is local. Scrapes are drafts — you can always edit.</p>
<p class="note">Scrape image cap is <strong>{}</strong> (config, not a lifetime cap). Bind: {}</p>
{}
<p class="note">{} item(s) in the vault.</p>"#,
            self.cap,
            esc(&self.bind_note),
            cards,
            self.total
        );
        Ok(shell(self.job_count, &self.query, &body))
    }
}

#[derive(Clone)]
pub struct ImageVm {
    pub id: String,
    pub url: String,
    pub role: String,
    pub is_cover: bool,
    pub is_user: bool,
    pub why: String,
    pub character_name: String,
}

#[derive(Clone)]
pub struct CharVm {
    pub id: String,
    pub name: String,
    pub name_original: String,
    pub role: String,
    pub look_notes: String,
    pub portrait_url: String,
}

#[derive(Clone)]
pub struct LinkVm {
    pub id: String,
    pub kind: String,
    pub url: String,
    pub label: String,
}

pub struct ItemTemplate {
    pub item: Item,
    pub id: String,
    pub title: String,
    pub work_title: String,
    pub description: String,
    pub art_style: String,
    pub notes: String,
    pub transcript: String,
    pub vlm_notes: String,
    pub tags_csv: String,
    pub type_str: String,
    pub status_str: String,
    pub canonical: String,
    pub plugin_label: String,
    pub verified: bool,
    pub challenge_needed: bool,
    pub warnings: Vec<String>,
    pub images: Vec<ImageVm>,
    pub characters: Vec<CharVm>,
    pub links: Vec<LinkVm>,
    pub types: Vec<&'static str>,
    pub statuses: Vec<&'static str>,
    pub job_count: u32,
    pub cap: u32,
    pub scrape_count: u32,
    pub user_image_count: u32,
    pub candidates: Vec<String>,
    pub query: String,
}

impl Template for ItemTemplate {
    fn render(&self) -> Result<String, String> {
        let mut warns = String::new();
        if self.challenge_needed {
            warns.push_str(&format!(
                r#"<div class="flash warn">This item needs a challenge. <form action="/items/{}/challenge" method="post" style="display:inline"><button>Open browser to complete check</button></form></div>"#,
                esc(&self.id)
            ));
        }
        for w in &self.warnings {
            warns.push_str(&format!(r#"<div class="flash warn">{}</div>"#, esc(w)));
        }
        let mut strip = String::from(r#"<h2>Character strip</h2><div class="strip">"#);
        if self.characters.is_empty() {
            strip.push_str(r#"<p class="note">No characters yet.</p>"#);
        }
        for c in &self.characters {
            let img = if c.portrait_url.is_empty() {
                r#"<div class="cover" style="height:96px;width:96px;margin:0 auto"></div>"#.into()
            } else {
                format!(
                    r#"<img src="{}" alt="{}">"#,
                    esc(&c.portrait_url),
                    esc(&c.name)
                )
            };
            strip.push_str(&format!(
                r#"<div class="ch">{img}<div class="nm">{}</div><div class="note">{}</div></div>"#,
                esc(&c.name),
                esc(&c.role)
            ));
        }
        strip.push_str("</div>");

        let mut type_opts = String::new();
        for t in &self.types {
            let sel = if self.type_str == *t { " selected" } else { "" };
            type_opts.push_str(&format!("<option value=\"{t}\"{sel}>{t}</option>"));
        }
        let mut st_opts = String::new();
        for s in &self.statuses {
            let sel = if self.status_str == *s { " selected" } else { "" };
            st_opts.push_str(&format!("<option value=\"{s}\"{sel}>{s}</option>"));
        }
        let mut gallery = String::new();
        for im in &self.images {
            let cls = if im.is_cover { "cover" } else { "" };
            gallery.push_str(&format!(
                r#"<div><img src="{url}" class="{cls}" alt="{role}">
          <form action="/items/{id}/images/{iid}" method="post"><input type="hidden" name="action" value="cover"><button class="ghost" type="submit">Cover</button></form>
          <form action="/items/{id}/images/{iid}" method="post"><input type="hidden" name="action" value="delete"><button class="danger" type="submit">Delete</button></form></div>"#,
                url = esc(&im.url),
                cls = cls,
                role = esc(&im.role),
                id = esc(&self.id),
                iid = esc(&im.id)
            ));
        }
        let mut links = String::new();
        for l in &self.links {
            links.push_str(&format!(
                r#"<p><span class="badge">{}</span> <a href="{}">{}</a></p>"#,
                esc(&l.kind),
                esc(&l.url),
                esc(&l.label)
            ));
        }
        let mut chars = String::new();
        for c in &self.characters {
            chars.push_str(&format!(
                r#"<form action="/items/{id}/characters/{cid}" method="post">
        <input type="text" name="name" value="{n}">
        <input type="text" name="role" value="{r}">
        <button type="submit">Save</button>
        <button class="danger" name="action" value="delete" type="submit">Delete</button>
      </form>"#,
                id = esc(&self.id),
                cid = esc(&c.id),
                n = esc(&c.name),
                r = esc(&c.role)
            ));
        }
        let checked = if self.verified { " checked" } else { "" };
        let body = format!(
            r#"<p class="meta mono">{canon} · plugin {plug}</p>
<h1>{title}</h1>
{warns}
{strip}
<div class="layout">
  <form class="panel" action="/items/{id}" method="post">
    <label>Title</label><input type="text" name="title" value="{title}">
    <label>Work title</label><input type="text" name="work_title" value="{wt}">
    <label>Type</label><select name="item_type">{type_opts}</select>
    <label>Status</label><select name="status">{st_opts}</select>
    <label>Description</label><textarea name="description">{desc}</textarea>
    <label>Art style</label><input type="text" name="art_style" value="{art}">
    <label>Tags (comma)</label><input type="text" name="tags" value="{tags}">
    <label>Notes</label><textarea name="notes">{notes}</textarea>
    <label>Transcript</label><textarea name="transcript">{tr}</textarea>
    <label>VLM notes</label><textarea name="vlm_notes">{vlm}</textarea>
    <p><label><input type="checkbox" name="verified" value="1"{checked}> Verified</label></p>
    <button type="submit">Save edits</button>
  </form>
  <div>
    <div class="panel">
      <h2>Images</h2>
      <p class="note">Scrape stored {scrape}/{cap}. User uploads: {uimg} (may exceed scrape cap).</p>
      <div class="gallery">{gallery}</div>
      <form action="/items/{id}/images" method="post" enctype="multipart/form-data">
        <label>Upload (does not count against scrape cap)</label>
        <input type="file" name="file" accept="image/*">
        <button type="submit">Upload</button>
      </form>
      <form action="/items/{id}/images" method="post" enctype="multipart/form-data">
        <label>Download from URL</label>
        <input type="url" name="url" placeholder="https://…">
        <button type="submit">Fetch</button>
      </form>
    </div>
    <div class="panel" style="margin-top:16px">
      <h2>Links</h2>
      {links}
      <form action="/items/{id}/links" method="post">
        <label>Add URL</label>
        <input type="url" name="url" required>
        <button type="submit">Add</button>
      </form>
    </div>
    <div class="panel" style="margin-top:16px">
      <h2>Characters</h2>
      {chars}
      <form action="/items/{id}/characters" method="post">
        <label>Add character</label>
        <input type="text" name="name" placeholder="name" required>
        <input type="text" name="role" placeholder="role">
        <button type="submit">Add</button>
      </form>
    </div>
    <div class="panel" style="margin-top:16px">
      <h2>Re-scrape</h2>
      <form action="/items/{id}/rescrape" method="post"><button type="submit">Fill empties (keep my edits)</button></form>
      <form action="/items/{id}/rescrape" method="post" onsubmit="return confirm('Overwrite unlocked scrape fields from source? Notes, user images, and user cover stay.');">
        <input type="hidden" name="overwrite" value="1">
        <button class="ghost" type="submit">Overwrite from scrape…</button>
      </form>
    </div>
  </div>
</div>"#,
            canon = esc(&self.canonical),
            plug = esc(&self.plugin_label),
            title = esc(&self.title),
            warns = warns,
            strip = strip,
            id = esc(&self.id),
            wt = esc(&self.work_title),
            type_opts = type_opts,
            st_opts = st_opts,
            desc = esc(&self.description),
            art = esc(&self.art_style),
            tags = esc(&self.tags_csv),
            notes = esc(&self.notes),
            tr = esc(&self.transcript),
            vlm = esc(&self.vlm_notes),
            checked = checked,
            scrape = self.scrape_count,
            cap = self.cap,
            uimg = self.user_image_count,
            gallery = gallery,
            links = links,
            chars = chars
        );
        Ok(shell(self.job_count, &self.query, &body))
    }
}

pub struct IngestTemplate {
    pub job_count: u32,
    pub cap: u32,
    pub flash: String,
    pub query: String,
}

impl Template for IngestTemplate {
    fn render(&self) -> Result<String, String> {
        let flash = if self.flash.is_empty() {
            String::new()
        } else {
            format!(r#"<div class="flash">{}</div>"#, esc(&self.flash))
        };
        let body = format!(
            r#"<h1>Ingest</h1>
{flash}
<div class="layout">
  <div class="panel">
    <h2>Paste URLs</h2>
    <form action="/ingest" method="post" enctype="multipart/form-data">
      <input type="hidden" name="mode" value="urls">
      <label>One URL per line</label>
      <textarea name="text" required placeholder="https://…"></textarea>
      <label>Scrape image cap override (optional)</label>
      <input type="text" name="cap" placeholder="default {cap}">
      <p class="note">Scrape cap is not a lifetime cap — user uploads may exceed it.</p>
      <p><label><input type="checkbox" name="force" value="1"> Force re-scrape duplicates</label></p>
      <button type="submit">Send to vault</button>
    </form>
  </div>
  <div>
    <div class="panel">
      <h2>Import .txt</h2>
      <form action="/ingest" method="post" enctype="multipart/form-data">
        <input type="hidden" name="mode" value="txt">
        <label>File (one URL per line; blanks and # comments ignored)</label>
        <input type="file" name="file" accept=".txt,text/plain">
        <p><button type="submit">Import</button></p>
      </form>
    </div>
    <div class="panel" style="margin-top:16px">
      <h2>Manual create</h2>
      <form action="/ingest" method="post" enctype="multipart/form-data">
        <input type="hidden" name="mode" value="manual">
        <label>Title</label><input type="text" name="title" required>
        <label>Work title</label><input type="text" name="work_title">
        <label>Type</label>
        <select name="item_type">
          <option value="unknown">unknown</option>
          <option value="visual_novel">visual novel</option>
          <option value="manga">manga</option>
          <option value="game">game</option>
          <option value="short_video">short video</option>
          <option value="discovery_post">discovery post</option>
        </select>
        <label>Description</label><textarea name="description"></textarea>
        <label>Notes (never overwritten by scrape)</label><textarea name="notes"></textarea>
        <label>Product URLs (optional, one per line)</label><textarea name="product_urls"></textarea>
        <p><button type="submit">Create</button></p>
      </form>
    </div>
  </div>
</div>"#,
            flash = flash,
            cap = self.cap
        );
        Ok(shell(self.job_count, &self.query, &body))
    }
}

#[derive(Clone)]
pub struct JobVm {
    pub id: String,
    pub kind: String,
    pub url: String,
    pub state: String,
    pub error: String,
    pub item_id: String,
    pub challenge: bool,
}

pub fn render_jobs_table(jobs: &[JobVm]) -> String {
    let mut rows = String::new();
    for j in jobs {
        let item = if j.item_id.is_empty() {
            String::new()
        } else {
            format!(r#"<a href="/items/{}">item</a>"#, esc(&j.item_id))
        };
        let ch = if j.challenge {
            format!(
                r#"<form action="/jobs/{}/challenge" method="post" style="display:inline"><button>Open browser to complete check</button></form>"#,
                esc(&j.id)
            )
        } else {
            String::new()
        };
        let err = if j.error.is_empty() {
            String::new()
        } else {
            format!(r#"<div class="note">{}</div>"#, esc(&j.error))
        };
        rows.push_str(&format!(
            r#"<tr><td class="state-{st}">{st}</td><td>{kind}</td><td class="mono">{url}</td><td>{item} {ch}{err}</td></tr>"#,
            st = esc(&j.state),
            kind = esc(&j.kind),
            url = esc(&j.url),
            item = item,
            ch = ch,
            err = err
        ));
    }
    let empty = if jobs.is_empty() {
        r#"<p class="note">No jobs yet.</p>"#
    } else {
        ""
    };
    format!(
        r#"<table class="jobs"><thead><tr><th>State</th><th>Kind</th><th>URL</th><th></th></tr></thead><tbody>{rows}</tbody></table>{empty}"#
    )
}

pub struct JobsTemplate {
    pub jobs: Vec<JobVm>,
    pub job_count: u32,
    pub query: String,
}

impl Template for JobsTemplate {
    fn render(&self) -> Result<String, String> {
        let body = format!(
            r#"<h1>Jobs</h1>
<p class="note">Durable queue with lease / ack / retry. Challenge jobs wait for a headed browser click — no retry storm.</p>
<div id="job-table" hx-get="/jobs/frag" hx-trigger="every 2s">{}</div>"#,
            render_jobs_table(&self.jobs)
        );
        Ok(shell(self.job_count, &self.query, &body))
    }
}

pub struct FragJobs {
    pub jobs: Vec<JobVm>,
}

impl Template for FragJobs {
    fn render(&self) -> Result<String, String> {
        Ok(render_jobs_table(&self.jobs))
    }
}

pub struct StatusTemplate {
    pub job_count: u32,
    pub query: String,
    pub bind: String,
    pub data_dir: String,
    pub cap: u32,
    pub llm: String,
    pub vlm: String,
    pub asr: String,
    pub yt_dlp: String,
    pub ffmpeg: String,
    pub playwright: String,
    pub curl: String,
}

impl Template for StatusTemplate {
    fn render(&self) -> Result<String, String> {
        let body = format!(
            r#"<h1>Status</h1>
<p class="lede">Core runs with every optional tool missing. Inference adapters default to <code>none</code>.</p>
<div class="kv panel">
  <div>Bind</div><div class="mono">{}</div>
  <div>Data dir</div><div class="mono">{}</div>
  <div>Scrape cap</div><div>{}</div>
  <div>LLM</div><div>{}</div>
  <div>VLM</div><div>{}</div>
  <div>ASR</div><div>{}</div>
  <div>yt-dlp</div><div>{}</div>
  <div>ffmpeg</div><div>{}</div>
  <div>Playwright</div><div>{}</div>
  <div>curl fetcher</div><div>{}</div>
</div>
<p class="note">Use <code>http://127.0.0.1</code> (not <code>localhost</code>) from the extension — some Windows stacks resolve localhost to IPv6 <code>::1</code>, which this process does not bind.</p>"#,
            esc(&self.bind),
            esc(&self.data_dir),
            self.cap,
            esc(&self.llm),
            esc(&self.vlm),
            esc(&self.asr),
            esc(&self.yt_dlp),
            esc(&self.ffmpeg),
            esc(&self.playwright),
            esc(&self.curl)
        );
        Ok(shell(self.job_count, &self.query, &body))
    }
}

pub fn item_card(item: &Item, cover: Option<String>) -> ItemCard {
    ItemCard {
        id: item.id.to_string(),
        title: if item.title.is_empty() {
            "(untitled)".into()
        } else {
            item.title.clone()
        },
        work_title: item.work_title.clone(),
        item_type: item.item_type.as_str().to_string(),
        status: item.status.as_str().to_string(),
        cover_url: cover.unwrap_or_default(),
        tags: item.tags.clone(),
        warning: item.status == ItemStatus::NeedsReview || item.challenge_needed,
    }
}

pub fn image_url(stored: &str) -> String {
    format!("/media/{}", stored.trim_start_matches('/'))
}

pub fn types() -> Vec<&'static str> {
    vec![
        "unknown",
        "visual_novel",
        "manga",
        "manhwa",
        "manhua",
        "novel",
        "game",
        "software",
        "discovery_post",
        "short_video",
    ]
}

pub fn statuses() -> Vec<&'static str> {
    vec!["draft", "needs_review", "complete", "archived", "verified"]
}
