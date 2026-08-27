//! Application use-cases. Depends only on domain + ports.

pub mod config;
pub mod context;
pub mod ingest;
pub mod merge;
pub mod normalize;
pub mod worker;

pub use config::Config;
pub use context::AppContext;
pub use ingest::IngestService;
pub use merge::merge_extract;
pub use normalize::DefaultNormalizer;
pub use worker::process_one_job;

mod tests_suite;
