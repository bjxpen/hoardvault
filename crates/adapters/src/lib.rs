//! Concrete adapters. The composition root wires these into ports.

pub mod cli_infer;
pub mod curl_fetch;
pub mod disk_images;
pub mod host_sessions;
pub mod openai_http;
pub mod quoting;
pub mod sidecars;
pub mod sqlite;
pub mod work_lookup;

pub use cli_infer::CliInfer;
pub use curl_fetch::CurlFetcher;
pub use disk_images::DiskImages;
pub use host_sessions::FsHostSessions;
pub use openai_http::{OpenAiConf, OpenAiHttpAsr, OpenAiHttpLlm, OpenAiHttpVlm};
pub use quoting::{quote_for_cmd_display, spawn_command};
pub use sidecars::{Ffmpeg, PlaywrightSidecar, YtDlp};
pub use sqlite::{SqliteCatalog, SqliteJobQueue};
pub use work_lookup::{VndbCharacterLookup, VndbSteamWorkLookup};
