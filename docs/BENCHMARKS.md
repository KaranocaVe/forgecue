# ForgeCue Performance & Benchmark Report

All figures in this report come from actual measurements executed on the test machine below. Freshly measured `0.6.4` Core microbenchmarks (Section 1) are reported separately from the historical `0.1.0` macOS release artifact, runtime footprint, and Gitify head-to-head baseline (Sections 3–5) so every number is truthfully attributed to the exact version and run that produced it.

## Test Environment (`v0.6.4` Core Benchmarks)

| Property | Value |
| --- | --- |
| Machine | Apple Silicon (`arm64`, Apple M5, 32 GiB unified memory) |
| Operating System | macOS 27.3 (`26C62`) |
| Rust Toolchain | `rustc 1.99.1 (58cf8f9c3 2026-10-13)` (`edition = 2024`) |
| ForgeCue Version | `0.6.4` (commit `e752631`) |
| Release Profile (`Cargo.toml`) | `opt-level = 3` (release default), `lto = "thin"`, `strip = "symbols"`, parallel codegen units (default `16`; ThinLTO optimizes across all CGUs at link time without single-threaded LLVM bottlenecks) |

---

## 1. Core Microbenchmarks (`v0.6.4`, Criterion `0.8.2`)

Executed via:

```bash
cargo bench -p forgecue-benchmarks --bench core_bench -- --warm-up-time 1 --measurement-time 2
```

Workload generator (`benchmarks/benches/core_bench.rs`) exercises all **15 built-in `ForgeKind::ALL` sources** across 25 repositories, mixed subject types/states/urgencies, bots, direct review requests, include/exclude search tokens (`org:`, `author:`), facet filters, free-text query matching, realistic external HTML URLs with tracking parameters (`utm_*`, `ref=`, uppercase hosts, fragments) and ~25% cross-source canonical URL duplicates, copy-on-write `StateStore` sync reconciliation, and both in-memory and real on-disk SQLite WAL persistence. Figures below are Criterion point estimates (`100` samples per benchmark).

### Query Pipeline Latencies (`query_pipeline`)

| Operation | 25 items | 250 items | 1,000 items | 5,000 items | Throughput @ 5,000 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `filter_and_search` (tokens + facets + text) | 2.14 µs | 20.02 µs | 82.33 µs | 441.80 µs | 11.32 Melem/s |
| `filter_alerts_category` (`InboxCategory::Alerts`) | 3.53 µs | 40.31 µs | 169.60 µs | 1.30 ms | 3.84 Melem/s |
| `group_by_repo` (first-seen order) | 7.58 µs | 86.55 µs | 340.26 µs | 1.83 ms | 2.73 Melem/s |
| `group_by_source_category` | 6.70 µs | 75.70 µs | 309.49 µs | 1.90 ms | 2.63 Melem/s |
| `group_by_urgency` | 6.93 µs | 71.25 µs | 299.89 µs | 1.58 ms | 3.16 Melem/s |
| `sort_updated_desc` *(see caveat below)* | 117.09 ns | 458.48 ns | 2.29 µs | 10.90 µs | 458.92 Melem/s |
| `sort_urgency_desc` (`UrgencyThenUpdated`) | 3.24 µs | 86.01 µs | 459.06 µs | 3.09 ms | 1.62 Melem/s |
| `sort_repository_alpha` (`RepositoryAlpha`) | 3.44 µs | 111.44 µs | 602.07 µs | 3.67 ms | 1.36 Melem/s |
| `facet_counts` (all facet buckets) | 4.03 µs | 34.38 µs | 138.92 µs | 708.34 µs | 7.06 Melem/s |
| `deduplicate_20pct_dups` (composite key, +20% dups) | 5.19 µs | 54.72 µs | 200.69 µs | 965.43 µs | 5.18 Melem/s |
| `deduplicate_canonical_url` (URL norm + strip + richness) | 7.49 µs | 81.83 µs | 309.17 µs | 1.50 ms | 3.34 Melem/s |
| `stabilize_order_repo` (`GroupBy::Repository`) | 1.32 µs | 106.10 µs | 531.95 µs | 3.15 ms | 1.59 Melem/s |

