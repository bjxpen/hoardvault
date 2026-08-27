use crate::config::Config;
use ports::*;
use std::sync::Arc;

/// Composition-root injected graph. HTTP and plugins share this.
#[derive(Clone)]
pub struct AppContext {
    pub catalog: Arc<dyn Catalog>,
    pub jobs: Arc<dyn JobQueue>,
    pub plugins: Arc<dyn PluginRegistry>,
    pub normalizer: Arc<dyn UrlNormalizer>,
    pub fetcher: Arc<dyn Fetcher>,
    pub browser: Arc<dyn Browser>,
    pub sessions: Arc<dyn HostSessions>,
    pub images: Arc<dyn Images>,
    pub asr: Arc<dyn Asr>,
    pub llm: Arc<dyn Llm>,
    pub vlm: Arc<dyn Vlm>,
    pub work_lookup: Arc<dyn WorkLookup>,
    pub character_lookup: Arc<dyn CharacterLookup>,
    pub clock: Arc<dyn Clock>,
    pub logger: Arc<dyn Logger>,
    pub config: Config,
}

impl AppContext {
    pub fn plugin_ctx(&self) -> PluginContext {
        PluginContext {
            fetcher: self.fetcher.clone(),
            browser: self.browser.clone(),
            sessions: self.sessions.clone(),
            asr: self.asr.clone(),
            llm: self.llm.clone(),
            vlm: self.vlm.clone(),
            work_lookup: self.work_lookup.clone(),
            character_lookup: self.character_lookup.clone(),
            clock: self.clock.clone(),
            logger: self.logger.clone(),
            max_scrape_images: self.config.max_scrape_images,
            enable_enrichment: self.config.enable_enrichment,
            yt_dlp: Config::tool_path(&self.config.yt_dlp),
            ffmpeg: Config::tool_path(&self.config.ffmpeg),
            data_dir: self.config.data_dir.clone(),
            job_max_pages: self.config.job_max_pages,
            job_max_lookups: self.config.job_max_lookups,
            job_timeout_secs: self.config.job_timeout_secs,
        }
    }
}
