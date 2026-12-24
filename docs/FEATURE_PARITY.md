# Gitify Feature Parity Matrix

This document tracks complete functional parity between upstream **Gitify** and **ForgeCue**.

## Upstream Audit Metadata

| Field | Value |
| --- | --- |
| Upstream Repository | `https://github.com/gitify-app/gitify` |
| Latest Stable Release Tag | `v8.4.0` |
| `main` Branch Commit SHA | `aa557ac1a11c21ff7a1bebf132156082030444bd` |
| Audit Date | `2026-12-24` |
| Upstream License | MIT License (`Copyright (c) 2015-2024 Emmanouil Konstantinidis`) |
| Stable vs `main` Delta | 2 commits after `v8.4.0`: `c9a94027` (`chore(deps): update release-please-action v5.0.4`) and `aa557ac1` (`fix(metrics): keep popovers above headers and restore tooltip styles (#3838)`). Zero business-logic or API differences between `v8.4.0` and `main`. |

## Status Legend

- **Not Started**: Not yet implemented.
- **In Progress**: Implementation underway.
- **Implemented**: Code written and compiles; pending full verification.
- **Verified**: Implemented and backed by passing automated tests (and runtime verification where applicable).
- **Intentionally Different**: Behavior deliberately improved or adapted for ForgeCue's architecture/security/native platform principles, with explicit rationale documented below.
- **Not Applicable**: Electron/Chromium-only or non-macOS-current-phase feature.

---

## 1. Forge Adapters & Deployments

| Feature | Upstream Source | Upstream Behavior & Edge Cases | Core Implementation | macOS GUI | Tests | Status | Intentional Differences / Rationale |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Adapter Registry & Trait Dispatch | `src/renderer/utils/forges/{types,registry}.ts` | Static registry for `github`, `gitea`, `bitbucket`, `gitlab`; no forge-specific branching outside adapters; exposes capabilities per account. | Planned: `crates/forgecue-adapters/src/registry.rs` | Planned | Pending | Not Started | Extensible runtime registry in Rust allowing third-party `ForgeAdapter` registration via SDK builder. |
| GitHub Cloud (`github.com`) | `src/renderer/utils/forges/github/{platform,utils,adapter}.ts` | REST `https://api.github.com`, GraphQL `https://api.github.com/graphql`, OAuth `https://github.com/`. Supports `markAsDone`, `unsubscribe`, full GraphQL enrichment, `X-Poll-Interval`, SSO detection. | Planned: `crates/forgecue-adapters/src/github/` | Planned | Pending | Not Started | Adds conditional requests (`If-Modified-Since`/`ETag`) for lower bandwidth & rate-limit savings. |
| GitHub Enterprise Cloud Data Residency (`*.ghe.com`) | `src/renderer/utils/forges/github/{platform,utils,capabilities}.ts` | Detected by `.endsWith('ghe.com')`; REST/GraphQL `https://api.<host>`, `stackedPullRequests=false`, other gated features enabled. | Planned: `crates/forgecue-adapters/src/github/` | Planned | Pending | Not Started | — |
| GitHub Enterprise Server (GHES) | `src/renderer/utils/forges/github/{platform,utils,capabilities,auth}.ts` | REST `https://<host>/api/v3`, GraphQL `https://<host>/api/graphql`, version from `x-github-enterprise-version` coerced via semver; gates `markAsDone` (>=3.13), `answeredDiscussion` (>=3.12), `subIssues` (>=3.17), `issueFields` (>=3.23), `issueStatuses=false`. | Planned: `crates/forgecue-adapters/src/github/` | Planned | Pending | Not Started | — |
| GitLab Cloud & Self-Managed | `src/renderer/utils/forges/gitlab/{adapter,client,transform}.ts` | REST `https://<host>/api/v4/todos` (`per_page=100`, `state=pending` + optional `done`, cap 10 pages); `/user`, `/version`, `/personal_access_tokens/self`; `PRIVATE-TOKEN` header; `POST /todos/{id}/mark_as_done`; 11 action->reason mappings; embeds `target` state/author/notes. | Planned: `crates/forgecue-adapters/src/gitlab/` | Planned | Pending | Not Started | Fixes upstream error classification gap (HTTP 401/403/429/5xx properly mapped instead of `UNKNOWN`), case-insensitive `gitlab.com` check, maps `target.short_id` to `commit_sha`, supports self-managed origins with ports/IPs. |
| Gitea / Forgejo / Codeberg | `src/renderer/utils/forges/gitea/{adapter,auth,client,transform}.ts` | Origin parser supporting `http(s)://`, ports, bare hosts, IPv4/IPv6; `/api/v1/user`, `/api/v1/notifications?limit=100&status-types=...`; `Authorization: token <tok>`; `PATCH /notifications/threads/{id}?to-status=read`; same-origin `followUrl`. | Planned: `crates/forgecue-adapters/src/gitea/` | Planned | Pending | Not Started | Uses `subject.html_url`/`latest_comment_html_url`/`state` directly when present (avoiding extra click-time GET), enforces bounded pagination safety cap, fixes HTTP error classification, detects Forgejo/Codeberg gracefully without breaking Gitea API v1 compatibility. |
| Bitbucket Cloud (Atlassian GraphQL) | `src/renderer/utils/forges/bitbucket/{adapter,client,transform}.ts`, `graphql/client.graphql` | Basic auth (`email:api_token`) to `https://api.atlassian.com/graphql`; `Me`, `MyNotifications` (`first: 200, flat: true`, filtered by `registrationProduct == 'bitbucket'`), `MarkAsRead`. | Planned: `crates/forgecue-adapters/src/bitbucket/` | Planned | Pending | Not Started | Adds SSRF origin/scheme validation on `followUrl` (missing upstream!), supports batch `MarkAsRead`, proper HTTP/GraphQL error classification, populates actor metadata from GraphQL response, and avoids leaking GitHub `notification_referrer_id` onto Bitbucket URLs. |