Even at **5,000 concurrent notifications** across all 15 sources, a combined filter + facet + repository grouping pass (`filter_and_search` + `facet_counts` + `group_by_repo`) completes in **~2.98 ms** — well below a single 8.3 ms frame budget at 120 Hz ProMotion.

### State Reconciliation (`state_reconciliation`, Copy-on-Write `StateStore`)

`StateStore` stores per-account notification vectors behind `Arc<Vec<Notification>>` (copy-on-write via `Arc::make_mut` on mutations so read snapshots and query paths clone cheap `Arc` handles rather than deep-copying vectors):

| Operation | 100 items | 1,000 items | Throughput @ 1,000 |
| --- | ---: | ---: | ---: |
| `commit_account_sync` (reconcile + order stabilization + event emit) | 80.57 µs | 1.00 ms | 998.41 Kelem/s |

### SQLite Persistence Latencies (`sqlite_persistence`, In-Memory & On-Disk WAL)

| Operation | 50 notifications | 500 notifications | Throughput @ 500 |
| --- | ---: | ---: | ---: |
| `memory_replace` (in-memory SQLite transactional delete + upsert) | 93.76 µs | 1.05 ms | 475.13 Kelem/s |
| `memory_load` (in-memory SQLite deserialized domain models) | 86.03 µs | 864.55 µs | 578.34 Kelem/s |
| `wal_disk_replace` (real on-disk SQLite WAL, `synchronous = NORMAL`) | 148.47 µs | 1.55 ms | 322.20 Kelem/s |
| `wal_disk_load` (real on-disk SQLite WAL deserialized domain models) | 86.56 µs | 863.17 µs | 579.26 Kelem/s |

### Core Benchmark Methodology Notes & Limitations

- **Pre-ordered `sort_updated_desc`:** `generate_workload` emits items with monotonically decreasing `updated_at` timestamps (`base_time - i * 17s`), and Criterion's `iter_batched` excludes the `Vec::clone()` setup from the timed closure. Rust's adaptive driftsort detects the already-sorted run in O(n) (~10.9 µs for 5,000 items), which represents the common steady-state case when forge APIs return newest-first lists. For worst-case unsorted reordering cost on the same structs, see `sort_urgency_desc` (3.09 ms) and `sort_repository_alpha` (3.67 ms).
- **Real canonical URL deduplication:** `deduplicate_canonical_url` runs on populated `subject.html_url` values with mixed-case hosts, trailing slashes, tracking query parameters (`utm_source`, `utm_medium`, `utm_campaign`, `ref`), URL fragments, and ~25% cross-source duplicates (1.50 ms at 5,000 items).
- **Single-machine snapshot:** All numbers above reflect Apple M5 local SSD performance under `lto = "thin"` and parallel CGUs; run `just benchmark` to measure on your target hardware.

---

## 2. Network & Energy Architecture

- **Single authoritative scheduler** inside `CoreEngine` (no duplicate timers across SwiftUI/WinUI/GTK/Qt views or background workers).
- **Conditional HTTP requests (`ETag` / `If-Modified-Since`)**: unmodified GitHub notification feeds return `304 Not Modified` without consuming primary rate-limit quota or re-running GraphQL enrichment.
- **Persistent SQLite enrichment cache**: keyed by `(account_id, notification_id, updated_at)`, eliminating redundant GraphQL enrichment queries across restarts.
- **Copy-on-write state snapshots (`Arc<Vec<Notification>>`)**: concurrent UI queries and snapshot reads share immutable notification buffers without cloning the underlying `Vec<Notification>`.
- **Bounded concurrency & power-aware scheduling**: semaphore-bounded adapter concurrency, immediate timer pause on OS sleep, and a 30-second wake-recovery window.

---

## 3. Historical Baseline (`v0.1.0`): macOS Release Artifact Size Optimization

