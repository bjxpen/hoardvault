# Stack decision

## Why Rust for everything in-process

HoardVault’s plugins run **in the same process** as the catalog, job worker, and HTTP API. That is a deliberate v1 choice: no `.dll` plugin loader, no plugin-over-HTTP.

Rust gives:

- One toolchain on Windows (MSVC/gnu via rustup). No WSL.
- Trait objects as hexagonal **ports** (not HTTP ports). Plugins depend on `ports` + `domain` only.
- Fearless send/sync across the tokio worker without a GC pause in the image pipeline.
- A compile-time registry (`InProcessRegistry::v1`) so “which plugin?” is a function call, not a network hop.

## Why axum on tokio

The product is a local HTTP service the extension and the UI both talk to. axum 0.8 + tokio is the boring, well-supported choice: extractors, JSON, multipart, and a Router that stays in `http_api` without pulling adapters.

`http_api` depends on application interfaces, **not** sqlite/curl/openai.

## Why askama-style templates + htmx (no Node frontend)

A catalog UI is forms, cards, and a character strip. HTML sources live in `crates/web_ui/templates/` (Jinja/Askama syntax for authoring). The `web_ui` crate implements the same `Template::render()` contract axum handlers use, so there is no Node pipeline and no `askama_parser`/`winnow` in the Windows binary. htmx is vendored under `crates/web_ui/static/` so the UI does not need a CDN.

The original Askama files remain the design source of truth; swapping the runtime back to `askama` derive is a one-crate change if you want compile-time template checking.

## Why SQLite via rusqlite

The spec allows sqlx *or* rusqlite. We chose **rusqlite** with the `bundled` feature:

- Single file at `data/hoardvault.db` — backup is “copy the folder”.
- Bundled amalgamation compiles on Windows without a preinstalled sqlite3.dll/dev package.
- Sync connection behind a mutex is enough for a single-user vault; async sqlx’s compile-time macros need `DATABASE_URL` at build, which is hostile to a “just cargo build” Windows flow.
- Durable jobs (lease/ack/retry) are rows, not a Redis.

sqlx remains a fine future swap behind the `Catalog` / `JobQueue` traits.

## Why sidecars, not in-process ML or browsers

yt-dlp, ffmpeg, Playwright, and llama.cpp are large, native, and version-volatile. Linking them would:

- Blow up the binary
- Force a GPU story we explicitly reject
- Make “core starts with nothing installed” false

Adapters spawn them with `std::process::Command` **argv** (never a concatenated shell string) so paths with spaces work on Windows. If the executable is missing, the adapter is `None*` and the UI still serves.

Inference is the same idea: OpenAI-compatible **local HTTP** (Ollama / LM Studio / llama.cpp server) or a CLI. Swap config, do not recompile plugins (T-AR-12).