---

## 2. Authentication & Security

| Feature | Upstream Source | Upstream Behavior & Edge Cases | Core Implementation | macOS GUI | Tests | Status | Intentional Differences / Rationale |
| --- | --- | --- | --- | --- | --- | --- | --- |
| GitHub OAuth Device Flow | `src/renderer/utils/forges/github/flows.ts`, `hooks/useDeviceFlow.ts` | `createDeviceCode` + `exchangeDeviceCode` polling (`authorization_pending`, `slow_down` +5s backoff, `expired_token`, 30s request timeout, 60s setup timeout); presets `full` (`notifications,read:user,repo`) and `public` (`notifications,read:user,public_repo`). | Planned: `crates/forgecue-adapters/src/github/auth.rs` | Planned | Pending | Not Started | Does NOT embed Gitify's production OAuth Client ID; requires caller/build-configured `client_id` or Custom OAuth App. |
| GitHub Custom OAuth App | `src/renderer/routes/github/LoginWithCustomOAuthApp.tsx`, `github/auth.ts` | Hostname + 20-char Client ID validation; launches device flow against configured host. | Planned: `crates/forgecue-adapters/src/github/auth.rs` | Planned | Pending | Not Started | Supports both standard 20-char (`Iv1.`/`Ov23` etc.) and arbitrary non-empty validated client IDs cleanly. |
| Personal Access Token (All 4 Forges) | `src/renderer/components/login/LoginWithPersonalAccessTokenForm.tsx`, per-forge `adapter.ts` | Validates hostname + token (+ email for Bitbucket); verifies via identity endpoint; encrypts token before persistence. | Planned: `crates/forgecue-core`, `crates/forgecue-adapters` | Planned | Pending | Not Started | Eliminates upstream's redundant double `fetchAuthenticatedUser` call during login; validates & stores token in OS secure credential store instead of encrypted localStorage blob. |
| GitHub CLI (`gh`) Integration | `src/main/handlers/github-cli.ts`, `src/renderer/utils/forges/github/{cli,octokit}.ts` | `gh auth status --hostname <h> --json hosts` + `gh auth token`; distinguishes stored account vs env token (`GH_TOKEN` etc., fails closed); 10s timeout; Unix PATH augmentation; per-request resolution; user-ID mismatch guard; 1x 401 retry; no token persisted at rest. | Planned: `crates/forgecue-adapters/src/github/cli.rs` | Planned | Pending | Not Started | Native Rust `tokio::process::Command` execution with strict cancellation & timeout; no Electron IPC hop. |
| OAuth Scope Inspection & Validation | `src/renderer/utils/auth/scopes.ts`, `github/adapter.ts` | Parses `x-oauth-scopes`; checks Required (`notifications,read:user`), Recommended (`+repo`), Alternate (`+public_repo`); special CLI rule (`repo` implies notifications). | Planned: `crates/forgecue-models/src/account.rs`, `github/` | Planned | Pending | Not Started | Also surfaces GitLab token scopes fetched from `/personal_access_tokens/self`. |
| GitHub PAT SSO Enforcement Detection | `src/renderer/utils/forges/github/client.ts`, `notifications/status.ts` | Reads `x-github-sso` directive before `;` (`partial-results` on 2xx or `required` on 403) for PAT accounts; never persists/opens untrusted SSO URL; cleared on token replacement. | Planned: `crates/forgecue-adapters/src/github/` | Planned | Pending | Not Started | — |
| Secure Credential Storage | `src/main/handlers/storage.ts`, `stores/useAccountsStore.ts` | Electron `safeStorage` base64 ciphertext in `localStorage`; handles key rotation. | Planned: `crates/forgecue-platform/src/credentials.rs` | Planned | Pending | Not Started | Uses native OS credential vaults (macOS Keychain / Windows Credential Manager / Linux Secret Service) via `CredentialStore` trait; headless environments require explicit custom/memory store — never silently persists plaintext. |
| Redirect & Origin Auth Protection | `gitlab/client.ts`, `gitea/client.ts` | GitLab checks HTTPS+host; Gitea checks exact origin; Bitbucket lacked guard. | Planned: `crates/forgecue-adapters/src/http.rs` | N/A | Pending | Not Started | Enforced centrally in `HttpClient`: custom redirect policy strips `Authorization`/`PRIVATE-TOKEN` on cross-origin redirects; `follow_url` enforces strict origin & HTTPS validation for ALL forges including Bitbucket. |

