# Adding a New Forge Adapter

ForgeCue's multi-forge architecture is strictly adapter-based: adding a new forge requires implementing `ForgeAdapter` and registering it — **not** scattering `match forge` branches across Core.

## Step-by-Step Guide

1. **Extend `ForgeKind` & `PlatformKind` (for built-in forges):**
   Add variants in `crates/forgecue-models/src/forge.rs` and define exact `ForgeCapabilities` in `compute_capabilities(...)`. Third-party SDK users can also override or wrap an adapter via `Engine::builder().with_adapter(Arc::new(MyAdapter))` (see `crates/forgecue/examples/custom_adapter.rs`).
2. **Implement `ForgeAdapter` (`crates/forgecue-adapters/src/traits.rs`):**
   - `validate_hostname` / `validate_token`: reject invalid inputs before touching the network.
   - `fetch_authenticated_user`: verify credentials, extract user identity, server version, and granted scopes.
   - `list_notifications`: fetch pages respecting `ListNotificationsOptions` (`fetch_all_pages`, `fetch_read`, `max_pages`, conditional `If-None-Match`/`If-Modified-Since`), tag page 2+ errors with `.with_page_error(true)`, and map payloads cleanly into `Notification` (use `forge_metadata` for forge-specific extra fields rather than discarding semantics).
   - `enrich_notifications`: optional secondary enrichment pass; preserve input order and leave `subject.enriched = false` on individual failures so Core's SQLite cache retries them.
   - `mark_as_read` / `mark_as_done` / `unsubscribe`: use per-item `ActionOutcome` settlement (or native batch API when available) and classify HTTP errors via `classify_http_error(...)`.
   - `resolve_notification_url`: ALWAYS call `ensure_same_origin(...)` before sending credentials to API-returned URLs.
   - `account_web_urls`: return profile, settings, issues, pull requests, notifications, and PAT settings URLs.
3. **Register the adapter:** Add it in `crates/forgecue-adapters/src/lib.rs` (`default_registry`).
4. **Add Contract Tests (`crates/forgecue-adapters/tests/contract_tests.rs`):**
   Use local `wiremock` servers (never live tokens in CI) to verify:
   - Auth verification & 401/403/429/5xx error classification
   - Pagination, conditional 304 (if supported), and data mapping
   - Notification actions & capability fallbacks
   - SSRF same-origin rejection on `resolve_notification_url`
5. **Update `docs/FEATURE_PARITY.md` and `docs/AUTHENTICATION.md`.**
