#!/usr/bin/env python3
"""Iteratively vendor crates.io dependencies from GitHub so cargo can build offline."""
from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
VENDOR = ROOT / "vendor"
SRC_CACHE = Path(os.environ.get("HOARDVAULT_SRC_CACHE", "/tmp/crate-src"))
CARGO = os.environ.get("CARGO", shutil.which("cargo") or "/home/user/rust-toolchain/bin/cargo")

# crate name -> (github repo URL, subdirectory inside repo or "")
MAP: dict[str, tuple[str, str]] = {
    # tokio / axum / hyper / tower
    "tokio": ("https://github.com/tokio-rs/tokio", "tokio"),
    "tokio-macros": ("https://github.com/tokio-rs/tokio", "tokio-macros"),
    "tokio-stream": ("https://github.com/tokio-rs/tokio", "tokio-stream"),
    "tokio-test": ("https://github.com/tokio-rs/tokio", "tokio-test"),
    "tokio-util": ("https://github.com/tokio-rs/tokio", "tokio-util"),
    "bytes": ("https://github.com/tokio-rs/bytes", ""),
    "mio": ("https://github.com/tokio-rs/mio", ""),
    "io-uring": ("https://github.com/tokio-rs/io-uring", ""),
    "tracing": ("https://github.com/tokio-rs/tracing", "tracing"),
    "tracing-core": ("https://github.com/tokio-rs/tracing", "tracing-core"),
    "tracing-attributes": ("https://github.com/tokio-rs/tracing", "tracing-attributes"),
    "tracing-subscriber": ("https://github.com/tokio-rs/tracing", "tracing-subscriber"),
    "tracing-log": ("https://github.com/tokio-rs/tracing", "tracing-log"),
    "axum": ("https://github.com/tokio-rs/axum", "axum"),
    "axum-core": ("https://github.com/tokio-rs/axum", "axum-core"),
    "axum-macros": ("https://github.com/tokio-rs/axum", "axum-macros"),
    "axum-extra": ("https://github.com/tokio-rs/axum", "axum-extra"),
    "hyper": ("https://github.com/hyperium/hyper", ""),
    "hyper-util": ("https://github.com/hyperium/hyper-util", ""),
    "http": ("https://github.com/hyperium/http", ""),
    "http-body": ("https://github.com/hyperium/http-body", "http-body"),
    "http-body-util": ("https://github.com/hyperium/http-body", "http-body-util"),
    "httparse": ("https://github.com/seanmonstar/httparse", ""),
    "httpdate": ("https://github.com/pyfisch/httpdate", ""),
    "h2": ("https://github.com/hyperium/h2", ""),
    "tower": ("https://github.com/tower-rs/tower", "tower"),
    "tower-layer": ("https://github.com/tower-rs/tower", "tower-layer"),
    "tower-service": ("https://github.com/tower-rs/tower", "tower-service"),
    "tower-http": ("https://github.com/tower-rs/tower-http", "tower-http"),
    "matchit": ("https://github.com/ibraheemdev/matchit", ""),
    "mime": ("https://github.com/hyperium/mime", ""),
    "mime_guess": ("https://github.com/abonander/mime_guess", ""),
    "sync_wrapper": ("https://github.com/Actyx/sync_wrapper", ""),
    "multer": ("https://github.com/rwf2/multer", ""),
    "spin": ("https://github.com/mvdnes/spin-rs", ""),
    "encoding_rs": ("https://github.com/hsivonen/encoding_rs", ""),
    "socket2": ("https://github.com/rust-lang/socket2", ""),
    "libc": ("https://github.com/rust-lang/libc", ""),
    "cfg-if": ("https://github.com/rust-lang/cfg-if", ""),
    "log": ("https://github.com/rust-lang/log", ""),
    "regex": ("https://github.com/rust-lang/regex", "regex"),
    "regex-automata": ("https://github.com/rust-lang/regex", "regex-automata"),
    "regex-syntax": ("https://github.com/rust-lang/regex", "regex-syntax"),
    "cc": ("https://github.com/rust-lang/cc-rs", "cc"),
    "pkg-config": ("https://github.com/rust-lang/pkg-config-rs", ""),
    "find-msvc-tools": ("https://github.com/rust-lang/cc-rs", "find-msvc-tools"),
    "jobserver": ("https://github.com/rust-lang/jobserver-rs", ""),
    "bitflags": ("https://github.com/bitflags/bitflags", ""),
    "hashbrown": ("https://github.com/rust-lang/hashbrown", ""),
    "indexmap": ("https://github.com/indexmap-rs/indexmap", ""),
    "equivalent": ("https://github.com/indexmap-rs/equivalent", ""),
    "once_cell": ("https://github.com/matklad/once_cell", ""),
    "lock_api": ("https://github.com/Amanieu/parking_lot", "lock_api"),
    "parking_lot": ("https://github.com/Amanieu/parking_lot", "parking_lot"),
    "parking_lot_core": ("https://github.com/Amanieu/parking_lot", "parking_lot_core"),
    "scopeguard": ("https://github.com/taiki-e/scopeguard", ""),
    "smallvec": ("https://github.com/servo/rust-smallvec", ""),
    "pin-project-lite": ("https://github.com/taiki-e/pin-project-lite", ""),
    "pin-project": ("https://github.com/taiki-e/pin-project", "pin-project"),
    "pin-project-internal": ("https://github.com/taiki-e/pin-project", "pin-project-internal"),
    "futures": ("https://github.com/rust-lang/futures-rs", "futures"),
    "futures-core": ("https://github.com/rust-lang/futures-rs", "futures-core"),
    "futures-util": ("https://github.com/rust-lang/futures-rs", "futures-util"),
    "futures-channel": ("https://github.com/rust-lang/futures-rs", "futures-channel"),
    "futures-task": ("https://github.com/rust-lang/futures-rs", "futures-task"),
    "futures-io": ("https://github.com/rust-lang/futures-rs", "futures-io"),
    "futures-sink": ("https://github.com/rust-lang/futures-rs", "futures-sink"),
    "futures-macro": ("https://github.com/rust-lang/futures-rs", "futures-macro"),
    "futures-executor": ("https://github.com/rust-lang/futures-rs", "futures-executor"),
    "slab": ("https://github.com/tokio-rs/slab", ""),
    "fnv": ("https://github.com/servo/rust-fnv", ""),
    "itoa": ("https://github.com/dtolnay/itoa", ""),
    "ryu": ("https://github.com/dtolnay/ryu", ""),
    "syn": ("https://github.com/dtolnay/syn", ""),
    "quote": ("https://github.com/dtolnay/quote", ""),
    "proc-macro2": ("https://github.com/dtolnay/proc-macro2", ""),
    "unicode-ident": ("https://github.com/dtolnay/unicode-ident", ""),
    "unicode-xid": ("https://github.com/dtolnay/unicode-xid", ""),
    "thiserror": ("https://github.com/dtolnay/thiserror", ""),
    "thiserror-impl": ("https://github.com/dtolnay/thiserror", "impl"),
    "anyhow": ("https://github.com/dtolnay/anyhow", ""),
    "async-trait": ("https://github.com/dtolnay/async-trait", ""),
    "prettyplease": ("https://github.com/dtolnay/prettyplease", ""),
    "semver": ("https://github.com/dtolnay/semver", ""),
    "rustversion": ("https://github.com/dtolnay/rustversion", ""),
    "displaydoc": ("https://github.com/yaahc/displaydoc", ""),
    "serde": ("https://github.com/serde-rs/serde", "serde"),
    "serde_core": ("https://github.com/serde-rs/serde", "serde_core"),
    "serde_derive": ("https://github.com/serde-rs/serde", "serde_derive"),
    "serde_json": ("https://github.com/serde-rs/json", ""),
    "serde_urlencoded": ("https://github.com/nox/serde_urlencoded", ""),
    "serde_path_to_error": ("https://github.com/dtolnay/path-to-error", ""),
    "erased-serde": ("https://github.com/dtolnay/erased-serde", ""),
    "form_urlencoded": ("https://github.com/servo/rust-url", "form_urlencoded"),
    "url": ("https://github.com/servo/rust-url", "url"),
    "idna": ("https://github.com/servo/rust-url", "idna"),
    "idna_adapter": ("https://github.com/servo/rust-url", "idna/idna_adapter")
    if False
    else ("https://github.com/hsivonen/idna_adapter", ""),
    "percent-encoding": ("https://github.com/servo/rust-url", "percent_encoding"),
    "utf8_iter": ("https://github.com/hsivonen/utf8_iter", ""),
    "icu_properties": ("https://github.com/unicode-org/icu4x", "components/properties"),
    "askama": ("https://github.com/askama-rs/askama", "askama"),
    "askama_derive": ("https://github.com/askama-rs/askama", "askama_derive"),
    "askama_parser": ("https://github.com/askama-rs/askama", "askama_parser"),
    "askama_escape": ("https://github.com/askama-rs/askama", "askama_escape"),
    "rusqlite": ("https://github.com/rusqlite/rusqlite", ""),
    "libsqlite3-sys": ("https://github.com/rusqlite/rusqlite", "libsqlite3-sys"),
    "fallible-iterator": ("https://github.com/sfackler/rust-fallible-iterator", ""),
    "fallible-streaming-iterator": (
        "https://github.com/sfackler/fallible-streaming-iterator",
        "",
    ),
    "hashlink": ("https://github.com/kyren/hashlink", ""),
    "uuid": ("https://github.com/uuid-rs/uuid", ""),
    "getrandom": ("https://github.com/rust-random/getrandom", ""),
    "rand": ("https://github.com/rust-random/rand", "rand"),
    "rand_core": ("https://github.com/rust-random/rand", "rand_core"),
    "rand_chacha": ("https://github.com/rust-random/rand", "rand_chacha"),
    "ppv-lite86": ("https://github.com/cryptocorrosion/cryptocorrosion", "utils-simd/ppv-lite86"),
    "zerocopy": ("https://github.com/google/zerocopy", ""),
    "zerocopy-derive": ("https://github.com/google/zerocopy", "zerocopy-derive"),
    "memchr": ("https://github.com/BurntSushi/memchr", ""),
    "aho-corasick": ("https://github.com/BurntSushi/aho-corasick", ""),
    "bstr": ("https://github.com/BurntSushi/bstr", ""),
    "termcolor": ("https://github.com/BurntSushi/termcolor", ""),
    "winapi-util": ("https://github.com/BurntSushi/winapi-util", ""),
    "same-file": ("https://github.com/BurntSushi/same-file", ""),
    "walkdir": ("https://github.com/BurntSushi/walkdir", ""),
    "ignore": ("https://github.com/BurntSushi/ripgrep", "crates/ignore"),
    "globset": ("https://github.com/BurntSushi/ripgrep", "crates/globset"),
    "tempfile": ("https://github.com/Stebalien/tempfile", ""),
    "fastrand": ("https://github.com/smol-rs/fastrand", ""),
    "rustix": ("https://github.com/bytecodealliance/rustix", ""),
    "linux-raw-sys": ("https://github.com/bytecodealliance/linux-raw-sys", ""),
    "errno": ("https://github.com/lambda-fairy/rust-errno", ""),
    "bitflags": ("https://github.com/bitflags/bitflags", ""),
    "vcpkg": ("https://github.com/mcgoo/vcpkg-rs", ""),
    "windows-sys": ("https://github.com/microsoft/windows-rs", "crates/libs/sys"),
    "windows-targets": ("https://github.com/microsoft/windows-rs", "crates/targets/inline"),
    "windows_x86_64_gnu": ("https://github.com/microsoft/windows-rs", "crates/targets/x86_64_gnu"),
    "windows_x86_64_msvc": ("https://github.com/microsoft/windows-rs", "crates/targets/x86_64_msvc"),
    "windows-link": ("https://github.com/microsoft/windows-rs", "crates/libs/link"),
    "sha2": ("https://github.com/RustCrypto/hashes", "sha2"),
    "digest": ("https://github.com/RustCrypto/traits", "digest"),
    "crypto-common": ("https://github.com/RustCrypto/traits", "crypto-common"),
    "block-buffer": ("https://github.com/RustCrypto/utils", "block-buffer"),
    "generic-array": ("https://github.com/fizyk20/generic-array", ""),
    "typenum": ("https://github.com/paholg/typenum", ""),
    "version_check": ("https://github.com/SergioBenitez/version_check", ""),
    "cpufeatures": ("https://github.com/RustCrypto/utils", "cpufeatures"),
    "cfg_aliases": ("https://github.com/kchibisov/cfg_aliases", ""),
    "unicase": ("https://github.com/seanmonstar/unicase", ""),
    "base64": ("https://github.com/marshallpierce/rust-base64", ""),
    "subtle": ("https://github.com/dalek-cryptography/subtle", ""),
    "zeroize": ("https://github.com/RustCrypto/utils", "zeroize"),
    "atomic-waker": ("https://github.com/smol-rs/atomic-waker", ""),
    "async-lock": ("https://github.com/smol-rs/async-lock", ""),
    "event-listener": ("https://github.com/smol-rs/event-listener", ""),
    "concurrent-queue": ("https://github.com/smol-rs/concurrent-queue", ""),
    "parking": ("https://github.com/smol-rs/parking", ""),
    "crossbeam-utils": ("https://github.com/crossbeam-rs/crossbeam", "crossbeam-utils"),
    "crossbeam-channel": ("https://github.com/crossbeam-rs/crossbeam", "crossbeam-channel"),
    "crossbeam-epoch": ("https://github.com/crossbeam-rs/crossbeam", "crossbeam-epoch"),
    "crossbeam-deque": ("https://github.com/crossbeam-rs/crossbeam", "crossbeam-deque"),
    "crossbeam-queue": ("https://github.com/crossbeam-rs/crossbeam", "crossbeam-queue"),
    "rayon": ("https://github.com/rayon-rs/rayon", "rayon"),
    "rayon-core": ("https://github.com/rayon-rs/rayon", "rayon-core"),
    "num_cpus": ("https://github.com/seanmonstar/num_cpus", ""),
    "hermit-abi": ("https://github.com/hermit-os/hermit-rs", "hermit-abi"),
    "wasi": ("https://github.com/bytecodealliance/wasi", ""),
    "wasite": ("https://github.com/daxpedoda/wasite", ""),
    "redox_syscall": ("https://github.com/redox-os/syscall", ""),
    "redox_users": ("https://github.com/redox-os/users", ""),
    "lazy_static": ("https://github.com/rust-lang-nursery/lazy-static.rs", ""),
    "memoffset": ("https://github.com/Gilnaa/memoffset", ""),
    "autocfg": ("https://github.com/cuviper/autocfg", ""),
    "version_check": ("https://github.com/SergioBenitez/version_check", ""),
    "unicase": ("https://github.com/seanmonstar/unicase", ""),
    "mime": ("https://github.com/hyperium/mime", ""),
    "try-lock": ("https://github.com/seanmonstar/try-lock", ""),
    "want": ("https://github.com/seanmonstar/want", ""),
    "httpdate": ("https://github.com/pyfisch/httpdate", ""),
    "itoa": ("https://github.com/dtolnay/itoa", ""),
    "ryu": ("https://github.com/dtolnay/ryu", ""),
    "powerfmt": ("https://github.com/jhpratt/powerfmt", ""),
    "deranged": ("https://github.com/jhpratt/deranged", ""),
    "num-conv": ("https://github.com/jhpratt/num-conv", ""),
    "time": ("https://github.com/time-rs/time", "time"),
    "time-core": ("https://github.com/time-rs/time", "time-core"),
    "time-macros": ("https://github.com/time-rs/time", "time-macros"),
    "iana-time-zone": ("https://github.com/strawlab/iana-time-zone", ""),
    "chrono": ("https://github.com/chronotope/chrono", ""),
    "android_system_properties": ("https://github.com/nical/android_system_properties", ""),
    "iana-time-zone-haiku": ("https://github.com/strawlab/iana-time-zone", "haiku"),
    "wasm-bindgen": ("https://github.com/rustwasm/wasm-bindgen", "crates/js-sys")
    if False
    else ("https://github.com/rustwasm/wasm-bindgen", ""),
    "js-sys": ("https://github.com/rustwasm/wasm-bindgen", "crates/js-sys"),
    "bumpalo": ("https://github.com/fitzgen/bumpalo", ""),
    "stable_deref_trait": ("https://github.com/storyyeller/stable_deref_trait", ""),
    "writeable": ("https://github.com/unicode-org/icu4x", "utils/writeable"),
    "litemap": ("https://github.com/unicode-org/icu4x", "components/litemap"),
    "tinystr": ("https://github.com/unicode-org/icu4x", "components/tinystr"),
    "icu_locid": ("https://github.com/unicode-org/icu4x", "components/locid"),
    "icu_provider": ("https://github.com/unicode-org/icu4x", "provider/core"),
    "icu_collections": ("https://github.com/unicode-org/icu4x", "components/collections"),
    "icu_normalizer": ("https://github.com/unicode-org/icu4x", "components/normalizer"),
    "icu_normalizer_data": ("https://github.com/unicode-org/icu4x", "provider/icu_normalizer_data")
    if False
    else ("https://github.com/unicode-org/icu4x", "components/normalizer/data"),
    "icu_properties_data": ("https://github.com/unicode-org/icu4x", "components/properties/data"),
    "yoke": ("https://github.com/unicode-org/icu4x", "utils/yoke"),
    "yoke-derive": ("https://github.com/unicode-org/icu4x", "utils/yoke/derive"),
    "zerovec": ("https://github.com/unicode-org/icu4x", "utils/zerovec"),
    "zerovec-derive": ("https://github.com/unicode-org/icu4x", "utils/zerovec/derive"),
    "zerofrom": ("https://github.com/unicode-org/icu4x", "utils/zerofrom"),
    "zerofrom-derive": ("https://github.com/unicode-org/icu4x", "utils/zerofrom/derive"),
    "databake": ("https://github.com/unicode-org/icu4x", "utils/databake"),
    "databake-derive": ("https://github.com/unicode-org/icu4x", "utils/databake/derive"),
    "tinyvec": ("https://github.com/Lokathor/tinyvec", ""),
    "tinyvec_macros": ("https://github.com/Soveu/tinyvec_macros", ""),
    "utf16_iter": ("https://github.com/hsivonen/utf16_iter", ""),
    "utf8_iter": ("https://github.com/hsivonen/utf8_iter", ""),
    "idna_adapter": ("https://github.com/hsivonen/idna_adapter", ""),
    "icu_locale_core": ("https://github.com/unicode-org/icu4x", "components/locale/core")
    if False
    else ("https://github.com/unicode-org/icu4x", "components/locale_core"),
    "potential_utf": ("https://github.com/unicode-org/icu4x", "utils/potential_utf"),
    "smallvec": ("https://github.com/servo/rust-smallvec", ""),
    "new_debug_unreachable": ("https://github.com/mbrubeck/rust-debug-unreachable", ""),
    "precomputed-hash": ("https://github.com/emilio/rust-precomputed-hash", ""),
    "mac": ("https://github.com/reem/rust-mac", ""),
    "futf": ("https://github.com/servo/futf", ""),
    "tendril": ("https://github.com/servo/tendril", ""),
    "string_cache": ("https://github.com/servo/string-cache", "string-cache"),
    "string_cache_codegen": ("https://github.com/servo/string-cache", "string-cache-codegen"),
    "phf": ("https://github.com/rust-phf/rust-phf", "phf"),
    "phf_shared": ("https://github.com/rust-phf/rust-phf", "phf_shared"),
    "phf_generator": ("https://github.com/rust-phf/rust-phf", "phf_generator"),
    "phf_codegen": ("https://github.com/rust-phf/rust-phf", "phf_codegen"),
    "phf_macros": ("https://github.com/rust-phf/rust-phf", "phf_macros"),
    "siphasher": ("https://github.com/jedisct1/rust-siphash", ""),
    "winnow": ("https://github.com/winnow-rs/winnow", ""),
    "toml": ("https://github.com/toml-rs/toml", "crates/toml"),
    "toml_edit": ("https://github.com/toml-rs/toml", "crates/toml_edit"),
    "toml_datetime": ("https://github.com/toml-rs/toml", "crates/toml_datetime"),
    "toml_parser": ("https://github.com/toml-rs/toml", "crates/toml_parser"),
    "toml_writer": ("https://github.com/toml-rs/toml", "crates/toml_writer"),
    "serde_spanned": ("https://github.com/toml-rs/toml", "crates/serde_spanned"),
    "winnow": ("https://github.com/winnow-rs/winnow", ""),
    "unindent": ("https://github.com/dtolnay/indoc", "unindent")
    if False
    else ("https://github.com/dtolnay/unindent", ""),
    "basic-toml": ("https://github.com/dtolnay/basic-toml", ""),
    "proc-macro-hack": ("https://github.com/dtolnay/proc-macro-hack", ""),
    "aliasable": ("https://github.com/avitex/rust-aliasable", ""),
    "static_assertions": ("https://github.com/nvzqz/static-assertions-rs", ""),
    "hex": ("https://github.com/KokaKiwi/rust-hex", ""),
    "data-encoding": ("https://github.com/ia0/data-encoding", "lib"),
    "cpufeatures": ("https://github.com/RustCrypto/utils", "cpufeatures"),
    "opaque-debug": ("https://github.com/RustCrypto/utils", "opaque-debug"),
    "inout": ("https://github.com/RustCrypto/utils", "inout"),
    "hybrid-array": ("https://github.com/RustCrypto/hybrid-array", ""),
    "const-oid": ("https://github.com/RustCrypto/formats", "const-oid"),
    "block-padding": ("https://github.com/RustCrypto/utils", "block-padding"),
    "crypto-common": ("https://github.com/RustCrypto/traits", "crypto-common"),
    "digest": ("https://github.com/RustCrypto/traits", "digest"),
    "hmac": ("https://github.com/RustCrypto/MACs", "hmac"),
    "sha1": ("https://github.com/RustCrypto/hashes", "sha1"),
    "md-5": ("https://github.com/RustCrypto/hashes", "md5"),
    "sha2": ("https://github.com/RustCrypto/hashes", "sha2"),
    "fnv": ("https://github.com/servo/rust-fnv", ""),
    "byteorder": ("https://github.com/BurntSushi/byteorder", ""),
    "either": ("https://github.com/bluss/either", ""),
    "itertools": ("https://github.com/rust-itertools/itertools", ""),
    "num-traits": ("https://github.com/rust-num/num-traits", ""),
    "num-integer": ("https://github.com/rust-num/num-integer", ""),
    "num-bigint": ("https://github.com/rust-num/num-bigint", ""),
    "num-complex": ("https://github.com/rust-num/num-complex", ""),
    "num-rational": ("https://github.com/rust-num/num-rational", ""),
    "num": ("https://github.com/rust-num/num", ""),
    "quick-error": ("https://github.com/tailhook/quick-error", ""),
    "strsim": ("https://github.com/rapidfuzz/strsim-rs", ""),
    "ident_case": ("https://github.com/TedDriggs/ident_case", ""),
    "fnv": ("https://github.com/servo/rust-fnv", ""),
    "heck": ("https://github.com/withoutboats/heck", ""),
    "strsim": ("https://github.com/rapidfuzz/strsim-rs", ""),
    "anstyle": ("https://github.com/rust-cli/anstyle", "crates/anstyle"),
    "anstyle-parse": ("https://github.com/rust-cli/anstyle", "crates/anstyle-parse"),
    "anstyle-query": ("https://github.com/rust-cli/anstyle", "crates/anstyle-query"),
    "anstream": ("https://github.com/rust-cli/anstyle", "crates/anstream"),
    "colorchoice": ("https://github.com/rust-cli/anstyle", "crates/colorchoice"),
    "is_terminal_polyfill": ("https://github.com/polyfill-rs/is_terminal_polyfill", ""),
    "anstyle-wincon": ("https://github.com/rust-cli/anstyle", "crates/anstyle-wincon"),
    "utf8parse": ("https://github.com/Aloso/utf8parse", "")
    if False
    else ("https://github.com/johannhof/utf8parse", ""),
    "clap": ("https://github.com/clap-rs/clap", "clap"),
    "clap_builder": ("https://github.com/clap-rs/clap", "clap_builder"),
    "clap_derive": ("https://github.com/clap-rs/clap", "clap_derive"),
    "clap_lex": ("https://github.com/clap-rs/clap", "clap_lex"),
    "strsim": ("https://github.com/rapidfuzz/strsim-rs", ""),
    "shlex": ("https://github.com/comex/rust-shlex", ""),
    "home": ("https://github.com/rust-lang/home", ""),
    "which": ("https://github.com/harryfei/which-rs", ""),
    "rustc-hash": ("https://github.com/rust-lang/rustc-hash", ""),
    "foldhash": ("https://github.com/orlp/foldhash", ""),
    "allocator-api2": ("https://github.com/zakarumych/allocator-api2", ""),
    "equivalent": ("https://github.com/indexmap-rs/equivalent", ""),
    "hashbrown": ("https://github.com/rust-lang/hashbrown", ""),
    "ahash": ("https://github.com/tkaitchuck/aHash", ""),
    "const-random": ("https://github.com/tkaitchuck/constrandom", "const-random"),
    "const-random-macro": ("https://github.com/tkaitchuck/constrandom", "const-random-macro"),
    "tiny-keccak": ("https://github.com/debris/tiny-keccak", ""),
    "crunchy": ("https://github.com/eira-eth/crunchy", ""),
    "dlv-list": ("https://github.com/sgodwincs/dlv-list", ""),
    "hashlink": ("https://github.com/kyren/hashlink", ""),
    "fallible-iterator": ("https://github.com/sfackler/rust-fallible-iterator", ""),
    "fallible-streaming-iterator": (
        "https://github.com/sfackler/fallible-streaming-iterator",
        "",
    ),
    "chrono": ("https://github.com/chronotope/chrono", ""),
    "iana-time-zone": ("https://github.com/strawlab/iana-time-zone", ""),
    "android_system_properties": ("https://github.com/nical/android_system_properties", ""),
    "windows-core": ("https://github.com/microsoft/windows-rs", "crates/libs/core"),
    "windows-implement": ("https://github.com/microsoft/windows-rs", "crates/libs/implement"),
    "windows-interface": ("https://github.com/microsoft/windows-rs", "crates/libs/interface"),
    "windows-result": ("https://github.com/microsoft/windows-rs", "crates/libs/result"),
    "windows-strings": ("https://github.com/microsoft/windows-rs", "crates/libs/strings"),
    "windows-threading": ("https://github.com/microsoft/windows-rs", "crates/libs/threading"),
    "windows-future": ("https://github.com/microsoft/windows-rs", "crates/libs/future"),
    "windows-numerics": ("https://github.com/microsoft/windows-rs", "crates/libs/numerics"),
    "windows-collections": ("https://github.com/microsoft/windows-rs", "crates/libs/collections"),
    "windows-version": ("https://github.com/microsoft/windows-rs", "crates/libs/version"),
    "windows": ("https://github.com/microsoft/windows-rs", "crates/libs/windows"),
    "signal-hook-registry": ("https://github.com/vorner/signal-hook", "signal-hook-registry"),
    "signal-hook": ("https://github.com/vorner/signal-hook", "signal-hook"),
    "async-stream": ("https://github.com/tokio-rs/async-stream", "async-stream"),
    "async-stream-impl": ("https://github.com/tokio-rs/async-stream", "async-stream-impl"),
    "pin-utils": ("https://github.com/rust-lang-nursery/pin-utils", ""),
    "slab": ("https://github.com/tokio-rs/slab", ""),
    "lazy_static": ("https://github.com/rust-lang-nursery/lazy-static.rs", ""),
    "thread_local": ("https://github.com/Amanieu/thread_local-rs", ""),
    "sharded-slab": ("https://github.com/hawkw/sharded-slab", ""),
    "matchers": ("https://github.com/hawkw/matchers", ""),
    "nu-ansi-term": ("https://github.com/nushell/nu-ansi-term", ""),
    "overload": ("https://github.com/danaugrs/overload", ""),
    "valuable": ("https://github.com/tokio-rs/valuable", "valuable"),
    "tracing-log": ("https://github.com/tokio-rs/tracing", "tracing-log"),
    "shlex": ("https://github.com/comex/rust-shlex", ""),
    "tinyvec": ("https://github.com/Lokathor/tinyvec", ""),
    "tinyvec_macros": ("https://github.com/Soveu/tinyvec_macros", ""),
    "unicode-normalization": ("https://github.com/unicode-rs/unicode-normalization", ""),
    "unicode-bidi": ("https://github.com/servo/unicode-bidi", ""),
    "unicode-properties": ("https://github.com/unicode-rs/unicode-properties", ""),
    "unicode-ccc": ("https://github.com/unicode-rs/unicode-ccc", ""),
    "unicode-script": ("https://github.com/unicode-rs/unicode-script", ""),
    "unicode-security": ("https://github.com/unicode-rs/unicode-security", ""),
    "unicode-width": ("https://github.com/unicode-rs/unicode-width", ""),
    "unicode-segmentation": ("https://github.com/unicode-rs/unicode-segmentation", ""),
    "matches": ("https://github.com/SimonSapin/rust-std-candidates", "matches"),
    "tinystr": ("https://github.com/unicode-org/icu4x", "components/tinystr"),
    "zerocopy": ("https://github.com/google/zerocopy", ""),
    "zerocopy-derive": ("https://github.com/google/zerocopy", "zerocopy-derive"),
    "bytecheck": ("https://github.com/rkyv/bytecheck", "bytecheck"),
    "ptr_meta": ("https://github.com/rkyv/ptr_meta", "ptr_meta"),
    "rend": ("https://github.com/rkyv/rend", ""),
    "rkyv": ("https://github.com/rkyv/rkyv", "rkyv"),
    "bytecheck_derive": ("https://github.com/rkyv/bytecheck", "bytecheck_derive"),
    "ptr_meta_derive": ("https://github.com/rkyv/ptr_meta", "ptr_meta_derive"),
    "simdutf8": ("https://github.com/rusticstuff/simdutf8", ""),
    "memmap2": ("https://github.com/RazrFalcon/memmap2-rs", ""),
    "fs_extra": ("https://github.com/webdesus/fs_extra", ""),
    "relative-path": ("https://github.com/udoprog/relative-path", ""),
    "dunce": ("https://github.com/kornelski/dunce", ""),
    "normpath": ("https://github.com/dylni/normpath", ""),
    "windows-sys": ("https://github.com/microsoft/windows-rs", "crates/libs/sys"),
    "windows-targets": ("https://github.com/microsoft/windows-rs", "crates/targets"),
    "windows_aarch64_msvc": ("https://github.com/microsoft/windows-rs", "crates/targets/aarch64_msvc"),
    "windows_i686_gnu": ("https://github.com/microsoft/windows-rs", "crates/targets/i686_gnu"),
    "windows_i686_gnullvm": ("https://github.com/microsoft/windows-rs", "crates/targets/i686_gnullvm"),
    "windows_i686_msvc": ("https://github.com/microsoft/windows-rs", "crates/targets/i686_msvc"),
    "windows_x86_64_gnu": ("https://github.com/microsoft/windows-rs", "crates/targets/x86_64_gnu"),
    "windows_x86_64_gnullvm": ("https://github.com/microsoft/windows-rs", "crates/targets/x86_64_gnullvm"),
    "windows_x86_64_msvc": ("https://github.com/microsoft/windows-rs", "crates/targets/x86_64_msvc"),
    "windows_aarch64_gnullvm": ("https://github.com/microsoft/windows-rs", "crates/targets/aarch64_gnullvm"),
    "ntapi": ("https://github.com/MSxDOS/ntapi", ""),
    "winapi": ("https://github.com/retep998/winapi-rs", ""),
    "winapi-x86_64-pc-windows-gnu": ("https://github.com/retep998/winapi-rs", "x86_64"),
    "output_vt100": ("https://github.com/Phate6660/output_vt100", ""),
    "pretty_assertions": ("https://github.com/rust-pretty-assertions/rust-pretty-assertions", ""),
    "diff": ("https://github.com/hashmismatch/diff.rs", ""),
    "yansi": ("https://github.com/SergioBenitez/yansi", ""),
    "ctor": ("https://github.com/mmastrac/rust-ctor", "ctor"),
    "dtor": ("https://github.com/mmastrac/rust-ctor", "dtor"),
    "inventory": ("https://github.com/dtolnay/inventory", ""),
    "ghost": ("https://github.com/dtolnay/ghost", ""),
    "remain": ("https://github.com/dtolnay/remain", ""),
    "ref-cast": ("https://github.com/dtolnay/ref-cast", ""),
    "ref-cast-impl": ("https://github.com/dtolnay/ref-cast", "impl"),
    "seq-macro": ("https://github.com/dtolnay/seq-macro", ""),
    "paste": ("https://github.com/dtolnay/paste", ""),
    "indoc": ("https://github.com/dtolnay/indoc", ""),
    "trybuild": ("https://github.com/dtolnay/trybuild", ""),
    "glob": ("https://github.com/rust-lang/glob", ""),
    "toml": ("https://github.com/toml-rs/toml", "crates/toml"),
    "proc-macro-error": ("https://github.com/teodorgrosan/proc-macro-error", "")
    if False
    else ("https://github.com/GnomedDev/proc-macro-error", ""),
    "proc-macro-error-attr": ("https://github.com/GnomedDev/proc-macro-error", "proc-macro-error-attr")
    if False
    else ("https://github.com/GnomedDev/proc-macro-error", ""),
    "proc-macro-error2": ("https://github.com/GnomedDev/proc-macro-error", ""),
    "proc-macro-error-attr2": ("https://github.com/GnomedDev/proc-macro-error", ""),
    "cfg-if": ("https://github.com/rust-lang/cfg-if", ""),
    "pin-project-lite": ("https://github.com/taiki-e/pin-project-lite", ""),
    "scopeguard": ("https://github.com/taiki-e/scopeguard", ""),
    "maybe-uninit": ("https://github.com/rust-lang/maybe-uninit", ""),
    "instant": ("https://github.com/sebcrozet/instant", ""),
    "wasm-bindgen-futures": ("https://github.com/rustwasm/wasm-bindgen", "crates/futures"),
    "js-sys": ("https://github.com/rustwasm/wasm-bindgen", "crates/js-sys"),
    "wasm-bindgen-macro": ("https://github.com/rustwasm/wasm-bindgen", "crates/macro"),
    "wasm-bindgen-macro-support": ("https://github.com/rustwasm/wasm-bindgen", "crates/macro-support"),
    "wasm-bindgen-shared": ("https://github.com/rustwasm/wasm-bindgen", "crates/shared"),
    "wasm-bindgen-backend": ("https://github.com/rustwasm/wasm-bindgen", "crates/backend"),
    "bumpalo": ("https://github.com/fitzgen/bumpalo", ""),
    "rustc-demangle": ("https://github.com/rust-lang/rustc-demangle", ""),
    "addr2line": ("https://github.com/gimli-rs/addr2line", ""),
    "gimli": ("https://github.com/gimli-rs/gimli", ""),
    "object": ("https://github.com/gimli-rs/object", ""),
    "miniz_oxide": ("https://github.com/Frommi/miniz_oxide", "miniz_oxide"),
    "adler2": ("https://github.com/oyvindln/adler2", ""),
    "adler": ("https://github.com/jonas-schievink/adler.git", "")
    if False
    else ("https://github.com/jonas-schievink/adler", ""),
    "crc32fast": ("https://github.com/srijs/rust-crc32fast", ""),
    "flate2": ("https://github.com/rust-lang/flate2-rs", ""),
    "miniz_oxide": ("https://github.com/Frommi/miniz_oxide", "miniz_oxide"),
    "simd-adler32": ("https://github.com/mcountryman/simd-adler32", ""),
    "zstd": ("https://github.com/gyscos/zstd-rs", "zstd"),
    "zstd-safe": ("https://github.com/gyscos/zstd-rs", "zstd-safe"),
    "zstd-sys": ("https://github.com/gyscos/zstd-rs", "zstd-sys"),
    "libz-sys": ("https://github.com/rust-lang/libz-sys", ""),
    "pkg-config": ("https://github.com/rust-lang/pkg-config-rs", ""),
    "vcpkg": ("https://github.com/mcgoo/vcpkg-rs", ""),
    "cc": ("https://github.com/rust-lang/cc-rs", "cc"),
    "jobserver": ("https://github.com/rust-lang/jobserver-rs", ""),
    "find-msvc-tools": ("https://github.com/rust-lang/cc-rs", "find-msvc-tools"),
    "fs-err": ("https://github.com/andrewhickman/fs-err", ""),
    "fastrand": ("https://github.com/smol-rs/fastrand", ""),
    "rustix": ("https://github.com/bytecodealliance/rustix", ""),
    "linux-raw-sys": ("https://github.com/bytecodealliance/linux-raw-sys", ""),
    "errno": ("https://github.com/lambda-fairy/rust-errno", ""),
    "io-lifetimes": ("https://github.com/sunfishcode/io-lifetimes", ""),
    "linux-raw-sys": ("https://github.com/bytecodealliance/linux-raw-sys", ""),
    "itoa": ("https://github.com/dtolnay/itoa", ""),
    "ryu": ("https://github.com/dtolnay/ryu", ""),
    "memchr": ("https://github.com/BurntSushi/memchr", ""),
    "serde_urlencoded": ("https://github.com/nox/serde_urlencoded", ""),
    "encoding_rs": ("https://github.com/hsivonen/encoding_rs", ""),
    "mime": ("https://github.com/hyperium/mime", ""),
    "mime_guess": ("https://github.com/abonander/mime_guess", ""),
    "unicase": ("https://github.com/seanmonstar/unicase", ""),
    "sync_wrapper": ("https://github.com/Actyx/sync_wrapper", ""),
    "matchit": ("https://github.com/ibraheemdev/matchit", ""),
    "multer": ("https://github.com/rwf2/multer", ""),
    "spin": ("https://github.com/mvdnes/spin-rs", ""),
    "encoding_rs": ("https://github.com/hsivonen/encoding_rs", ""),
    "http-range-header": ("https://github.com/MarcusBuffett/http-range-header", ""),
    "bitflags": ("https://github.com/bitflags/bitflags", ""),
    "httpdate": ("https://github.com/pyfisch/httpdate", ""),
    "iri-string": ("https://github.com/lo48576/iri-string", ""),
    "tower-http": ("https://github.com/tower-rs/tower-http", "tower-http"),
    "http-body-util": ("https://github.com/hyperium/http-body", "http-body-util"),
    "http-body": ("https://github.com/hyperium/http-body", "http-body"),
    "atomic-waker": ("https://github.com/smol-rs/atomic-waker", ""),
    "futures-channel": ("https://github.com/rust-lang/futures-rs", "futures-channel"),
    "pin-project-lite": ("https://github.com/taiki-e/pin-project-lite", ""),
    "socket2": ("https://github.com/rust-lang/socket2", ""),
    "mio": ("https://github.com/tokio-rs/mio", ""),
    "signal-hook-registry": ("https://github.com/vorner/signal-hook", "signal-hook-registry"),
    "libc": ("https://github.com/rust-lang/libc", ""),
    "windows-sys": ("https://github.com/microsoft/windows-rs", "crates/libs/sys"),
    "parking_lot": ("https://github.com/Amanieu/parking_lot", "parking_lot"),
    "ppv-lite86": ("https://github.com/cryptocorrosion/cryptocorrosion", "utils-simd/ppv-lite86"),
    "zerocopy": ("https://github.com/google/zerocopy", ""),
    "cfg-if": ("https://github.com/rust-lang/cfg-if", ""),
    "log": ("https://github.com/rust-lang/log", ""),
    "value-bag": ("https://github.com/sval-rs/value-bag", ""),
    "value-bag-serde1": ("https://github.com/sval-rs/value-bag", "value-bag-serde1"),
    "value-bag-sval2": ("https://github.com/sval-rs/value-bag", "value-bag-sval2"),
    "sval": ("https://github.com/sval-rs/sval", "sval"),
    "sval_derive": ("https://github.com/sval-rs/sval", "sval_derive"),
    "sval_fmt": ("https://github.com/sval-rs/sval", "sval_fmt"),
    "sval_buffer": ("https://github.com/sval-rs/sval", "sval_buffer"),
    "sval_dynamic": ("https://github.com/sval-rs/sval", "sval_dynamic"),
    "sval_ref": ("https://github.com/sval-rs/sval", "sval_ref"),
    "sval_serde": ("https://github.com/sval-rs/sval", "sval_serde"),
    "sval_nested": ("https://github.com/sval-rs/sval", "sval_nested"),
    "sval_json": ("https://github.com/sval-rs/sval", "sval_json"),
    "thiserror": ("https://github.com/dtolnay/thiserror", ""),
    "thiserror-impl": ("https://github.com/dtolnay/thiserror", "impl"),
    "askama_parser": ("https://github.com/askama-rs/askama", "askama_parser"),
    "askama_derive": ("https://github.com/askama-rs/askama", "askama_derive"),
    "askama": ("https://github.com/askama-rs/askama", "askama"),
    "basic-toml": ("https://github.com/dtolnay/basic-toml", ""),
    "pulldown-cmark": ("https://github.com/pulldown-cmark/pulldown-cmark", "pulldown-cmark"),
    "unicase": ("https://github.com/seanmonstar/unicase", ""),
    "html2text": ("https://github.com/jugglerchris/rust-html2text", ""),
    "ammonia": ("https://github.com/rust-ammonia/ammonia", ""),
    "html5ever": ("https://github.com/servo/html5ever", "html5ever"),
    "markup5ever": ("https://github.com/servo/html5ever", "markup5ever"),
    "markup5ever_rcdom": ("https://github.com/servo/html5ever", "rcdom"),
    "cssparser": ("https://github.com/servo/rust-cssparser", ""),
    "cssparser-macros": ("https://github.com/servo/rust-cssparser", "macros"),
    "dtoa": ("https://github.com/dtolnay/dtoa", ""),
    "dtoa-short": ("https://github.com/upsuper/dtoa-short", ""),
    "selectors": ("https://github.com/servo/stylo", "selectors"),
    "derive_more": ("https://github.com/JelteF/derive_more", ""),
    "convert_case": ("https://github.com/rutrum/convert-case", ""),
    "scraper": ("https://github.com/causal-agent/scraper", ""),
    "ego-tree": ("https://github.com/rust-scraper/ego-tree", ""),
    "getopts": ("https://github.com/rust-lang/getopts", ""),
    "rustc-hash": ("https://github.com/rust-lang/rustc-hash", ""),
    "ahash": ("https://github.com/tkaitchuck/aHash", ""),
    "getrandom": ("https://github.com/rust-random/getrandom", ""),
    "uuid": ("https://github.com/uuid-rs/uuid", ""),
    "atomic": ("https://github.com/Amanieu/atomic-rs", ""),
    "bytemuck": ("https://github.com/Lokathor/bytemuck", "src")
    if False
    else ("https://github.com/Lokathor/bytemuck", ""),
    "bytemuck_derive": ("https://github.com/Lokathor/bytemuck", "derive"),
    "image": ("https://github.com/image-rs/image", ""),
    "png": ("https://github.com/image-rs/image-png", ""),
    "jpeg-decoder": ("https://github.com/image-rs/jpeg-decoder", ""),
    "color_quant": ("https://github.com/image-rs/color_quant", ""),
    "tiff": ("https://github.com/image-rs/image-tiff", ""),
    "exr": ("https://github.com/johannesvollmer/exrs", ""),
    "leptonica-sys": ("https://github.com/ccouzens/tesseract-rs", "leptonica-sys"),
    "weezl": ("https://github.com/image-rs/weezl", ""),
    "gif": ("https://github.com/image-rs/image-gif", ""),
    "qoi": ("https://github.com/aldanor/qoi-rust", ""),
    "ravif": ("https://github.com/kornelski/cavif-rs", "ravif"),
    "rav1e": ("https://github.com/xiph/rav1e", ""),
    "rgb": ("https://github.com/kornelski/rust-rgb", ""),
    "bit_field": ("https://github.com/phil-opp/rust-bit-field", ""),
    "lebe": ("https://github.com/johannesvollmer/lebe", ""),
    "zune-inflate": ("https://github.com/etemesi254/zune-image", "zune-inflate"),
    "zune-core": ("https://github.com/etemesi254/zune-image", "zune-core"),
    "zune-jpeg": ("https://github.com/etemesi254/zune-image", "zune-jpeg"),
    "byteorder-lite": ("https://github.com/image-rs/byteorder-lite", ""),
    "pxfm": ("https://github.com/awxkeep/pxfm", ""),
    "moxcms": ("https://github.com/awxkeep/moxcms", ""),
    "quick-error": ("https://github.com/tailhook/quick-error", ""),
    "fallible-iterator": ("https://github.com/sfackler/rust-fallible-iterator", ""),
    "rusqlite": ("https://github.com/rusqlite/rusqlite", ""),
    "libsqlite3-sys": ("https://github.com/rusqlite/rusqlite", "libsqlite3-sys"),
    "hashlink": ("https://github.com/kyren/hashlink", ""),
    "fallible-streaming-iterator": (
        "https://github.com/sfackler/fallible-streaming-iterator",
        "",
    ),
    "chrono": ("https://github.com/chronotope/chrono", ""),
    "iana-time-zone": ("https://github.com/strawlab/iana-time-zone", ""),
    "windows-sys": ("https://github.com/microsoft/windows-rs", "crates/libs/sys"),
    "core-foundation-sys": ("https://github.com/servo/core-foundation-rs", "core-foundation-sys"),
    "core-foundation": ("https://github.com/servo/core-foundation-rs", "core-foundation"),
    "security-framework": ("https://github.com/kornelski/rust-security-framework", "security-framework"),
    "security-framework-sys": (
        "https://github.com/kornelski/rust-security-framework",
        "security-framework-sys",
    ),
    "native-tls": ("https://github.com/sfackler/rust-native-tls", ""),
    "openssl": ("https://github.com/sfackler/rust-openssl", "openssl"),
    "openssl-sys": ("https://github.com/sfackler/rust-openssl", "openssl-sys"),
    "openssl-macros": ("https://github.com/sfackler/rust-openssl", "openssl-macros"),
    "openssl-probe": ("https://github.com/alexcrichton/openssl-probe", ""),
    "foreign-types": ("https://github.com/sfackler/foreign-types", "foreign-types"),
    "foreign-types-shared": ("https://github.com/sfackler/foreign-types", "foreign-types-shared"),
    "schannel": ("https://github.com/steffengy/schannel-rs", ""),
    "tempfile": ("https://github.com/Stebalien/tempfile", ""),
    "remove_dir_all": ("https://github.com/XAMPPRocky/remove_dir_all", ""),
    "fastrand": ("https://github.com/smol-rs/fastrand", ""),
    "rustix": ("https://github.com/bytecodealliance/rustix", ""),
    "linux-raw-sys": ("https://github.com/bytecodealliance/linux-raw-sys", ""),
    "errno": ("https://github.com/lambda-fairy/rust-errno", ""),
    "io-lifetimes": ("https://github.com/sunfishcode/io-lifetimes", ""),
    "windows-sys": ("https://github.com/microsoft/windows-rs", "crates/libs/sys"),
    "redox_syscall": ("https://github.com/redox-os/syscall", ""),
    "wasi": ("https://github.com/bytecodealliance/wasi", ""),
    "compiler_builtins": ("https://github.com/rust-lang/compiler-builtins", ""),
    "rustc-std-workspace-core": ("https://github.com/rust-lang/rustc-std-workspace", "core"),
    "cfg-if": ("https://github.com/rust-lang/cfg-if", ""),
    "libc": ("https://github.com/rust-lang/libc", ""),
    "synstructure": ("https://github.com/mystor/synstructure", ""),
    "quote": ("https://github.com/dtolnay/quote", ""),
    "proc-macro2": ("https://github.com/dtolnay/proc-macro2", ""),
    "unicode-ident": ("https://github.com/dtolnay/unicode-ident", ""),
    "syn": ("https://github.com/dtolnay/syn", ""),
    "prettyplease": ("https://github.com/dtolnay/prettyplease", ""),
    "rustversion": ("https://github.com/dtolnay/rustversion", ""),
    "semver": ("https://github.com/dtolnay/semver", ""),
    "anyhow": ("https://github.com/dtolnay/anyhow", ""),
    "thiserror": ("https://github.com/dtolnay/thiserror", ""),
    "async-trait": ("https://github.com/dtolnay/async-trait", ""),
    "itoa": ("https://github.com/dtolnay/itoa", ""),
    "ryu": ("https://github.com/dtolnay/ryu", ""),
    "serde": ("https://github.com/serde-rs/serde", "serde"),
    "serde_derive": ("https://github.com/serde-rs/serde", "serde_derive"),
    "serde_core": ("https://github.com/serde-rs/serde", "serde_core"),
    "serde_json": ("https://github.com/serde-rs/json", ""),
    "indexmap": ("https://github.com/indexmap-rs/indexmap", ""),
    "equivalent": ("https://github.com/indexmap-rs/equivalent", ""),
    "hashbrown": ("https://github.com/rust-lang/hashbrown", ""),
    "foldhash": ("https://github.com/orlp/foldhash", ""),
    "allocator-api2": ("https://github.com/zakarumych/allocator-api2", ""),
    "bitflags": ("https://github.com/bitflags/bitflags", ""),
    "cfg_aliases": ("https://github.com/kchibisov/cfg_aliases", ""),
    "libloading": ("https://github.com/nagisa/rust_libloading", ""),
    "tiny-keccak": ("https://github.com/debris/tiny-keccak", ""),
    "const-random": ("https://github.com/tkaitchuck/constrandom", "const-random"),
    "const-random-macro": ("https://github.com/tkaitchuck/constrandom", "const-random-macro"),
    "tiny-keccak": ("https://github.com/debris/tiny-keccak", ""),
    "crunchy": ("https://github.com/eira-eth/crunchy", ""),
    "once_cell": ("https://github.com/matklad/once_cell", ""),
    "lock_api": ("https://github.com/Amanieu/parking_lot", "lock_api"),
    "parking_lot": ("https://github.com/Amanieu/parking_lot", "parking_lot"),
    "parking_lot_core": ("https://github.com/Amanieu/parking_lot", "parking_lot_core"),
    "scopeguard": ("https://github.com/taiki-e/scopeguard", ""),
    "smallvec": ("https://github.com/servo/rust-smallvec", ""),
    "petgraph": ("https://github.com/petgraph/petgraph", ""),
    "fixedbitset": ("https://github.com/petgraph/fixedbitset", ""),
    "paste": ("https://github.com/dtolnay/paste", ""),
    "heck": ("https://github.com/withoutboats/heck", ""),
    "strsim": ("https://github.com/rapidfuzz/strsim-rs", ""),
    "ident_case": ("https://github.com/TedDriggs/ident_case", ""),
    "fnv": ("https://github.com/servo/rust-fnv", ""),
    "byteorder": ("https://github.com/BurntSushi/byteorder", ""),
    "either": ("https://github.com/bluss/either", ""),
    "itertools": ("https://github.com/rust-itertools/itertools", ""),
    "num-traits": ("https://github.com/rust-num/num-traits", ""),
    "num-integer": ("https://github.com/rust-num/num-integer", ""),
    "autocfg": ("https://github.com/cuviper/autocfg", ""),
    "version_check": ("https://github.com/SergioBenitez/version_check", ""),
    "rustc_version": ("https://github.com/djc/rustc-version-rs", ""),
    "semver": ("https://github.com/dtolnay/semver", ""),
    "build-context": ("https://github.com/taiki-e/build-context", ""),
    "easy-ext": ("https://github.com/taiki-e/easy-ext", ""),
    "syn-mid": ("https://github.com/taiki-e/syn-mid", ""),
    "proc-macro-crate": ("https://github.com/bkchr/proc-macro-crate", ""),
    "toml_datetime": ("https://github.com/toml-rs/toml", "crates/toml_datetime"),
    "toml_edit": ("https://github.com/toml-rs/toml", "crates/toml_edit"),
    "winnow": ("https://github.com/winnow-rs/winnow", ""),
    "unindent": ("https://github.com/dtolnay/unindent", ""),
    "indoc": ("https://github.com/dtolnay/indoc", ""),
    "litrs": ("https://github.com/LukasKalbertodt/litrs", ""),
    "unicode-xid": ("https://github.com/dtolnay/unicode-xid", ""),
    "proc-macro2-diagnostics": ("https://github.com/SergioBenitez/proc-macro2-diagnostics", ""),
    "yansi": ("https://github.com/SergioBenitez/yansi", ""),
    "annotate-snippets": ("https://github.com/rust-lang/annotate-snippets-rs", ""),
    "anstyle": ("https://github.com/rust-cli/anstyle", "crates/anstyle"),
    "unicode-width": ("https://github.com/unicode-rs/unicode-width", ""),
    "memchr": ("https://github.com/BurntSushi/memchr", ""),
    "regex-automata": ("https://github.com/rust-lang/regex", "regex-automata"),
    "regex-syntax": ("https://github.com/rust-lang/regex", "regex-syntax"),
    "regex": ("https://github.com/rust-lang/regex", "regex"),
    "aho-corasick": ("https://github.com/BurntSushi/aho-corasick", ""),
    "same-file": ("https://github.com/BurntSushi/same-file", ""),
    "walkdir": ("https://github.com/BurntSushi/walkdir", ""),
    "termcolor": ("https://github.com/BurntSushi/termcolor", ""),
    "winapi-util": ("https://github.com/BurntSushi/winapi-util", ""),
    "bstr": ("https://github.com/BurntSushi/bstr", ""),
    "globset": ("https://github.com/BurntSushi/ripgrep", "crates/globset"),
    "ignore": ("https://github.com/BurntSushi/ripgrep", "crates/ignore"),
    "log": ("https://github.com/rust-lang/log", ""),
    "env_logger": ("https://github.com/rust-cli/env_logger", ""),
    "humantime": ("https://github.com/tailhook/humantime", ""),
    "termcolor": ("https://github.com/BurntSushi/termcolor", ""),
    "is-terminal": ("https://github.com/sunfishcode/is-terminal", ""),
    "jiff": ("https://github.com/BurntSushi/jiff", "crates/jiff"),
    "jiff-static": ("https://github.com/BurntSushi/jiff", "crates/jiff-static"),
    "jiff-tzdb": ("https://github.com/BurntSushi/jiff", "crates/jiff-tzdb"),
    "jiff-tzdb-platform": ("https://github.com/BurntSushi/jiff", "crates/jiff-tzdb-platform"),
    "portable-atomic": ("https://github.com/taiki-e/portable-atomic", ""),
    "portable-atomic-util": ("https://github.com/taiki-e/portable-atomic", "portable-atomic-util"),
    "critical-section": ("https://github.com/rust-embedded/critical-section", ""),
    "spin": ("https://github.com/mvdnes/spin-rs", ""),
    "lock_api": ("https://github.com/Amanieu/parking_lot", "lock_api"),
    "valuable": ("https://github.com/tokio-rs/valuable", "valuable"),
    "tracing-core": ("https://github.com/tokio-rs/tracing", "tracing-core"),
    "tracing-attributes": ("https://github.com/tokio-rs/tracing", "tracing-attributes"),
    "tracing": ("https://github.com/tokio-rs/tracing", "tracing"),
    "tracing-subscriber": ("https://github.com/tokio-rs/tracing", "tracing-subscriber"),
    "sharded-slab": ("https://github.com/hawkw/sharded-slab", ""),
    "matchers": ("https://github.com/hawkw/matchers", ""),
    "nu-ansi-term": ("https://github.com/nushell/nu-ansi-term", ""),
    "overload": ("https://github.com/danaugrs/overload", ""),
    "thread_local": ("https://github.com/Amanieu/thread_local-rs", ""),
    "lazy_static": ("https://github.com/rust-lang-nursery/lazy-static.rs", ""),
    "regex": ("https://github.com/rust-lang/regex", "regex"),
    "serde_spanned": ("https://github.com/toml-rs/toml", "crates/serde_spanned"),
    "toml": ("https://github.com/toml-rs/toml", "crates/toml"),
    "toml_writer": ("https://github.com/toml-rs/toml", "crates/toml_writer"),
    "toml_parser": ("https://github.com/toml-rs/toml", "crates/toml_parser"),
    "winnow": ("https://github.com/winnow-rs/winnow", ""),
    "unicase": ("https://github.com/seanmonstar/unicase", ""),
    "mime_guess": ("https://github.com/abonander/mime_guess", ""),
    "unicase": ("https://github.com/seanmonstar/unicase", ""),
    "phf": ("https://github.com/rust-phf/rust-phf", "phf"),
    "phf_shared": ("https://github.com/rust-phf/rust-phf", "phf_shared"),
    "phf_generator": ("https://github.com/rust-phf/rust-phf", "phf_generator"),
    "phf_macros": ("https://github.com/rust-phf/rust-phf", "phf_macros"),
    "phf_codegen": ("https://github.com/rust-phf/rust-phf", "phf_codegen"),
    "siphasher": ("https://github.com/jedisct1/rust-siphash", ""),
    "proc-macro-hack": ("https://github.com/dtolnay/proc-macro-hack", ""),
    "rand": ("https://github.com/rust-random/rand", "rand"),
    "rand_core": ("https://github.com/rust-random/rand", "rand_core"),
    "rand_chacha": ("https://github.com/rust-random/rand", "rand_chacha"),
    "getrandom": ("https://github.com/rust-random/getrandom", ""),
    "ppv-lite86": ("https://github.com/cryptocorrosion/cryptocorrosion", "utils-simd/ppv-lite86"),
    "zerocopy": ("https://github.com/google/zerocopy", ""),
    "zerocopy-derive": ("https://github.com/google/zerocopy", "zerocopy-derive"),
    "syn": ("https://github.com/dtolnay/syn", ""),
    "quote": ("https://github.com/dtolnay/quote", ""),
    "proc-macro2": ("https://github.com/dtolnay/proc-macro2", ""),
    "unicode-ident": ("https://github.com/dtolnay/unicode-ident", ""),
}

