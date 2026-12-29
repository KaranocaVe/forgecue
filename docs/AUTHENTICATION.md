# Authentication Architecture

ForgeCue supports 15 built-in notification sources plus open custom adapters (`ForgeKind::custom`), while hardening credential persistence, scope inspection, URL/token redaction, and token transport.

## Supported Providers, Read-State Ownership & Auth Transport

| Provider (`ForgeKind`) | Category | Read State | Done / Resolve Semantics | Credential Policy | Transport |
| --- | --- | --- | --- | --- | --- |
| **GitHub** (`github`) | Git Forge | `server` | `archive_inbox` | OAuth Device Flow, Custom OAuth App, PAT, GitHub CLI (`gh`) | `Authorization: token <token>` |
| **GitLab** (`gitlab`) | Git Forge | `server` | `none` | Token required (`api` / fine-grained Todo+User) | `PRIVATE-TOKEN: <token>` |
| **Gitea / Forgejo** (`gitea`) | Git Forge | `server` | `none` | Token required (40-char lowercase hex) | `Authorization: token <token>` |
| **Bitbucket Cloud** (`bitbucket`) | Git Forge | `server` | `none` | Basic required (Atlassian Email + API Token) | `Authorization: Basic <base64>` |
| **Bitbucket Data Center** (`bitbucket_dc`) | Git Forge | `local_watermark` | `local_dismiss` | Token + optional username | `Authorization: Bearer <pat>` or `Basic` |
| **Gitee** (`gitee`) | Git Forge | `server` | `none` | Token required (Cloud & Enterprise OpenAPI v5) | `Authorization: Bearer <token>` |
| **GitCode** (`gitcode`) | Git Forge | `server` *(system notices local-only)* | `none` | Token required (OpenAPI v5) | `Authorization: Bearer <token>` |
| **Hugging Face Hub** (`huggingface`) | Git Forge | `server` | `archive_inbox` | User Access Token (`hf_...`) required | `Authorization: Bearer <token>` |
| **Gerrit** (`gerrit`) | Code Review | `server` (Attention Set) | `archive_inbox` | Token + optional username (Basic HTTP Password/Token or 3.13+ OAuth Bearer) | `Authorization: Basic` or `Bearer` |
| **Linear** (`linear`) | Issue Tracker | `server` | `archive_inbox` | Personal API Key (raw) or OAuth `Bearer` token | `Authorization: <key>` (no `Bearer` for API keys) |
| **Discourse** (`discourse`) | Community | `server` | `none` | Token + optional username (`User-Api-Key` or Admin `Api-Key`+`Api-Username`) | `User-Api-Key` or `Api-Key` + `Api-Username` |
| **Sentry** (`sentry`) | Observability | `local_watermark` | `local_dismiss` *(explicit `resolve_notifications` resolves issue)* | User Auth Token (`sntryu_...`) required | `Authorization: Bearer <token>` |
| **Gotify** (`gotify`) | Push Relay | `local_watermark` | `delete_remote` *(explicit `mark_as_done` calls `DELETE /message/{id}`)* | Client Token required | `X-Gotify-Key: <client_token>` |
| **ntfy** (`ntfy`) | Push Relay | `local_watermark` | `local_dismiss` | Optional (public topic, Bearer, or Basic) | None, `Authorization: Bearer <tk>`, or `Basic` |
| **Atom / RSS Feed** (`feed`) | Feed | `local_watermark` | `local_dismiss` | Optional (public feed, Bearer, or Basic) | None, `Authorization: Bearer <tk>`, or `Basic` |

## Credential Validation & Isolation Rules

