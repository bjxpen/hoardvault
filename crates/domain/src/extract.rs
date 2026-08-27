use crate::{CharacterHit, ImageRole, ItemType, LinkKind, WorkCandidate};
use serde::{Deserialize, Serialize};

/// Stable plugin extract contract (spec §4).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ExtractResult {
    pub title: String,
    pub work_title: String,
    pub suggested_type: ItemType,
    pub creators: Vec<String>,
    pub description: String,
    pub art_style: String,
    pub tags: Vec<String>,
    pub images: Vec<ExtractImage>,
    pub characters: Vec<ExtractCharacter>,
    pub links: Vec<ExtractLink>,
    pub extra: serde_json::Value,
    pub metadata: serde_json::Value,
    pub extracted_work: Option<ExtractedWork>,
    pub warnings: Vec<String>,
    pub low_confidence_fields: Vec<String>,
    pub plugin_name: String,
    pub plugin_version: String,
    pub challenge_needed: bool,
    pub geo_locked_sources: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractImage {
    pub url: String,
    pub role: ImageRole,
    pub character_name: Option<String>,
    pub rank: i32,
    pub why: String,
    /// When false, the file is for analysis only (VLM frames) and must not count toward the gallery cap.
    pub store: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractCharacter {
    pub name: String,
    pub name_original: String,
    pub role: String,
    pub look_notes: String,
    pub portrait_url: Option<String>,
    pub source: String,
    pub confidence: f32,
}

impl From<CharacterHit> for ExtractCharacter {
    fn from(c: CharacterHit) -> Self {
        Self {
            name: c.name,
            name_original: c.name_original,
            role: c.role,
            look_notes: c.look_notes,
            portrait_url: c.portrait_url,
            source: c.source,
            confidence: c.confidence,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractLink {
    pub kind: LinkKind,
    pub url: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedWork {
    pub aliases: Vec<String>,
    pub confidence: f32,
    pub evidence: Vec<Evidence>,
    pub summary: String,
    pub product_urls: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Evidence {
    pub source: String,
    pub quote: String,
    pub weight: f32,
}

#[derive(Debug, Clone)]
pub enum ExtractError {
    BlockedChallenge { host: String, detail: String },
    GeoLocked { sources: Vec<String> },
    NotAPost,
    NotFound,
    AmbiguousWork { candidates: Vec<WorkCandidate> },
    Unavailable(String),
    Fetch(String),
    Other(String),
}

impl ExtractError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::BlockedChallenge { .. } => "blocked_challenge",
            Self::GeoLocked { .. } => "geo_locked",
            Self::NotAPost => "not_a_post",
            Self::NotFound => "not_found",
            Self::AmbiguousWork { .. } => "ambiguous_work",
            Self::Unavailable(_) => "unavailable",
            Self::Fetch(_) => "fetch",
            Self::Other(_) => "other",
        }
    }
}

impl std::fmt::Display for ExtractError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BlockedChallenge { host, detail } => {
                write!(f, "blocked_challenge host={host}: {detail}")
            }
            Self::GeoLocked { sources } => write!(f, "geo_locked: {}", sources.join(",")),
            Self::NotAPost => write!(f, "not_a_post"),
            Self::NotFound => write!(f, "not_found"),
            Self::AmbiguousWork { candidates } => {
                write!(f, "ambiguous_work ({} candidates)", candidates.len())
            }
            Self::Unavailable(s) | Self::Fetch(s) | Self::Other(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for ExtractError {}

/// Hard cap on description length persisted from scrape.
pub const MAX_DESCRIPTION_CHARS: usize = 4_000;

/// Hard cap on transcript head+tail stored from ASR.
pub const TRANSCRIPT_HEAD_CHARS: usize = 4_000;
pub const TRANSCRIPT_TAIL_CHARS: usize = 2_000;

pub fn cap_description(s: &str) -> String {
    if s.chars().count() <= MAX_DESCRIPTION_CHARS {
        s.to_string()
    } else {
        s.chars().take(MAX_DESCRIPTION_CHARS).collect::<String>() + "…"
    }
}

pub fn transcript_head_tail(full: &str) -> String {
    let chars: Vec<char> = full.chars().collect();
    if chars.len() <= TRANSCRIPT_HEAD_CHARS + TRANSCRIPT_TAIL_CHARS + 32 {
        return full.to_string();
    }
    let head: String = chars.iter().take(TRANSCRIPT_HEAD_CHARS).collect();
    let tail: String = chars
        .iter()
        .rev()
        .take(TRANSCRIPT_TAIL_CHARS)
        .cloned()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{head}\n\n…[truncated]…\n\n{tail}")
}

/// Tight VLM prompt — last-resort on-screen text, not OCR, not guessing.
pub const VLM_SAUCE_PROMPT: &str =
    "Quote any visible work title/sauce text. If none readable, say NONE. Do not guess.";
