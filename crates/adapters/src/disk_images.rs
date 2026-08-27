use domain::*;
use ports::*;
use std::path::{Path, PathBuf};

pub struct DiskImages {
    pub root: PathBuf,
    pub cap: u32,
}

impl DiskImages {
    pub fn new(root: PathBuf, cap: u32) -> Result<Self, String> {
        std::fs::create_dir_all(root.join("images")).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(root.join("thumbs")).map_err(|e| e.to_string())?;
        Ok(Self { root, cap })
    }

    fn ext_for(mime: &str, hint: Option<&str>) -> &'static str {
        if let Some(h) = hint {
            let l = h.to_ascii_lowercase();
            if l.ends_with(".png") {
                return "png";
            }
            if l.ends_with(".webp") {
                return "webp";
            }
            if l.ends_with(".gif") {
                return "gif";
            }
        }
        match mime {
            "image/png" => "png",
            "image/webp" => "webp",
            "image/gif" => "gif",
            _ => "jpg",
        }
    }
}

impl Images for DiskImages {
    fn store(&self, req: StoreImage) -> BoxFuture<'_, Result<Image, String>> {
        let root = self.root.clone();
        bf(async move {
            let id = ImageId::new();
            let bytes = match req.bytes {
                Some(b) => b,
                None => return Err("no image bytes".into()),
            };
            // refuse tiny site-chrome-like payloads under 32 bytes
            if bytes.len() < 32 && !req.is_user_upload {
                return Err("refusing tiny image (likely site chrome)".into());
            }
            let mime = sniff_mime(&bytes);
            let ext = Self::ext_for(mime, req.filename_hint.as_deref());
            let rel = format!("images/{id}.{ext}");
            let path = root.join(&rel);
            if let Some(p) = path.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
            // thumbs: copy as identity (no image crate). Optional ffmpeg could replace this.
            let thumb = root.join("thumbs").join(format!("{id}.{ext}"));
            let _ = std::fs::copy(&path, thumb);
            Ok(Image {
                id,
                item_id: req.item_id,
                role: req.role,
                character_name: req.character_name,
                rank: req.rank,
                why: req.why,
                stored_path: rel.replace('\\', "/"),
                original_url: req.url,
                is_user_upload: req.is_user_upload,
                is_cover: req.role == ImageRole::Cover,
                width: None,
                height: None,
                mime: mime.into(),
                analysis_only: !req.store,
            })
        })
    }
    fn delete_file(&self, stored_path: &str) -> Result<(), String> {
        let p = self.abs_path(stored_path);
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    fn abs_path(&self, stored_path: &str) -> PathBuf {
        // stored_path is relative under data/; never allow ..
        let clean = stored_path.replace('\\', "/");
        if clean.contains("..") {
            return self.root.join("images").join("rejected");
        }
        self.root.join(Path::new(&clean))
    }
    fn scrape_cap(&self) -> u32 {
        self.cap
    }
}

fn sniff_mime(b: &[u8]) -> &'static str {
    if b.len() >= 8 && b.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if b.len() >= 3 && b[0] == 0xFF && b[1] == 0xD8 {
        "image/jpeg"
    } else if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        "image/webp"
    } else if b.starts_with(b"GIF8") {
        "image/gif"
    } else {
        "application/octet-stream"
    }
}