# extra guesses when MAP misses
ORG_GUESSES = [
    "rust-lang",
    "tokio-rs",
    "dtolnay",
    "serde-rs",
    "hyperium",
    "tower-rs",
    "seanmonstar",
    "BurntSushi",
    "servo",
    "rust-random",
    "RustCrypto",
    "taiki-e",
    "Amanieu",
    "smol-rs",
    "crossbeam-rs",
    "indexmap-rs",
    "bitflags",
    "uuid-rs",
    "rusqlite",
    "askama-rs",
    "microsoft",
    "bytecodealliance",
]


def run(cmd, **kw):
    return subprocess.run(cmd, text=True, capture_output=True, **kw)


def git_clone(url: str, dest: Path, extra_args=None) -> bool:
    if dest.exists() and any(dest.iterdir()):
        return True
    dest.parent.mkdir(parents=True, exist_ok=True)
    args = ["git", "clone", "--depth", "1"]
    if extra_args:
        args.extend(extra_args)
    args += [url, str(dest)]
    p = run(args, timeout=120)
    if p.returncode != 0:
        print(f"  clone failed {url}: {p.stderr[-400:]}")
        if dest.exists():
            shutil.rmtree(dest, ignore_errors=True)
        return False
    return True


def find_package_dir(repo_dir: Path, crate: str) -> Path | None:
    """Find the Cargo.toml whose package.name == crate."""
    candidates = []
    for toml in repo_dir.rglob("Cargo.toml"):
        # skip target and vendor-like
        parts = set(toml.parts)
        if "target" in parts or ".git" in parts:
            continue
        try:
            text = toml.read_text(encoding="utf-8", errors="replace")
        except Exception:
            continue
        m = re.search(r'(?m)^name\s*=\s*"([^"]+)"', text)
        if m and m.group(1) == crate:
            # prefer ones under [package]
            if "[package]" in text.split("name")[0][-80:] or re.search(
                r'\[package\][^\[]*name\s*=\s*"%s"' % re.escape(crate), text, re.S
            ):
                candidates.append(toml.parent)
            else:
                candidates.append(toml.parent)
    if not candidates:
        # fallback: directory named crate
        for c in [repo_dir / crate, repo_dir / crate.replace("-", "_")]:
            if (c / "Cargo.toml").exists():
                return c
        return None
    # shortest path wins
    candidates.sort(key=lambda p: len(p.parts))
    return candidates[0]


