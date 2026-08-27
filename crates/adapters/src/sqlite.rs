use domain::*;
use ports::*;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::{Arc, Mutex};

const SCHEMA: &str = r#"
PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;
CREATE TABLE IF NOT EXISTS items (
  id TEXT PRIMARY KEY,
  canonical_url TEXT,
  title TEXT NOT NULL DEFAULT '',
  work_title TEXT NOT NULL DEFAULT '',
  item_type TEXT NOT NULL DEFAULT 'unknown',
  description TEXT NOT NULL DEFAULT '',
  art_style TEXT NOT NULL DEFAULT '',
  tags TEXT NOT NULL DEFAULT '[]',
  notes TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'draft',
  transcript TEXT NOT NULL DEFAULT '',
  vlm_notes TEXT NOT NULL DEFAULT '',
  extra TEXT NOT NULL DEFAULT '{}',
  metadata TEXT NOT NULL DEFAULT '{}',
  plugin_name TEXT,
  plugin_version TEXT,
  scrape_image_cap INTEGER NOT NULL DEFAULT 5,
  cover_image_id TEXT,
  challenge_needed INTEGER NOT NULL DEFAULT 0,
  geo_locked_sources TEXT NOT NULL DEFAULT '[]',
  warnings TEXT NOT NULL DEFAULT '[]',
  low_confidence_fields TEXT NOT NULL DEFAULT '[]',
  user_modified TEXT NOT NULL DEFAULT '[]',
  verified INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_items_canonical
  ON items(canonical_url) WHERE canonical_url IS NOT NULL AND canonical_url != '';
CREATE TABLE IF NOT EXISTS images (
  id TEXT PRIMARY KEY,
  item_id TEXT NOT NULL,
  role TEXT NOT NULL,
  character_name TEXT,
  rank INTEGER NOT NULL DEFAULT 0,
  why TEXT NOT NULL DEFAULT '',
  stored_path TEXT NOT NULL,
  original_url TEXT,
  is_user_upload INTEGER NOT NULL DEFAULT 0,
  is_cover INTEGER NOT NULL DEFAULT 0,
  width INTEGER,
  height INTEGER,
  mime TEXT NOT NULL DEFAULT '',
  analysis_only INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS characters (
  id TEXT PRIMARY KEY,
  item_id TEXT NOT NULL,
  name TEXT NOT NULL,
  name_original TEXT NOT NULL DEFAULT '',
  role TEXT NOT NULL DEFAULT '',
  look_notes TEXT NOT NULL DEFAULT '',
  portrait_image_id TEXT,
  source TEXT NOT NULL DEFAULT '',
  confidence REAL NOT NULL DEFAULT 0,
  sort_order INTEGER NOT NULL DEFAULT 0,
  user_created INTEGER NOT NULL DEFAULT 0,
  user_deleted INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS links (
  id TEXT PRIMARY KEY,
  item_id TEXT NOT NULL,
  kind TEXT NOT NULL,
  url TEXT NOT NULL,
  label TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS jobs (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  url TEXT NOT NULL,
  item_id TEXT,
  state TEXT NOT NULL,
  attempts INTEGER NOT NULL DEFAULT 0,
  max_attempts INTEGER NOT NULL DEFAULT 5,
  lease_until INTEGER,
  last_error TEXT,
  payload TEXT NOT NULL DEFAULT '{}',
  result TEXT NOT NULL DEFAULT '{}',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS work_candidates (
  item_id TEXT NOT NULL,
  idx INTEGER NOT NULL,
  payload TEXT NOT NULL,
  PRIMARY KEY (item_id, idx)
);
"#;

#[derive(Clone)]
pub struct SqliteCatalog {
    conn: Arc<Mutex<Connection>>,
}

impl SqliteCatalog {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        conn.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
        conn.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }
}

fn js<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "[]".into())
}
fn from_js<T: serde::de::DeserializeOwned>(s: &str, fallback: T) -> T {
    serde_json::from_str(s).unwrap_or(fallback)
}

fn row_item(r: &rusqlite::Row<'_>) -> rusqlite::Result<Item> {
    Ok(Item {
        id: ItemId::from_str_lossy(&r.get::<_, String>(0)?).unwrap_or_default(),
        canonical_url: r.get::<_, Option<String>>(1)?,
        title: r.get(2)?,
        work_title: r.get(3)?,
        item_type: ItemType::parse(&r.get::<_, String>(4)?),
        description: r.get(5)?,
        art_style: r.get(6)?,
        tags: from_js(&r.get::<_, String>(7)?, vec![]),
        notes: r.get(8)?,
        status: ItemStatus::parse(&r.get::<_, String>(9)?),
        transcript: r.get(10)?,
        vlm_notes: r.get(11)?,
        extra: from_js(&r.get::<_, String>(12)?, serde_json::json!({})),
        metadata: from_js(&r.get::<_, String>(13)?, serde_json::json!({})),
        plugin_name: r.get(14)?,
        plugin_version: r.get(15)?,
        scrape_image_cap: r.get::<_, i64>(16)? as u32,
        cover_image_id: r
            .get::<_, Option<String>>(17)?
            .and_then(|s| ImageId::from_str_lossy(&s)),
        challenge_needed: r.get::<_, i64>(18)? != 0,
        geo_locked_sources: from_js(&r.get::<_, String>(19)?, vec![]),
        warnings: from_js(&r.get::<_, String>(20)?, vec![]),
        low_confidence_fields: from_js(&r.get::<_, String>(21)?, vec![]),
        user_modified: from_js(&r.get::<_, String>(22)?, vec![]),
        verified: r.get::<_, i64>(23)? != 0,
        created_at: r.get(24)?,
        updated_at: r.get(25)?,
    })
}

impl Catalog for SqliteCatalog {
    fn get_item(&self, id: ItemId) -> BoxFuture<'_, Result<Option<Item>, CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            let c = conn.lock().map_err(|e| CatalogError(e.to_string()))?;
            let mut stmt = c
                .prepare("SELECT * FROM items WHERE id=?1")
                .map_err(|e| CatalogError(e.to_string()))?;
            let v = stmt
                .query_row(params![id.to_string()], row_item)
                .optional()
                .map_err(|e| CatalogError(e.to_string()))?;
            Ok(v)
        })
    }
    fn get_bundle(&self, id: ItemId) -> BoxFuture<'_, Result<Option<ItemBundle>, CatalogError>> {
        let this = self.clone();
        bf(async move {
            let Some(item) = this.get_item(id).await? else {
                return Ok(None);
            };
            Ok(Some(ItemBundle {
                item,
                images: this.list_images(id).await?,
                characters: this.list_characters(id).await?,
                links: this.list_links(id).await?,
            }))
        })
    }
    fn find_by_canonical_url(
        &self,
        url: &str,
    ) -> BoxFuture<'_, Result<Option<Item>, CatalogError>> {
        let conn = self.conn.clone();
        let url = url.to_string();
        bf(async move {
            let c = conn.lock().map_err(|e| CatalogError(e.to_string()))?;
            let mut stmt = c
                .prepare("SELECT * FROM items WHERE canonical_url=?1")
                .map_err(|e| CatalogError(e.to_string()))?;
            let v = stmt
                .query_row(params![url], row_item)
                .optional()
                .map_err(|e| CatalogError(e.to_string()))?;
            Ok(v)
        })
    }
    fn list_items(
        &self,
        query: Option<String>,
        status: Option<ItemStatus>,
        limit: u32,
        offset: u32,
    ) -> BoxFuture<'_, Result<Vec<Item>, CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            let c = conn.lock().map_err(|e| CatalogError(e.to_string()))?;
            let mut sql = String::from("SELECT * FROM items WHERE 1=1");
            if status.is_some() {
                sql.push_str(" AND status=?");
            }
            if query.as_ref().map(|q| !q.is_empty()).unwrap_or(false) {
                sql.push_str(" AND (title LIKE ? OR work_title LIKE ? OR tags LIKE ? OR canonical_url LIKE ?)");
            }
            sql.push_str(" ORDER BY updated_at DESC LIMIT ? OFFSET ?");
            let mut stmt = c.prepare(&sql).map_err(|e| CatalogError(e.to_string()))?;
            let mut idx = 1;
            if let Some(st) = &status {
                stmt.raw_bind_parameter(idx, st.as_str())
                    .map_err(|e| CatalogError(e.to_string()))?;
                idx += 1;
            }
            if let Some(q) = &query {
                if !q.is_empty() {
                    let like = format!("%{q}%");
                    for _ in 0..4 {
                        stmt.raw_bind_parameter(idx, like.as_str())
                            .map_err(|e| CatalogError(e.to_string()))?;
                        idx += 1;
                    }
                }
            }
            stmt.raw_bind_parameter(idx, limit as i64)
                .map_err(|e| CatalogError(e.to_string()))?;
            idx += 1;
            stmt.raw_bind_parameter(idx, offset as i64)
                .map_err(|e| CatalogError(e.to_string()))?;
            let mut rows = stmt.raw_query();
            let mut out = Vec::new();
            while let Some(row) = rows.next().map_err(|e| CatalogError(e.to_string()))? {
                out.push(row_item(row).map_err(|e| CatalogError(e.to_string()))?);
            }
            Ok(out)
        })
    }
    fn count_items(&self, query: Option<String>) -> BoxFuture<'_, Result<u32, CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            let c = conn.lock().map_err(|e| CatalogError(e.to_string()))?;
            let n: i64 = if let Some(q) = query {
                if q.is_empty() {
                    c.query_row("SELECT COUNT(*) FROM items", [], |r| r.get(0))
                } else {
                    let like = format!("%{q}%");
                    c.query_row(
                        "SELECT COUNT(*) FROM items WHERE title LIKE ?1 OR work_title LIKE ?1",
                        params![like],
                        |r| r.get(0),
                    )
                }
            } else {
                c.query_row("SELECT COUNT(*) FROM items", [], |r| r.get(0))
            }
            .map_err(|e| CatalogError(e.to_string()))?;
            Ok(n as u32)
        })
    }
    fn upsert_item(&self, item: Item) -> BoxFuture<'_, Result<(), CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            let c = conn.lock().map_err(|e| CatalogError(e.to_string()))?;
            c.execute(
                "INSERT INTO items (id,canonical_url,title,work_title,item_type,description,art_style,tags,notes,status,transcript,vlm_notes,extra,metadata,plugin_name,plugin_version,scrape_image_cap,cover_image_id,challenge_needed,geo_locked_sources,warnings,low_confidence_fields,user_modified,verified,created_at,updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26)
                 ON CONFLICT(id) DO UPDATE SET
                   canonical_url=excluded.canonical_url, title=excluded.title, work_title=excluded.work_title,
                   item_type=excluded.item_type, description=excluded.description, art_style=excluded.art_style,
                   tags=excluded.tags, notes=excluded.notes, status=excluded.status, transcript=excluded.transcript,
                   vlm_notes=excluded.vlm_notes, extra=excluded.extra, metadata=excluded.metadata,
                   plugin_name=excluded.plugin_name, plugin_version=excluded.plugin_version,
                   scrape_image_cap=excluded.scrape_image_cap, cover_image_id=excluded.cover_image_id,
                   challenge_needed=excluded.challenge_needed, geo_locked_sources=excluded.geo_locked_sources,
                   warnings=excluded.warnings, low_confidence_fields=excluded.low_confidence_fields,
                   user_modified=excluded.user_modified, verified=excluded.verified, updated_at=excluded.updated_at",
                params![
                    item.id.to_string(),
                    item.canonical_url,
                    item.title,
                    item.work_title,
                    item.item_type.as_str(),
                    item.description,
                    item.art_style,
                    js(&item.tags),
                    item.notes,
                    item.status.as_str(),
                    item.transcript,
                    item.vlm_notes,
                    js(&item.extra),
                    js(&item.metadata),
                    item.plugin_name,
                    item.plugin_version,
                    item.scrape_image_cap as i64,
                    item.cover_image_id.map(|i| i.to_string()),
                    item.challenge_needed as i64,
                    js(&item.geo_locked_sources),
                    js(&item.warnings),
                    js(&item.low_confidence_fields),
                    js(&item.user_modified),
                    item.verified as i64,
                    item.created_at,
                    item.updated_at,
                ],
            )
            .map_err(|e| CatalogError(e.to_string()))?;
            Ok(())
        })
    }
    fn delete_item(&self, id: ItemId) -> BoxFuture<'_, Result<(), CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            let c = conn.lock().map_err(|e| CatalogError(e.to_string()))?;
            let s = id.to_string();
            c.execute("DELETE FROM images WHERE item_id=?1", params![s])
                .map_err(|e| CatalogError(e.to_string()))?;
            c.execute("DELETE FROM characters WHERE item_id=?1", params![s])
                .map_err(|e| CatalogError(e.to_string()))?;
            c.execute("DELETE FROM links WHERE item_id=?1", params![s])
                .map_err(|e| CatalogError(e.to_string()))?;
            c.execute("DELETE FROM items WHERE id=?1", params![s])
                .map_err(|e| CatalogError(e.to_string()))?;
            Ok(())
        })
    }
    fn list_images(&self, item_id: ItemId) -> BoxFuture<'_, Result<Vec<Image>, CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            let c = conn.lock().map_err(|e| CatalogError(e.to_string()))?;
            let mut stmt = c
                .prepare("SELECT id,item_id,role,character_name,rank,why,stored_path,original_url,is_user_upload,is_cover,width,height,mime,analysis_only FROM images WHERE item_id=?1 ORDER BY is_cover DESC, rank ASC")
                .map_err(|e| CatalogError(e.to_string()))?;
            let rows = stmt
                .query_map(params![item_id.to_string()], |r| {
                    Ok(Image {
                        id: ImageId::from_str_lossy(&r.get::<_, String>(0)?).unwrap_or_default(),
                        item_id: ItemId::from_str_lossy(&r.get::<_, String>(1)?).unwrap_or_default(),
                        role: ImageRole::parse(&r.get::<_, String>(2)?),
                        character_name: r.get(3)?,
                        rank: r.get(4)?,
                        why: r.get(5)?,
                        stored_path: r.get(6)?,
                        original_url: r.get(7)?,
                        is_user_upload: r.get::<_, i64>(8)? != 0,
                        is_cover: r.get::<_, i64>(9)? != 0,
                        width: r.get::<_, Option<i64>>(10)?.map(|n| n as u32),
                        height: r.get::<_, Option<i64>>(11)?.map(|n| n as u32),
                        mime: r.get(12)?,
                        analysis_only: r.get::<_, i64>(13)? != 0,
                    })
                })
                .map_err(|e| CatalogError(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| CatalogError(e.to_string()))
        })
    }
    fn upsert_image(&self, image: Image) -> BoxFuture<'_, Result<(), CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            let c = conn.lock().map_err(|e| CatalogError(e.to_string()))?;
            c.execute(
                "INSERT INTO images (id,item_id,role,character_name,rank,why,stored_path,original_url,is_user_upload,is_cover,width,height,mime,analysis_only)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
                 ON CONFLICT(id) DO UPDATE SET role=excluded.role, character_name=excluded.character_name, rank=excluded.rank, why=excluded.why,
                   stored_path=excluded.stored_path, original_url=excluded.original_url, is_user_upload=excluded.is_user_upload,
                   is_cover=excluded.is_cover, width=excluded.width, height=excluded.height, mime=excluded.mime, analysis_only=excluded.analysis_only",
                params![
                    image.id.to_string(),
                    image.item_id.to_string(),
                    image.role.as_str(),
                    image.character_name,
                    image.rank,
                    image.why,
                    image.stored_path,
                    image.original_url,
                    image.is_user_upload as i64,
                    image.is_cover as i64,
                    image.width.map(|n| n as i64),
                    image.height.map(|n| n as i64),
                    image.mime,
                    image.analysis_only as i64,
                ],
            )
            .map_err(|e| CatalogError(e.to_string()))?;
            Ok(())
        })
    }
    fn delete_image(&self, id: ImageId) -> BoxFuture<'_, Result<(), CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            conn.lock()
                .map_err(|e| CatalogError(e.to_string()))?
                .execute("DELETE FROM images WHERE id=?1", params![id.to_string()])
                .map_err(|e| CatalogError(e.to_string()))?;
            Ok(())
        })
    }
    fn list_characters(
        &self,
        item_id: ItemId,
    ) -> BoxFuture<'_, Result<Vec<Character>, CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            let c = conn.lock().map_err(|e| CatalogError(e.to_string()))?;
            let mut stmt = c
                .prepare("SELECT id,item_id,name,name_original,role,look_notes,portrait_image_id,source,confidence,sort_order,user_created,user_deleted FROM characters WHERE item_id=?1 ORDER BY sort_order")
                .map_err(|e| CatalogError(e.to_string()))?;
            let rows = stmt
                .query_map(params![item_id.to_string()], |r| {
                    Ok(Character {
                        id: CharacterId::from_str_lossy(&r.get::<_, String>(0)?).unwrap_or_default(),
                        item_id: ItemId::from_str_lossy(&r.get::<_, String>(1)?).unwrap_or_default(),
                        name: r.get(2)?,
                        name_original: r.get(3)?,
                        role: r.get(4)?,
                        look_notes: r.get(5)?,
                        portrait_image_id: r
                            .get::<_, Option<String>>(6)?
                            .and_then(|s| ImageId::from_str_lossy(&s)),
                        source: r.get(7)?,
                        confidence: r.get(8)?,
                        sort_order: r.get(9)?,
                        user_created: r.get::<_, i64>(10)? != 0,
                        user_deleted: r.get::<_, i64>(11)? != 0,
                    })
                })
                .map_err(|e| CatalogError(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| CatalogError(e.to_string()))
        })
    }
    fn upsert_character(&self, ch: Character) -> BoxFuture<'_, Result<(), CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            conn.lock()
                .map_err(|e| CatalogError(e.to_string()))?
                .execute(
                    "INSERT INTO characters (id,item_id,name,name_original,role,look_notes,portrait_image_id,source,confidence,sort_order,user_created,user_deleted)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
                     ON CONFLICT(id) DO UPDATE SET name=excluded.name, name_original=excluded.name_original, role=excluded.role,
                       look_notes=excluded.look_notes, portrait_image_id=excluded.portrait_image_id, source=excluded.source,
                       confidence=excluded.confidence, sort_order=excluded.sort_order, user_created=excluded.user_created, user_deleted=excluded.user_deleted",
                    params![
                        ch.id.to_string(),
                        ch.item_id.to_string(),
                        ch.name,
                        ch.name_original,
                        ch.role,
                        ch.look_notes,
                        ch.portrait_image_id.map(|i| i.to_string()),
                        ch.source,
                        ch.confidence,
                        ch.sort_order,
                        ch.user_created as i64,
                        ch.user_deleted as i64,
                    ],
                )
                .map_err(|e| CatalogError(e.to_string()))?;
            Ok(())
        })
    }
    fn delete_character(&self, id: CharacterId) -> BoxFuture<'_, Result<(), CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            conn.lock()
                .map_err(|e| CatalogError(e.to_string()))?
                .execute("DELETE FROM characters WHERE id=?1", params![id.to_string()])
                .map_err(|e| CatalogError(e.to_string()))?;
            Ok(())
        })
    }
    fn list_links(&self, item_id: ItemId) -> BoxFuture<'_, Result<Vec<Link>, CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            let c = conn.lock().map_err(|e| CatalogError(e.to_string()))?;
            let mut stmt = c
                .prepare("SELECT id,item_id,kind,url,label FROM links WHERE item_id=?1")
                .map_err(|e| CatalogError(e.to_string()))?;
            let rows = stmt
                .query_map(params![item_id.to_string()], |r| {
                    Ok(Link {
                        id: LinkId::from_str_lossy(&r.get::<_, String>(0)?).unwrap_or_default(),
                        item_id: ItemId::from_str_lossy(&r.get::<_, String>(1)?).unwrap_or_default(),
                        kind: LinkKind::parse(&r.get::<_, String>(2)?),
                        url: r.get(3)?,
                        label: r.get(4)?,
                    })
                })
                .map_err(|e| CatalogError(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| CatalogError(e.to_string()))
        })
    }
    fn upsert_link(&self, link: Link) -> BoxFuture<'_, Result<(), CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            conn.lock()
                .map_err(|e| CatalogError(e.to_string()))?
                .execute(
                    "INSERT INTO links (id,item_id,kind,url,label) VALUES (?1,?2,?3,?4,?5)
                     ON CONFLICT(id) DO UPDATE SET kind=excluded.kind, url=excluded.url, label=excluded.label",
                    params![
                        link.id.to_string(),
                        link.item_id.to_string(),
                        link.kind.as_str(),
                        link.url,
                        link.label,
                    ],
                )
                .map_err(|e| CatalogError(e.to_string()))?;
            Ok(())
        })
    }
    fn delete_link(&self, id: LinkId) -> BoxFuture<'_, Result<(), CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            conn.lock()
                .map_err(|e| CatalogError(e.to_string()))?
                .execute("DELETE FROM links WHERE id=?1", params![id.to_string()])
                .map_err(|e| CatalogError(e.to_string()))?;
            Ok(())
        })
    }
    fn save_work_candidates(
        &self,
        item_id: ItemId,
        cands: Vec<WorkCandidate>,
    ) -> BoxFuture<'_, Result<(), CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            let c = conn.lock().map_err(|e| CatalogError(e.to_string()))?;
            c.execute(
                "DELETE FROM work_candidates WHERE item_id=?1",
                params![item_id.to_string()],
            )
            .map_err(|e| CatalogError(e.to_string()))?;
            for (i, cand) in cands.iter().enumerate() {
                c.execute(
                    "INSERT INTO work_candidates (item_id, idx, payload) VALUES (?1,?2,?3)",
                    params![item_id.to_string(), i as i64, js(cand)],
                )
                .map_err(|e| CatalogError(e.to_string()))?;
            }
            Ok(())
        })
    }
    fn list_work_candidates(
        &self,
        item_id: ItemId,
    ) -> BoxFuture<'_, Result<Vec<WorkCandidate>, CatalogError>> {
        let conn = self.conn.clone();
        bf(async move {
            let c = conn.lock().map_err(|e| CatalogError(e.to_string()))?;
            let mut stmt = c
                .prepare("SELECT payload FROM work_candidates WHERE item_id=?1 ORDER BY idx")
                .map_err(|e| CatalogError(e.to_string()))?;
            let rows = stmt
                .query_map(params![item_id.to_string()], |r| r.get::<_, String>(0))
                .map_err(|e| CatalogError(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let s = row.map_err(|e| CatalogError(e.to_string()))?;
                if let Ok(c) = serde_json::from_str(&s) {
                    out.push(c);
                }
            }
            Ok(out)
        })
    }
}

