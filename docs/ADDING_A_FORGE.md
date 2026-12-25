# Adding a New Forge or Notification Source Adapter

ForgeCue's multi-source architecture is strictly adapter-based: adding a new source — whether built into the workspace or registered externally by a third-party SDK consumer — requires implementing `ForgeAdapter` and registering it, **not** scattering `match forge` branches across Core.

Core routes provider discovery, capability discovery, enrollment credential requirements, default delivery policies, OAuth scope evaluation, secondary enrichment, and remote actions dynamically through the registered `ForgeAdapter`.

## Option A: External Custom Adapter (Third-Party SDK Users)

Third-party applications can add brand-new notification sources (e.g., Jira, PagerDuty, Buildkite, custom internal tools) using **only** the public `forgecue` crate — zero workspace modifications and zero extra dependencies required:

1. **Create a validated custom identifier:**
   `let jira = ForgeKind::custom("jira")?;` and `PlatformKind::custom("jira-cloud")?`.
   Custom slugs serialize as flat strings (`"jira"`) in SQLite, JSON config, and `AccountId`.
2. **Implement `ForgeAdapter` (using `#[forgecue::async_trait]`):**
   - `forge_kind(&self) -> ForgeKind`: return your `ForgeKind::Custom(...)`.
   - `descriptor(&self) -> ProviderDescriptor`: build via `ProviderDescriptor::custom(kind, "Jira", SourceCategory::IssueTracker)` with fluent builders (`.with_credential_requirement(...)`, `.with_read_state_ownership(...)`, `.with_done_semantics(...)`, `.with_remote_resolve(true)`, etc.).
   - `capabilities(&self, account: &Account) -> ForgeCapabilities`: build via `ForgeCapabilities::for_server()` or `ForgeCapabilities::for_local_watermark()` plus fluent flags (`.with_detailed_enrichment(true)`, `.with_remote_resolve(true)`, etc.).
   - `default_delivery_policy(&self) -> AccountDeliveryPolicy` & `evaluate_scopes(&self, account: &Account) -> OAuthScopeStatus`: optional overrides for provider-specific defaults (queried dynamically via `CapabilitiesApi::scope_status`).
   - Use `forgecue::adapter_kit` helpers (`normalize_instance_origin`, `normalize_service_base_url`, `normalize_http_resource_url`, `ensure_same_origin`, `classify_http_error`, `read_error_json_or_cancel`, `validate_path_segment`, `parse_next_link_header`) instead of reimplementing SSRF and HTTP safety primitives.
3. **Register via `EngineBuilder::with_adapter_factory`:**
   ```rust
   let engine = Engine::builder()
       .config(EngineConfig::ephemeral())
       .without_default_adapters() // optional: keep only your registered adapters
       .with_adapter_factory(|http| Arc::new(MyCustomAdapter::new(http.clone())))
       .build()?;
   ```
   Using `with_adapter_factory` automatically shares the engine's configured `ForgeHttpClient` (custom proxy, root CA certificates, timeouts, and retry policy).

See the complete runnable example in `crates/forgecue/examples/custom_adapter.rs`.

## Option B: Built-in Workspace Adapter

1. **Extend `ForgeKind` & `PlatformKind`:**
   Add variants in `crates/forgecue-models/src/forge.rs`, classify `SourceCategory`, `ReadStateOwnership`, `CredentialRequirement`, and `ForgeCapabilities` in `compute_capabilities(...)`.
2. **Implement `ForgeAdapter` (`crates/forgecue-adapters/src/`):**
   - Validate inputs in `validate_hostname` / `validate_token` before network I/O.
   - Implement `fetch_authenticated_user`, `list_notifications` (using `ListNotificationsOutcome::fetched(...)` or conditional `NotModified`, tagging page 2+ errors with `.with_page_error(true)`), optional `enrich_notifications`, `mark_as_read` / `mark_as_done` (or context-aware `mark_notifications_read` / `mark_notifications_done`), optional `resolve_notifications`, `unsubscribe`, `resolve_notification_url` (always calling `ensure_same_origin`), and `account_web_urls`.
   - Check `cancel.is_cancelled()` before each per-item HTTP mutation in bulk loops so cancelled operations stop immediately.
3. **Register the adapter:** Add it in `crates/forgecue-adapters/src/lib.rs` (`default_registry`) under the appropriate Cargo feature group (`git-forges`, `trackers`, `push-relays`, `feed`). Native frontends and CLI discover it automatically via `Engine::capabilities().providers()`.
4. **Add Contract Tests (`crates/forgecue-adapters/tests/`):**
   Use local `wiremock` servers (never live tokens in CI) to verify auth, pagination, conditional 304, actions, cancellation, path-traversal guards, and SSRF guards. Put optional real-network checks in `crates/forgecue-adapters/tests/live_api_tests.rs` gated behind `#[ignore]`.
5. **Update `docs/AUTHENTICATION.md` and `docs/FEATURE_PARITY.md`.**
