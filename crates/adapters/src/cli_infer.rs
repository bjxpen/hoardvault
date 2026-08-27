use crate::quoting::spawn_command;
use ports::*;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Secondary inference adapter: user points at a local executable/script.
pub struct CliInfer {
    pub cmd: PathBuf,
    pub extra_args: Vec<String>,
}

impl CliInfer {
    pub fn parse(spec: &str) -> Option<Self> {
        let spec = spec.trim();
        if spec.is_empty() {
            return None;
        }
        // Split on spaces but keep quoted groups — display only; we still spawn argv.
        let parts = split_cmd(spec);
        if parts.is_empty() {
            return None;
        }
        Some(Self {
            cmd: PathBuf::from(&parts[0]),
            extra_args: parts[1..].to_vec(),
        })
    }

    fn run(&self, prompt: &str) -> Result<String, String> {
        let mut args: Vec<String> = self.extra_args.clone();
        args.push(prompt.to_string());
        let mut child = spawn_command(&self.cmd, &args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cli spawn {}: {e}", self.cmd.display()))?;
        if let Some(mut sin) = child.stdin.take() {
            let _ = sin.write_all(prompt.as_bytes());
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
}

impl Llm for CliInfer {
    fn enabled(&self) -> bool {
        true
    }
    fn complete(&self, prompt: &str) -> BoxFuture<'_, Result<String, String>> {
        let s = self.run(prompt);
        bf(async move { s })
    }
    fn complete_json(&self, prompt: &str) -> BoxFuture<'_, Result<serde_json::Value, String>> {
        let p = format!("{prompt}\nJSON only.");
        bf(async move {
            let s = self.complete(&p).await?;
            serde_json::from_str(&s).map_err(|e| e.to_string())
        })
    }
}

impl Vlm for CliInfer {
    fn enabled(&self) -> bool {
        true
    }
    fn describe(&self, images: &[PathBuf], prompt: &str) -> BoxFuture<'_, Result<String, String>> {
        let mut p = prompt.to_string();
        for i in images {
            p.push(' ');
            p.push_str(&i.to_string_lossy());
        }
        let s = self.run(&p);
        bf(async move { s })
    }
}

impl Asr for CliInfer {
    fn enabled(&self) -> bool {
        true
    }
    fn transcribe(&self, audio_path: &Path) -> BoxFuture<'_, Result<Transcript, String>> {
        let s = self.run(&audio_path.to_string_lossy());
        bf(async move {
            Ok(Transcript {
                text: s?,
                timestamps: vec![],
            })
        })
    }
}

fn split_cmd(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut q = false;
    for c in s.chars() {
        match c {
            '"' => q = !q,
            ch if ch.is_whitespace() && !q => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            ch => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[allow(dead_code)]
fn _unused_command_type(_: Command) {}