---

## 3. Account Management

| Feature | Upstream Source | Upstream Behavior & Edge Cases | Core Implementation | macOS GUI | Tests | Status | Intentional Differences / Rationale |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Multi-Account Support & Isolation | `src/renderer/stores/useAccountsStore.ts`, `utils/auth/identity.ts` | Multiple accounts across any forge; deterministic account ID; replacing same account updates in-place; removing account clears cached notifications & filter references. | Planned: `crates/forgecue-core/src/engine.rs` | Planned | Pending | Not Started | Adds per-account `credential_generation` epoch so in-flight requests from removed or re-authenticated accounts can never write stale data. |
| Primary Account Selection | `src/renderer/routes/Accounts.tsx`, `useAccountsStore.ts` | Star action moves chosen account to index 0 (primary). | Planned: `crates/forgecue-core` | Planned | Pending | Not Started | — |
| Periodic Account Metadata Refresh | `src/renderer/hooks/useAccounts.ts` | Refreshes user profile, scopes, server version at startup, every 1 hour, and on system wake. | Planned: `crates/forgecue-core/src/scheduler.rs` | Planned | Pending | Not Started | — |
| Re-Authentication Flow | `src/renderer/routes/Accounts.tsx` | Triggered on `BAD_CREDENTIALS`; preserves host/method/clientId/cliIdentity; clears old token caches and SSO flags. | Planned: `crates/forgecue-core` | Planned | Pending | Not Started | Works for ALL forges (not just GitHub) because HTTP 401 is classified uniformly. |

---

## 4. Notification Synchronization & Caching