def write_checksum(crate_dir: Path) -> None:
    (crate_dir / ".cargo-checksum.json").write_text(
        json.dumps({"package": None, "files": {}}), encoding="utf-8"
    )


def parse_workspace_package(ws_toml: Path) -> dict[str, str]:
    if not ws_toml.exists():
        return {}
    text = ws_toml.read_text(encoding="utf-8", errors="replace")
    m = re.search(r"\[workspace\.package\](.*?)(\n\[|\Z)", text, re.S)
    if not m:
        return {}
    out = {}
    for line in m.group(1).splitlines():
        line = line.strip()
        mm = re.match(r'^([A-Za-z0-9_-]+)\s*=\s*(.+)$', line)
        if mm:
            out[mm.group(1)] = mm.group(2).strip()
    return out


def parse_workspace_deps(ws_toml: Path) -> dict[str, str]:
    """Map crate -> version string from [workspace.dependencies]."""
    if not ws_toml.exists():
        return {}
    text = ws_toml.read_text(encoding="utf-8", errors="replace")
    m = re.search(r"\[workspace\.dependencies\](.*?)(\n\[|\Z)", text, re.S)
    if not m:
        return {}
    body = m.group(1)
    deps = {}
    for line in body.splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        mm = re.match(r'^([A-Za-z0-9_-]+)\s*=\s*(.+)$', line)
        if not mm:
            continue
        name, rhs = mm.group(1), mm.group(2).strip()
        if rhs.startswith('"'):
            deps[name] = rhs
        else:
            deps[name] = rhs  # full { version = "...", ... }
    return deps


