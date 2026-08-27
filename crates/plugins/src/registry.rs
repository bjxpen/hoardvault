use crate::{TiangalPlugin, YoutubePlugin};
use domain::SimpleUrl;
use ports::{Plugin, PluginRegistry};
use std::sync::Arc;

pub struct InProcessRegistry {
    plugins: Vec<Arc<dyn Plugin>>,
}

impl InProcessRegistry {
    pub fn v1() -> Self {
        Self {
            plugins: vec![Arc::new(YoutubePlugin), Arc::new(TiangalPlugin)],
        }
    }

    pub fn with(plugins: Vec<Arc<dyn Plugin>>) -> Self {
        Self { plugins }
    }
}

impl PluginRegistry for InProcessRegistry {
    fn select(&self, url: &SimpleUrl) -> Option<&dyn Plugin> {
        self.plugins
            .iter()
            .find(|p| p.matches(url))
            .map(|p| p.as_ref())
    }
    fn all(&self) -> Vec<&dyn Plugin> {
        self.plugins.iter().map(|p| p.as_ref()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ports::PluginRegistry;

    #[test]
    fn t_rt_01_02_youtube_and_tiangal() {
        let r = InProcessRegistry::v1();
        let yt = SimpleUrl::parse("https://www.youtube.com/watch?v=aaaaaaaaaaa").unwrap();
        let tg = SimpleUrl::parse("https://tiangal.com/post/1").unwrap();
        let unk = SimpleUrl::parse("https://example.com/x").unwrap();
        assert_eq!(r.select(&yt).unwrap().name(), "youtube");
        assert_eq!(r.select(&tg).unwrap().name(), "tiangal");
        assert!(r.select(&unk).is_none());
    }
}
