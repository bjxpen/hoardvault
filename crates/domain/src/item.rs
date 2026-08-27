use crate::{
    CharacterId, ImageId, ImageRole, ItemId, ItemStatus, ItemType, LinkId, LinkKind,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: ItemId,
    pub canonical_url: Option<String>,
    pub title: String,
    pub work_title: String,
    pub item_type: ItemType,
    pub description: String,
    pub art_style: String,
    pub tags: Vec<String>,
    pub notes: String,
    pub status: ItemStatus,
    pub transcript: String,
    pub vlm_notes: String,
    pub extra: serde_json::Value,
    pub metadata: serde_json::Value,
    pub plugin_name: Option<String>,
    pub plugin_version: Option<String>,
    pub scrape_image_cap: u32,
    pub cover_image_id: Option<ImageId>,
    pub challenge_needed: bool,
    pub geo_locked_sources: Vec<String>,
    pub warnings: Vec<String>,
    pub low_confidence_fields: Vec<String>,
    /// Per-field flags: user has edited this field; default merge must not clobber.
    pub user_modified: Vec<String>,
    pub verified: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Item {
    pub fn stub(url: Option<String>, now: i64, cap: u32) -> Self {
        Self {
            id: ItemId::new(),
            canonical_url: url,
            title: String::new(),
            work_title: String::new(),
            item_type: ItemType::Unknown,
            description: String::new(),
            art_style: String::new(),
            tags: Vec::new(),
            notes: String::new(),
            status: ItemStatus::NeedsReview,
            transcript: String::new(),
            vlm_notes: String::new(),
            extra: serde_json::json!({}),
            metadata: serde_json::json!({}),
            plugin_name: None,
            plugin_version: None,
            scrape_image_cap: cap,
            cover_image_id: None,
            challenge_needed: false,
            geo_locked_sources: Vec::new(),
            warnings: vec!["Unknown URL: no plugin matched. Stored as stub (no generic scrape).".into()],
            low_confidence_fields: vec!["title".into(), "work_title".into()],
            user_modified: Vec::new(),
            verified: false,
            created_at: now,
            updated_at: now,
        }
    }

    pub fn is_user_modified(&self, field: &str) -> bool {
        self.user_modified.iter().any(|f| f == field)
    }

    pub fn mark_user_modified(&mut self, field: &str) {
        if !self.is_user_modified(field) {
            self.user_modified.push(field.to_string());
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Image {
    pub id: ImageId,
    pub item_id: ItemId,
    pub role: ImageRole,
    pub character_name: Option<String>,
    pub rank: i32,
    pub why: String,
    pub stored_path: String,
    pub original_url: Option<String>,
    pub is_user_upload: bool,
    pub is_cover: bool,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub mime: String,
    /// Analysis-only frames (store:false) that should be deleted after use.
    pub analysis_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Character {
    pub id: CharacterId,
    pub item_id: ItemId,
    pub name: String,
    pub name_original: String,
    pub role: String,
    pub look_notes: String,
    pub portrait_image_id: Option<ImageId>,
    pub source: String,
    pub confidence: f32,
    pub sort_order: i32,
    pub user_created: bool,
    pub user_deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Link {
    pub id: LinkId,
    pub item_id: ItemId,
    pub kind: LinkKind,
    pub url: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemBundle {
    pub item: Item,
    pub images: Vec<Image>,
    pub characters: Vec<Character>,
    pub links: Vec<Link>,
}

impl ItemBundle {
    pub fn gallery_images(&self) -> Vec<&Image> {
        let mut imgs: Vec<&Image> = self
            .images
            .iter()
            .filter(|i| !i.analysis_only)
            .collect();
        imgs.sort_by_key(|i| (if i.is_cover { 0 } else { 1 }, i.rank, i.id.0));
        imgs
    }

    pub fn live_characters(&self) -> Vec<&Character> {
        let mut cs: Vec<&Character> = self.characters.iter().filter(|c| !c.user_deleted).collect();
        cs.sort_by_key(|c| c.sort_order);
        cs
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ItemPatch {
    pub title: Option<String>,
    pub work_title: Option<String>,
    pub item_type: Option<ItemType>,
    pub description: Option<String>,
    pub art_style: Option<String>,
    pub tags: Option<Vec<String>>,
    pub notes: Option<String>,
    pub status: Option<ItemStatus>,
    pub transcript: Option<String>,
    pub vlm_notes: Option<String>,
    pub verified: Option<bool>,
    pub extra: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkCandidate {
    pub title: String,
    pub product_url: Option<String>,
    pub source: String,
    pub confidence: f32,
    pub extra_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterHit {
    pub name: String,
    pub name_original: String,
    pub role: String,
    pub portrait_url: Option<String>,
    pub source: String,
    pub confidence: f32,
    pub look_notes: String,
}