def flatten_manifest(crate_dir: Path, repo_dir: Path | None = None) -> None:
    p = crate_dir / "Cargo.toml"
    if not p.exists():
        return
    text = p.read_text(encoding="utf-8", errors="replace")
    ws_deps = {}
    ws_pkg = {}
    if repo_dir:
        ws_toml = repo_dir / "Cargo.toml"
        ws_deps = parse_workspace_deps(ws_toml)
        ws_pkg = parse_workspace_package(ws_toml)

    def repl_ws(match):
        name = match.group(1)
        extra = match.group(2) or ""
        if name in ws_pkg:
            return f"{name} = {ws_pkg[name]}"
        spec = ws_deps.get(name)
        if spec is None:
            # drop unknown workspace inheritance
            return f"# {name} workspace-inherited (dropped)"
        if spec.startswith("{"):
            return f"{name} = {spec}"
        return f"{name} = {spec}"

    text = re.sub(
        r'([A-Za-z0-9_-]+)\s*=\s*\{\s*workspace\s*=\s*true([^}]*)\}',
        repl_ws,
        text,
    )
    text = re.sub(r"(?m)^workspace\s*=\s*true\s*$", "", text)
    text = re.sub(r"(?m)^[A-Za-z0-9_-]+\.workspace\s*=\s*true\s*$", "", text)

    def drop_sections(src: str, prefixes: tuple[str, ...]) -> str:
        out = []
        skip = False
        for line in src.splitlines(True):
            if line.startswith("["):
                skip = any(line.startswith(p) for p in prefixes)
            if not skip:
                out.append(line)
        return "".join(out)

    text = drop_sections(
        text,
        (
            "[lints]",
            "[dev-dependencies]",
            "[workspace]",
            "[workspace.",
        ),
    )
    if re.search(r"(?m)^name\s*=", text) and not re.search(r"(?m)^version\s*=", text):
        text = text.replace("[package]", '[package]\nversion = "0.0.0"', 1)
    p.write_text(text, encoding="utf-8")