#[derive(Clone)]
pub struct SqliteJobQueue {
    conn: Arc<Mutex<Connection>>,
}

impl SqliteJobQueue {
    pub fn from_catalog(cat: &SqliteCatalog) -> Self {
        Self {
            conn: cat.conn.clone(),
        }
    }
}

fn row_job(r: &rusqlite::Row<'_>) -> rusqlite::Result<Job> {
    Ok(Job {
        id: JobId::from_str_lossy(&r.get::<_, String>(0)?).unwrap_or_default(),
        kind: JobKind::parse(&r.get::<_, String>(1)?),
        url: r.get(2)?,
        item_id: r
            .get::<_, Option<String>>(3)?
            .and_then(|s| ItemId::from_str_lossy(&s)),
        state: JobState::parse(&r.get::<_, String>(4)?),
        attempts: r.get::<_, i64>(5)? as u32,
        max_attempts: r.get::<_, i64>(6)? as u32,
        lease_until: r.get(7)?,
        last_error: r.get(8)?,
        payload: from_js(&r.get::<_, String>(9)?, serde_json::json!({})),
        result: from_js(&r.get::<_, String>(10)?, serde_json::json!({})),
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
    })
}

impl JobQueue for SqliteJobQueue {
    fn enqueue(&self, job: Job) -> BoxFuture<'_, Result<(), JobError>> {
        let conn = self.conn.clone();
        bf(async move {
            conn.lock()
                .map_err(|e| JobError(e.to_string()))?
                .execute(
                    "INSERT INTO jobs (id,kind,url,item_id,state,attempts,max_attempts,lease_until,last_error,payload,result,created_at,updated_at)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
                    params![
                        job.id.to_string(),
                        job.kind.as_str(),
                        job.url,
                        job.item_id.map(|i| i.to_string()),
                        job.state.as_str(),
                        job.attempts as i64,
                        job.max_attempts as i64,
                        job.lease_until,
                        job.last_error,
                        js(&job.payload),
                        js(&job.result),
                        job.created_at,
                        job.updated_at,
                    ],
                )
                .map_err(|e| JobError(e.to_string()))?;
            Ok(())
        })
    }
    fn get(&self, id: JobId) -> BoxFuture<'_, Result<Option<Job>, JobError>> {
        let conn = self.conn.clone();
        bf(async move {
            let c = conn.lock().map_err(|e| JobError(e.to_string()))?;
            let mut stmt = c
                .prepare("SELECT id,kind,url,item_id,state,attempts,max_attempts,lease_until,last_error,payload,result,created_at,updated_at FROM jobs WHERE id=?1")
                .map_err(|e| JobError(e.to_string()))?;
            stmt.query_row(params![id.to_string()], row_job)
                .optional()
                .map_err(|e| JobError(e.to_string()))
        })
    }
    fn list(&self, limit: u32) -> BoxFuture<'_, Result<Vec<Job>, JobError>> {
        let conn = self.conn.clone();
        bf(async move {
            let c = conn.lock().map_err(|e| JobError(e.to_string()))?;
            let mut stmt = c
                .prepare("SELECT id,kind,url,item_id,state,attempts,max_attempts,lease_until,last_error,payload,result,created_at,updated_at FROM jobs ORDER BY created_at DESC LIMIT ?1")
                .map_err(|e| JobError(e.to_string()))?;
            let rows = stmt
                .query_map(params![limit as i64], row_job)
                .map_err(|e| JobError(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| JobError(e.to_string()))
        })
    }
    fn list_for_item(&self, item_id: ItemId) -> BoxFuture<'_, Result<Vec<Job>, JobError>> {
        let conn = self.conn.clone();
        bf(async move {
            let c = conn.lock().map_err(|e| JobError(e.to_string()))?;
            let mut stmt = c
                .prepare("SELECT id,kind,url,item_id,state,attempts,max_attempts,lease_until,last_error,payload,result,created_at,updated_at FROM jobs WHERE item_id=?1 ORDER BY created_at DESC")
                .map_err(|e| JobError(e.to_string()))?;
            let rows = stmt
                .query_map(params![item_id.to_string()], row_job)
                .map_err(|e| JobError(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| JobError(e.to_string()))
        })
    }
    fn lease_next(&self, _worker: &str, lease_secs: i64) -> BoxFuture<'_, Result<Option<Job>, JobError>> {
        let conn = self.conn.clone();
        bf(async move {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let c = conn.lock().map_err(|e| JobError(e.to_string()))?;
            let mut stmt = c
                .prepare(
                    "SELECT id,kind,url,item_id,state,attempts,max_attempts,lease_until,last_error,payload,result,created_at,updated_at FROM jobs
                     WHERE (state='pending' OR state='running') AND (lease_until IS NULL OR lease_until < ?1)
                     ORDER BY created_at ASC LIMIT 1",
                )
                .map_err(|e| JobError(e.to_string()))?;
            let job = stmt
                .query_row(params![now], row_job)
                .optional()
                .map_err(|e| JobError(e.to_string()))?;
            let Some(mut job) = job else {
                return Ok(None);
            };
            job.state = JobState::Running;
            job.attempts += 1;
            job.lease_until = Some(now + lease_secs);
            job.updated_at = now;
            c.execute(
                "UPDATE jobs SET state='running', attempts=?1, lease_until=?2, updated_at=?3 WHERE id=?4",
                params![job.attempts as i64, job.lease_until, now, job.id.to_string()],
            )
            .map_err(|e| JobError(e.to_string()))?;
            Ok(Some(job))
        })
    }
    fn ack(
        &self,
        id: JobId,
        state: JobState,
        result: serde_json::Value,
    ) -> BoxFuture<'_, Result<(), JobError>> {
        let conn = self.conn.clone();
        bf(async move {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            conn.lock()
                .map_err(|e| JobError(e.to_string()))?
                .execute(
                    "UPDATE jobs SET state=?1, result=?2, lease_until=NULL, updated_at=?3 WHERE id=?4",
                    params![state.as_str(), js(&result), now, id.to_string()],
                )
                .map_err(|e| JobError(e.to_string()))?;
            Ok(())
        })
    }
    fn retry(&self, id: JobId, error: &str, backoff_secs: i64) -> BoxFuture<'_, Result<(), JobError>> {
        let conn = self.conn.clone();
        let error = error.to_string();
        bf(async move {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let c = conn.lock().map_err(|e| JobError(e.to_string()))?;
            let attempts: i64 = c
                .query_row(
                    "SELECT attempts, max_attempts FROM jobs WHERE id=?1",
                    params![id.to_string()],
                    |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
                )
                .map_err(|e| JobError(e.to_string()))
                .map(|pair| pair.0)
                .unwrap_or(0);
            let max: i64 = c
                .query_row(
                    "SELECT max_attempts FROM jobs WHERE id=?1",
                    params![id.to_string()],
                    |r| r.get(0),
                )
                .unwrap_or(5);
            if attempts >= max {
                c.execute(
                    "UPDATE jobs SET state='failed', last_error=?1, lease_until=NULL, updated_at=?2 WHERE id=?3",
                    params![error, now, id.to_string()],
                )
                .map_err(|e| JobError(e.to_string()))?;
            } else {
                c.execute(
                    "UPDATE jobs SET state='pending', last_error=?1, lease_until=?2, updated_at=?3 WHERE id=?4",
                    params![error, now + backoff_secs, now, id.to_string()],
                )
                .map_err(|e| JobError(e.to_string()))?;
            }
            Ok(())
        })
    }
    fn set_state(
        &self,
        id: JobId,
        state: JobState,
        error: Option<String>,
    ) -> BoxFuture<'_, Result<(), JobError>> {
        let conn = self.conn.clone();
        bf(async move {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            conn.lock()
                .map_err(|e| JobError(e.to_string()))?
                .execute(
                    "UPDATE jobs SET state=?1, last_error=COALESCE(?2, last_error), updated_at=?3 WHERE id=?4",
                    params![state.as_str(), error, now, id.to_string()],
                )
                .map_err(|e| JobError(e.to_string()))?;
            Ok(())
        })
    }
    fn count_open(&self) -> BoxFuture<'_, Result<u32, JobError>> {
        let conn = self.conn.clone();
        bf(async move {
            let n: i64 = conn
                .lock()
                .map_err(|e| JobError(e.to_string()))?
                .query_row(
                    "SELECT COUNT(*) FROM jobs WHERE state IN ('pending','running','needs_challenge')",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| JobError(e.to_string()))?;
            Ok(n as u32)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sqlite_roundtrip_spaces_in_path() {
        let dir = std::env::temp_dir().join(format!("hv sqlite dir {}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("cat.db");
        let cat = SqliteCatalog::open(&db).unwrap();
        let mut item = Item::stub(Some("https://e.example/a".into()), 1, 5);
        item.title = "hello".into();
        cat.upsert_item(item.clone()).await.unwrap();
        let got = cat.get_item(item.id).await.unwrap().unwrap();
        assert_eq!(got.title, "hello");
    }
}
