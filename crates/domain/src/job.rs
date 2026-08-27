use crate::{ItemId, JobId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    Ingest,
    Rescrape,
    Enrich,
    Challenge,
}

impl JobKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ingest => "ingest",
            Self::Rescrape => "rescrape",
            Self::Enrich => "enrich",
            Self::Challenge => "challenge",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "rescrape" => Self::Rescrape,
            "enrich" => Self::Enrich,
            "challenge" => Self::Challenge,
            _ => Self::Ingest,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Pending,
    Running,
    NeedsChallenge,
    Succeeded,
    Failed,
    Cancelled,
    Partial,
}

impl JobState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::NeedsChallenge => "needs_challenge",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Partial => "partial",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "running" => Self::Running,
            "needs_challenge" => Self::NeedsChallenge,
            "succeeded" => Self::Succeeded,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            "partial" => Self::Partial,
            _ => Self::Pending,
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Succeeded | Self::Failed | Self::Cancelled | Self::Partial
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: JobId,
    pub kind: JobKind,
    pub url: String,
    pub item_id: Option<ItemId>,
    pub state: JobState,
    pub attempts: u32,
    pub max_attempts: u32,
    pub lease_until: Option<i64>,
    pub last_error: Option<String>,
    pub payload: serde_json::Value,
    pub result: serde_json::Value,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Job {
    pub fn new(kind: JobKind, url: String, item_id: Option<ItemId>, now: i64) -> Self {
        Self {
            id: JobId::new(),
            kind,
            url,
            item_id,
            state: JobState::Pending,
            attempts: 0,
            max_attempts: 5,
            lease_until: None,
            last_error: None,
            payload: serde_json::json!({}),
            result: serde_json::json!({}),
            created_at: now,
            updated_at: now,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestRequest {
    pub urls: Vec<String>,
    pub source: String,
    pub scrape_image_cap: Option<u32>,
    pub force: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestOutcome {
    pub item_id: crate::ItemId,
    pub job_id: JobId,
    pub url: String,
    pub canonical_url: String,
    pub duplicate: bool,
    pub stub: bool,
}