| Feature | Upstream Source | Upstream Behavior & Edge Cases | Core Implementation | macOS GUI | Tests | Status | Intentional Differences / Rationale |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Multi-Account Parallel Sync | `src/renderer/utils/notifications/notifications.ts` | Fetches all accounts concurrently; partial failures isolated per account without failing other accounts. | Planned: `crates/forgecue-core/src/sync.rs` | Planned | Pending | Not Started | Bounded concurrency semaphore (`max_concurrent_requests`) + cancellation tokens. |
| Pagination (`fetchAllNotifications`) | Per-forge `client.ts` | Page 1 only when false; paginated when true; mid-pagination network failure yields `NotificationPageError` (non-transport failure to avoid violating `X-Poll-Interval`). | Planned: `crates/forgecue-adapters` | Planned | Pending | Not Started | Adds configurable safety page cap across all forges (prevents Gitea unbounded loop) and real cursor pagination for Bitbucket. |
| Conditional Requests (`ETag` / `If-Modified-Since`) | Not implemented upstream (`Cache-Control: no-cache`) | Upstream always fetches full pages without conditional validators. | Planned: `crates/forgecue-adapters`, `crates/forgecue-core/src/storage.rs` | N/A | Pending | Not Started | Intentionally added per spec §8/§16: stores `ETag`/`Last-Modified` per account & query params; HTTP 304 preserves cached notifications with zero rate-limit penalty on GitHub! Bypassed on forced manual refresh when needed. |
| Server `X-Poll-Interval` & `Retry-After` Respect | `src/renderer/utils/notifications/pollInterval.ts` | Computes `max(userInterval, ...serverPollIntervals)`. Upstream ignored `Retry-After`. | Planned: `crates/forgecue-core/src/scheduler.rs`, `forgecue-adapters` | Planned | Pending | Not Started | Honors both `X-Poll-Interval` and HTTP `Retry-After` / `X-RateLimit-Reset` headers per account with exponential jittered backoff. |
| GitHub GraphQL Merged Enrichment & Batch Splitting | `src/renderer/utils/forges/github/{enrich,graphql/*}.ts` | Batches up to 50 Issues/PRs/Discussions into single GraphQL query via `MergeQueryBuilder`; splits down to 25 on resource limit error; falls back to individual query; strips `@gated` fields by capability; sets `GraphQL-Features` header. | Planned: `crates/forgecue-adapters/src/github/graphql.rs` | Planned | Pending | Not Started | — |
| All 12 GitHub Subject Handlers + Default | `src/renderer/utils/forges/github/handlers/*.ts` | Issue, PullRequest, Discussion (GraphQL), Commit, Release (REST), AgentSessionThread (local Copilot), CheckSuite & WorkflowRun (regex parse), RepositoryAdvisory, RepositoryDependabotAlertsThread, RepositoryInvitation, RepositoryVulnerabilityAlert, Default. | Planned: `crates/forgecue-adapters/src/github/handlers.rs` | Planned | Pending | Not Started | — |
| Enrichment Cache & Focus Invalidation | `src/renderer/utils/notifications/notifications.ts`, `useNotificationEffects.ts` | Keyed by `(account, notification_id, updated_at)`; never caches failed enrichments; prunes stale entries; throttled invalidation on window focus. | Planned: `crates/forgecue-core/src/storage.rs` | Planned | Pending | Not Started | Persisted in SQLite so cold restarts don't re-fetch unchanged GraphQL details! |
| Review-Request Carry-Forward | `src/renderer/utils/notifications/notifications.ts` | Preserves `reviewRequested` classification across polls while `reason == review_requested` even if request closes or poll errors. | Planned: `crates/forgecue-core/src/sync.rs` | N/A | Pending | Not Started | — |
| Sleep / Wake / Offline / 30s Recovery Fast-Poll | `src/renderer/hooks/notifications/{useNotificationsQuery,useNotificationEffects}.ts`, `usePowerStateStore.ts` | Pauses scheduler on sleep/lock; resumes + immediate refetch on wake (30s dedup); 5s fast-poll within 30s recovery window when all accounts suffer transport failure; suppresses stale error flash during recovery. | Planned: `crates/forgecue-core/src/scheduler.rs` | Planned | Pending | Not Started | Driven cleanly by Core lifecycle events (`notify_system_sleep`, `notify_system_wake`, `notify_network_change`) — works identically across CLI, macOS, and future frontends. |
| SQLite Local Persistence & Migrations | Upstream uses in-memory TanStack cache + localStorage | Upstream loses notification cache on restart. | Planned: `crates/forgecue-core/src/storage.rs` | N/A | Pending | Not Started | Versioned SQLite WAL schema with transactional writes, forward migrations, and corruption backup/recovery. |

