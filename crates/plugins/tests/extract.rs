use domain::*;
use plugins::{TiangalPlugin, YoutubePlugin};
use ports::fakes::*;
use ports::none::*;
use ports::*;
use std::path::PathBuf;
use std::sync::Arc;

fn ctx(fetcher: Arc<FakeFetcher>, data: PathBuf) -> PluginContext {
    PluginContext {
        fetcher,
        browser: Arc::new(FakeBrowser::new(false)),
        sessions: Arc::new(FakeSessions {
            root: data.join("sessions"),
        }),
        asr: Arc::new(NoneAsr),
        llm: Arc::new(NoneLlm),
        vlm: Arc::new(NoneVlm),
        work_lookup: Arc::new(NoneWorkLookup),
        character_lookup: Arc::new(NoneCharacterLookup),
        clock: Arc::new(SystemClock),
        logger: Arc::new(QuietLogger),
        max_scrape_images: 5,
        enable_enrichment: true,
        yt_dlp: None,
        ffmpeg: None,
        data_dir: data,
        job_max_pages: 8,
        job_max_lookups: 5,
        job_timeout_secs: 30,
    }
}

fn tmp() -> PathBuf {
    let p = std::env::temp_dir().join(format!("hv-plug-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[tokio::test]
async fn t_yt_01_02_03_oembed_thumb_degrades_without_ytdlp() {
    let f = Arc::new(FakeFetcher::new());
    f.add_json(
        "https://www.youtube.com/oembed",
        r#"{"title":"I played Nightshade","thumbnail_url":"https://i.ytimg.com/vi/abc/hqdefault.jpg","author_name":"Poster"}"#,
    );
    f.add_bytes(
        "https://i.ytimg.com/vi/abc/hqdefault.jpg",
        "image/jpeg",
        b"JPEGDATAXXXX".to_vec(),
    );
    let pctx = ctx(f, tmp());
    let url = SimpleUrl::parse("https://www.youtube.com/watch?v=abcdefghijk").unwrap();
    let r = YoutubePlugin.extract(&url, &pctx).await.unwrap();
    assert_eq!(r.title, "I played Nightshade");
    assert_eq!(r.images.len(), 1);
    assert_eq!(r.images[0].role, ImageRole::Cover);
    assert!(r.warnings.iter().any(|w| w.contains("yt-dlp")));
    assert!(r.characters.is_empty()); // T-YT-05 no character lookup
}

#[tokio::test]
async fn t_yt_05_no_character_lookup_by_default() {
    let f = Arc::new(FakeFetcher::new());
    f.add_json(
        "https://www.youtube.com/oembed",
        r#"{"title":"x","thumbnail_url":"https://i.ytimg.com/vi/abc/hqdefault.jpg","author_name":"a"}"#,
    );
    let pctx = ctx(f, tmp());
    let url = SimpleUrl::parse("https://youtu.be/abcdefghijk").unwrap();
    let r = YoutubePlugin.extract(&url, &pctx).await.unwrap();
    assert!(r.characters.is_empty());
}

#[tokio::test]
async fn t_tg_01_post_page_extract() {
    let html = include_str!("../../../fixtures/tiangal/post.html");
    let f = Arc::new(FakeFetcher::new());
    f.add_text("https://tiangal.com/post/42", html);
    let pctx = ctx(f, tmp());
    let url = SimpleUrl::parse("https://tiangal.com/post/42").unwrap();
    let r = TiangalPlugin.extract(&url, &pctx).await.unwrap();
    assert_eq!(r.title, "Spring Magical Girl VN");
    assert!(r.links.iter().any(|l| l.kind == LinkKind::Vndb));
    assert!(r.links.iter().any(|l| l.kind == LinkKind::Steam));
    assert!(!r.images.is_empty());
}

#[tokio::test]
async fn t_tg_02_not_a_post() {
    let html = include_str!("../../../fixtures/tiangal/not_a_post.html");
    let f = Arc::new(FakeFetcher::new());
    f.add_text("https://tiangal.com/tag/vn", html);
    let pctx = ctx(f, tmp());
    let url = SimpleUrl::parse("https://tiangal.com/tag/vn").unwrap();
    let err = TiangalPlugin.extract(&url, &pctx).await.err().unwrap();
    assert_eq!(err.code(), "not_a_post");
}

#[tokio::test]
async fn t_tg_04_ambiguous_work_stop() {
    let html = include_str!("../../../fixtures/tiangal/post_no_product.html");
    let f = Arc::new(FakeFetcher::new());
    f.add_text("https://tiangal.com/post/99", html);
    let mut pctx = ctx(f, tmp());
    pctx.work_lookup = Arc::new(FakeWorkLookup {
        hits: vec![
            WorkCandidate {
                title: "A".into(),
                product_url: Some("https://vndb.org/v1".into()),
                source: "vndb".into(),
                confidence: 0.4,
                extra_id: Some("v1".into()),
            },
            WorkCandidate {
                title: "B".into(),
                product_url: Some("https://vndb.org/v2".into()),
                source: "vndb".into(),
                confidence: 0.4,
                extra_id: Some("v2".into()),
            },
        ],
    });
    let url = SimpleUrl::parse("https://tiangal.com/post/99").unwrap();
    let err = TiangalPlugin.extract(&url, &pctx).await.err().unwrap();
    assert_eq!(err.code(), "ambiguous_work");
}

#[tokio::test]
async fn t_tg_06_geo_locked_skip_keep_others() {
    let html = include_str!("../../../fixtures/tiangal/post_geo.html");
    let f = Arc::new(FakeFetcher::new());
    f.add_text("https://tiangal.com/post/7", html);
    let pctx = ctx(f, tmp());
    let url = SimpleUrl::parse("https://tiangal.com/post/7").unwrap();
    let r = TiangalPlugin.extract(&url, &pctx).await.unwrap();
    assert!(r.geo_locked_sources.iter().any(|s| s.contains(".jp")));
    assert!(r.links.iter().any(|l| l.kind == LinkKind::Vndb));
    assert!(!r.links.iter().any(|l| l.kind == LinkKind::JpSite));
}

#[tokio::test]
async fn t_tg_07_enrichment_optional() {
    let html = include_str!("../../../fixtures/tiangal/post.html");
    let f = Arc::new(FakeFetcher::new());
    f.add_text("https://tiangal.com/post/42", html);
    let mut pctx = ctx(f, tmp());
    pctx.enable_enrichment = false;
    let url = SimpleUrl::parse("https://tiangal.com/post/42").unwrap();
    let r = TiangalPlugin.extract(&url, &pctx).await.unwrap();
    assert!(r.warnings.iter().any(|w| w.contains("enrichment disabled")));
    assert!(!r.title.is_empty());
}

#[tokio::test]
async fn t_vlm_02_skip_if_unavailable() {
    let f = Arc::new(FakeFetcher::new());
    f.add_json(
        "https://www.youtube.com/oembed",
        r#"{"title":"x","thumbnail_url":"https://i.ytimg.com/vi/abc/hqdefault.jpg","author_name":"a"}"#,
    );
    let pctx = ctx(f, tmp());
    assert!(!pctx.vlm.enabled());
    let url = SimpleUrl::parse("https://www.youtube.com/watch?v=abcdefghijk").unwrap();
    let r = YoutubePlugin.extract(&url, &pctx).await.unwrap();
    assert!(r.extra.get("vlm_notes").is_none());
}

#[tokio::test]
async fn t_ch_01_detect_challenge() {
    let f = Arc::new(FakeFetcher::new());
    f.add_challenge("https://tiangal.com/post/cf");
    let pctx = ctx(f, tmp());
    let url = SimpleUrl::parse("https://tiangal.com/post/cf").unwrap();
    let err = TiangalPlugin.extract(&url, &pctx).await.err().unwrap();
    assert_eq!(err.code(), "blocked_challenge");
}
