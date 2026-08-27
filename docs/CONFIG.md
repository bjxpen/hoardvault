# Config reference

File: `config.toml` (see `config.example.toml`). All keys optional; defaults match the empty file.

| Key | Default | Notes |
| --- | --- | --- |
| `bind` | `127.0.0.1` | IPv4 loopback. Do not use `0.0.0.0` unless you understand the risk. |
| `port` | `8765` | Extension default. |
| `data_dir` | `data` | May contain spaces. Subdirs: `images`, `thumbs`, `sessions`, `temp`, `logs`. |
| `max_scrape_images` | `5` | Plugin ranking; user uploads may exceed. No code edit required. |
| `shared_secret` | `""` | If set, `/api/ingest` requires `X-HoardVault-Secret`. |
| `inference.llm` | `none` | `none` \| `openai_http` \| `cli` |
| `inference.vlm` | `none` | same |
| `inference.asr` | `none` | same |
| `inference.openai_http.base_url` | `http://127.0.0.1:11434/v1` | Ollama-compatible |
| `inference.openai_http.api_key` | `""` | Optional bearer |
| `inference.openai_http.llm_model` | `llama3.2` | |
| `inference.openai_http.vlm_model` | `llava` | |
| `inference.openai_http.asr_model` | `whisper` | |
| `inference.cli.llm_cmd` | `""` | Executable + args; prompt appended |
| `tools.yt_dlp` | `""` | Path to yt-dlp.exe |
| `tools.ffmpeg` | `""` | Path to ffmpeg.exe |
| `tools.playwright_sidecar` | `""` | `sidecars/playwright_challenge.js` |
| `tools.enable_enrichment` | `true` | WorkLookup / CharacterLookup |
| `fetch.max_bytes` | `5000000` | |
| `fetch.timeout_secs` | `30` | |
| `fetch.delay_ms` | `200` | Politeness gap |
| `fetch.max_redirects` | `5` | |
| `job.max_pages` | `8` | |
| `job.max_lookups` | `5` | |
| `job.timeout_secs` | `120` | |

Environment (wins over file): `HOARDVAULT_BIND`, `HOARDVAULT_PORT`, `HOARDVAULT_DATA_DIR`, `HOARDVAULT_SECRET`, `HOARDVAULT_MAX_SCRAPE_IMAGES`.