---

## 5. Notification Actions & URL Resolution

| Feature | Upstream Source | Upstream Behavior & Edge Cases | Core Implementation | macOS GUI | Tests | Status | Intentional Differences / Rationale |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Mark as Read (Single & Batch / Repo / Account / All) | `src/renderer/hooks/notifications/useNotificationMutations.ts`, per-forge `client.ts` | GitHub `PATCH /notifications/threads/{id}`, GitLab `POST /todos/{id}/mark_as_done`, Gitea `PATCH /notifications/threads/{id}?to-status=read`, Bitbucket `MarkAsRead` GraphQL; per-item `allSettled` partial settlement; rollback & failure tracking. | Planned: `crates/forgecue-core/src/actions.rs` | Planned | Pending | Not Started | Core supports single, repository, account, and all-inbox bulk operations; Bitbucket uses native GraphQL batching; per-thread mutation epoch prevents stale sync resurrection. |
| Mark as Done (with Capability Fallback) | `useNotificationMutations.ts`, `github/capabilities.ts` | GitHub `DELETE /notifications/threads/{id}` on Cloud/DR/GHES>=3.13; falls back to Mark as Read when unsupported. | Planned: `crates/forgecue-core/src/actions.rs` | Planned | Pending | Not Started | — |
| Unsubscribe Thread | `useNotificationMutations.ts`, `github/client.ts` | GitHub `PUT /notifications/threads/{id}/subscription` `{ignored: true}`, followed by Mark as Done (if `markAsDoneOnUnsubscribe`) else Mark as Read. | Planned: `crates/forgecue-core/src/actions.rs` | Planned | Pending | Not Started | — |
| `delayNotificationState` & `fetchReadNotifications` Semantics | `src/renderer/utils/notifications/remove.ts` | When either flag is true, actioned notifications stay in state with `unread = false` instead of being removed until next sync. | Planned: `crates/forgecue-core/src/actions.rs` | Planned | Pending | Not Started | — |
| URL Resolution, Referrer ID & Shareable Link Copy | `src/renderer/utils/notifications/url.ts` | Priority: `htmlUrl` -> `latestCommentUrl` -> `url` -> `defaultUrl`; copy intent falls through 404/410 from deleted comment to `url`; GitHub open adds `notification_referrer_id`, copy strips it. | Planned: `crates/forgecue-core/src/url.rs` | Planned | Pending | Not Started | Fixes upstream bug: only attaches GitHub's `notification_referrer_id` to GitHub accounts (not GitLab/Gitea/Bitbucket). |

---

## 6. Filtering, Searching, Grouping & Sorting

