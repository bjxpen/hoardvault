# HoardVault

A **local, single-user catalog** for the tabs you meant to keep: visual novels, manga/manhwa/manhua, novels, games, software, discovery posts, short videos.

After ingest, close the tab. The UI serves **local files**. Scraped data is a **draft** you can always edit.

User-initiated URLs only. Metadata, excerpts, preview/character images, transcripts, VLM frame notes — **never** full manga chapters, VN/game archives, patches, torrents, or novels.

Windows-first. No WSL.

## What you get

- Four ingest paths: Chromium MV3 extension, paste URLs, `.txt` import, manual create
- Unknown URLs become a **stub** (`needs_review`) — there is **no generic scraper**
- In-process Rust plugins (YouTube, Tiangal) registered at compile time
- Scrape image cap default **5** (config, not a lifetime cap; uploads may exceed it)
- Character strip, edit + merge that will not clobber your notes/title/cover
- Optional yt-dlp / ffmpeg / Playwright / local LLM-VLM-ASR — core still starts if they are missing
- Inference is a **swappable adapter** (`none` | `openai_http` | `cli`). Nothing ML-related is linked into the binary.

## Windows install

1. Install [Rust](https://rustup.rs/) (stable).
2. Clone this repo.
3. From a `cmd` or PowerShell in the repo:

```bat
cargo build --release
copy config.example.toml config.toml
target\release\hoardvault.exe
```

Open **http://127.0.0.1:8765** (not `http://localhost` — see IPv6 note).

Optional tools, if you want the enhanced paths:

| Tool | Used for | If missing |
| --- | --- | --- |
| curl.exe (Windows 10+) | polite HTTP GET | fetch degrades; stubs still work |
| yt-dlp | YouTube description / audio | oEmbed title+thumbnail only |
| ffmpeg | VLM frame sampling | VLM last-resort skipped |
| Node + Playwright | headed Cloudflare click | challenge jobs stay `needs_challenge` |
| Local OpenAI-compatible server (Ollama, LM Studio, llama.cpp) | LLM / VLM / ASR | adapters stay `none` |

The core **must** start with none of those installed.

### IPv6 / `localhost` caveat

HoardVault binds **127.0.0.1** by default (IPv4 loopback). Some Windows browsers and extensions resolve `localhost` to `::1`. The Chromium extension is hard-coded to `http://127.0.0.1:PORT`. Do not switch it to `localhost`.

## Run

```bat
hoardvault.exe
hoardvault.exe path\to\config.toml
```

Environment overrides:

- `HOARDVAULT_BIND` (default `127.0.0.1`)
- `HOARDVAULT_PORT` (default `8765`)
- `HOARDVAULT_DATA_DIR` (default `data`)
- `HOARDVAULT_SECRET`
- `HOARDVAULT_MAX_SCRAPE_IMAGES`

## Backup

Everything lives under `data/` (SQLite `hoardvault.db`, `images/`, `thumbs/`, `sessions/`, `temp/`, `logs/`). Copy the folder. Paths are `PathBuf` throughout and tolerate spaces (`C:\Users\You\Hoard Vault\data dir`).

## Security stance

- Single-user, **loopback-only** by default. Do not bind `0.0.0.0` on an untrusted network.
- Optional shared secret header `X-HoardVault-Secret` for the extension.
- User-initiated URLs only. No crawler, no search-engine scrape, no recursive walk.
- No captcha farm, no Cloudflare exploit, no fingerprint product, no IP rotation.
- Geo-lock is **warn + skip**, not a VPN/proxy guide.
- Challenge flow: headed Playwright window, you click, cookies stored under `data/sessions/{host}/`.

## Chromium extension

Load `extension/` unpacked in Chrome/Edge (`chrome://extensions` → Developer mode). It sends page URL / link URL / all tabs to `http://127.0.0.1:8765/api/ingest`. It does not scrape.

## Tests

```bat
cargo test --workspace
```

See `docs/TEST_REPORT.md`. CI uses fixtures; no live network/ML.

## Docs

- [Stack decision](docs/STACK.md)
- [Model research](docs/MODEL_RESEARCH.md)
- [Plugin authoring](docs/PLUGIN_AUTHORING.md)
- [Config reference](docs/CONFIG.md)
- [Test report](docs/TEST_REPORT.md)
