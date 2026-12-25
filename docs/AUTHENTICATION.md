# Authentication Architecture

ForgeCue supports 15 built-in notification sources covering Git forges, code review systems, issue trackers, developer communities, observability alerts, push relays, and standard feeds, while hardening credential persistence, scope inspection, and token transport.

## Supported Providers, Read-State Ownership & Auth Transport

| Provider (`ForgeKind`) | Category | Read State | Credential Policy | Transport |
| --- | --- | --- | --- | --- |
| **GitHub** (`github`) | Git Forge | `server` | OAuth Device Flow, Custom OAuth App, PAT, GitHub CLI (`gh`) | `Authorization: token <token>` |
| **GitLab** (`gitlab`) | Git Forge | `server` | Token required (`api` / fine-grained Todo+User) | `PRIVATE-TOKEN: <token>` |
| **Gitea / Forgejo** (`gitea`) | Git Forge | `server` | Token required (40-char lowercase hex) | `Authorization: token <token>` |
| **Bitbucket Cloud** (`bitbucket`) | Git Forge | `server` | Basic required (Atlassian Email + API Token) | `Authorization: Basic <base64>` |
| **Bitbucket Data Center** (`bitbucket_dc`) | Git Forge | `local_watermark` | Token + optional username | `Authorization: Bearer <pat>` or `Basic` |
| **Gitee** (`gitee`) | Git Forge | `server` | Token required (Cloud & Enterprise OpenAPI v5) | `Authorization: Bearer <token>` |
| **GitCode** (`gitcode`) | Git Forge | `server` *(system notices local-only)* | Token required (OpenAPI v5) | `Authorization: Bearer <token>` |
| **Hugging Face Hub** (`huggingface`) | Git Forge | `server` | User Access Token (`hf_...`) required | `Authorization: Bearer <token>` |
| **Gerrit** (`gerrit`) | Code Review | `server` (Attention Set) | Token + optional username (Basic HTTP Password/Token or 3.13+ OAuth Bearer) | `Authorization: Basic` or `Bearer` |
| **Linear** (`linear`) | Issue Tracker | `server` | Personal API Key (raw) or OAuth `Bearer` token | `Authorization: <key>` (no `Bearer` for API keys) |
| **Discourse** (`discourse`) | Community | `server` | Token + optional username (`User-Api-Key` or Admin `Api-Key`+`Api-Username`) | `User-Api-Key` or `Api-Key` + `Api-Username` |
| **Sentry** (`sentry`) | Observability | `local_watermark` *(remote Resolve on Done)* | User Auth Token (`sntryu_...`) required | `Authorization: Bearer <token>` |
| **Gotify** (`gotify`) | Push Relay | `server` (`DELETE /message/{id}`) | Client Token required | `X-Gotify-Key: <client_token>` |
| **ntfy** (`ntfy`) | Push Relay | `local_watermark` | Optional (public topic, Bearer, or Basic) | None, `Authorization: Bearer <tk>`, or `Basic` |
| **Atom / RSS Feed** (`feed`) | Feed | `local_watermark` | Optional (public feed, Bearer, or Basic) | None, `Authorization: Bearer <tk>`, or `Basic` |

## Public (Unauthenticated) Sources (`AuthMethod::None`)

- Sources with `CredentialRequirement::Optional` (`ntfy` public topics and public Atom/RSS/JSON Feeds) enroll with `AuthMethod::None` and `ResolvedAuth::None`.
- Zero entries are written to the OS Keychain / Secret Service (`Account::credential_key() == None`).

## OAuth Device Flow Policy

- ForgeCue **never** embeds Gitify's production OAuth Client ID.
- Official release builds or self-hosted deployments configure their own OAuth App Client ID, or users enroll using **Custom OAuth App** (public client ID only — no client secret needed for Device Flow).
- Polling respects `interval` (>= 5s), handles `authorization_pending`, increments backoff on `slow_down` (+5s), stops cleanly on `expired_token` or `access_denied`, and supports cooperative `CancellationToken`.

## GitHub CLI (`gh`) Integration

- Executes `gh auth status --hostname <host> --json hosts` for discovery and `gh auth token` per request with a 10-second timeout and Unix `PATH` augmentation (`/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin`).
- Distinguishes stored CLI accounts from environment tokens (`GH_TOKEN`, `GITHUB_TOKEN`, `GH_ENTERPRISE_TOKEN`, `GITHUB_ENTERPRISE_TOKEN`), failing closed if an `Environment` identity is pinned and those env vars disappear.
- Enforces a user-ID mismatch check so silently switching active `gh` accounts returns `ErrorKind::BadCredentials` rather than mixing cross-account notifications.
- Never stores resolved `gh` tokens on disk.

## OAuth Scopes, Hugging Face Probe & GitHub SSO

- **GitHub PAT/OAuth:** Required (`notifications`, `read:user`), Recommended (`+ repo`), Alternate (`+ public_repo`).
- **GitHub CLI:** `repo` satisfies notification read access without explicit `notifications`; missing scope fails enrollment with actionable guidance (`gh auth refresh -s notifications`).
- **GitHub PAT SSO:** Extracts **only** the directive before `;` from `x-github-sso` (`partial-results` on 2xx or `required` on 403). Untrusted organization URLs inside the header are never persisted or opened.
- **Hugging Face Hub:** If `GET /api/whoami-v2` reports an OAuth CLI token (`auth.type == "oauth"`), enrollment performs a read-only probe against `GET /api/notifications?p=0` and fails fast with `ErrorKind::MissingScopes` if `/api/notifications` rejects it, instructing the user to create a `hf_...` User Access Token.
- **Sentry Multi-Region Guard:** Regional URLs (`links.regionUrl`) returned by `sentry.io/api/0/organizations/` are validated before forwarding credentials (strictly restricted to same-origin or HTTPS `*.sentry.io`).
