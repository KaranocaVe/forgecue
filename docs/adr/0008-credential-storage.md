# ADR-0008: Cross-Platform Secure Credential Storage

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

Forge access tokens (GitHub PAT/OAuth, GitLab PAT, Gitea PAT, Bitbucket Atlassian API Token) grant broad repository and notification access. Plaintext persistence in SQLite or JSON config files is unacceptable.

## Decision

Define a `CredentialStore` trait in `forgecue-platform` with:
- **Native OS implementation (`OsCredentialStore`)** backed by `keyring` (`apple-native` macOS Keychain, `windows-native` Windows Credential Manager, Linux `async-secret-service` with pure-Rust crypto + Tokio).
- **Explicit non-persistent test/headless implementation (`InMemoryCredentialStore`)** and support for caller-provided custom `CredentialStore` via `EngineBuilder::credential_store(...)`.
- **Fail-closed policy:** If the OS credential vault is unavailable (e.g., headless server without Secret Service), `OsCredentialStore` returns a structured `CredentialStoreUnavailable` error rather than silently degrading to plaintext disk storage.
- **Zero-secret exposure:** Tokens are wrapped in `secrecy::SecretString`, omitted from `Debug` output and tracing logs, and never stored in `config.json` or SQLite.

## Consequences

- Headless CI/server users explicitly inject credentials via custom `CredentialStore`, environment-backed store, or `gh` CLI integration.
- Accounts stored in SQLite reference credentials strictly by opaque `AccountId`.
