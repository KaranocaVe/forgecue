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

Workload generator simulates 4 accounts across all 4 forges (`GitHub`, `GitLab`, `Gitea`, `Bitbucket`) spanning 25 repositories, mixed PR/Issue states, bots, review requests, include/exclude search tokens (`org:`, `author:`), facet filters, and free-text query matching.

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

## 5. Comparison with Gitify (Methodology & Current Limitations)

Upstream **Gitify `v8.4.0`** was audited from source code for feature parity, but a packaged Electron `Gitify.app` release binary was **not** installed or executed on this test machine. Per ForgeCue's engineering policy against unverified claims:

- **No head-to-head Electron speedup multiples are claimed in this document or in the README.**
- To run a fair side-by-side comparison on macOS, install the official Gitify release alongside a signed `ForgeCue.app` with identical accounts, identical poll interval (60s), and `detailedNotifications = true`, then measure both over a 10-minute idle window and a 500-notification sync burst using:
  - `footprint -p` (summed across main + renderer + GPU + network helper PIDs for Electron vs single PID for ForgeCue)
  - `powermetrics --samplers tasks --show-process-energy` (idle wakeups/sec and energy impact)
  - `du -sh` on `.app` bundles and `.dmg` installers
  - Packet/request counts against a local mock forge server (verifying ForgeCue's `304 Not Modified` and SQLite cache hits)
