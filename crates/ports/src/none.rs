//! None* adapters so the core runs with every optional port disabled.

use crate::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};

pub struct NoneFetcher;
impl Fetcher for NoneFetcher {
    fn enabled(&self) -> bool {
        false
    }
    fn get(&self, _req: FetchRequest) -> BoxFuture<'_, Result<FetchResponse, String>> {
        bf(async { Err("fetcher disabled".into()) })
    }
}

pub struct NoneBrowser;
impl Browser for NoneBrowser {
    fn enabled(&self) -> bool {
        false
    }
    fn fetch(&self, _req: BrowserFetch) -> BoxFuture<'_, Result<FetchResponse, String>> {
        bf(async { Err("browser adapter disabled (playwright sidecar not configured)".into()) })
    }
    fn open_challenge(&self, _url: &str, _dir: &Path) -> BoxFuture<'_, Result<(), String>> {
        bf(async { Err("browser adapter disabled".into()) })
    }
}

pub struct NoneAsr;
impl Asr for NoneAsr {
    fn enabled(&self) -> bool {
        false
    }
    fn transcribe(&self, _p: &Path) -> BoxFuture<'_, Result<Transcript, String>> {
        bf(async { Err("asr adapter=none".into()) })
    }
}

pub struct NoneLlm;
impl Llm for NoneLlm {
    fn enabled(&self) -> bool {
        false
    }
    fn complete(&self, _p: &str) -> BoxFuture<'_, Result<String, String>> {
        bf(async { Err("llm adapter=none".into()) })
    }
    fn complete_json(&self, _p: &str) -> BoxFuture<'_, Result<serde_json::Value, String>> {
        bf(async { Err("llm adapter=none".into()) })
    }
}

pub struct NoneVlm;
impl Vlm for NoneVlm {
    fn enabled(&self) -> bool {
        false
    }
    fn describe(&self, _i: &[PathBuf], _p: &str) -> BoxFuture<'_, Result<String, String>> {
        bf(async { Err("vlm adapter=none".into()) })
    }
}

pub struct NoneWorkLookup;
impl WorkLookup for NoneWorkLookup {
    fn enabled(&self) -> bool {
        false
    }
    fn lookup(&self, _t: &str, _h: &[String]) -> BoxFuture<'_, Result<Vec<WorkCandidate>, String>> {
        bf(async { Ok(Vec::new()) })
    }
}

pub struct NoneCharacterLookup;
impl CharacterLookup for NoneCharacterLookup {
    fn enabled(&self) -> bool {
        false
    }
    fn lookup(&self, _id: &str) -> BoxFuture<'_, Result<Vec<CharacterHit>, String>> {
        bf(async { Ok(Vec::new()) })
    }
}

pub struct SystemClock;
impl Clock for SystemClock {
    fn now_secs(&self) -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
}

pub struct AtomicClock {
    pub now: AtomicI64,
}
impl AtomicClock {
    pub fn new(now: i64) -> Self {
        Self {
            now: AtomicI64::new(now),
        }
    }
}
impl Clock for AtomicClock {
    fn now_secs(&self) -> i64 {
        self.now.load(Ordering::SeqCst)
    }
}

pub struct EprintLogger;
impl Logger for EprintLogger {
    fn info(&self, msg: &str) {
        eprintln!("[info] {msg}");
    }
    fn warn(&self, msg: &str) {
        eprintln!("[warn] {msg}");
    }
    fn error(&self, msg: &str) {
        eprintln!("[error] {msg}");
    }
    fn debug(&self, msg: &str) {
        eprintln!("[debug] {msg}");
    }
}

pub struct QuietLogger;
impl Logger for QuietLogger {
    fn info(&self, _msg: &str) {}
    fn warn(&self, _msg: &str) {}
    fn error(&self, _msg: &str) {}
    fn debug(&self, _msg: &str) {}
}

pub struct RecordingLogger {
    pub lines: std::sync::Mutex<Vec<(String, String)>>,
}
impl RecordingLogger {
    pub fn new() -> Self {
        Self {
            lines: std::sync::Mutex::new(Vec::new()),
        }
    }
}
impl Default for RecordingLogger {
    fn default() -> Self {
        Self::new()
    }
}
impl Logger for RecordingLogger {
    fn info(&self, msg: &str) {
        self.lines.lock().unwrap().push(("info".into(), msg.into()));
    }
    fn warn(&self, msg: &str) {
        self.lines.lock().unwrap().push(("warn".into(), msg.into()));
    }
    fn error(&self, msg: &str) {
        self.lines.lock().unwrap().push(("error".into(), msg.into()));
    }
    fn debug(&self, msg: &str) {
        self.lines.lock().unwrap().push(("debug".into(), msg.into()));
    }
}
