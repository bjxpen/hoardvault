use ports::HostSessions;
use std::path::{Path, PathBuf};

pub struct FsHostSessions {
    pub root: PathBuf,
}

impl FsHostSessions {
    pub fn new(root: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        Ok(Self { root })
    }

    fn sanitize(host: &str) -> String {
        host.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    }
}

impl HostSessions for FsHostSessions {
    fn dir_for_host(&self, host: &str) -> PathBuf {
        self.root.join(Self::sanitize(host))
    }
    fn has_session(&self, host: &str) -> bool {
        let d = self.dir_for_host(host);
        d.join("storage_state.json").exists() || d.join("cookies.json").exists()
    }
    fn clear(&self, host: &str) -> Result<(), String> {
        let d = self.dir_for_host(host);
        if d.exists() {
            std::fs::remove_dir_all(&d).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

#[allow(dead_code)]
fn _path_ty(_: &Path) {}
