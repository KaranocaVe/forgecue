# Authentication Architecture

ForgeCue supports every authentication mechanism verified in upstream Gitify v8.4.0 across all four forge ecosystems, while hardening credential persistence, scope inspection, and token transport.

## Supported Methods by Forge

| Forge | Deployment | Methods | Transport |
| --- | --- | --- | --- |
| **GitHub** | Cloud (`github.com`), Data Residency (`*.ghe.com`), GHES | OAuth Device Flow, Custom OAuth App, Classic PAT, GitHub CLI (`gh`) | `Authorization: token <token>` |
| **GitLab** | Cloud (`gitlab.com`), Self-Managed (`https://host[:port]`) | Personal Access Token (`api` or fine-grained Todo+User) | `PRIVATE-TOKEN: <token>` |
| **Gitea / Forgejo / Codeberg** | Any self-hosted or hosted origin (`http(s)://host[:port]`) | Personal Access Token (40-char lowercase hex) | `Authorization: token <token>` |
| **Bitbucket** | Cloud (`bitbucket.org` via `api.atlassian.com/graphql`) | Atlassian Email + Atlassian API Token | `Authorization: Basic <base64(email:token)>` |

## OAuth Device Flow Policy

- ForgeCue **never** embeds Gitify's production OAuth Client ID.
- Official release builds or self-hosted deployments configure their own OAuth App Client ID, or users enroll using **Custom OAuth App** (public client ID only — no client secret needed for Device Flow).
- Polling respects `interval` (>= 5s), handles `authorization_pending`, increments backoff on `slow_down` (+5s), stops cleanly on `expired_token` or `access_denied`, and supports cooperative `CancellationToken`.

## GitHub CLI (`gh`) Integration

- Executes `gh auth status --hostname <host> --json hosts` for discovery and `gh auth token` per request with a 10-second timeout and Unix `PATH` augmentation (`/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin`).
- Distinguishes stored CLI accounts from environment tokens (`GH_TOKEN`, `GITHUB_TOKEN`, `GH_ENTERPRISE_TOKEN`, `GITHUB_ENTERPRISE_TOKEN`), failing closed if an `Environment` identity is pinned and those env vars disappear.
- Enforces a user-ID mismatch check so silently switching active `gh` accounts returns `ErrorKind::BadCredentials` rather than mixing cross-account notifications.
- Never stores resolved `gh` tokens on disk.

## OAuth Scopes & GitHub SSO

- **GitHub PAT/OAuth:** Required (`notifications`, `read:user`), Recommended (`+ repo`), Alternate (`+ public_repo`).
- **GitHub CLI:** `repo` satisfies notification read access without explicit `notifications`; missing scope fails enrollment with actionable guidance (`gh auth refresh -s notifications`).
- **GitHub PAT SSO:** Extracts **only** the directive before `;` from `x-github-sso` (`partial-results` on 2xx or `required` on 403). Untrusted organization URLs inside the header are never persisted or opened. Re-authenticating clears stale SSO warnings automatically.
