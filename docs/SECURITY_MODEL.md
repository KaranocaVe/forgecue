# Security Threat Model

This document enumerates ForgeCue's primary security threats and the controls implemented in Core and native frontends.

## Threat Matrix

| Threat | Attack Vector | ForgeCue Mitigation |
| --- | --- | --- |
| **Credential Leakage** | Plaintext tokens in SQLite/JSON, debug logs, error strings, or crash dumps | Tokens are wrapped in `secrecy::SecretString`, stored exclusively in OS credential vaults (`OsCredentialStore` via macOS Keychain / Windows Credential Manager / Linux Secret Service). Fail-closed when OS keyring is unavailable (never silently writes plaintext). HTTP error handlers drop raw bodies and mark auth headers `sensitive`. |
| **Cross-Origin Token Forwarding / SSRF** | Malicious or misconfigured forge returns an HTTP 3xx redirect or `subject.url` pointing to an attacker host | `ForgeHttpClient` blocks cross-origin redirects (`scheme + host + port` mismatch). `ensure_same_origin()` enforces strict origin and HTTPS checks before sending credentials on `follow_url` for **all** forges (including Bitbucket, fixing an upstream gap). |
| **Untrusted Notification URLs** | Crafted API payload injects `file://`, `javascript:`, or `https://user:pass@evil` URLs | `sanitize_external_url()` in `forgecue-platform` rejects non-`http(s)` schemes, empty hosts, and embedded userinfo before invoking the OS browser. Untrusted `X-GitHub-SSO` authorization URLs are discarded. |
| **Untrusted Configuration Files** | Malformed or giant dotfile / symlink attack / downgrading newer config | `ConfigService` caps reads/writes at 1 MiB, detects dangling symlinks, opens newer `schemaVersion` files read-only, writes atomically via temp file + `0o600` Unix mode + rename, and strips sensitive keys during Gitify import. |
| **TLS Downgrade / MITM** | Self-signed or spoofed forge endpoints | Uses `reqwest` + `rustls` + `rustls-platform-verifier` respecting OS root trust stores. TLS certificate verification is never disabled by default. |
| **Cross-Account Data Leakage** | Stale async responses after account deletion or re-authentication; CLI account swap | `StateStore` enforces per-account `credential_generation` and per-thread `mutation_epoch`. GitHub CLI adapter verifies `/user` ID matches the enrolled account ID. SQLite uses `ON DELETE CASCADE` on `account_id`. |
| **Dependency Supply Chain** | Vulnerable or license-incompatible crates | Locked `Cargo.lock`, automated `cargo-deny` (`deny.toml`) license/source/wildcard enforcement, `cargo-audit`, and Dependabot grouping in CI. |
| **Update Integrity** | Tampered release downloads | Release pipeline publishes SHA-256 checksums and SBOMs; macOS official releases support Developer ID signing, Apple notarization, and Sparkle 2 EdDSA signature verification (unsigned local builds disable auto-update cleanly). |
