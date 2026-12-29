# ADR-0008: Cross-Platform Secure Credential Storage

- **Status:** Accepted (Updated 2026-12-29)
- **Date:** 2026-12-24

## Context

Forge access tokens (GitHub PAT/OAuth, GitLab PAT, Gitea PAT, Bitbucket Atlassian API Token, etc.) and private tokenized URLs (such as Atom/RSS feeds or push relay endpoints carrying query tokens like `?token=...`) grant sensitive access. Plaintext persistence in SQLite or JSON config files is unacceptable.

## Decision

Define a `CredentialStore` trait in `forgecue-platform` with:
- **Native OS implementation (`OsCredentialStore`)**:
  - **macOS:** Keychain Services via `keyring` (`apple-native`).
  - **Windows:** Windows Credential Manager via `keyring` (`windows-native`).
  - **Linux:** freedesktop.org Secret Service directly via `secret-service` 6 (`rt-tokio`, `crypto-rust` over `zbus` 6), preserving the `keyring` v3 attribute schema (`service`, `username`, `target=default`, `application=rust-keyring`) for seamless credential migration while avoiding `keyring`'s older Linux backend dependency chain.
- **Tokenized URL secret isolation:** Private source URLs carrying query secrets (`has_url_query_secret`) are stripped before SQLite persistence (`strip_url_secret_for_storage`), while the full tokenized URL is stored exclusively in `CredentialStore` (and legacy SQLite rows with query tokens are migrated automatically at startup). Zero URL or API secrets ever reside in SQLite.
- **Explicit non-persistent test/headless implementation (`InMemoryCredentialStore`)** and support for caller-provided custom `CredentialStore` via `EngineBuilder::credential_store(...)`. Custom `storage_dir` instances automatically derive isolated OS keyring namespaces via `derive_keyring_service_for_dir`.
- **Fail-closed policy:** If the OS credential vault is unavailable (e.g., headless server without Secret Service) or `os-keyring` is disabled, `OsCredentialStore` / `UnavailableCredentialStore` returns a structured `CredentialStoreUnavailable` error rather than silently degrading to plaintext disk storage.
- **Zero-secret exposure:** Tokens and tokenized URLs are wrapped in `secrecy::SecretString`, omitted from `Debug` output and tracing logs, redacted via `redact_hostname_for_display`, and never stored in `config.json` or SQLite.

## Consequences

- Headless CI/server users explicitly inject credentials via custom `CredentialStore`, environment-backed store, or `gh` CLI integration.
- Accounts stored in SQLite reference credentials and tokenized URLs strictly by opaque `AccountId` (zero secrets at rest in SQLite).