| Feature | Upstream Source | Upstream Behavior & Edge Cases | Core Implementation | macOS GUI | Tests | Status | Intentional Differences / Rationale |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Account Filter | `src/renderer/components/filters/AccountFilter.tsx`, `routes/Notifications.tsx` | Device-local list of `AccountUUID`s; auto-pruned on account removal. | Planned: `crates/forgecue-models/src/filter.rs` | Planned | Pending | Not Started | Supported cleanly in Core query API while allowing frontends to query both global tray count and view-filtered list. |
| Search Token Qualifiers (Include & Exclude) | `src/renderer/utils/notifications/filters/search.ts` | 5 qualifiers: `org:`, `repo:`, `title:` (base; `title:` substring on first token), `author:`, `commenter:` (detailed; exact CI). Per-qualifier OR for includes, NOR for excludes, AND across qualifiers. | Planned: `crates/forgecue-models/src/filter.rs` | Planned | Pending | Not Started | Also supports free-text quick search query in SDK/CLI/GUI on top of exact Gitify token qualifier semantics! |
| Subject Type Filter | `src/renderer/utils/notifications/filters/subjectType.ts` | All 14 `SubjectType` values + `other`; base filter. | Planned: `crates/forgecue-models/src/filter.rs` | Planned | Pending | Not Started | — |
| Reason Filter | `src/renderer/utils/notifications/filters/reason.ts` | All 16 `Reason` values + `other`; base filter. | Planned: `crates/forgecue-models/src/filter.rs` | Planned | Pending | Not Started | — |
| User Type / Bot Filter | `src/renderer/utils/notifications/filters/userType.ts` | `User` (incl. `EnterpriseUserAccount`), `Bot`, `Organization`, `other`; matches `subject.author.type`; detailed filter. | Planned: `crates/forgecue-models/src/filter.rs` | Planned | Pending | Not Started | — |
| State Filter | `src/renderer/utils/notifications/filters/state.ts` | `open`, `closed`, `merged`, `draft`, `other`; detailed filter. | Planned: `crates/forgecue-models/src/filter.rs` | Planned | Pending | Not Started | — |
| Issue Status Filter | `src/renderer/utils/notifications/filters/issueStatus.ts` | `backlog`, `todo`, `in_progress`, `in_review`, `done`, `not_planned`, `duplicate`, `other` in workflow order; detailed filter. | Planned: `crates/forgecue-models/src/filter.rs` | Planned | Pending | Not Started | — |
| Review Request Type Filter | `src/renderer/utils/notifications/filters/reviewRequestType.ts` | `direct`, `team`, `other`; `classify()` prioritizes `direct` over `team` for mutually exclusive counts; detailed filter. | Planned: `crates/forgecue-models/src/filter.rs` | Planned | Pending | Not Started | — |
| Grouping (`REPOSITORY` / `DATE`) & Order Stabilization | `src/renderer/utils/notifications/{group,listItems,notifications}.ts` | Groups by `repository.fullName` preserving first-seen order or flat chronological order; stable ordering across mutations and rollbacks. | Planned: `crates/forgecue-models/src/query.rs` | Planned | Pending | Not Started | Adds deterministic tie-breaking sort (`updated_at` DESC, `id` ASC) plus explicit sort modes (`UpdatedDesc`, `UpdatedAsc`, `Repository`) in SDK/CLI/GUI. |

---

## 7. Configuration & Persistence

| Feature | Upstream Source | Upstream Behavior & Edge Cases | Core Implementation | macOS GUI | Tests | Status | Intentional Differences / Rationale |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Versioned Portable JSON Config + Schema | `src/shared/configSchema.ts`, `src/main/configuration/*` | Strict JSON Schema, 1 MiB limit, atomic writes (`0600`), read-only & newer-schema protection, unknown key stripping on write / preservation on read, `--config-path`, `--config-schema`, `--config-check`. | Planned: `crates/forgecue-models/src/config.rs`, `crates/forgecue-core/src/config_service.rs` | Planned | Pending | Not Started | Versioned schema (`schema_version`) separating cross-platform settings, platform settings, UI preferences; exposes `config path/schema/check/import-gitify` in CLI. |
| Gitify Non-Sensitive Config Import | New for ForgeCue (Spec §21) | Imports `settings` & `filters` from existing `~/.config/gitify/config.json` safely without touching credentials. | Planned: `crates/forgecue-models/src/config.rs` | Planned | Pending | Not Started | Explicitly ignores any credential fields if mistakenly present. |
| 3-Level Reset (Settings / File / Full) | `SettingsReset.tsx`, `ConfigurationSettings.tsx`, `main/lifecycle/reset.ts` | Reset Settings keeps language & filters; Reset File clears portable config; Full Reset signs out + clears caches/writable config. | Planned: `crates/forgecue-core` | Planned | Pending | Not Started | — |

---

## 8. Native macOS GUI, System Integrations & Localization