def copy_crate(src: Path, dest: Path, repo_dir: Path | None = None) -> None:
    if dest.exists():
        shutil.rmtree(dest)
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copytree(
        src,
        dest,
        ignore=shutil.ignore_patterns(
            ".git", "target", "vendor", "tests", "benches", "examples", "fuzz"
        ),
        dirs_exist_ok=False,
    )
    if repo_dir is None:
        repo_dir = src.parent if (src.parent / "Cargo.toml").exists() else None
    flatten_manifest(dest, repo_dir)
    write_checksum(dest)


def github_search(crate: str) -> str | None:
    p = run(
        [
            "gh",
            "api",
            f"/search/repositories?q={crate}+language:Rust&per_page=5",
        ],
        timeout=30,
    )
    if p.returncode != 0:
        print("  gh search failed", p.stderr[-200:])
        return None
    try:
        data = json.loads(p.stdout)
    except Exception:
        return None
    items = data.get("items") or []
    for it in items:
        name = (it.get("name") or "").lower()
        if name == crate.lower() or name == crate.lower().replace("-", "_"):
            return it.get("clone_url") or it.get("html_url")
    if items:
        return items[0].get("clone_url")
    return None


def try_guess_url(crate: str) -> str | None:
    for org in ORG_GUESSES:
        url = f"https://github.com/{org}/{crate}"
        p = run(["git", "ls-remote", "--heads", url], timeout=20)
        if p.returncode == 0 and p.stdout.strip():
            return url
        # rust-foo style
        url2 = f"https://github.com/{org}/rust-{crate}"
        p = run(["git", "ls-remote", "--heads", url2], timeout=20)
        if p.returncode == 0 and p.stdout.strip():
            return url2
    return None


