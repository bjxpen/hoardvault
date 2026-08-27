use domain::*;
use ports::*;

pub struct TiangalPlugin;

impl TiangalPlugin {
    pub fn is_host(host: &str) -> bool {
        let h = host.strip_prefix("www.").unwrap_or(host);
        h == "tiangal.com" || h.ends_with(".tiangal.com")
    }

    pub fn is_post_path(path: &str) -> bool {
        // post pages only — not listing/tag/user
        let p = path.trim_end_matches('/');
        if p.is_empty() || p == "/" {
            return false;
        }
        let lower = p.to_ascii_lowercase();
        if lower.contains("/tag/")
            || lower.contains("/user/")
            || lower.contains("/login")
            || lower.contains("/search")
            || lower.contains("/category")
        {
            return false;
        }
        // /post/123 or /12345.html or /archives/123
        lower.contains("/post/")
            || lower.contains("/archives/")
            || lower.ends_with(".html")
            || p.matches('/').count() >= 1
    }
}

impl Plugin for TiangalPlugin {
    fn name(&self) -> &str {
        "tiangal"
    }
    fn version(&self) -> &str {
        "1.0.0"
    }
    fn matches(&self, url: &SimpleUrl) -> bool {
        Self::is_host(&url.host)
    }
    fn extract<'a>(
        &'a self,
        url: &'a SimpleUrl,
        ctx: &'a PluginContext,
    ) -> BoxFuture<'a, Result<ExtractResult, ExtractError>> {
        bf(async move { extract_tiangal(url, ctx).await })
    }
}

