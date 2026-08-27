//! HoardVault domain types. No I/O, no HTTP, no adapters.

mod extract;
mod ids;
mod item;
mod job;
mod simple_url;

pub use extract::*;
pub use ids::*;
pub use item::*;
pub use job::*;
pub use simple_url::*;

use serde::{Deserialize, Serialize};

/// Extensible item type. Unknown strings are preserved as `Other`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemType {
    VisualNovel,
    Manga,
    Manhwa,
    Manhua,
    Novel,
    Game,
    Software,
    DiscoveryPost,
    ShortVideo,
    Other(String),
    Unknown,
}

impl Default for ItemType {
    fn default() -> Self {
        Self::Unknown
    }
}

impl ItemType {
    pub fn as_str(&self) -> &str {
        match self {
            Self::VisualNovel => "visual_novel",
            Self::Manga => "manga",
            Self::Manhwa => "manhwa",
            Self::Manhua => "manhua",
            Self::Novel => "novel",
            Self::Game => "game",
            Self::Software => "software",
            Self::DiscoveryPost => "discovery_post",
            Self::ShortVideo => "short_video",
            Self::Unknown => "unknown",
            Self::Other(s) => s.as_str(),
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "visual_novel" | "vn" | "visual-novel" => Self::VisualNovel,
            "manga" => Self::Manga,
            "manhwa" => Self::Manhwa,
            "manhua" => Self::Manhua,
            "novel" | "light_novel" | "ln" => Self::Novel,
            "game" => Self::Game,
            "software" => Self::Software,
            "discovery_post" | "post" => Self::DiscoveryPost,
            "short_video" | "shorts" | "youtube" => Self::ShortVideo,
            "" | "unknown" => Self::Unknown,
            other => Self::Other(other.to_string()),
        }
    }
}

impl std::fmt::Display for ItemType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    Draft,
    NeedsReview,
    Complete,
    Archived,
    Verified,
}

impl Default for ItemStatus {
    fn default() -> Self {
        Self::Draft
    }
}

impl ItemStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::NeedsReview => "needs_review",
            Self::Complete => "complete",
            Self::Archived => "archived",
            Self::Verified => "verified",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "needs_review" => Self::NeedsReview,
            "complete" => Self::Complete,
            "archived" => Self::Archived,
            "verified" => Self::Verified,
            _ => Self::Draft,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageRole {
    Cover,
    Character,
    Screenshot,
    Gallery,
    Frame,
    Other,
}

impl ImageRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Character => "character",
            Self::Screenshot => "screenshot",
            Self::Gallery => "gallery",
            Self::Frame => "frame",
            Self::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "cover" => Self::Cover,
            "character" => Self::Character,
            "screenshot" => Self::Screenshot,
            "gallery" => Self::Gallery,
            "frame" => Self::Frame,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    Source,
    Official,
    Steam,
    Vndb,
    Dlsite,
    JpSite,
    Store,
    Thread,
    Other,
}

impl LinkKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Official => "official",
            Self::Steam => "steam",
            Self::Vndb => "vndb",
            Self::Dlsite => "dlsite",
            Self::JpSite => "jp_site",
            Self::Store => "store",
            Self::Thread => "thread",
            Self::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "source" => Self::Source,
            "official" => Self::Official,
            "steam" => Self::Steam,
            "vndb" => Self::Vndb,
            "dlsite" => Self::Dlsite,
            "jp_site" => Self::JpSite,
            "store" => Self::Store,
            "thread" => Self::Thread,
            _ => Self::Other,
        }
    }
}

/// Fields the user can lock against automatic merge.
pub const USER_LOCKABLE_FIELDS: &[&str] = &[
    "title",
    "work_title",
    "item_type",
    "description",
    "art_style",
    "tags",
    "notes",
    "status",
    "transcript",
    "vlm_notes",
    "cover",
    "characters",
    "images",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_type_roundtrip() {
        assert_eq!(ItemType::parse("vn"), ItemType::VisualNovel);
        assert_eq!(ItemType::parse("shorts").as_str(), "short_video");
        assert_eq!(ItemType::parse("custom_thing"), ItemType::Other("custom_thing".into()));
    }
}
