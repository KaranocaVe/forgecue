# ForgeCue Performance & Benchmark Report

All figures in this report come from actual measurements executed on the test machine below. Unmeasured metrics and uninstalled baseline comparisons are explicitly identified as pending rather than estimated.

## Test Environment

| Property | Value |
| --- | --- |
| Machine | Apple Silicon (`arm64`, Apple M5, 32 GiB unified memory) |
| Operating System | macOS 27.3 |
| Rust Toolchain | `rustc 1.99.1` (`edition = 2024`) |
| Swift / Xcode | Swift 6.4.4 / Xcode 27.3 |
| ForgeCue Version | `0.1.0` |
| Release Profile | `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"` |

---

## 1. Core Microbenchmarks (Criterion)

Executed via:

```bash
cargo bench -p forgecue-benchmarks --bench core_bench -- --warm-up-time 1 --measurement-time 2 --sample-size 30
```

Workload generator for the baseline `0.1.0` table below simulated 4 accounts across the original 4 forges (`GitHub`, `GitLab`, `Gitea`, `Bitbucket`) spanning 25 repositories, mixed PR/Issue states, bots, review requests, include/exclude search tokens (`org:`, `author:`), facet filters, and free-text query matching.

*(Note: `benchmarks/benches/core_bench.rs` has since been expanded to cover all 15 built-in `ForgeKind::ALL` sources plus generalized 5-mode grouping, urgency sorting, URL deduplication, and `InboxCategory` filtering; run `just benchmark` to collect updated numbers on your hardware.)*

### Query Pipeline Latencies (Median)

| Operation | 25 items | 250 items | 1,000 items | 5,000 items | Scaling |
| --- | ---: | ---: | ---: | ---: | --- |
| `filter_and_search` (tokens + facets + text) | 3.60 µs | 30.63 µs | 124.92 µs | 633.88 µs | ~O(n), ~7.9M items/s |
| `group_by_repo` (first-seen order) | 7.01 µs | 79.60 µs | 301.93 µs | 1.47 ms | ~O(n) |
| `sort_updated_desc` (clone + stable tie-break) | 4.05 µs | 41.94 µs | 179.29 µs | 905.29 µs | ~O(n log n) |
| `facet_counts` (all 6 facet buckets) | 2.00 µs | 20.62 µs | 85.67 µs | 434.23 µs | ~O(n), ~11.5M items/s |
| `deduplicate` (composite key latest-wins) | 7.41 µs | 80.09 µs | 326.14 µs | 1.63 ms | ~O(n) |

Even at **5,000 concurrent notifications**, the entire filter + search + facet + group pipeline executes in under **2.6 ms** — well below a single 8.3 ms frame budget at 120 Hz ProMotion.

### SQLite WAL Persistence Latencies (Median, In-Memory SQLite)

| Operation | 50 notifications | 500 notifications |
| --- | ---: | ---: |
| `replace_notifications` (transactional delete + upsert) | 80.07 µs | 869.81 µs |
| `load_notifications` (deserialized domain models) | 66.85 µs | 643.56 µs |

---

## 2. Release Artifact Size Optimization

Adding thin LTO (`lto = "thin"`), single codegen unit (`codegen-units = 1`), and symbol stripping (`strip = "symbols"` + `strip -x` on the macOS binary) produced the following measured reductions on `aarch64-apple-darwin`:

| Artifact | Before Optimization | After LTO + Strip | Delta |
| --- | ---: | ---: | ---: |
| `forgecue` CLI binary (`arm64`) | 19.0 MB | 13.0 MB | -31.6% |
| `ForgeCue.app` bundle (`arm64`, incl. 1.3 MB `.icns`) | 24.37 MB (24,368 KB) | 16.01 MB (16,008 KB) | -34.3% |
| `ForgeCue-0.1.0-macos.dmg` (arm64, UDZO compressed) | 9.6 MB | 8.0 MB | -16.7% |
| `ForgeCue.app` Universal (`arm64 + x86_64`, LTO + stripped) | — | **31.73 MB** (32,488 KB) | Verified Mach-O fat binary |

---

## 3. Runtime Footprint & Startup Measurements

### Native macOS Menu Bar App (`ForgeCue.app`, `arm64` Release)

Measured by launching `./dist/ForgeCue.app/Contents/MacOS/ForgeCue` directly and sampling at `t = 3s` and `t = 6s` with `ps` and macOS `footprint`:

| Metric | Measured Value | Tool |
| --- | ---: | --- |
| Physical Memory Footprint (idle) | **22 MB** | `footprint -p <pid>` |
| Resident Set Size (RSS, incl. AppKit/SwiftUI mapped frameworks) | **63.3 MB** (`64,864 KB`) | `ps -o rss` |
| Idle CPU (`t = 3s`, `t = 6s`) | **0.0%** | `ps -o %cpu` |
| Process Count | **1** (in-process Rust Core, zero helper/renderer/GPU processes) | `ps` |

### Standalone CLI (`forgecue status --json`, `arm64` Release)

Measured over 10 consecutive runs against an isolated temporary `--data-dir` / `--config-path` with `--memory-credentials`:

| Metric | Measured Value |
| --- | ---: |
| Cold first invocation (macOS AMFI verification + SQLite schema creation) | **515.35 ms** |
| Warm median (runs 2–10: engine startup + SQLite WAL open + JSON output + clean shutdown) | **7.84 ms** |
| Fastest run | **6.32 ms** |

---

## 4. Network & Energy Architecture

- **Single authoritative scheduler** inside `CoreEngine` (no duplicate timers across SwiftUI views or background workers).
- **Conditional HTTP requests (`ETag` / `If-Modified-Since`)**: unmodified GitHub notification feeds return `304 Not Modified` without consuming primary rate-limit quota or re-running GraphQL enrichment.
- **Persistent SQLite enrichment cache**: keyed by `(account_id, notification_id, updated_at)`, eliminating redundant GraphQL enrichment queries across restarts.
- **Bounded concurrency & power-aware scheduling**: semaphore-bounded adapter concurrency, immediate timer pause on macOS sleep (`NSWorkspace.willSleepNotification`), and 30-second wake-recovery window.

---

## 5. Head-to-Head Comparison: ForgeCue 0.1.0 vs. Gitify v8.4.0

Measured on the **same machine** (Apple M5, 32 GiB RAM, macOS 27.3) against the official installed **`/Applications/Gitify.app` (`v8.4.0`, `arm64`, Electron)** running live alongside **`ForgeCue.app` (`0.1.0`, native Swift + Rust)**:

| Metric | Gitify `v8.4.0` (Electron, `arm64`) | ForgeCue `0.1.0` (Native, `arm64`) | Measured Delta |
| --- | ---: | ---: | --- |
| App Bundle Size on Disk (`du -sk`) | **266.2 MB** (`272,568 KB`) | **15.6 MB** (`16,008 KB`) | **17.0× smaller** (-94.1%) |
| Universal App Bundle (`arm64+x86_64`) | N/A (single `arm64` build) | **31.7 MB** (`32,488 KB`) | **8.4× smaller** than single-arch Gitify |
| Running Process Count | **5 processes** (Main, GPU, Network, Renderer, Audio) | **1 process** (in-process Rust Core) | **5× fewer processes** |
| Total Physical Memory (`footprint -p`) | **203.0 MB** (56 + 48 + 7.3 + 84 + 7.7 MB) | **22.0 MB** | **9.2× lower** (-89.2%) |
| Total Resident Set Size (`ps -o rss`) | **275.8 MB** (`282,448 KB`) | **63.5 MB** (`65,008 KB`) | **4.3× lower** (-77.0%) |
| Idle CPU (`top` / `ps`) | **0.0%** | **0.0%** | Equivalent |

### Raw Process Breakdown (`footprint -p` & `ps -o rss`)

- **Gitify `v8.4.0` (5 processes):**
  - Main (`Gitify`): `56 MB` footprint, `74,784 KB` RSS
  - Renderer (`Gitify Helper (Renderer)`): `84 MB` footprint, `121,712 KB` RSS
  - GPU (`Gitify Helper --type=gpu-process`): `48 MB` footprint, `43,360 KB` RSS
  - Network Service (`Gitify Helper --utility-sub-type=network`): `7,473 KB` footprint, `24,320 KB` RSS
  - Audio Service (`Gitify Helper --utility-sub-type=audio`): `7,841 KB` footprint, `18,272 KB` RSS
- **ForgeCue `0.1.0` (1 process):**
  - `ForgeCue`: `22 MB` footprint, `65,008 KB` RSS

### Methodology Notes & Caveats

- Gitify `v8.4.0` was measured passively in its running idle state (with its existing active session) so the user's session was not disrupted; ForgeCue `0.1.0` was measured idle 3–6 seconds after fresh launch.
- Cumulative idle wakeup counters (`top` `IDLEW`) reflect differing process uptimes and are therefore not directly compared as a ratio; long-duration `powermetrics --samplers tasks --show-process-energy` runs over matched 10-minute windows are the recommended way to compare sustained energy impact.