TAGS = {
    "tokio": "tokio-1.47.1",
    "tokio-macros": "tokio-1.47.1",
    "tokio-util": "tokio-util-0.7.15",
    "bytes": "v1.10.1",
    "mio": "v1.0.4",
    "socket2": "v0.5.10",
    "axum": "axum-v0.8.4",
    "axum-core": "axum-core-v0.5.2",
    "askama": "v0.13.1",
    "askama_derive": "v0.13.1",
    "askama_parser": "v0.13.1",
    "rusqlite": "v0.32.1",
    "libsqlite3-sys": "v0.32.1",
    "serde": "v1.0.219",
    "serde_derive": "v1.0.219",
    "serde_core": "v1.0.219",
    "serde_json": "v1.0.140",
    "uuid": "v1.16.0",
    "http": "v1.3.1",
    "http-body": "v1.0.1",
    "http-body-util": "v0.1.2",
    "hyper": "v1.6.0",
    "hyper-util": "v0.1.10",
    "pin-project-lite": "v0.2.16",
    "syn": "2.0.101",
    "quote": "1.0.40",
    "proc-macro2": "1.0.95",
    "libc": "0.2.172",
    "bitflags": "2.9.1",
    "log": "0.4.27",
    "cfg-if": "1.0.0",
    "itoa": "1.0.15",
    "ryu": "1.0.20",
    "memchr": "2.7.4",
    "percent-encoding": "v2.3.1",
    "form_urlencoded": "v1.2.1",
    "tower": "tower-0.5.2",
    "tower-layer": "tower-layer-0.3.3",
    "tower-service": "tower-service-0.3.3",
    "mime": "v0.3.17",
    "sync_wrapper": "v1.0.2",
    "matchit": "v0.8.4",
    "serde_urlencoded": "v0.7.1",
    "serde_path_to_error": "1.0.26",
    "multer": "v3.1.0",
    "encoding_rs": "v0.8.35",
    "spin": "0.9.8",
    "futures-util": "0.3.31",
    "futures-core": "0.3.31",
    "futures-channel": "0.3.31",
    "futures-task": "0.3.31",
    "futures-sink": "0.3.31",
    "pin-project": "v1.1.10",
    "pin-project-internal": "v1.1.10",
    "tracing": "tracing-0.1.41",
    "tracing-core": "tracing-core-0.1.33",
    "tracing-attributes": "tracing-attributes-0.1.28",
    "once_cell": "v1.21.3",
    "hashbrown": "v0.15.2",
    "indexmap": "2.9.0",
    "equivalent": "v1.0.2",
    "smallvec": "v1.15.0",
    "scopeguard": "v1.2.0",
    "lock_api": "v0.4.12",
    "parking_lot": "v0.12.3",
    "parking_lot_core": "v0.9.10",
    "cc": "1.2.22",
    "pkg-config": "0.3.32",
    "vcpkg": "0.2.15",
    "fallible-iterator": "0.3.0",
    "fallible-streaming-iterator": "0.1.9",
    "hashlink": "0.9.1",
    "getrandom": "v0.3.2",
    "zerocopy": "v0.8.24",
    "zerocopy-derive": "v0.8.24",
    "unicode-ident": "1.0.18",
    "thiserror": "2.0.12",
    "thiserror-impl": "2.0.12",
    "async-trait": "0.1.88",
    "httparse": "v1.10.1",
    "httpdate": "v1.0.3",
    "h2": "v0.4.10",
    "atomic-waker": "v1.1.2",
    "slab": "v0.4.9",
    "fnv": "1.0.7",
    "try-lock": "v0.2.5",
    "want": "v0.3.1",
    "rustversion": "1.0.20",
    "version_check": "0.9.5",
    "autocfg": "1.4.0",
}


