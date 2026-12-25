# Adding a New Forge Adapter

ForgeCue's multi-forge architecture is strictly adapter-based: adding a new forge requires implementing `ForgeAdapter` and registering it — **not** scattering `match forge` branches across Core.

## Step-by-Step Guide

1. **Extend `ForgeKind` & `PlatformKind` (for built-in sources):**
   Add variants in `crates/forgecue-models/src/forge.rs`, classify `SourceCategory`, `ReadStateOwnership` (`Server` vs `LocalWatermark`), `CredentialRequirement` (`TokenRequired`, `BasicRequired`, `TokenWithOptionalUsername`, or `Optional`), and exact `ForgeCapabilities` in `compute_capabilities(...)`. Third-party SDK users can also override or wrap an adapter via `Engine::builder().with_adapter(Arc::new(MyAdapter))` (see `crates/forgecue/examples/custom_adapter.rs`).
2. **Implement `ForgeAdapter` (`crates/forgecue-adapters/src/traits.rs`):**
   - `validate_hostname` / `validate_token`: reject invalid inputs before touching the network. Use `normalize_instance_origin`, `normalize_service_base_url` (context paths), or `normalize_http_resource_url` (full feed/topic URLs).
   - `fetch_authenticated_user`: verify credentials (or public reachability for `ResolvedAuth::None`), extract identity, server version, and scopes.
   - `list_notifications`: fetch pages respecting `ListNotificationsOptions` (`fetch_all_pages`, `fetch_read`, `max_pages`, conditional `If-None-Match`/`If-Modified-Since`), tag page 2+ errors with `.with_page_error(true)`, and map payloads cleanly into `Notification` (use `Subject.key` for non-numeric identifiers like `ENG-142` or `API-42` and `forge_metadata` for provider-specific routing fields).
   - `enrich_notifications`: optional secondary enrichment pass; preserve input order and leave `subject.enriched = false` on individual failures so Core's SQLite cache retries them.
   - `mark_as_read` / `mark_as_done` (or context-aware `mark_notifications_read` / `mark_notifications_done` when remote mutation requires repository/organization metadata such as GitCode or Sentry): use per-item `ActionOutcome` settlement and classify HTTP errors via `classify_http_error(...)`. For `ReadStateOwnership::LocalWatermark` sources without remote write-backs, return `ActionOutcome::all_ok(notification_ids)` — `CoreEngine` manages SQLite `local_watermarks` automatically.
   - `resolve_notification_url`: ALWAYS call `ensure_same_origin(...)` before sending credentials to API-returned URLs.
   - `account_web_urls`: return `AccountWebUrls` with `Option<Url>` shortcuts (use `None` for inapplicable views like `pull_requests` on non-Git sources).
3. **Register the adapter:** Add it in `crates/forgecue-adapters/src/lib.rs` (`default_registry`). Native frontends and CLI discover it automatically via `Engine::capabilities().providers()` / `FfiEngine::list_providers()`.
4. **Add Contract Tests (`crates/forgecue-adapters/tests/`):**
   Use local `wiremock` servers (never live tokens in CI) to verify auth, pagination, conditional 304, actions, path-traversal guards, and SSRF guards. Put optional real-network checks in `crates/forgecue-adapters/tests/live_api_tests.rs` gated behind `#[ignore]`.
5. **Update `docs/AUTHENTICATION.md` and `docs/FEATURE_PARITY.md`.**