| Feature | Upstream Source | Upstream Behavior & Edge Cases | Core Implementation | macOS GUI | Tests | Status | Intentional Differences / Rationale |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Menu Bar App (Status Item, Unread Count, States) | `src/main/{handlers/tray,icons,menu}.ts` | Offline / Error / Unread / Idle states; unread count in menu bar; click outside to dismiss (configurable `keepWindowOnBlur`); no Dock icon by default; multi-display & fullscreen Spaces support. | Core emits status & counts | Planned: `apps/macos/` | Pending | Not Started | Truly native AppKit `NSStatusItem` + `NSPanel`/`NSPopover` + SwiftUI (zero Electron/Chromium). |
| Liquid Glass & Appearance | `src/renderer/hooks/useAppearance.ts`, `utils/ui/theme.ts` | Classic vs Glass vibrancy, light/dark/system, high contrast, reduced transparency, status icon colors. | Core stores preferences | Planned: `apps/macos/` | Pending | Not Started | Uses native macOS 26+ Liquid Glass (`glassEffect`, `GlassEffectContainer`) gated with `@available(macOS 26.0, *)`, gracefully falling back to native macOS 15 SwiftUI materials; respects Reduce Motion, Reduce Transparency, Increase Contrast, VoiceOver. |
| Native Inbox, Search, Filters, Grouping, Metrics Pills | `src/renderer/components/{notifications,filters,metrics}/*` | Account/repo collapsible headers, inline code titles, identifiers, 11 metric pills (issue type, parent, sub-issues, stacked PRs, linked issues, milestone, checks, reviews, comments, reactions, labels/fields), hover/context actions, copy link. | Core provides full models & queries | Planned: `apps/macos/` | Pending | Not Started | Native SwiftUI layout following macOS HIG rather than pixel-cloning Primer/Electron DOM. |
| Native macOS Notifications & Quick Actions | `src/main/notifications.ts`, `renderer/utils/system/native.ts` | Single detailed vs >1 summary alert, "Mark as read" action button, click-to-open, auto-remove when read, test notification, sound & volume. | Core computes new-notification diffs & events | Planned: `apps/macos/` | Pending | Not Started | Uses native `UserNotifications` (`UNUserNotificationCenter`) + `NSSound`/`AVAudioPlayer`. |
| Launch at Startup | `src/main/handlers/system.ts` | Login item toggle + System Settings deep link on approval required. | Platform abstraction | Planned: `apps/macos/` (`SMAppService`) | Pending | Not Started | Uses Apple `ServiceManagement` (`SMAppService.mainApp`). |
| Keyboard Shortcuts & Navigation | `GlobalShortcuts.tsx`, `main/handlers/system.ts` | Global toggle shortcut + single-key in-app shortcuts (`h`, `n`, `w`, `f`, `i`, `p`, `r`, `s`, `a`, `q`, `Cmd+C`, `Esc`) + full keyboard focus. | Core stores shortcut config | Planned: `apps/macos/` | Pending | Not Started | Native macOS keyboard navigation & Carbon/NSEvent global hotkey integration. |
| Localization (`en` & `zh-Hans`) | `src/shared/i18n/*`, `src/renderer/i18n/*` | English & Simplified Chinese with system locale matching (`zh-CN`/`zh-SG` -> `zh-Hans`, `zh-TW`/`zh-HK`/`zh-MO` -> fallback `en`). | Core returns structured error codes & parameters | Planned: `apps/macos/` (`Localizable.xcstrings`) | Pending | Not Started | Core is localization-agnostic; macOS frontend uses Xcode String Catalog (`Localizable.xcstrings`) for `en` and `zh-Hans`. |
| Auto-Update Integration | `src/main/updater.ts` | Automatic updates with release notes & restart prompt. | Core stores update policy config | Planned: `apps/macos/` | Pending | Not Started | Sparkle 2 architecture wired for signed release builds; unsigned local builds cleanly disable update checks without faking updates. |
| Electron / Linux-only Features (Electron Fuses, Ozone X11, GNOME/KDE scripts, Linux pixel-art badge) | `src/main/{ozone,badge,linux-autostart}.ts`, `electron-builder.js` | Electron-specific or Linux desktop GUI workarounds. | N/A | N/A | N/A | Not Applicable | Not applicable to native Rust + Swift macOS phase; future Linux GUI will use native GTK/Qt/StatusNotifier integrations. |