def vendor_one(crate: str) -> bool:
    if (VENDOR / crate).exists() and (VENDOR / crate / "Cargo.toml").exists():
        print(f"  already vendored {crate}")
        return True
    url, sub = MAP.get(crate, ("", ""))
    if not url:
        url = try_guess_url(crate) or ""
    if not url:
        url = github_search(crate) or ""
    if not url:
        print(f"  NO REPO for {crate}")
        return False
    cache_name = url.rstrip("/").split("/")[-1].replace(".git", "")
    tag = TAGS.get(crate)
    if tag:
        cache_name = f"{cache_name}@{tag.replace('/', '_')}"
    repo_dir = SRC_CACHE / cache_name
    extra = ["--branch", tag] if tag else None
    print(f"  cloning {crate} from {url} tag={tag} (sub={sub!r})")
    if not git_clone(url, repo_dir, extra):
        # retry with v prefix, then without tag
        cloned = False
        if tag and not tag.startswith("v"):
            vtag = "v" + tag
            repo_dir = SRC_CACHE / f"{url.rstrip('/').split('/')[-1].replace('.git','')}@{vtag}"
            print(f"  retry tag {vtag}")
            cloned = git_clone(url, repo_dir, ["--branch", vtag])
        if not cloned and tag:
            repo_dir = SRC_CACHE / url.rstrip("/").split("/")[-1].replace(".git", "")
            print("  retry without tag")
            cloned = git_clone(url, repo_dir)
        if not cloned and not repo_dir.exists():
            return False
    pkg = None
    if sub:
        cand = repo_dir / sub
        if (cand / "Cargo.toml").exists():
            pkg = cand
    if pkg is None:
        pkg = find_package_dir(repo_dir, crate)
    if pkg is None:
        print(f"  could not find package {crate} in {repo_dir}")
        return False
    copy_crate(pkg, VENDOR / crate, repo_dir)
    print(f"  vendored {crate} from {pkg}")
    # sibling path deps (../foo)
    toml_text = (VENDOR / crate / "Cargo.toml").read_text(encoding="utf-8", errors="replace")
    for m in re.finditer(r'path\s*=\s*"\.\./([^"]+)"', toml_text):
        sib = m.group(1)
        src_sib = repo_dir / sib
        if src_sib.exists() and not (VENDOR / Path(sib).name).exists():
            print(f"  also vendoring sibling {sib}")
            copy_crate(src_sib, VENDOR / Path(sib).name, repo_dir)
    return True