- **Strict username policy:** Providers declaring `CredentialRequirement::TokenRequired` reject non-empty usernames at enrollment (`ErrorKind::Validation`) instead of storing a username that would break subsequent auth resolution.
- **Public (unauthenticated) sources (`AuthMethod::None`):** Sources with `CredentialRequirement::Optional` (`ntfy` public topics and public Atom/RSS/JSON Feeds) enroll with `AuthMethod::None` and `ResolvedAuth::None`. Zero entries are written to the OS Keychain / Secret Service (`Account::credential_key() == None`).
- **Multi-instance OS keyring isolation:** When an `Engine` configures a custom `storage_dir` (and no explicit `credential_store`), `EngineBuilder` derives an isolated OS keyring namespace via `OsCredentialStore::for_storage_dir` (or accepts an explicit `EngineConfig::with_credential_namespace(...)`) so parallel instances never collide on keychain entries.
- **Query-secret URL isolation & redaction:** Private feed/topic URLs carrying query parameters (e.g. `?token=...`) hash their query string when generating `AccountId`, strip query/fragment secrets before SQLite persistence (`strip_url_secret_for_storage`), and isolate the full tokenized URL exclusively inside `CredentialStore` (with automatic startup migration for any legacy stored rows) so zero URL secrets reside in SQLite. Display strings, `Debug` output, CLI output, and FFI/C-ABI records are additionally redacted via `redact_hostname_for_display`.

## OAuth Device Flow Policy

- ForgeCue **never** embeds Gitify's production OAuth Client ID.
- Official release builds or self-hosted deployments configure their own OAuth App Client ID, or users enroll using **Custom OAuth App** (public client ID only — no client secret needed for Device Flow).
- `DeviceFlowSession` stores `device_code` as a private `SecretToken`, redacts it from `Debug`, omits `Serialize`/`Deserialize`, and exposes an opaque `FfiDeviceFlowSession` handle across UniFFI so `device_code` never leaves Rust memory.
- Polling returns typed `DeviceFlowPollResult` (`Authorized(Box<Account>)` or `Pending { next_interval }`), respects `interval` (>= 5s), handles `authorization_pending`, increments backoff on `slow_down` (+5s), stops cleanly on `expired_token` or `access_denied`, and supports cooperative `CancellationToken`.

## GitHub CLI (`gh`) Integration

- Controlled by the `github-cli` Cargo feature. Executes `gh auth status --hostname <host> --json hosts` for discovery and `gh auth token` per request with a 10-second timeout and Unix `PATH` augmentation (`/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin`).
- Distinguishes stored CLI accounts from environment tokens (`GH_TOKEN`, `GITHUB_TOKEN`, `GH_ENTERPRISE_TOKEN`, `GITHUB_ENTERPRISE_TOKEN`), failing closed if an `Environment` identity is pinned and those env vars disappear.
- Enforces a user-ID mismatch check so silently switching active `gh` accounts returns `ErrorKind::BadCredentials` rather than mixing cross-account notifications.
- Never stores resolved `gh` tokens on disk.

## OAuth Scopes, Hugging Face Probe & GitHub SSO

- **GitHub PAT/OAuth:** Required (`notifications`, `read:user`), Recommended (`+ repo`), Alternate (`+ public_repo`).
- **GitHub CLI:** `repo` satisfies notification read access without explicit `notifications`; missing scope fails enrollment with actionable guidance (`gh auth refresh -s notifications`).
- **GitHub PAT SSO:** Extracts **only** the directive before `;` from `x-github-sso` (`partial-results` on 2xx or `required` on 403). Untrusted organization URLs inside the header are never persisted or opened.
- **Hugging Face Hub:** If `GET /api/whoami-v2` reports an OAuth CLI token (`auth.type == "oauth"`), enrollment performs a read-only probe against `GET /api/notifications?p=0` and fails fast with `ErrorKind::MissingScopes` if `/api/notifications` rejects it, instructing the user to create a `hf_...` User Access Token.
- **Sentry Multi-Region Guard:** Regional URLs (`links.regionUrl`) returned by `sentry.io/api/0/organizations/` are validated before forwarding credentials (strictly restricted to same-origin or HTTPS `*.sentry.io`).