async fn extract_tiangal(
    url: &SimpleUrl,
    ctx: &PluginContext,
) -> Result<ExtractResult, ExtractError> {
    if !TiangalPlugin::is_host(&url.host) {
        return Err(ExtractError::NotFound);
    }
    if !TiangalPlugin::is_post_path(&url.path) {
        return Err(ExtractError::NotAPost);
    }
    let page = ctx
        .fetcher
        .get(FetchRequest {
            url: url.to_string_canonical(),
            max_bytes: ctx.fetcher_max(),
            timeout_secs: 30,
            host_hint: Some(url.host.clone()),
        })
        .await
        .map_err(ExtractError::Fetch)?;

    if page.is_challenge() {
        return Err(ExtractError::BlockedChallenge {
            host: url.host.clone(),
            detail: "challenge page".into(),
        });
    }
    let html = page.text();
    if html.to_ascii_lowercase().contains("not a post")
        || has_meta(&html, "hv:not-a-post")
    {
        return Err(ExtractError::NotAPost);
    }

    let title = first_match(&html, "<h1>", "</h1>")
        .or_else(|| first_match(&html, "<title>", "</title>"))
        .map(|s| strip_tags(&s))
        .unwrap_or_default();
    let excerpt = first_match(&html, "class=\"excerpt\"", "</")
        .or_else(|| first_match(&html, "<p class=\"excerpt\">", "</p>"))
        .or_else(|| first_match(&html, "id=\"excerpt\"", "</"))
        .map(|s| strip_tags(&s))
        .unwrap_or_else(|| {
            first_match(&html, "<p>", "</p>")
                .map(|s| strip_tags(&s))
                .unwrap_or_default()
        });
    let tags = extract_tags(&html);
    let creators = extract_creators(&html);
    let mut links = extract_links(&html);
    links.insert(
        0,
        ExtractLink {
            kind: LinkKind::Source,
            url: url.to_string_canonical(),
            label: "Tiangal".into(),
        },
    );

    let mut warnings = Vec::new();
    let mut geo = Vec::new();
    let mut images = extract_images(&html);
    let mut characters = Vec::new();
    let mut work_title = String::new();
    let mut extracted_work = None;
    let mut metadata = serde_json::json!({});

    // Prefer existing VNDB/Steam/official links
    let product: Vec<String> = links
        .iter()
        .filter(|l| {
            matches!(
                l.kind,
                LinkKind::Vndb | LinkKind::Steam | LinkKind::Official | LinkKind::Dlsite
            )
        })
        .map(|l| l.url.clone())
        .collect();

    if !ctx.enable_enrichment {
        warnings.push("enrichment disabled; post-only success".into());
    } else if !product.is_empty() {
        work_title = title.clone();
        metadata["product_urls"] = serde_json::json!(product);
        if let Some(vndb) = product.iter().find(|u| u.contains("vndb.org")) {
            if ctx.character_lookup.enabled() {
                match ctx.character_lookup.lookup(vndb).await {
                    Ok(hits) => {
                        for (i, h) in hits.into_iter().take(8).enumerate() {
                            if let Some(pu) = &h.portrait_url {
                                images.push(ExtractImage {
                                    url: pu.clone(),
                                    role: ImageRole::Character,
                                    character_name: Some(h.name.clone()),
                                    rank: 10 + i as i32,
                                    why: "character portrait".into(),
                                    store: true,
                                });
                            }
                            characters.push(h.into());
                        }
                    }
                    Err(e) => warnings.push(format!("character lookup skipped: {e}")),
                }
            }
        }
    } else if ctx.work_lookup.enabled() {
        match ctx.work_lookup.lookup(&title, &[]).await {
            Ok(cands) => {
                if cands.len() > 1 {
                    return Err(ExtractError::AmbiguousWork { candidates: cands });
                }
                if let Some(c) = cands.into_iter().next() {
                    work_title = c.title.clone();
                    if let Some(u) = c.product_url.clone() {
                        let kind = if u.contains("vndb") {
                            LinkKind::Vndb
                        } else if u.contains("steam") {
                            LinkKind::Steam
                        } else {
                            LinkKind::Store
                        };
                        links.push(ExtractLink {
                            kind,
                            url: u.clone(),
                            label: c.source.clone(),
                        });
                        if ctx.character_lookup.enabled() && u.contains("vndb") {
                            if let Ok(hits) = ctx.character_lookup.lookup(&u).await {
                                for (i, h) in hits.into_iter().take(8).enumerate() {
                                    if let Some(pu) = &h.portrait_url {
                                        images.push(ExtractImage {
                                            url: pu.clone(),
                                            role: ImageRole::Character,
                                            character_name: Some(h.name.clone()),
                                            rank: 10 + i as i32,
                                            why: "character portrait".into(),
                                            store: true,
                                        });
                                    }
                                    characters.push(h.into());
                                }
                            }
                        }
                    }
                    extracted_work = Some(ExtractedWork {
                        aliases: vec![],
                        confidence: c.confidence,
                        evidence: vec![Evidence {
                            source: c.source,
                            quote: title.clone(),
                            weight: c.confidence,
                        }],
                        summary: String::new(),
                        product_urls: c.product_url.into_iter().collect(),
                    });
                }
            }
            Err(e) => warnings.push(format!("work lookup skipped: {e}")),
        }
    }

    // JP official geo-lock: mark and skip that source, keep others
    links.retain(|l| {
        if l.kind == LinkKind::JpSite || l.url.contains(".jp/") && l.kind == LinkKind::Official {
            geo.push(l.url.clone());
            warnings.push(format!("geo_locked skipped: {}", l.url));
            false
        } else {
            true
        }
    });

    // Rank: cover first, then portraits, then a few true art screenshots
    for (i, img) in images.iter_mut().enumerate() {
        img.rank = match img.role {
            ImageRole::Cover => i as i32,
            ImageRole::Character => 50 + i as i32,
            _ => 100 + i as i32,
        };
    }
    images.retain(|i| !looks_like_chrome(&i.url));

    Ok(ExtractResult {
        title,
        work_title,
        suggested_type: ItemType::DiscoveryPost,
        creators,
        description: cap_description(&excerpt),
        art_style: String::new(),
        tags,
        images,
        characters,
        links,
        extra: serde_json::json!({"site":"tiangal"}),
        metadata,
        extracted_work,
        warnings,
        low_confidence_fields: vec![],
        plugin_name: "tiangal".into(),
        plugin_version: "1.0.0".into(),
        challenge_needed: false,
        geo_locked_sources: geo,
    })
}

trait FetcherMax {
    fn fetcher_max(&self) -> u64;
}
impl FetcherMax for PluginContext {
    fn fetcher_max(&self) -> u64 {
        2_000_000
    }
}

fn first_match(html: &str, start: &str, end: &str) -> Option<String> {
    let i = html.find(start)?;
    let rest = &html[i + start.len()..];
    // if start is an opening tag leftover
    let rest = if start.starts_with('<') {
        rest
    } else if let Some(gt) = rest.find('>') {
        &rest[gt + 1..]
    } else {
        rest
    };
    let j = rest.find(end)?;
    Some(rest[..j].to_string())
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    html_unescape(out.trim())
}

fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

fn extract_tags(html: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let lower = html;
    for cap in split_href_texts(lower, "/tag/") {
        if !cap.is_empty() {
            tags.push(cap);
        }
    }
    if let Some(rel) = first_match(html, "name=\"keywords\"", ">") {
        if let Some(c) = attr(&format!("x {rel}"), "content") {
            for t in c.split(',') {
                let t = t.trim();
                if !t.is_empty() {
                    tags.push(t.to_string());
                }
            }
        }
    }
    tags.sort();
    tags.dedup();
    tags
}

fn extract_creators(html: &str) -> Vec<String> {
    let mut v = Vec::new();
    if let Some(a) = first_match(html, "class=\"author\"", "</") {
        let s = strip_tags(&a);
        if !s.is_empty() {
            v.push(s);
        }
    }
    v
}

fn extract_links(html: &str) -> Vec<ExtractLink> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(pos) = html[i..].find("href=\"") {
        let start = i + pos + 6;
        if let Some(end) = html[start..].find('"') {
            let href = &html[start..start + end];
            i = start + end;
            if href.starts_with('#') || href.starts_with("javascript:") {
                continue;
            }
            let kind = classify(href);
            if kind != LinkKind::Other || href.starts_with("http") {
                if matches!(
                    kind,
                    LinkKind::Vndb
                        | LinkKind::Steam
                        | LinkKind::Dlsite
                        | LinkKind::Official
                        | LinkKind::JpSite
                        | LinkKind::Store
                ) {
                    out.push(ExtractLink {
                        kind,
                        url: href.to_string(),
                        label: kind.as_str().into(),
                    });
                }
            }
        } else {
            break;
        }
    }
    out
}

fn classify(url: &str) -> LinkKind {
    let u = url.to_ascii_lowercase();
    if u.contains("vndb.org") {
        LinkKind::Vndb
    } else if u.contains("steampowered.com") {
        LinkKind::Steam
    } else if u.contains("dlsite.com") {
        LinkKind::Dlsite
    } else if u.contains(".jp/") && (u.contains("official") || u.contains("product")) {
        LinkKind::JpSite
    } else {
        LinkKind::Other
    }
}

fn extract_images(html: &str) -> Vec<ExtractImage> {
    let mut out = Vec::new();
    let mut i = 0;
    let mut rank = 1;
    while let Some(pos) = html[i..].find("<img") {
        let start = i + pos;
        let rest = &html[start..];
        let end = rest.find('>').unwrap_or(rest.len());
        let tag = &rest[..end];
        i = start + 2;
        let src = attr(tag, "src").or_else(|| attr(tag, "data-src"));
        let Some(src) = src else { continue };
        if looks_like_chrome(&src) {
            continue;
        }
        let role = if rank == 1 {
            ImageRole::Cover
        } else {
            ImageRole::Screenshot
        };
        out.push(ExtractImage {
            url: src,
            role,
            character_name: None,
            rank,
            why: "post image".into(),
            store: true,
        });
        rank += 1;
        if rank > 12 {
            break;
        }
    }
    out
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let pat = format!("{name}=\"");
    let i = tag.find(&pat)?;
    let rest = &tag[i + pat.len()..];
    let j = rest.find('"')?;
    Some(rest[..j].to_string())
}

fn looks_like_chrome(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    u.contains("favicon")
        || u.contains("sprite")
        || u.contains("/ads/")
        || u.contains("avatar")
        || u.contains("emoji")
        || u.contains("logo")
        || u.contains("icon-")
        || u.ends_with(".ico")
        || u.contains("1x1")
}

fn split_href_texts(html: &str, needle: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(pos) = html[i..].find(needle) {
        let start = i + pos + needle.len();
        let rest = &html[start..];
        let end = rest
            .find('"')
            .or_else(|| rest.find('<'))
            .unwrap_or(rest.len().min(40));
        let slug = rest[..end].trim_matches('/').split('/').next().unwrap_or("");
        if !slug.is_empty() {
            out.push(slug.replace('-', " "));
        }
        i = start + 1;
    }
    out
}

fn has_meta(html: &str, v: &str) -> bool {
    html.contains(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_tg_host_and_post() {
        assert!(TiangalPlugin::is_host("www.tiangal.com"));
        assert!(!TiangalPlugin::is_post_path("/tag/foo"));
        assert!(TiangalPlugin::is_post_path("/post/123"));
    }
}
