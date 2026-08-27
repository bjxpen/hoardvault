# Test report

`cargo test --workspace` — 2026-08-27. All listed tests **pass**. Live-network tests (yt-dlp against YouTube, VNDB API, headed Playwright) are **skip** (not implemented as live tests; fixtures only).

Fixtures: `fixtures/tiangal/*.html`, `fixtures/youtube/oembed.json`, `fixtures/vlm/frame_note.txt`.

| ID | Area | Test | Result |
| --- | --- | --- | --- |
| T-IN-01 | ingest | paste URLs | **pass** |
| T-IN-02 | ingest | txt import | **pass** |
| T-IN-03 | ingest | manual create | **pass** |
| T-IN-04 | ingest | extension-shaped API payload | **pass** |
| T-IN-05 | ingest | unknown URL stub, no generic scrape | **pass** |
| T-IN-06 | ingest | duplicate canonical URL | **pass** |
| T-IN-08 | ingest | blanks and `#` in txt | **pass** |
| T-RT-01 | routing | YouTube plugin match | **pass** |
| T-RT-02 | routing | Tiangal plugin match | **pass** |
| T-RT-03 | routing | unknown, no plugin | **pass** |
| T-RT-04 | routing | URL normalizer (youtu.be / shorts / tracking) | **pass** |
| T-IM-01 | images | cap default 5 | **pass** |
| T-IM-02 | images | rank, cover first | **pass** |
| T-IM-03 | images | store:false frames deleted | **pass** |
| T-IM-04 | images | user upload exceeds cap | **pass** |
| T-IM-07 | images | cap from config text | **pass** |
| T-ED-01 | edits | user-modified flags | **pass** |
| T-ED-02 | edits | merge fill empties, no clobber | **pass** |
| T-ED-03 | edits | overwrite from scrape separate | **pass** |
| T-ED-04 | edits | failed re-scrape keeps data | **pass** |
| T-YT-01 | youtube | oEmbed base path | **pass** |
| T-YT-02 | youtube | thumbnail listed | **pass** |
| T-YT-03 | youtube | yt-dlp missing degrades | **pass** |
| T-YT-05 | youtube | no CharacterLookup by default | **pass** |
| T-YT-06 | youtube | shorts URL | **pass** |
| T-YT-07 | youtube | youtu.be | **pass** |
| T-TG-01 | tiangal | post page extract | **pass** |
| T-TG-02 | tiangal | not a post | **pass** |
| T-TG-04 | tiangal | ambiguous work stop | **pass** |
| T-TG-06 | tiangal | geo-lock skip, keep others | **pass** |
| T-TG-07 | tiangal | enrichment optional | **pass** |
| T-CH-01 | challenge | detect → needs_challenge | **pass** |
| T-VLM-02 | vlm | skip if unavailable | **pass** |
| T-AR-11 | arch | plugins Cargo.toml has no axum dep | **pass** |
| T-AR-12 | arch | inference behind traits | **pass** |
| T-WIN-01 | windows | spaces in data dir / argv | **pass** |
| T-WIN-02 | windows | default bind 127.0.0.1; extension uses that | **pass** |
| T-EG-01 | edge | optional tools missing, core still constructs | **pass** |
| T-SEC-04 | security | no crawler; empty ingest is a no-op | **pass** |
| sqlite_roundtrip_spaces_in_path | sqlite | open DB under spaced path | **pass** |
| item_type_roundtrip | domain | type parse | **pass** |
| parses_youtube | domain | SimpleUrl | **pass** |

**Totals:** 42 unit/integration tests passed, 0 failed, 0 ignored.

**Skip (live / optional tools):** T-YT-04 transcript head+tail (needs yt-dlp+ASR), T-VLM-01 frame sampling (needs ffmpeg+VLM server), T-CH-04 headed Playwright session reuse, T-GEO bypass (explicitly not implemented).
