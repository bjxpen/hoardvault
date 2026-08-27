# Model research note (Windows, CPU-viable, 2026)

HoardVault does **not** link an ML runtime. Default config is `llm = "none"`, `vlm = "none"`, `asr = "none"`. The 3 GB GTX 1060 is **not** a dependency.

## Why OpenAI-compatible local HTTP is the default adapter shape

1. **One client, many servers.** Ollama, LM Studio, llama.cpp’s `--host` server, vLLM, and several Windows “local ChatGPT” shells all speak `/v1/chat/completions` (and often `/v1/audio/transcriptions`).
2. **Process isolation.** A 4–8 GB GGUF stays in *their* process. If it crashes or you swap a model, HoardVault keeps serving the catalog.
3. **No recompile.** Plugins see `dyn Llm` / `dyn Vlm` / `dyn Asr`. Changing `inference.llm = "openai_http"` in config is enough (T-AR-12).
4. **CPU path is first-class.** llama.cpp and Ollama run Q4_K_M / Q5_K_M GGUFs on CPU. Slow, but correct. A 3 GB GPU is optional acceleration, not a requirement.

The secondary adapter is **CLI**: point at an executable, HoardVault passes the prompt on argv/stdin. Useful for a one-off `whisper-cli` or a personal script.

## ASR (audio → transcript)

| Option | Windows CPU notes | How to wire |
| --- | --- | --- |
| **whisper.cpp** (`whisper-cli`) | ggml Q5/Q8 tiny/base/small are CPU-sane; medium is sluggish | `asr = "cli"`, `cli_asr_cmd = 'whisper-cli -m ggml-base.bin -f'` or OpenAI-compatible `/audio/transcriptions` if you wrap it |
| **faster-whisper** | Needs Python; CTranslate2 CPU works, first run downloads | CLI wrapper |
| **sherpa-onnx** | ONNX Runtime CPU, small models | CLI |
| **OpenAI-compatible ASR** | LM Studio / some llama.cpp builds | `asr = "openai_http"` |

HoardVault stores **head + tail** of the transcript only (not a full novel). Timestamps are kept when the adapter returns them.

## LLM (short prompt → short JSON)

Work extraction is a *bounded* JSON call, not an agent.

| Option | Windows CPU notes | Typical size |
| --- | --- | --- |
| **Llama 3.2 1B/3B** GGUF via Ollama / llama.cpp | Comfortable on CPU, 8 GB RAM | ~1–2 GB Q4 |
| **Phi-3 mini / Phi-4 mini** | Strong small instruction models | ~2–3 GB Q4 |
| **Qwen2.5 3B instruct** | Good JSON discipline | ~2 GB Q4 |
| **Mistral 7B** | CPU-possible, not pleasant | ~4 GB Q4 |

Prompt is fixed-shape: title, description, comments, transcript head/tail, VLM notes → `{work_title, confidence, evidence, product_urls}`. “Do not guess.”

## VLM (image(s) + tight prompt)

Used **instead of OCR** for on-screen sauce text. Last resort, 2–4 end-biased frames + thumbnail.

Prompt (frozen in `domain::VLM_SAUCE_PROMPT`):

> Quote any visible work title/sauce text. If none readable, say NONE. Do not guess.

| Option | Windows CPU notes |
| --- | --- |
| **Moondream 2** (llama.cpp / Ollama) | Smallest useful VLM; CPU viable |
| **MiniCPM-V 2.6 GGUF** | Heavier; still no 1060 requirement if you accept CPU |
| **LLaVA 1.5 7B Q4** | Works on CPU, slow; fine as an optional |
| **Qwen2-VL 2B** | Good OCR-ish quoting for title cards |

Frames are deleted after the call unless `store_analysis_frames` is on. They never count toward `MAX_SCRAPE_IMAGES`.

There is **no Tesseract / bitmap-OCR pipeline** in this repo.

## How to swap

```toml
[inference]
llm = "openai_http"
vlm = "openai_http"
asr = "none"

[inference.openai_http]
base_url = "http://127.0.0.1:11434/v1"
llm_model = "llama3.2"
vlm_model = "moondream"
```

Or:

```toml
[inference]
llm = "cli"
[inference.cli]
llm_cmd = 'C:\tools\my-llm.exe --json'
```

Plugins are not rebuilt. The composition root in `crates/hoardvault/src/main.rs` constructs `NoneLlm`, `OpenAiHttpLlm`, or `CliInfer` and injects `Arc<dyn Llm>`.