MISSING_RE = re.compile(r"no matching package named `([^`]+)` found")
FAILED_GET_RE = re.compile(r"failed to get `([^`]+)` as a dependency")
PARSE_RE = re.compile(r"failed to parse manifest at `[^`]*vendor/([^/]+)/Cargo.toml`")
VERSION_RE = re.compile(
    r"failed to select a version for `([^`]+)`[\s\S]{0,400}?version required: ([^\n]+)"
)


def parse_missing(log: str) -> list[str]:
    names = []
    for rx in (PARSE_RE, MISSING_RE, FAILED_GET_RE):
        for m in rx.finditer(log):
            n = m.group(1)
            if n not in names:
                names.append(n)
    return names


def cargo_build() -> tuple[int, str]:
    env = os.environ.copy()
    env["PATH"] = "/home/user/rust-toolchain/bin:" + env.get("PATH", "")
    env["CARGO"] = CARGO
    p = subprocess.run(
        [CARGO, "test", "--no-run", "--workspace", "--offline"]
        if "--offline-only" in sys.argv
        else [CARGO, "build", "--workspace", "--tests"],
        cwd=ROOT,
        text=True,
        capture_output=True,
        env=env,
        timeout=300,
    )
    log = (p.stdout or "") + "\n" + (p.stderr or "")
    return p.returncode, log


def ensure_config():
    cfg = ROOT / ".cargo" / "config.toml"
    cfg.parent.mkdir(parents=True, exist_ok=True)
    cfg.write_text(
        """[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"

[net]
offline = false
""",
        encoding="utf-8",
    )


def main():
    VENDOR.mkdir(parents=True, exist_ok=True)
    SRC_CACHE.mkdir(parents=True, exist_ok=True)
    ensure_config()
    failed: dict[str, int] = {}
    for i in range(200):
        print(f"\n=== cargo build attempt {i+1} ===")
        code, log = cargo_build()
        Path("/tmp/cargo-last.log").write_text(log, encoding="utf-8")
        if code == 0:
            print("BUILD OK")
            return 0
        missing = parse_missing(log)
        if not missing:
            # version errors?
            vm = list(VERSION_RE.finditer(log))
            if vm:
                for m in vm:
                    print("version issue", m.group(1), m.group(2))
                    missing.append(m.group(1))
        if not missing:
            print("Unparsed cargo failure:\n", log[-4000:])
            return 1
        print("missing:", missing)
        progressed = False
        for crate in missing:
            if failed.get(crate, 0) >= 2:
                print(f"giving up on {crate}")
                continue
            ok = vendor_one(crate)
            if ok:
                progressed = True
            else:
                failed[crate] = failed.get(crate, 0) + 1
        if not progressed:
            print("no progress, last log:\n", log[-3000:])
            return 1
    print("too many iterations")
    return 1


if __name__ == "__main__":
    sys.exit(main())
