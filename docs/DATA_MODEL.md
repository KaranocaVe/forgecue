# Domain Data Model

All core domain types live in `crates/forgecue-models` (re-exported cleanly by `forgecue`) with zero I/O or GUI dependencies.

## Core Entities

- **`Account`**: Enrolled forge identity keyed by deterministic `AccountId` (`<forge>:<host>:<user_id>:<method>`). Stores `ForgeKind`, `PlatformKind`, `AuthMethod`, `hostname`, optional `version`, `client_id`, `username`, `cli_identity`, `AuthenticatedUser`, `scopes`, `credential_generation`, and `position` (`0` = primary). **Never holds secrets.**
- **`Notification`**: Unified thread item with forge-native `id`, `account_id`, `forge`, `unread`, `updated_at`, `NotificationReason` (all 16 Gitify reasons + `Other`), `Subject`, `Repository`, stable presentation `order`, and optional `forge_metadata: serde_json::Value` to preserve forge-specific semantics without lossy abstraction.
- **`Subject`**: Base fields (`title`, `subject_type` across all 14 Gitify subject types + `Other`, `api_url`, `latest_comment_api_url`) plus rich optional metadata populated by enrichment or forge list payloads (`html_url`, `number`, `tag_name`, `commit_sha`, `state`, `user`, `author`, `commenter`, `review_requested`, `reviewers`, `review_decision`, `checks`, `issue_type`, `issue_status`, `issue_fields`, `parent_issue`, `sub_issue_progress`, `is_stacked`/`stack_position`/`stack_depth`, `linked_issues`, `milestone`, `comment_count`, `labels`, `label_count`, `reactions_count`, `reaction_groups`, `enriched`).
- **`ForgeCapabilities`**: Uniform per-account capability flags (`mark_as_done`, `unsubscribe_thread`, `detailed_enrichment`, `participating_filter`, `oauth_scopes`, `device_flow_auth`, `cli_auth`, `batch_mark_as_read`) plus `GitHubGraphQlCapabilities` semver-gated for Cloud, Data Residency (`*.ghe.com`), and GHES (`>= 3.12`, `>= 3.13`, `>= 3.17`, `>= 3.23`).
- **`ForgeCueConfig`**: Versioned portable JSON configuration (`schema_version = 1`) separating `CrossPlatformSettings`, `UiPreferences`, `PlatformSettings`, and `PortableFilters` (all 8 Gitify filter arrays + validated `SearchToken` qualifiers `org:`, `repo:`, `title:`, `author:`, `commenter:`).
