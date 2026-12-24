# ForgeCue Public Rust SDK (`forgecue`)

The `forgecue` crate is the single public entry point for Rust applications, CLI clients, and language binding layers. Internal workspace crates (`forgecue-core`, `forgecue-adapters`, `forgecue-platform`) are implementation modules and are not guaranteed to preserve semver compatibility independently.

## Entry Point

```rust
use forgecue::{Engine, EngineConfig, ForgeKind, SecretToken};

#[tokio::main]
async fn main() -> Result<(), forgecue::ForgeCueError> {
    let engine = Engine::builder()
        .config(EngineConfig::default())
        .build()?;

    engine.start().await?;

    let snapshot = engine.snapshot();
    println!("Accounts: {}, Unread: {}", snapshot.accounts.len(), snapshot.unread_count);

    engine.shutdown().await?;
    Ok(())
}
```

## API Surface

| Sub-API | Accessor | Responsibilities |
| --- | --- | --- |
| Lifecycle & State | `Engine` | `start()`, `shutdown()`, `request_shutdown()`, `is_running()`, `snapshot()`, OS sleep/wake/network/focus hooks |
| Accounts | `engine.accounts()` | `list()`, `get()`, `add_personal_access_token()`, `start_github_device_flow()`, `poll_github_device_flow()`, `discover_github_cli_accounts()`, `add_github_cli()`, `remove()`, `set_primary()`, `refresh_metadata()` |
| Notifications | `engine.notifications()` | `list()`, `query()`, `query_grouped()`, `facet_counts()`, `refresh()`, `refresh_account()`, `mark_as_read()`, `mark_as_done()`, `unsubscribe()`, `mark_repository()`, `mark_all()`, `resolve_url()`, `open()` |
| Configuration | `engine.config()` | `get()`, `path()`, `schema_json()`, `check_strict()`, `update(&ForgeCueConfig)`, `reload()`, `local_account_filters()`, `set_local_account_filters()`, `import_gitify()`, `reset_settings()`, `reset_file()`, `full_reset()` |
| Events | `engine.events()` | `subscribe_with_snapshot()`, `subscribe_progress()` |
| Capabilities | `engine.capabilities()` | `for_account()`, `web_urls()` |

## Contracts & Guarantees

- **Runtime:** Async methods require an active Tokio runtime. Multiple independent `Engine` instances can coexist in the same process.
- **Thread Safety:** `Engine` is `Clone + Send + Sync`. Locks are strictly short-lived and never held across `.await`.
- **Cancellation:** Network calls accept `Option<&CancellationToken>` and also cancel automatically on `Engine::shutdown()`.
- **Errors:** Structured `ForgeCueError` with `ErrorKind`, optional `http_status`, optional `retry_after`, `sso_required`, and sanitized message (zero tokens/auth headers).
- **Ephemeral Isolation:** `EngineConfig::ephemeral()` uses in-memory SQLite, `ConfigService::in_memory()`, and in-memory credentials with zero filesystem side effects.
- **Query Model:** `NotificationQuery` and `FilterSet` support all 8 portable Gitify filter dimensions plus `InboxCategory`, `extra_reasons`, `repository`, and free-text search.
- **Versioning:** Pre-1.0 SemVer (`0.x`). Custom `ForgeAdapter` registration via `EngineBuilder::with_adapter` is experimental during `0.x`.
