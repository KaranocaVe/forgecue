# ForgeCue Public Rust SDK (`forgecue`)

The `forgecue` crate is the single public entry point for Rust applications, CLI clients, and language binding layers. Internal workspace crates (`forgecue-core`, `forgecue-adapters`, `forgecue-models`, `forgecue-platform`, `forgecue-bridge`, `forgecue-ffi`, `forgecue-cabi`, `xtask`) are implementation modules and must not be depended upon directly.

Every third-party type appearing in public method signatures or traits (`Url`, `DateTime`, `Utc`, `JsonValue`, `SecretToken`, `ExposeSecret`, `CancellationToken`, `watch`, `async_trait`) is re-exported at the root of `forgecue`, so downstream crates need **zero** additional dependencies to embed the engine or author custom adapters.

## Entry Point

```rust
use forgecue::{Engine, EngineConfig, LifecycleState, NotificationQuery};

#[tokio::main]
async fn main() -> Result<(), forgecue::ForgeCueError> {
    let engine = Engine::builder()
        .config(EngineConfig::ephemeral())
        .build()?;

    assert_eq!(engine.lifecycle_state(), LifecycleState::Created);
    engine.start().await?;

    let snapshot = engine.snapshot();
    println!("Accounts: {}, Unread: {}", snapshot.accounts.len(), snapshot.unread_count);

    let items = engine.notifications().query(&NotificationQuery::new().unread_only());
    println!("Unread visible: {}", items.len());

    engine.shutdown().await?;
    Ok(())
}
```

## API Surface

| Sub-API | Accessor | Responsibilities |
| --- | --- | --- |
| Builder & Config | `EngineBuilder`, `EngineConfig`, `HttpClientConfig` | Fluent storage/memory/namespace/scheduler/HTTP-TLS-proxy config, `paths()`, `without_default_adapters()`, `with_adapter()`, `with_adapter_factory(\|http\| ...)`, fail-closed `with_github_api_base_override()`, custom `Clock` / `CredentialStore` / `UrlOpener` / `NetworkMonitor` |
| Lifecycle & State | `Engine` | `start()`, `shutdown()`, `request_shutdown()`, `is_running()`, `lifecycle_state()`, `credential_backend_name()`, `snapshot()`, OS sleep/wake/network/focus hooks |
| Accounts | `engine.accounts()` | `list()`, `get()`, `add_personal_access_token()`, `add_public()`, `start_github_device_flow()`, `poll_github_device_flow() -> DeviceFlowPollResult`, `discover_github_cli_accounts()`, `add_github_cli()`, `remove()`, `set_primary()`, `set_delivery_policy()`, `refresh_metadata()` |
| Notifications | `engine.notifications()` | `get()`, `list()`, `query()`, `query_grouped()`, `query_groups()`, `container_summaries()`, `facet_counts()`, `refresh()`, `refresh_account()`, `mark_as_read()`, `mark_as_done()`, `resolve()`, `unsubscribe()`, `mark_repository()`, `mark_all()`, `resolve_url()`, `open()` |
| Configuration | `engine.config()` | `get()`, `path()`, `schema_json()` *(feature `schema`)*, `check_strict() -> ConfigCheck`, `update()`, `patch_json()` *(RFC 7396)*, `modify(\|cfg\| ...)`, `reload()`, `local_account_filters()`, `set_local_account_filters()`, `import_gitify()`, `reset_settings()`, `reset_file()`, `full_reset()` |
| Events | `engine.events()` | `subscribe_with_snapshot() -> (EngineStateSnapshot, EventSubscription)`, `subscribe_progress() -> ProgressSubscription` |
| Capabilities | `engine.capabilities()` | `providers()`, `provider(&ForgeKind)`, `for_account()`, `scope_status()`, `web_urls()` |
| Custom Adapters | `forgecue::adapter_kit` | Open third-party `ForgeKind::custom("slug")` / `PlatformKind::custom("slug")` support with HTTP client, re-exported HTTP types (`Method`, `Response`, `StatusCode`, `header`, `HeaderMap`, `HeaderName`, `HeaderValue`), SSRF same-origin guards, URL normalizers, and HTTP error classifiers |

## Cargo Feature Flags

Default features: `["schema", "os-keyring", "browser-open", "all-adapters", "github-cli"]`.

| Feature | Purpose |
| --- | --- |
| `schema` | Enables `ForgeCueConfig::json_schema()` and `ConfigApi::schema_json()`. |
| `os-keyring` | Enables `OsCredentialStore` (macOS Keychain, Windows Credential Manager, Linux Secret Service). Disabled builds fail closed via `UnavailableCredentialStore` unless a custom `CredentialStore` or `in_memory_credentials` is provided. |
| `browser-open` | Enables `SystemUrlOpener`. Disabled builds (and `EngineConfig::ephemeral()`) default to `NoopUrlOpener`. |
| `all-adapters` | Enables all 15 built-in source adapters (or select subsets: `git-forges`, `trackers`, `push-relays`, `feed`). |
| `github-cli` | Enables local `gh` CLI subprocess discovery and token resolution. |

For minimal headless custom-adapter deployments, depend on `forgecue` with `default-features = false`.

## Contracts & Guarantees

- **Runtime:** Async methods require an active Tokio runtime. Multiple independent `Engine` instances can coexist safely in one process (custom `storage_dir` instances automatically isolate OS keyring namespaces via `OsCredentialStore::for_storage_dir`, or set `credential_namespace(...)`).
- **Single-use Lifecycle:** `Created -> Running -> ShutDown`. `start()` is idempotent while running and returns `ErrorKind::NotRunning` after shutdown; build a fresh `Engine` to restart. `shutdown()` is idempotent.
- **Thread Safety:** `Engine` is `Clone + Send + Sync`. Locks are strictly short-lived and never held across `.await`.
- **Cancellation:** Network calls and bulk mutations accept `Option<&CancellationToken>` and also cancel automatically on `Engine::shutdown()`. Cancelled items never pollute `action_failures` and never launch external browsers.
- **Errors:** Structured `ForgeCueError` (`#[non_exhaustive]`, `PartialEq + Eq`) with accessors (`kind()`, `message()`, `http_status()`, `retry_after()`, `sso_required()`, `is_retryable()`, `is_cancelled()`, `is_auth_error()`) and sanitized messages (zero tokens/auth headers).
- **Ephemeral Isolation:** `EngineConfig::ephemeral()` uses in-memory SQLite, in-memory config, in-memory credentials, `NoopUrlOpener`, and disabled background schedulers with zero filesystem or OS keyring side effects.
- **Query Model:** `NotificationQuery::default()` sets `apply_account_filter = true` (matching Serde) and provides fluent builders across all 8 portable Gitify filter dimensions plus `InboxCategory`, `forges`, `source_categories`, `urgencies`, `extra_reasons`, `repository`, canonical URL deduplication, and free-text search.
- **Versioning & Stability:** Pre-1.0 SemVer (`0.x`). All public enums and read-only output structs are `#[non_exhaustive]`. Core SDK APIs are stable within `0.x` minor lines; custom `ForgeAdapter` / `adapter_kit` / `with_adapter_factory` are marked experimental during `0.x`.