*Historical baseline measured on `v0.1.0` (`aarch64-apple-darwin`, Apple M5, macOS 27.3, Swift 6.4.4 / Xcode 27.3) comparing unoptimized release builds against LTO + symbol stripping (`strip = "symbols"` + `strip -x` on the macOS binary; `v0.1.0` also used `codegen-units = 1`, which has since been replaced by parallel CGUs with `lto = "thin"` in `Cargo.toml` for faster builds with equivalent ThinLTO link-time optimization). Updated `v0.6.4` multi-platform binary sizes (including Sparkle 2, 12-language localization catalogs, and 15 adapters) have not yet been re-tabulated here.*

| Artifact (`v0.1.0`) | Before Optimization | After LTO + Strip | Delta |
| --- | ---: | ---: | ---: |
| `forgecue` CLI binary (`arm64`) | 19.0 MB | 13.0 MB | -31.6% |
| `ForgeCue.app` bundle (`arm64`, incl. 1.3 MB `.icns`) | 24.37 MB (24,368 KB) | 16.01 MB (16,008 KB) | -34.3% |
| `ForgeCue-0.1.0-macos.dmg` (`arm64`, UDZO compressed) | 9.6 MB | 8.0 MB | -16.7% |
| `ForgeCue.app` Universal (`arm64 + x86_64`, LTO + stripped) | — | **31.73 MB** (32,488 KB) | Verified Mach-O fat binary |

---

## 4. Historical Baseline (`v0.1.0`): macOS Runtime Footprint & CLI Startup

*Historical baseline measured on `v0.1.0` (`arm64` Release, Apple M5, macOS 27.3).*

### Native macOS Menu Bar App (`ForgeCue.app`, `v0.1.0` `arm64` Release)

Measured by launching `./dist/ForgeCue.app/Contents/MacOS/ForgeCue` directly and sampling at `t = 3s` and `t = 6s` with `ps` and macOS `footprint`:

| Metric | Measured Value | Tool |
| --- | ---: | --- |
| Physical Memory Footprint (idle) | **22 MB** | `footprint -p <pid>` |
| Resident Set Size (RSS, incl. AppKit/SwiftUI mapped frameworks) | **63.3 MB** (`64,864 KB`) | `ps -o rss` |
| Idle CPU (`t = 3s`, `t = 6s`) | **0.0%** | `ps -o %cpu` |
| Process Count | **1** (in-process Rust Core, zero helper/renderer/GPU processes) | `ps` |

### Standalone CLI (`forgecue status --json`, `v0.1.0` `arm64` Release)

Measured over 10 consecutive runs against an isolated temporary `--data-dir` / `--config-path` with `--memory-credentials`:

| Metric | Measured Value |
| --- | ---: |
| Cold first invocation (macOS AMFI verification + SQLite schema creation) | **515.35 ms** |
| Warm median (runs 2–10: engine startup + SQLite WAL open + JSON output + clean shutdown) | **7.84 ms** |
| Fastest run | **6.32 ms** |

---

## 5. Historical Baseline (`v0.1.0`): Head-to-Head vs. Gitify `v8.4.0`

Measured on the **same machine** (Apple M5, 32 GiB RAM, macOS 27.3) against the official installed **`/Applications/Gitify.app` (`v8.4.0`, `arm64`, Electron)** running live alongside **`ForgeCue.app` (`0.1.0`, native Swift + Rust)**:

| Metric | Gitify `v8.4.0` (Electron, `arm64`) | ForgeCue `0.1.0` (Native, `arm64`) | Measured Delta |
| --- | ---: | ---: | ---: |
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

### Head-to-Head Methodology Notes & Caveats

- Gitify `v8.4.0` was measured passively in its running idle state (with its existing active session) so the user's session was not disrupted; ForgeCue `0.1.0` was measured idle 3–6 seconds after fresh launch.
- Cumulative idle wakeup counters (`top` `IDLEW`) reflect differing process uptimes and are therefore not directly compared as a ratio; long-duration `powermetrics --samplers tasks --show-process-energy` runs over matched 10-minute windows are the recommended way to compare sustained energy impact.
- Windows 11, Linux GNOME, and Linux KDE desktop memory/startup comparisons are pending live measurement on dedicated target hardware and are intentionally omitted rather than estimated.
