//! Composition root: build adapters from config, inject into application, serve HTTP.

use adapters::*;
use application::{worker, AppContext, Config};
use http_api::{router, HttpState};
use plugins::InProcessRegistry;
use ports::none::*;
use ports::*;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("hoardvault: {e}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let cfg_path = std::env::args().nth(1).map(PathBuf::from);
    let cfg = Config::from_env_and_file(cfg_path.as_deref())?;
    cfg.ensure_dirs()?;

    let logger: Arc<dyn Logger> = Arc::new(EprintLogger);
    logger.info(&format!(
        "HoardVault starting on {} (data {})",
        cfg.listen_addr(),
        cfg.data_dir.display()
    ));
    if cfg.bind != "127.0.0.1" {
        logger.warn("bind is not 127.0.0.1 — only do this on a trusted network");
    }

    let catalog = Arc::new(SqliteCatalog::open(&cfg.db_path())?);
    let jobs = Arc::new(SqliteJobQueue::from_catalog(&catalog));
    let images = Arc::new(DiskImages::new(cfg.data_dir.clone(), cfg.max_scrape_images)?);
    let sessions = Arc::new(FsHostSessions::new(cfg.sessions_dir())?);
    let normalizer: Arc<dyn UrlNormalizer> = Arc::new(application::DefaultNormalizer);
    let plugins: Arc<dyn PluginRegistry> = Arc::new(InProcessRegistry::v1());
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);

    let fetcher: Arc<dyn Fetcher> = match CurlFetcher::detect(cfg.fetch_delay_ms, cfg.fetch_max_redirects) {
        Some(c) => {
            logger.info(&format!("curl fetcher: {}", c.curl.display()));
            Arc::new(c)
        }
        None => {
            logger.warn("curl not found; HTTP fetch disabled (core still runs)");
            Arc::new(NoneFetcher)
        }
    };

    let browser: Arc<dyn Browser> = match PlaywrightSidecar::from_config(&cfg.playwright_sidecar) {
        Some(p) if p.enabled() => Arc::new(p),
        _ => Arc::new(NoneBrowser),
    };

    let llm: Arc<dyn Llm> = match cfg.llm_adapter.as_str() {
        "openai_http" => Arc::new(OpenAiHttpLlm {
            conf: openai_conf(&cfg, &cfg.openai_llm_model),
        }),
        "cli" => CliInfer::parse(&cfg.cli_llm_cmd)
            .map(|c| Arc::new(c) as Arc<dyn Llm>)
            .unwrap_or_else(|| Arc::new(NoneLlm)),
        _ => Arc::new(NoneLlm),
    };
    let vlm: Arc<dyn Vlm> = match cfg.vlm_adapter.as_str() {
        "openai_http" => Arc::new(OpenAiHttpVlm {
            conf: openai_conf(&cfg, &cfg.openai_vlm_model),
        }),
        "cli" => CliInfer::parse(&cfg.cli_vlm_cmd)
            .map(|c| Arc::new(c) as Arc<dyn Vlm>)
            .unwrap_or_else(|| Arc::new(NoneVlm)),
        _ => Arc::new(NoneVlm),
    };
    let asr: Arc<dyn Asr> = match cfg.asr_adapter.as_str() {
        "openai_http" => Arc::new(OpenAiHttpAsr {
            conf: openai_conf(&cfg, &cfg.openai_asr_model),
        }),
        "cli" => CliInfer::parse(&cfg.cli_asr_cmd)
            .map(|c| Arc::new(c) as Arc<dyn Asr>)
            .unwrap_or_else(|| Arc::new(NoneAsr)),
        _ => Arc::new(NoneAsr),
    };

    let work_lookup: Arc<dyn WorkLookup> = if cfg.enable_enrichment {
        Arc::new(VndbSteamWorkLookup::default())
    } else {
        Arc::new(NoneWorkLookup)
    };
    let character_lookup: Arc<dyn CharacterLookup> = if cfg.enable_enrichment {
        Arc::new(VndbCharacterLookup::default())
    } else {
        Arc::new(NoneCharacterLookup)
    };

    let app = AppContext {
        catalog,
        jobs,
        plugins,
        normalizer,
        fetcher,
        browser,
        sessions,
        images,
        asr,
        llm,
        vlm,
        work_lookup,
        character_lookup,
        clock,
        logger: logger.clone(),
        config: cfg.clone(),
    };

    let worker_app = app.clone();
    tokio::spawn(async move {
        loop {
            match worker::process_one_job(&worker_app).await {
                Ok(true) => continue,
                Ok(false) => tokio::time::sleep(std::time::Duration::from_millis(400)).await,
                Err(e) => {
                    worker_app.logger.error(&format!("worker: {e}"));
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                }
            }
        }
    });

    let static_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("web_ui")
        .join("static");
    let router = router(HttpState {
        app,
        static_dir,
    });

    let addr: SocketAddr = cfg
        .listen_addr()
        .parse()
        .map_err(|e| format!("bind {}: {e}", cfg.listen_addr()))?;
    logger.info(&format!("listening on http://{addr}"));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("listen {addr}: {e}"))?;
    axum::serve(listener, router)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn openai_conf(cfg: &Config, model: &str) -> OpenAiConf {
    OpenAiConf {
        base_url: cfg.openai_base_url.clone(),
        api_key: cfg.openai_api_key.clone(),
        model: model.to_string(),
    }
}
