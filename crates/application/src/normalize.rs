use domain::{is_tracking_param, percent_encode, SimpleUrl};
use ports::UrlNormalizer;

pub struct DefaultNormalizer;

impl DefaultNormalizer {
    pub fn youtube_id(url: &SimpleUrl) -> Option<String> {
        let host = url.host_without_www();
        if host == "youtu.be" {
            let id = url.path.trim_matches('/');
            if !id.is_empty() {
                return Some(id.split('/').next().unwrap_or(id).to_string());
            }
        }
        if host.ends_with("youtube.com") || host == "youtube.com" {
            if let Some(v) = url.query_param("v") {
                if !v.is_empty() {
                    return Some(v);
                }
            }
            // /shorts/ID /embed/ID /live/ID
            for prefix in ["/shorts/", "/embed/", "/live/", "/v/"] {
                if let Some(rest) = url.path.strip_prefix(prefix) {
                    let id = rest.split('/').next().unwrap_or(rest);
                    if !id.is_empty() {
                        return Some(id.to_string());
                    }
                }
            }
        }
        None
    }

    pub fn is_youtube_host(host: &str) -> bool {
        let h = host.strip_prefix("www.").unwrap_or(host);
        h == "youtube.com" || h == "youtu.be" || h == "m.youtube.com" || h == "music.youtube.com"
    }

    pub fn is_tiangal_host(host: &str) -> bool {
        let h = host.strip_prefix("www.").unwrap_or(host);
        h == "tiangal.com" || h.ends_with(".tiangal.com")
    }
}

impl UrlNormalizer for DefaultNormalizer {
    fn canonicalize(&self, raw: &str) -> Result<String, String> {
        let mut u = SimpleUrl::parse(raw)?;
        if Self::is_youtube_host(&u.host) {
            if let Some(id) = Self::youtube_id(&u) {
                return Ok(format!("https://www.youtube.com/watch?v={}", percent_encode(&id)));
            }
        }
        // strip tracking params
        if !u.query.is_empty() {
            let kept: Vec<String> = u
                .query_pairs()
                .into_iter()
                .filter(|(k, _)| !is_tracking_param(k))
                .map(|(k, v)| {
                    if v.is_empty() {
                        k
                    } else {
                        format!("{k}={v}")
                    }
                })
                .collect();
            u.query = kept.join("&");
        }
        if u.path.ends_with('/') && u.path.len() > 1 {
            u.path.pop();
        }
        Ok(u.to_string_canonical())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ports::UrlNormalizer;

    #[test]
    fn t_rt_04_url_normalizer_youtube() {
        let n = DefaultNormalizer;
        let a = n
            .canonicalize("https://youtu.be/dQw4w9wgGcQ?si=junk")
            .unwrap();
        let b = n
            .canonicalize("https://www.youtube.com/watch?v=dQw4w9wgGcQ&utm_source=x")
            .unwrap();
        let c = n
            .canonicalize("https://youtube.com/shorts/dQw4w9wgGcQ")
            .unwrap();
        assert_eq!(a, b);
        assert_eq!(b, c);
        assert_eq!(a, "https://www.youtube.com/watch?v=dQw4w9wgGcQ");
    }
}
