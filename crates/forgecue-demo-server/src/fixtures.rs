//! Profile-aware fixture catalog, in-memory mutation state, and protocol routers.
//!
//! Serves all 6 ForgeCue protocol families across [`DemoProfile::Unified`],
//! [`DemoProfile::Gnome`], [`DemoProfile::Kde`], and [`DemoProfile::Windows`]:
//! 1. GitHub REST + GraphQL (`FetchMergedNotifications`) + OAuth Device Flow
//! 2. GitLab API v4
//! 3. Bitbucket Data Center REST API v1.0 & servlet endpoints (`/bbdc/...` and unprefixed)
//! 4. Sentry API v0
//! 5. Gotify push relay (`/gotify/...` and unprefixed root paths)
//! 6. Atom 1.0 & RSS 2.0 feeds

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::Mutex;

use chrono::{DateTime, Duration, Utc};
use serde_json::{Map, Value, json};

use crate::DemoProfile;
use crate::http::{HttpRequest, HttpResponse, percent_decode};

/// Thread-safe server state combining immutable server metadata with mutable QA state.
pub(crate) struct DemoState {
    profile: DemoProfile,
    base_url: String,
    port: u16,
    mutable: Mutex<MutableFixtures>,
}

#[derive(Debug, Clone)]
struct MutableFixtures {
    version: u64,
    gh_mutated_read: HashSet<String>,
    gh_done: HashSet<String>,
    gh_ignored: HashSet<String>,
    gitlab_done: HashSet<u64>,
    sentry_status: HashMap<String, String>,
    sentry_deleted: HashSet<String>,
    gotify_deleted: HashSet<u64>,
    gotify_extra: Vec<GotifyMessageSpec>,
    gotify_next_id: u64,
    bbdc_approved: HashMap<u64, bool>,
}

impl MutableFixtures {
    fn new() -> Self {
        Self {
            version: 1,
            gh_mutated_read: HashSet::new(),
            gh_done: HashSet::new(),
            gh_ignored: HashSet::new(),
            gitlab_done: HashSet::new(),
            sentry_status: HashMap::new(),
            sentry_deleted: HashSet::new(),
            gotify_deleted: HashSet::new(),
            gotify_extra: Vec::new(),
            gotify_next_id: 9000,
            bbdc_approved: HashMap::new(),
        }
    }

    fn reset(&mut self) {
        let next_version = self.version.saturating_add(1);
        *self = Self::new();
        self.version = next_version;
    }

    fn bump(&mut self) {
        self.version = self.version.saturating_add(1);
    }
}

#[derive(Debug, Clone)]
struct GhUserSpec {
    id: u64,
    login: &'static str,
    name: &'static str,
}

#[derive(Debug, Clone)]
struct GhThreadSpec {
    id: &'static str,
    unread: bool,
    minutes_ago: i64,
    reason: &'static str,
    title: &'static str,
    subject_type: &'static str,
    owner: &'static str,
    repo: &'static str,
    subject_path: &'static str,
    latest_comment_path: Option<&'static str>,
}

#[derive(Debug, Clone)]
struct GitLabTodoSpec {
    id: u64,
    action_name: &'static str,
    target_type: &'static str,
    target_url: &'static str,
    body: &'static str,
    minutes_ago: i64,
    author_username: &'static str,
    author_name: &'static str,
    project_path: &'static str,
    project_namespace: &'static str,
    target_iid: u64,
    target_title: &'static str,
    notes_count: u32,
}

#[derive(Debug, Clone)]
struct SentryIssueSpec {
    id: &'static str,
    short_id: &'static str,
    title: &'static str,
    culprit: &'static str,
    level: &'static str,
    count: &'static str,
    user_count: u64,
    last_seen_mins_ago: i64,
    first_seen_mins_ago: i64,
    project_slug: &'static str,
}

#[derive(Debug, Clone)]
struct GotifyMessageSpec {
    id: u64,
    appid: u64,
    title: String,
    message: String,
    priority: i64,
    minutes_ago: i64,
    click_url: Option<String>,
}

#[derive(Debug, Clone)]
struct FeedEntrySpec {
    id: &'static str,
    title: &'static str,
    link: &'static str,
    summary: &'static str,
    minutes_ago: i64,
    categories: &'static [&'static str],
}

impl DemoState {
    pub(crate) fn new(profile: DemoProfile, base_url: String, port: u16) -> Self {
        Self {
            profile,
            base_url,
            port,
            mutable: Mutex::new(MutableFixtures::new()),
        }
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, MutableFixtures> {
        self.mutable
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Dispatch an HTTP/1.1 request to the matching forge or utility handler.
    pub(crate) fn route(&self, req: &HttpRequest) -> HttpResponse {
        let now = Utc::now();
        let method = req.method.as_str();
        let path = req.path.as_str();

        // ---- Demo health & control ----
        if method == "GET" && matches!(path, "/healthz" | "/_demo/health") {
            return HttpResponse::json_ok(&json!({
                "status": "ok",
                "profile": self.profile.as_str(),
                "port": self.port,
                "base_url": self.base_url,
            }));
        }
        if method == "POST" && path == "/_demo/reset" {
            self.lock_state().reset();
            return HttpResponse::json_ok(&json!({ "status": "reset" }));
        }

        // ---- 1. GitHub REST + GraphQL + OAuth Device Flow ----
        if let Some(resp) = self.route_github(req, now) {
            return resp;
        }

        // ---- 2. GitLab API v4 ----
        if let Some(resp) = self.route_gitlab(req, now) {
            return resp;
        }

        // ---- 3. Bitbucket Data Center (/bbdc/... and unprefixed) ----
        if let Some(resp) = self.route_bitbucket_dc(req, now) {
            return resp;
        }

        // ---- 4. Sentry API v0 ----
        if let Some(resp) = self.route_sentry(req, now) {
            return resp;
        }

        // ---- 5. Gotify (/gotify/... and unprefixed root) ----
        if let Some(resp) = self.route_gotify(req, now) {
            return resp;
        }

        // ---- 6. Atom 1.0 & RSS 2.0 Feeds ----
        if let Some(resp) = self.route_feeds(req, now) {
            return resp;
        }

        HttpResponse::not_found(path)
    }
}

// ============================================================================
// 1. GitHub REST + GraphQL + OAuth Device Flow
// ============================================================================

impl DemoState {
    fn github_user(&self) -> GhUserSpec {
        match self.profile {
            DemoProfile::Gnome => GhUserSpec {
                id: 1001,
                login: "alice-dev",
                name: "Alice Chen",
            },
            DemoProfile::Kde | DemoProfile::Unified => GhUserSpec {
                id: 1001,
                login: "elena",
                name: "Elena Vance",
            },
            DemoProfile::Windows => GhUserSpec {
                id: 777,
                login: "alice",
                name: "Alice Vance",
            },
        }
    }

    fn github_threads(&self) -> Vec<GhThreadSpec> {
        match self.profile {
            DemoProfile::Gnome => vec![
                GhThreadSpec {
                    id: "gh-pr-1936",
                    unread: true,
                    minutes_ago: 4,
                    reason: "review_requested",
                    title: "feat: solve the Halting Problem in O(1) using a 3-second timeout",
                    subject_type: "PullRequest",
                    owner: "academia",
                    repo: "halting-problem",
                    subject_path: "/repos/academia/halting-problem/pulls/1936",
                    latest_comment_path: Some(
                        "/repos/academia/halting-problem/issues/comments/881936",
                    ),
                },
                GhThreadSpec {
                    id: "gh-ci-9001",
                    unread: true,
                    minutes_ago: 14,
                    reason: "ci_activity",
                    title: "ci: node_modules exceeded Schwarzschild radius and collapsed into a black hole",
                    subject_type: "WorkflowRun",
                    owner: "web-scale",
                    repo: "monorepo",
                    subject_path: "/repos/web-scale/monorepo/actions/runs/9001",
                    latest_comment_path: None,
                },
                GhThreadSpec {
                    id: "gh-issue-418",
                    unread: true,
                    minutes_ago: 31,
                    reason: "mention",
                    title: "Bug: office espresso machine returns HTTP 418 when asked for decaf",
                    subject_type: "Issue",
                    owner: "coffee-os",
                    repo: "firmware",
                    subject_path: "/repos/coffee-os/firmware/issues/418",
                    latest_comment_path: Some("/repos/coffee-os/firmware/issues/comments/880418"),
                },
            ],
            DemoProfile::Kde => vec![
                GhThreadSpec {
                    id: "gh-666",
                    unread: true,
                    minutes_ago: 2,
                    reason: "review_requested",
                    title: "chore: remove load-bearing TODO comment from 1998 (DO NOT MERGE)",
                    subject_type: "PullRequest",
                    owner: "legacy",
                    repo: "cobol-core",
                    subject_path: "/repos/legacy/cobol-core/pulls/666",
                    latest_comment_path: Some("/repos/legacy/cobol-core/issues/comments/880666"),
                },
                GhThreadSpec {
                    id: "gh-1",
                    unread: true,
                    minutes_ago: 15,
                    reason: "mention",
                    title: "Help: stuck inside Vim since 2019, please send rescue",
                    subject_type: "Issue",
                    owner: "dotfiles",
                    repo: "vim-escape",
                    subject_path: "/repos/dotfiles/vim-escape/issues/1",
                    latest_comment_path: Some("/repos/dotfiles/vim-escape/issues/comments/880001"),
                },
                GhThreadSpec {
                    id: "gh-1337",
                    unread: true,
                    minutes_ago: 38,
                    reason: "review_requested",
                    title: "fix: silence the borrow checker by cloning the entire universe",
                    subject_type: "PullRequest",
                    owner: "compiler-club",
                    repo: "borrow-therapy",
                    subject_path: "/repos/compiler-club/borrow-therapy/pulls/1337",
                    latest_comment_path: Some(
                        "/repos/compiler-club/borrow-therapy/issues/comments/881337",
                    ),
                },
                GhThreadSpec {
                    id: "gh-2026",
                    unread: false,
                    minutes_ago: 52,
                    reason: "subscribed",
                    title: "refactor: replace 40,000 lines of prompt engineering with an if-statement",
                    subject_type: "PullRequest",
                    owner: "ai-hype",
                    repo: "agi-wrapper",
                    subject_path: "/repos/ai-hype/agi-wrapper/pulls/2026",
                    latest_comment_path: Some("/repos/ai-hype/agi-wrapper/issues/comments/882026"),
                },
            ],
            DemoProfile::Windows => vec![
                GhThreadSpec {
                    id: "gh-1337",
                    unread: true,
                    minutes_ago: 2,
                    reason: "review_requested",
                    title: "fix: silence the borrow checker by cloning the entire universe",
                    subject_type: "PullRequest",
                    owner: "compiler-club",
                    repo: "borrow-therapy",
                    subject_path: "/repos/compiler-club/borrow-therapy/pulls/1337",
                    latest_comment_path: Some(
                        "/repos/compiler-club/borrow-therapy/issues/comments/9910",
                    ),
                },
                GhThreadSpec {
                    id: "gh-1",
                    unread: true,
                    minutes_ago: 14,
                    reason: "assign",
                    title: "Help: been stuck inside Vim since 2019, please send rescue",
                    subject_type: "Issue",
                    owner: "dotfiles",
                    repo: "vim-escape",
                    subject_path: "/repos/dotfiles/vim-escape/issues/1",
                    latest_comment_path: Some("/repos/dotfiles/vim-escape/issues/comments/9912"),
                },
                GhThreadSpec {
                    id: "gh-2026",
                    unread: true,
                    minutes_ago: 48,
                    reason: "mention",
                    title: "refactor: replace 40,000 lines of prompt engineering with an if-statement",
                    subject_type: "PullRequest",
                    owner: "ai-hype",
                    repo: "agi-wrapper",
                    subject_path: "/repos/ai-hype/agi-wrapper/pulls/2026",
                    latest_comment_path: Some("/repos/ai-hype/agi-wrapper/issues/comments/9915"),
                },
            ],
            DemoProfile::Unified => vec![
                GhThreadSpec {
                    id: "gh-666",
                    unread: true,
                    minutes_ago: 2,
                    reason: "review_requested",
                    title: "chore: remove load-bearing TODO comment from 1998 (DO NOT MERGE)",
                    subject_type: "PullRequest",
                    owner: "legacy",
                    repo: "cobol-core",
                    subject_path: "/repos/legacy/cobol-core/pulls/666",
                    latest_comment_path: Some("/repos/legacy/cobol-core/issues/comments/880666"),
                },
                GhThreadSpec {
                    id: "gh-pr-1936",
                    unread: true,
                    minutes_ago: 4,
                    reason: "review_requested",
                    title: "feat: solve the Halting Problem in O(1) using a 3-second timeout",
                    subject_type: "PullRequest",
                    owner: "academia",
                    repo: "halting-problem",
                    subject_path: "/repos/academia/halting-problem/pulls/1936",
                    latest_comment_path: Some(
                        "/repos/academia/halting-problem/issues/comments/881936",
                    ),
                },
                GhThreadSpec {
                    id: "gh-ci-9001",
                    unread: true,
                    minutes_ago: 11,
                    reason: "ci_activity",
                    title: "ci: node_modules exceeded Schwarzschild radius and collapsed into a black hole",
                    subject_type: "WorkflowRun",
                    owner: "web-scale",
                    repo: "monorepo",
                    subject_path: "/repos/web-scale/monorepo/actions/runs/9001",
                    latest_comment_path: None,
                },
                GhThreadSpec {
                    id: "gh-1",
                    unread: true,
                    minutes_ago: 15,
                    reason: "mention",
                    title: "Help: stuck inside Vim since 2019, please send rescue",
                    subject_type: "Issue",
                    owner: "dotfiles",
                    repo: "vim-escape",
                    subject_path: "/repos/dotfiles/vim-escape/issues/1",
                    latest_comment_path: Some("/repos/dotfiles/vim-escape/issues/comments/880001"),
                },
                GhThreadSpec {
                    id: "gh-issue-418",
                    unread: true,
                    minutes_ago: 27,
                    reason: "mention",
                    title: "Bug: office espresso machine returns HTTP 418 when asked for decaf",
                    subject_type: "Issue",
                    owner: "coffee-os",
                    repo: "firmware",
                    subject_path: "/repos/coffee-os/firmware/issues/418",
                    latest_comment_path: Some("/repos/coffee-os/firmware/issues/comments/880418"),
                },
                GhThreadSpec {
                    id: "gh-1337",
                    unread: true,
                    minutes_ago: 38,
                    reason: "review_requested",
                    title: "fix: silence the borrow checker by cloning the entire universe",
                    subject_type: "PullRequest",
                    owner: "compiler-club",
                    repo: "borrow-therapy",
                    subject_path: "/repos/compiler-club/borrow-therapy/pulls/1337",
                    latest_comment_path: Some(
                        "/repos/compiler-club/borrow-therapy/issues/comments/881337",
                    ),
                },
                GhThreadSpec {
                    id: "gh-2026",
                    unread: false,
                    minutes_ago: 52,
                    reason: "subscribed",
                    title: "refactor: replace 40,000 lines of prompt engineering with an if-statement",
                    subject_type: "PullRequest",
                    owner: "ai-hype",
                    repo: "agi-wrapper",
                    subject_path: "/repos/ai-hype/agi-wrapper/pulls/2026",
                    latest_comment_path: Some("/repos/ai-hype/agi-wrapper/issues/comments/882026"),
                },
            ],
        }
    }

    fn serialize_gh_thread(&self, spec: &GhThreadSpec, unread: bool, now: DateTime<Utc>) -> Value {
        let full_name = format!("{}/{}", spec.owner, spec.repo);
        let subject_url = format!("{}{}", self.base_url, spec.subject_path);
        let latest_comment_url = spec.latest_comment_path.map_or(Value::Null, |p| {
            Value::String(format!("{}{p}", self.base_url))
        });
        json!({
            "id": spec.id,
            "unread": unread,
            "updated_at": iso_minutes_ago(now, spec.minutes_ago),
            "reason": spec.reason,
            "subject": {
                "title": spec.title,
                "type": spec.subject_type,
                "url": subject_url,
                "latest_comment_url": latest_comment_url,
            },
            "repository": {
                "name": spec.repo,
                "full_name": full_name,
                "html_url": format!("https://github.com/{full_name}"),
                "owner": {
                    "login": spec.owner,
                    "type": "Organization",
                },
            },
        })
    }

    fn route_github(&self, req: &HttpRequest, now: DateTime<Utc>) -> Option<HttpResponse> {
        let method = req.method.as_str();
        let path = req.path.as_str();

        // Authenticated user
        if method == "GET" && path == "/user" {
            let user = self.github_user();
            return Some(
                HttpResponse::json_ok(&json!({
                    "id": user.id,
                    "login": user.login,
                    "name": user.name,
                    "avatar_url": Value::Null,
                }))
                .with_header("X-OAuth-Scopes", "notifications, read:user, repo")
                .with_header("X-RateLimit-Limit", "5000")
                .with_header("X-RateLimit-Remaining", "4999"),
            );
        }

        // Notifications feed (with ETag / If-None-Match + interactive mutation state)
        if method == "GET" && path == "/notifications" {
            let state = self.lock_state();
            let etag = format!(
                r#"W/"forgecue-gh-{}-v{}""#,
                self.profile.as_str(),
                state.version
            );
            if req.if_none_match_matches(&etag) {
                return Some(
                    HttpResponse::not_modified(&etag).with_header("X-Poll-Interval", "60"),
                );
            }

            let exclude_mutated_read = req.query_param("all") == Some("false");
            let items: Vec<Value> = self
                .github_threads()
                .iter()
                .filter(|t| !state.gh_done.contains(t.id))
                .filter(|t| !(exclude_mutated_read && state.gh_mutated_read.contains(t.id)))
                .map(|t| {
                    let unread = t.unread && !state.gh_mutated_read.contains(t.id);
                    self.serialize_gh_thread(t, unread, now)
                })
                .collect();
            drop(state);

            return Some(
                HttpResponse::json_ok(&Value::Array(items))
                    .with_header("ETag", etag)
                    .with_header("X-Poll-Interval", "60"),
            );
        }

        if method == "PUT" && path == "/notifications" {
            let mut state = self.lock_state();
            for t in self.github_threads() {
                state.gh_mutated_read.insert(t.id.to_string());
            }
            state.bump();
            return Some(HttpResponse::reset_content());
        }

        // Notification thread mutations & inspection
        if let Some(rest) = path.strip_prefix("/notifications/threads/") {
            if let Some(thread_id) = rest.strip_suffix("/subscription") {
                return Some(self.handle_gh_thread_subscription(method, thread_id, &req.body));
            }
            let thread_id = rest.trim_end_matches('/');
            if !thread_id.is_empty() && !thread_id.contains('/') {
                return Some(self.handle_gh_thread(method, thread_id, now));
            }
        }

        // GraphQL merged enrichment endpoint
        if method == "POST" && path == "/graphql" {
            let payload = self.build_github_graphql_response(&req.body, now);
            return Some(HttpResponse::json_ok(&payload));
        }

        // GitHub OAuth Device Flow endpoints
        if method == "POST" && path == "/login/device/code" {
            return Some(HttpResponse::json_ok(&json!({
                "device_code": "demo_device_code_forgecue_0123456789",
                "user_code": "WXYZ-4829",
                "verification_uri": format!("{}/login/device", self.base_url),
                "expires_in": 900,
                "interval": 5,
            })));
        }
        if method == "POST" && path == "/login/oauth/access_token" {
            let body_json: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
            if body_json.get("device_code").and_then(Value::as_str) == Some("pending") {
                return Some(HttpResponse::json_ok(&json!({
                    "error": "authorization_pending",
                    "error_description": "The authorization request is still pending.",
                    "interval": 5,
                })));
            }
            return Some(HttpResponse::json_ok(&json!({
                "access_token": "gho_demo_device_flow_token_0123456789abcdef",
                "token_type": "bearer",
                "scope": "notifications,read:user,repo",
            })));
        }

        // GitHub REST repository endpoints (`/repos/{owner}/{repo}/...`)
        if method == "GET"
            && let Some(rest) = path.strip_prefix("/repos/")
        {
            return self.route_github_repo_resource(rest, now);
        }

        None
    }

    fn handle_gh_thread(&self, method: &str, thread_id: &str, now: DateTime<Utc>) -> HttpResponse {
        match method {
            "GET" => {
                let state = self.lock_state();
                if state.gh_done.contains(thread_id) {
                    return HttpResponse::not_found(thread_id);
                }
                if let Some(spec) = self
                    .github_threads()
                    .into_iter()
                    .find(|t| t.id == thread_id)
                {
                    let unread = spec.unread && !state.gh_mutated_read.contains(thread_id);
                    HttpResponse::json_ok(&self.serialize_gh_thread(&spec, unread, now))
                } else {
                    HttpResponse::not_found(thread_id)
                }
            }
            "PATCH" => {
                let mut state = self.lock_state();
                state.gh_mutated_read.insert(thread_id.to_string());
                state.bump();
                HttpResponse::reset_content()
            }
            "DELETE" => {
                let mut state = self.lock_state();
                state.gh_done.insert(thread_id.to_string());
                state.bump();
                HttpResponse::no_content()
            }
            _ => HttpResponse::not_found(thread_id),
        }
    }

    fn handle_gh_thread_subscription(
        &self,
        method: &str,
        thread_id: &str,
        body: &[u8],
    ) -> HttpResponse {
        let sub_url = format!(
            "{}/notifications/threads/{thread_id}/subscription",
            self.base_url
        );
        match method {
            "GET" => {
                let ignored = self.lock_state().gh_ignored.contains(thread_id);
                HttpResponse::json_ok(&json!({
                    "subscribed": !ignored,
                    "ignored": ignored,
                    "reason": Value::Null,
                    "url": sub_url,
                }))
            }
            "PUT" => {
                let parsed: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
                let ignored = parsed
                    .get("ignored")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let mut state = self.lock_state();
                if ignored {
                    state.gh_ignored.insert(thread_id.to_string());
                } else {
                    state.gh_ignored.remove(thread_id);
                }
                state.bump();
                HttpResponse::json_ok(&json!({
                    "subscribed": !ignored,
                    "ignored": ignored,
                    "reason": Value::Null,
                    "url": sub_url,
                }))
            }
            "DELETE" => {
                let mut state = self.lock_state();
                state.gh_ignored.insert(thread_id.to_string());
                state.bump();
                HttpResponse::no_content()
            }
            _ => HttpResponse::not_found(thread_id),
        }
    }

    fn route_github_repo_resource(&self, rest: &str, now: DateTime<Utc>) -> Option<HttpResponse> {
        let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
        if segs.len() < 4 {
            return None;
        }
        let owner = segs[0];
        let repo = segs[1];
        let full_name = format!("{owner}/{repo}");

        match segs.as_slice() {
            [_, _, "pulls", num_str] => {
                let number: u64 = num_str.parse().unwrap_or(1);
                let (title, state_str, merged, author_login) = match number {
                    666 => (
                        "chore: remove load-bearing TODO comment from 1998 (DO NOT MERGE)",
                        "open",
                        false,
                        "archaeologist",
                    ),
                    1936 => (
                        "feat: solve the Halting Problem in O(1) using a 3-second timeout",
                        "open",
                        false,
                        "alan-t",
                    ),
                    1337 => (
                        "fix: silence the borrow checker by cloning the entire universe",
                        "open",
                        false,
                        if self.profile == DemoProfile::Windows {
                            "ferris-wheel"
                        } else {
                            "clone-enjoyer"
                        },
                    ),
                    2026 => (
                        "refactor: replace 40,000 lines of prompt engineering with an if-statement",
                        if self.profile == DemoProfile::Windows {
                            "open"
                        } else {
                            "closed"
                        },
                        self.profile != DemoProfile::Windows,
                        if self.profile == DemoProfile::Windows {
                            "pragmatist"
                        } else {
                            "marcus"
                        },
                    ),
                    _ => ("Demo Pull Request", "open", false, self.github_user().login),
                };
                Some(HttpResponse::json_ok(&json!({
                    "id": 100_000 + number,
                    "number": number,
                    "title": title,
                    "state": state_str,
                    "draft": false,
                    "merged": merged,
                    "html_url": format!("https://github.com/{full_name}/pull/{number}"),
                    "user": rest_actor(author_login, "User"),
                    "head": { "sha": format!("deadbeef{number:032x}") },
                    "comments": 8,
                    "review_comments": 4,
                    "created_at": iso_minutes_ago(now, 180),
                    "updated_at": iso_minutes_ago(now, 4),
                })))
            }
            [_, _, "issues", num_str] => {
                let number: u64 = num_str.parse().unwrap_or(1);
                let (title, author_login) = match number {
                    1 => (
                        "Help: stuck inside Vim since 2019, please send rescue",
                        if self.profile == DemoProfile::Windows {
                            "new-hire"
                        } else {
                            "trapped-in-normal"
                        },
                    ),
                    418 => (
                        "Bug: office espresso machine returns HTTP 418 when asked for decaf",
                        "barista-bot",
                    ),
                    _ => ("Demo Issue", self.github_user().login),
                };
                Some(HttpResponse::json_ok(&json!({
                    "id": 200_000 + number,
                    "number": number,
                    "title": title,
                    "state": "open",
                    "html_url": format!("https://github.com/{full_name}/issues/{number}"),
                    "user": rest_actor(author_login, "User"),
                    "comments": 6,
                    "created_at": iso_minutes_ago(now, 240),
                    "updated_at": iso_minutes_ago(now, 15),
                })))
            }
            [_, _, "issues" | "pulls", "comments", id_str] => {
                let comment_id: u64 = id_str.parse().unwrap_or(1);
                let (html_url, body, author) = match comment_id {
                    880_666 => (
                        format!("https://github.com/{full_name}/pull/666#issuecomment-880666"),
                        "Removing the 1998 comment breaks payroll reconciliation on leap years.",
                        "archaeologist",
                    ),
                    881_936 => (
                        format!("https://github.com/{full_name}/pull/1936#issuecomment-881936"),
                        "Technically undecidable, practically solved with tokio::time::timeout. Reviewer #2 still asked for ablation benchmarks.",
                        "alan-t",
                    ),
                    880_418 => (
                        format!("https://github.com/{full_name}/issues/418#issuecomment-880418"),
                        "@alice-dev Per RFC 2324 section 2.3.2, refusing decaf requests is required for protocol compliance.",
                        "barista-bot",
                    ),
                    881_337 | 9910 => (
                        format!(
                            "https://github.com/{full_name}/pull/1337#issuecomment-{comment_id}"
                        ),
                        "RAM usage grew by 14 GB, but it compiles on the first try and my therapist says I am making real progress.",
                        "ferris-wheel",
                    ),
                    880_001 | 9912 => (
                        format!(
                            "https://github.com/{full_name}/issues/1#issuecomment-{comment_id}"
                        ),
                        "Tried Ctrl+C, Esc, and unplugging the monitor. Still in NORMAL mode.",
                        "trapped-in-normal",
                    ),
                    882_026 | 9915 => (
                        format!(
                            "https://github.com/{full_name}/pull/2026#issuecomment-{comment_id}"
                        ),
                        "Latency dropped from 14s to 0.002ms and accuracy went up 19%.",
                        "marcus",
                    ),
                    _ => (
                        format!("https://github.com/{full_name}#issuecomment-{comment_id}"),
                        "Demo notification comment.",
                        self.github_user().login,
                    ),
                };
                Some(HttpResponse::json_ok(&json!({
                    "id": comment_id,
                    "html_url": html_url,
                    "body": body,
                    "user": rest_actor(author, "User"),
                    "created_at": iso_minutes_ago(now, 10),
                    "updated_at": iso_minutes_ago(now, 5),
                })))
            }
            [_, _, "actions", "runs", run_id_str] => {
                let run_id: u64 = run_id_str.parse().unwrap_or(9001);
                Some(HttpResponse::json_ok(&json!({
                    "id": run_id,
                    "name": "CI",
                    "display_title": "ci: node_modules exceeded Schwarzschild radius and collapsed into a black hole",
                    "status": "completed",
                    "conclusion": "failure",
                    "run_number": 42,
                    "head_branch": "main",
                    "head_sha": "c0ffee0123456789abcdef0123456789abcdef01",
                    "html_url": format!("https://github.com/{full_name}/actions/runs/{run_id}"),
                    "actor": rest_actor("github-actions[bot]", "Bot"),
                    "created_at": iso_minutes_ago(now, 20),
                    "updated_at": iso_minutes_ago(now, 14),
                })))
            }
            [_, _, "commits", sha, "check-runs"] => Some(HttpResponse::json_ok(&json!({
                "total_count": 3,
                "check_runs": [
                    {
                        "id": 5001,
                        "name": "cargo test (ubuntu-latest)",
                        "head_sha": sha,
                        "status": "completed",
                        "conclusion": "success",
                        "html_url": format!("https://github.com/{full_name}/runs/5001"),
                        "started_at": iso_minutes_ago(now, 18),
                        "completed_at": iso_minutes_ago(now, 15),
                    },
                    {
                        "id": 5002,
                        "name": "clippy --all-targets",
                        "head_sha": sha,
                        "status": "completed",
                        "conclusion": "success",
                        "html_url": format!("https://github.com/{full_name}/runs/5002"),
                        "started_at": iso_minutes_ago(now, 18),
                        "completed_at": iso_minutes_ago(now, 16),
                    },
                    {
                        "id": 5003,
                        "name": "webpack-prod",
                        "head_sha": sha,
                        "status": "completed",
                        "conclusion": "failure",
                        "html_url": format!("https://github.com/{full_name}/runs/5003"),
                        "started_at": iso_minutes_ago(now, 18),
                        "completed_at": iso_minutes_ago(now, 14),
                    },
                ],
            }))),
            [_, _, "commits", sha, "status"] => Some(HttpResponse::json_ok(&json!({
                "state": "success",
                "sha": sha,
                "total_count": 1,
                "statuses": [
                    {
                        "state": "success",
                        "context": "ci/forgecue",
                        "description": "All required checks passed",
                        "target_url": format!("https://github.com/{full_name}/commit/{sha}"),
                    }
                ],
            }))),
            [_, _, "commits", sha] => Some(HttpResponse::json_ok(&json!({
                "sha": sha,
                "html_url": format!("https://github.com/{full_name}/commit/{sha}"),
                "author": rest_actor(self.github_user().login, "User"),
                "commit": {
                    "message": "chore: deterministic demo commit",
                    "author": {
                        "name": self.github_user().name,
                        "date": iso_minutes_ago(now, 25),
                    },
                },
            }))),
            [_, _, "releases", id_str] => {
                let rel_id: u64 = id_str.parse().unwrap_or(1);
                Some(HttpResponse::json_ok(&json!({
                    "id": rel_id,
                    "tag_name": "v0.6.4",
                    "name": "ForgeCue v0.6.4",
                    "html_url": format!("https://github.com/{full_name}/releases/tag/v0.6.4"),
                    "author": rest_actor("github-actions[bot]", "Bot"),
                    "published_at": iso_minutes_ago(now, 60),
                })))
            }
            _ => None,
        }
    }

    fn build_github_graphql_response(&self, body: &[u8], now: DateTime<Utc>) -> Value {
        let req_obj: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        let vars = req_obj.get("variables").and_then(Value::as_object);
        let mut data = Map::new();

        if let Some(vars) = vars {
            let mut matched_indexed = false;
            for idx in 0..64 {
                let num_key = format!("number{idx}");
                let Some(number) = vars.get(&num_key).and_then(Value::as_u64) else {
                    break;
                };
                matched_indexed = true;
                let owner = vars
                    .get(&format!("owner{idx}"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let repo = vars
                    .get(&format!("name{idx}"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let alias = format!("node{idx}");
                if let Some(node_obj) = self.graphql_node_for(owner, repo, number, now) {
                    data.insert(alias, node_obj);
                }
            }

            if !matched_indexed && let Some(number) = vars.get("number").and_then(Value::as_u64) {
                let owner = vars.get("owner").and_then(Value::as_str).unwrap_or("");
                let repo = vars.get("name").and_then(Value::as_str).unwrap_or("");
                if let Some(node_obj) = self.graphql_node_for(owner, repo, number, now) {
                    data.insert("repository".to_string(), node_obj);
                }
            }
        }

        // If a smoke test sends an empty or malformed GraphQL payload without variables, return
        // the profile's primary hero PR as `node0` so clients still get a valid structured reply.
        if data.is_empty() {
            let default_num = match self.profile {
                DemoProfile::Gnome => 1936,
                DemoProfile::Windows => 1337,
                DemoProfile::Kde | DemoProfile::Unified => 666,
            };
            if let Some(node_obj) = self.graphql_node_for("", "", default_num, now) {
                data.insert("node0".to_string(), node_obj);
            }
        }

        json!({ "data": data })
    }

    fn graphql_node_for(
        &self,
        owner: &str,
        repo: &str,
        number: u64,
        now: DateTime<Utc>,
    ) -> Option<Value> {
        match number {
            666 => Some(json!({ "pullRequest": graphql_pr_666(now) })),
            1936 => Some(json!({ "pullRequest": graphql_pr_1936(now) })),
            1337 => Some(json!({ "pullRequest": self.graphql_pr_1337(now) })),
            2026 => Some(json!({ "pullRequest": self.graphql_pr_2026(now) })),
            1 => Some(json!({ "issue": self.graphql_issue_1(now) })),
            418 => Some(json!({ "issue": graphql_issue_418(now) })),
            _ if !owner.is_empty() && !repo.is_empty() => Some(json!({
                "discussion": graphql_generic_discussion(owner, repo, number, now),
            })),
            _ => None,
        }
    }

    fn graphql_pr_1337(&self, now: DateTime<Utc>) -> Value {
        if self.profile == DemoProfile::Windows {
            let reactions =
                graphql_reaction_groups(&[("THUMBS_UP", 18), ("ROCKET", 7), ("HEART", 4)]);
            json!({
                "__typename": "PullRequest",
                "number": 1337,
                "title": "fix: silence the borrow checker by cloning the entire universe",
                "url": "https://github.com/compiler-club/borrow-therapy/pull/1337",
                "state": "OPEN",
                "merged": false,
                "isDraft": false,
                "isInMergeQueue": false,
                "reviewDecision": "CHANGES_REQUESTED",
                "milestone": { "state": "OPEN", "title": "v1.0 Before Heat Death" },
                "author": graphql_actor("ferris-wheel", "Ferris Vance", "User"),
                "comments": {
                    "totalCount": 14,
                    "nodes": [{
                        "updatedAt": iso_minutes_ago(now, 2),
                        "url": "https://github.com/compiler-club/borrow-therapy/pull/1337#issuecomment-9910",
                        "body": "RAM usage grew by 14 GB, but it compiles on the first try and my therapist says I am making real progress.",
                        "author": graphql_actor("ferris-wheel", "Ferris Vance", "User"),
                        "reactions": { "totalCount": 29 },
                        "reactionGroups": reactions,
                    }],
                },
                "reviewRequests": {
                    "nodes": [{
                        "requestedReviewer": { "__typename": "User", "login": "alice" },
                    }],
                },
                "reviews": {
                    "totalCount": 3,
                    "nodes": [
                        {
                            "state": "APPROVED",
                            "submittedAt": iso_minutes_ago(now, 18),
                            "url": "https://github.com/compiler-club/borrow-therapy/pull/1337#pullrequestreview-1",
                            "author": graphql_actor("clippy-enjoyer", "Clippy Enjoyer", "User"),
                        },
                        {
                            "state": "CHANGES_REQUESTED",
                            "submittedAt": iso_minutes_ago(now, 11),
                            "url": "https://github.com/compiler-club/borrow-therapy/pull/1337#pullrequestreview-2",
                            "author": graphql_actor("linus-jr", "Linus Jr", "User"),
                        },
                        {
                            "state": "PENDING",
                            "submittedAt": iso_minutes_ago(now, 7),
                            "url": "https://github.com/compiler-club/borrow-therapy/pull/1337#pullrequestreview-3",
                            "author": graphql_actor("senior-oncall", "Senior Oncall", "User"),
                        },
                    ],
                },
                "reviewThreads": {
                    "nodes": [
                        graphql_review_thread("clippy-enjoyer", "Clippy Enjoyer", true),
                        graphql_review_thread("clippy-enjoyer", "Clippy Enjoyer", true),
                        graphql_review_thread("clippy-enjoyer", "Clippy Enjoyer", true),
                        graphql_review_thread("linus-jr", "Linus Jr", true),
                        graphql_review_thread("linus-jr", "Linus Jr", true),
                        graphql_review_thread("linus-jr", "Linus Jr", false),
                    ],
                },
                "labels": {
                    "totalCount": 4,
                    "nodes": [
                        { "name": "works-on-my-machine", "color": "0078D4" },
                        { "name": "zero-cost-ish", "color": "6B4FBB" },
                        { "name": "ram-is-cheap", "color": "CA5010" },
                        { "name": "lgtm", "color": "107C10" },
                    ],
                },
                "closingIssuesReferences": {
                    "nodes": [
                        { "number": 42, "url": "https://github.com/compiler-club/borrow-therapy/issues/42" },
                        { "number": 108, "url": "https://github.com/compiler-club/borrow-therapy/issues/108" },
                    ],
                },
                "reactions": { "totalCount": 29 },
                "reactionGroups": reactions,
                "statusCheckRollup": {
                    "state": "FAILURE",
                    "contexts": {
                        "checkRunCountsByState": [
                            { "state": "SUCCESS", "count": 11 },
                            { "state": "FAILURE", "count": 1 },
                        ],
                        "statusContextCountsByState": [],
                    },
                },
            })
        } else {
            let reactions =
                graphql_reaction_groups(&[("THUMBS_UP", 11), ("ROCKET", 4), ("HOORAY", 2)]);
            json!({
                "__typename": "PullRequest",
                "number": 1337,
                "title": "fix: silence the borrow checker by cloning the entire universe",
                "url": "https://github.com/compiler-club/borrow-therapy/pull/1337",
                "state": "OPEN",
                "merged": false,
                "isDraft": false,
                "isInMergeQueue": false,
                "reviewDecision": "REVIEW_REQUIRED",
                "milestone": { "state": "OPEN", "title": "Zero-Copy Eventually" },
                "author": graphql_actor("clone-enjoyer", "Nadia Lind", "User"),
                "comments": {
                    "totalCount": 7,
                    "nodes": [{
                        "updatedAt": iso_minutes_ago(now, 38),
                        "url": "https://github.com/compiler-club/borrow-therapy/pull/1337#issuecomment-881337",
                        "author": graphql_actor("clone-enjoyer", "Nadia Lind", "User"),
                        "reactions": { "totalCount": 17 },
                        "reactionGroups": reactions,
                    }],
                },
                "reviewRequests": { "nodes": [] },
                "reviews": { "totalCount": 0, "nodes": [] },
                "reviewThreads": { "nodes": [] },
                "labels": {
                    "totalCount": 2,
                    "nodes": [
                        { "name": "arc-mutex-clone", "color": "9b59b6" },
                        { "name": "yolo", "color": "f67400" },
                    ],
                },
                "closingIssuesReferences": { "nodes": [] },
                "reactions": { "totalCount": 17 },
                "reactionGroups": reactions,
                "statusCheckRollup": {
                    "state": "SUCCESS",
                    "contexts": {
                        "checkRunCountsByState": [
                            { "state": "SUCCESS", "count": 9 },
                        ],
                        "statusContextCountsByState": [],
                    },
                },
            })
        }
    }

    fn graphql_pr_2026(&self, now: DateTime<Utc>) -> Value {
        if self.profile == DemoProfile::Windows {
            let reactions = graphql_reaction_groups(&[("ROCKET", 31), ("HEART", 14)]);
            json!({
                "__typename": "PullRequest",
                "number": 2026,
                "title": "refactor: replace 40,000 lines of prompt engineering with an if-statement",
                "url": "https://github.com/ai-hype/agi-wrapper/pull/2026",
                "state": "OPEN",
                "merged": false,
                "isDraft": false,
                "isInMergeQueue": false,
                "reviewDecision": "APPROVED",
                "milestone": { "state": "OPEN", "title": "Series B Demo" },
                "author": graphql_actor("pragmatist", "Ada Pragmatist", "User"),
                "comments": {
                    "totalCount": 8,
                    "nodes": [{
                        "updatedAt": iso_minutes_ago(now, 48),
                        "url": "https://github.com/ai-hype/agi-wrapper/pull/2026#issuecomment-9915",
                        "author": graphql_actor("pragmatist", "Ada Pragmatist", "User"),
                        "reactions": { "totalCount": 45 },
                        "reactionGroups": reactions,
                    }],
                },
                "reviewRequests": { "nodes": [] },
                "reviews": {
                    "totalCount": 1,
                    "nodes": [{
                        "state": "APPROVED",
                        "submittedAt": iso_minutes_ago(now, 52),
                        "url": "https://github.com/ai-hype/agi-wrapper/pull/2026#pullrequestreview-9",
                        "author": graphql_actor("alice", "Alice Vance", "User"),
                    }],
                },
                "reviewThreads": { "nodes": [] },
                "labels": {
                    "totalCount": 2,
                    "nodes": [
                        { "name": "10x-reduction", "color": "107C10" },
                        { "name": "no-more-hallucinations", "color": "6B4FBB" },
                    ],
                },
                "closingIssuesReferences": { "nodes": [] },
                "reactions": { "totalCount": 45 },
                "reactionGroups": reactions,
                "statusCheckRollup": {
                    "state": "SUCCESS",
                    "contexts": {
                        "checkRunCountsByState": [
                            { "state": "SUCCESS", "count": 12 },
                        ],
                        "statusContextCountsByState": [],
                    },
                },
            })
        } else {
            let reactions =
                graphql_reaction_groups(&[("THUMBS_UP", 14), ("ROCKET", 9), ("HOORAY", 4)]);
            json!({
                "__typename": "PullRequest",
                "number": 2026,
                "title": "refactor: replace 40,000 lines of prompt engineering with an if-statement",
                "url": "https://github.com/ai-hype/agi-wrapper/pull/2026",
                "state": "MERGED",
                "merged": true,
                "isDraft": false,
                "isInMergeQueue": false,
                "reviewDecision": "APPROVED",
                "milestone": { "state": "OPEN", "title": "Series B Buzzwords" },
                "author": graphql_actor("marcus", "Marcus Chen", "User"),
                "comments": {
                    "totalCount": 6,
                    "nodes": [{
                        "updatedAt": iso_minutes_ago(now, 52),
                        "url": "https://github.com/ai-hype/agi-wrapper/pull/2026#issuecomment-882026",
                        "author": graphql_actor("marcus", "Marcus Chen", "User"),
                        "reactions": { "totalCount": 27 },
                        "reactionGroups": reactions,
                    }],
                },
                "reviewRequests": { "nodes": [] },
                "reviews": {
                    "totalCount": 2,
                    "nodes": [{
                        "state": "APPROVED",
                        "submittedAt": iso_minutes_ago(now, 55),
                        "url": "https://github.com/ai-hype/agi-wrapper/pull/2026#pullrequestreview-201",
                        "author": graphql_actor("david", "David Edmundson", "User"),
                    }],
                },
                "reviewThreads": { "nodes": [] },
                "labels": {
                    "totalCount": 2,
                    "nodes": [
                        { "name": "cost-savings", "color": "27ae60" },
                        { "name": "vibes-verified", "color": "3daee9" },
                    ],
                },
                "closingIssuesReferences": { "nodes": [] },
                "reactions": { "totalCount": 27 },
                "reactionGroups": reactions,
                "statusCheckRollup": {
                    "state": "SUCCESS",
                    "contexts": {
                        "checkRunCountsByState": [
                            { "state": "SUCCESS", "count": 12 },
                        ],
                        "statusContextCountsByState": [],
                    },
                },
            })
        }
    }

    fn graphql_issue_1(&self, _now: DateTime<Utc>) -> Value {
        if self.profile == DemoProfile::Windows {
            let reactions = graphql_reaction_groups(&[("THUMBS_UP", 42), ("LAUGH", 19)]);
            json!({
                "__typename": "Issue",
                "number": 1,
                "title": "Help: been stuck inside Vim since 2019, please send rescue",
                "url": "https://github.com/dotfiles/vim-escape/issues/1",
                "state": "OPEN",
                "stateReason": Value::Null,
                "milestone": { "state": "OPEN", "title": "v1.0 Escape Plan" },
                "author": graphql_actor("new-hire", "New Hire", "User"),
                "comments": {
                    "totalCount": 19,
                    "nodes": [{
                        "url": "https://github.com/dotfiles/vim-escape/issues/1#issuecomment-9912",
                        "author": graphql_actor("new-hire", "New Hire", "User"),
                        "reactions": { "totalCount": 61 },
                        "reactionGroups": reactions,
                    }],
                },
                "labels": {
                    "totalCount": 2,
                    "nodes": [
                        { "name": "help-wanted", "color": "0078D4" },
                        { "name": "ctrl-c-didnt-work", "color": "D13438" },
                    ],
                },
                "issueType": { "name": "SOS", "color": "RED" },
                "status": {
                    "name": "In Progress",
                    "category": { "key": "started", "state": "OPEN" },
                },
                "subIssuesSummary": { "total": 5, "completed": 1, "percentCompleted": 20 },
                "issueFieldValues": {
                    "nodes": [
                        {
                            "__typename": "IssueFieldSingleSelectValue",
                            "name": "P0 — Send Help",
                            "color": "RED",
                            "field": { "name": "Priority" },
                        },
                        {
                            "__typename": "IssueFieldSingleSelectValue",
                            "name": "Tried :q! (failed)",
                            "color": "BLUE",
                            "field": { "name": "Escape Attempt" },
                        },
                    ],
                },
                "reactions": { "totalCount": 61 },
                "reactionGroups": reactions,
            })
        } else {
            let reactions = graphql_reaction_groups(&[("THUMBS_UP", 21), ("EYES", 8)]);
            json!({
                "__typename": "Issue",
                "number": 1,
                "title": "Help: stuck inside Vim since 2019, please send rescue",
                "url": "https://github.com/dotfiles/vim-escape/issues/1",
                "state": "OPEN",
                "stateReason": Value::Null,
                "milestone": { "state": "OPEN", "title": "Exit Code 0" },
                "author": graphql_actor("trapped-in-normal", "Sam Patel", "User"),
                "comments": {
                    "totalCount": 9,
                    "nodes": [{
                        "url": "https://github.com/dotfiles/vim-escape/issues/1#issuecomment-880001",
                        "author": graphql_actor("trapped-in-normal", "Sam Patel", "User"),
                        "reactions": { "totalCount": 29 },
                        "reactionGroups": reactions,
                    }],
                },
                "labels": {
                    "totalCount": 2,
                    "nodes": [
                        { "name": "sos", "color": "da4453" },
                        { "name": "good-first-issue", "color": "27ae60" },
                    ],
                },
                "issueType": { "name": "Support", "color": "BLUE" },
                "status": {
                    "name": "In Progress",
                    "category": { "key": "started", "state": "OPEN" },
                },
                "subIssuesSummary": { "total": 5, "completed": 4, "percentCompleted": 80 },
                "issueFieldValues": {
                    "nodes": [
                        {
                            "__typename": "IssueFieldSingleSelectValue",
                            "name": "High",
                            "color": "ORANGE",
                            "field": { "name": "Priority" },
                        },
                        {
                            "__typename": "IssueFieldTextValue",
                            "textValue": ":q!",
                            "field": { "name": "Workaround" },
                        },
                    ],
                },
                "reactions": { "totalCount": 29 },
                "reactionGroups": reactions,
            })
        }
    }
}

fn graphql_pr_666(now: DateTime<Utc>) -> Value {
    let reactions = graphql_reaction_groups(&[("THUMBS_UP", 19), ("ROCKET", 8), ("HOORAY", 5)]);
    json!({
        "__typename": "PullRequest",
        "number": 666,
        "title": "chore: remove load-bearing TODO comment from 1998 (DO NOT MERGE)",
        "url": "https://github.com/legacy/cobol-core/pull/666",
        "state": "OPEN",
        "merged": false,
        "isDraft": false,
        "isInMergeQueue": false,
        "reviewDecision": "CHANGES_REQUESTED",
        "milestone": { "state": "OPEN", "title": "Y2K38 Readiness" },
        "author": graphql_actor("archaeologist", "Linnea Holm", "User"),
        "comments": {
            "totalCount": 12,
            "nodes": [{
                "updatedAt": iso_minutes_ago(now, 2),
                "url": "https://github.com/legacy/cobol-core/pull/666#issuecomment-880666",
                "author": graphql_actor("archaeologist", "Linnea Holm", "User"),
                "reactions": { "totalCount": 32 },
                "reactionGroups": reactions,
            }],
        },
        "reviewRequests": {
            "nodes": [{
                "requestedReviewer": { "__typename": "User", "login": "elena" },
            }],
        },
        "reviews": {
            "totalCount": 3,
            "nodes": [
                {
                    "state": "APPROVED",
                    "submittedAt": iso_minutes_ago(now, 18),
                    "url": "https://github.com/legacy/cobol-core/pull/666#pullrequestreview-101",
                    "author": graphql_actor("marcus", "Marcus Chen", "User"),
                },
                {
                    "state": "CHANGES_REQUESTED",
                    "submittedAt": iso_minutes_ago(now, 5),
                    "url": "https://github.com/legacy/cobol-core/pull/666#pullrequestreview-102",
                    "author": graphql_actor("linnea", "Linnea Holm", "User"),
                },
                {
                    "state": "PENDING",
                    "submittedAt": iso_minutes_ago(now, 12),
                    "url": "https://github.com/legacy/cobol-core/pull/666#pullrequestreview-103",
                    "author": graphql_actor("david", "David Edmundson", "User"),
                },
            ],
        },
        "reviewThreads": {
            "nodes": [
                graphql_review_thread("marcus", "Marcus Chen", true),
                graphql_review_thread("marcus", "Marcus Chen", true),
                graphql_review_thread("marcus", "Marcus Chen", true),
                graphql_review_thread("linnea", "Linnea Holm", true),
                graphql_review_thread("linnea", "Linnea Holm", true),
                graphql_review_thread("linnea", "Linnea Holm", false),
            ],
        },
        "labels": {
            "totalCount": 4,
            "nodes": [
                { "name": "load-bearing", "color": "3daee9" },
                { "name": "black-magic", "color": "9b59b6" },
                { "name": "do-not-touch", "color": "f67400" },
                { "name": "legacy", "color": "27ae60" },
            ],
        },
        "closingIssuesReferences": {
            "nodes": [
                { "number": 1998, "url": "https://github.com/legacy/cobol-core/issues/1998" },
                { "number": 1999, "url": "https://github.com/legacy/cobol-core/issues/1999" },
            ],
        },
        "stackEntry": {
            "position": 2,
            "stack": { "size": 3 },
        },
        "reactions": { "totalCount": 32 },
        "reactionGroups": reactions,
        "statusCheckRollup": {
            "state": "FAILURE",
            "contexts": {
                "checkRunCountsByState": [
                    { "state": "SUCCESS", "count": 13 },
                    { "state": "FAILURE", "count": 1 },
                ],
                "statusContextCountsByState": [
                    { "state": "SUCCESS", "count": 1 },
                ],
            },
        },
    })
}

fn graphql_pr_1936(now: DateTime<Utc>) -> Value {
    let reactions = graphql_reaction_groups(&[("THUMBS_UP", 14), ("ROCKET", 7), ("HEART", 5)]);
    json!({
        "__typename": "PullRequest",
        "number": 1936,
        "title": "feat: solve the Halting Problem in O(1) using a 3-second timeout",
        "url": "https://github.com/academia/halting-problem/pull/1936",
        "state": "OPEN",
        "merged": false,
        "isDraft": false,
        "isInMergeQueue": false,
        "reviewDecision": "APPROVED",
        "milestone": { "state": "OPEN", "title": "Turing Award Q4" },
        "author": graphql_actor("alan-t", "Alan T.", "User"),
        "comments": {
            "totalCount": 8,
            "nodes": [{
                "updatedAt": iso_minutes_ago(now, 4),
                "url": "https://github.com/academia/halting-problem/pull/1936#issuecomment-881936",
                "body": "Technically undecidable, practically solved with tokio::time::timeout. Reviewer #2 still asked for ablation benchmarks.",
                "author": graphql_actor("alan-t", "Alan T.", "User"),
                "reactions": { "totalCount": 26 },
                "reactionGroups": reactions,
            }],
        },
        "reviewRequests": {
            "nodes": [{
                "requestedReviewer": { "__typename": "User", "login": "alice-dev" },
            }],
        },
        "reviews": {
            "totalCount": 2,
            "nodes": [
                {
                    "state": "APPROVED",
                    "submittedAt": iso_minutes_ago(now, 16),
                    "url": "https://github.com/academia/halting-problem/pull/1936#pullrequestreview-19361",
                    "author": graphql_actor("goedel-incomp", "Kurt Goedel", "User"),
                },
                {
                    "state": "COMMENTED",
                    "submittedAt": iso_minutes_ago(now, 9),
                    "url": "https://github.com/academia/halting-problem/pull/1936#pullrequestreview-19362",
                    "author": graphql_actor("curry-howard", "Haskell Curry", "User"),
                },
            ],
        },
        "reviewThreads": {
            "nodes": [
                graphql_review_thread("goedel-incomp", "Kurt Goedel", true),
                graphql_review_thread("goedel-incomp", "Kurt Goedel", true),
                graphql_review_thread("goedel-incomp", "Kurt Goedel", true),
                graphql_review_thread("curry-howard", "Haskell Curry", true),
                graphql_review_thread("curry-howard", "Haskell Curry", true),
            ],
        },
        "labels": {
            "totalCount": 4,
            "nodes": [
                { "name": "undecidable", "color": "9141ac" },
                { "name": "o-of-one", "color": "3584e4" },
                { "name": "good-first-issue", "color": "2ec27e" },
                { "name": "needs-proof", "color": "e5a50a" },
            ],
        },
        "closingIssuesReferences": {
            "nodes": [
                { "number": 1931, "url": "https://github.com/academia/halting-problem/issues/1931" },
            ],
        },
        "stackEntry": {
            "position": 2,
            "stack": { "size": 3 },
        },
        "reactions": { "totalCount": 26 },
        "reactionGroups": reactions,
        "statusCheckRollup": {
            "state": "SUCCESS",
            "contexts": {
                "checkRunCountsByState": [
                    { "state": "SUCCESS", "count": 8 },
                ],
                "statusContextCountsByState": [],
            },
        },
    })
}

fn graphql_issue_418(_now: DateTime<Utc>) -> Value {
    let reactions = graphql_reaction_groups(&[("THUMBS_UP", 12), ("LAUGH", 7)]);
    json!({
        "__typename": "Issue",
        "number": 418,
        "title": "Bug: office espresso machine returns HTTP 418 when asked for decaf",
        "url": "https://github.com/coffee-os/firmware/issues/418",
        "state": "OPEN",
        "stateReason": Value::Null,
        "milestone": { "state": "OPEN", "title": "RFC 2324 Compliance" },
        "author": graphql_actor("barista-bot", "Barista Bot", "User"),
        "comments": {
            "totalCount": 4,
            "nodes": [{
                "url": "https://github.com/coffee-os/firmware/issues/418#issuecomment-880418",
                "author": graphql_actor("barista-bot", "Barista Bot", "User"),
                "reactions": { "totalCount": 19 },
                "reactionGroups": reactions,
            }],
        },
        "labels": {
            "totalCount": 2,
            "nodes": [
                { "name": "wontfix", "color": "e01b24" },
                { "name": "by-design", "color": "26a269" },
            ],
        },
        "issueType": { "name": "Bug", "color": "RED" },
        "status": {
            "name": "In Progress",
            "category": { "key": "started", "state": "OPEN" },
        },
        "subIssuesSummary": { "total": 4, "completed": 2, "percentCompleted": 50 },
        "issueFieldValues": {
            "nodes": [
                {
                    "__typename": "IssueFieldSingleSelectValue",
                    "name": "Medium",
                    "color": "YELLOW",
                    "field": { "name": "Priority" },
                },
            ],
        },
        "reactions": { "totalCount": 19 },
        "reactionGroups": reactions,
    })
}

fn graphql_generic_discussion(owner: &str, repo: &str, number: u64, now: DateTime<Utc>) -> Value {
    let reactions = graphql_reaction_groups(&[("THUMBS_UP", 5)]);
    json!({
        "__typename": "Discussion",
        "number": number,
        "title": format!("Discussion #{number} in {owner}/{repo}"),
        "stateReason": Value::Null,
        "isAnswered": true,
        "url": format!("https://github.com/{owner}/{repo}/discussions/{number}"),
        "author": graphql_actor("elena", "Elena Vance", "User"),
        "comments": {
            "totalCount": 1,
            "nodes": [{
                "createdAt": iso_minutes_ago(now, 10),
                "url": format!("https://github.com/{owner}/{repo}/discussions/{number}#discussioncomment-1"),
                "author": graphql_actor("elena", "Elena Vance", "User"),
                "reactions": { "totalCount": 5 },
                "reactionGroups": reactions,
                "replies": { "totalCount": 0, "nodes": [] },
            }],
        },
        "labels": { "totalCount": 0, "nodes": [] },
        "reactions": { "totalCount": 5 },
        "reactionGroups": reactions,
    })
}

fn graphql_actor(login: &str, name: &str, actor_type: &str) -> Value {
    json!({
        "login": login,
        "name": name,
        "htmlUrl": format!("https://github.com/{login}"),
        "avatarUrl": "",
        "type": actor_type,
    })
}

fn rest_actor(login: &str, actor_type: &str) -> Value {
    json!({
        "login": login,
        "html_url": format!("https://github.com/{login}"),
        "type": actor_type,
    })
}

fn graphql_reaction_groups(entries: &[(&str, u32)]) -> Value {
    Value::Array(
        entries
            .iter()
            .filter(|(_, count)| *count > 0)
            .map(|(content, count)| {
                json!({
                    "content": content,
                    "reactors": { "totalCount": count },
                })
            })
            .collect(),
    )
}

fn graphql_review_thread(author_login: &str, author_name: &str, resolved: bool) -> Value {
    json!({
        "isResolved": resolved,
        "comments": {
            "nodes": [{
                "author": graphql_actor(author_login, author_name, "User"),
            }],
        },
    })
}

// ============================================================================
// 2. GitLab API v4 (/api/v4/...)
// ============================================================================

impl DemoState {
    fn gitlab_user(&self) -> (u64, &'static str, &'static str, &'static str) {
        match self.profile {
            DemoProfile::Gnome => (101, "alice-dev", "Alice Chen", "17.8.2-ee"),
            DemoProfile::Kde | DemoProfile::Unified => (101, "elena", "Elena Vance", "17.8.2-ee"),
            DemoProfile::Windows => (101, "alice", "Alice Vance", "17.7.0"),
        }
    }

    fn gitlab_todos(&self) -> Vec<GitLabTodoSpec> {
        match self.profile {
            DemoProfile::Windows => vec![
                GitLabTodoSpec {
                    id: 1001,
                    action_name: "review_requested",
                    target_type: "MergeRequest",
                    target_url: "https://gitlab.com/friday-ops/prod-deploy/-/merge_requests/404",
                    body: "All unit tests pass after I commented out the failing ones. Pizza is already ordered for on-call.",
                    minutes_ago: 5,
                    author_username: "yolo-dave",
                    author_name: "Dave Ops",
                    project_path: "prod-deploy",
                    project_namespace: "friday-ops/prod-deploy",
                    target_iid: 404,
                    target_title: "feat: deploy directly to prod at 17:59 on Friday (what could go wrong)",
                    notes_count: 11,
                },
                GitLabTodoSpec {
                    id: 1002,
                    action_name: "mentioned",
                    target_type: "MergeRequest",
                    target_url: "https://gitlab.com/infra/glue-scripts/-/merge_requests/179",
                    body: "@alice It has been running in a detached tmux session since 2021 without restarting, so technically it counts as battle-tested.",
                    minutes_ago: 19,
                    author_username: "bash-wizard",
                    author_name: "Marcus Bash",
                    project_path: "glue-scripts",
                    project_namespace: "infra/glue-scripts",
                    target_iid: 179,
                    target_title: "chore: promote 'temp_fix_v2_FINAL_REAL.sh' to permanent infrastructure",
                    notes_count: 6,
                },
            ],
            DemoProfile::Kde | DemoProfile::Gnome | DemoProfile::Unified => vec![
                GitLabTodoSpec {
                    id: 9101,
                    action_name: "review_requested",
                    target_type: "MergeRequest",
                    target_url: "https://gitlab.example.com/friday-ops/prod-deploy/-/merge_requests/404",
                    body: "All unit tests pass after I commented out the failing ones. Pizza is on the way.",
                    minutes_ago: 5,
                    author_username: "marcus",
                    author_name: "Marcus Chen",
                    project_path: "prod-deploy",
                    project_namespace: "friday-ops/prod-deploy",
                    target_iid: 404,
                    target_title: "feat: deploy directly to prod at 17:59 on Friday (what could go wrong)",
                    notes_count: 12,
                },
                GitLabTodoSpec {
                    id: 9102,
                    action_name: "mentioned",
                    target_type: "MergeRequest",
                    target_url: "https://gitlab.example.com/infra/glue-scripts/-/merge_requests/179",
                    body: "@elena Nobody knows what line 47 does, but if we delete it DNS stops resolving in three time zones.",
                    minutes_ago: 19,
                    author_username: "linnea",
                    author_name: "Linnea Holm",
                    project_path: "glue-scripts",
                    project_namespace: "infra/glue-scripts",
                    target_iid: 179,
                    target_title: "chore: promote 'temp_fix_v2_FINAL_REAL.sh' to permanent infrastructure",
                    notes_count: 7,
                },
            ],
        }
    }

    fn route_gitlab(&self, req: &HttpRequest, now: DateTime<Utc>) -> Option<HttpResponse> {
        let method = req.method.as_str();
        let path = req.path.as_str();
        let rest = path.strip_prefix("/api/v4/")?;
        let trimmed = rest.trim_end_matches('/');

        let (uid, username, name, version) = self.gitlab_user();

        if method == "GET" && trimmed == "user" {
            return Some(HttpResponse::json_ok(&json!({
                "id": uid,
                "username": username,
                "name": name,
            })));
        }
        if method == "GET" && trimmed == "version" {
            return Some(HttpResponse::json_ok(&json!({ "version": version })));
        }
        if method == "GET" && trimmed == "personal_access_tokens/self" {
            return Some(HttpResponse::json_ok(&json!({
                "scopes": ["api", "read_user"],
            })));
        }
        if method == "GET" && trimmed == "todos" {
            let state_filter = req.query_param("state");
            let state = self.lock_state();
            let items: Vec<Value> = self
                .gitlab_todos()
                .iter()
                .filter_map(|todo| {
                    let current_state = if state.gitlab_done.contains(&todo.id) {
                        "done"
                    } else {
                        "pending"
                    };
                    if let Some(filter) = state_filter
                        && filter != current_state
                    {
                        return None;
                    }
                    Some(json!({
                        "id": todo.id,
                        "state": current_state,
                        "action_name": todo.action_name,
                        "target_type": todo.target_type,
                        "target_url": todo.target_url,
                        "body": todo.body,
                        "updated_at": iso_minutes_ago(now, todo.minutes_ago),
                        "author": {
                            "username": todo.author_username,
                            "name": todo.author_name,
                        },
                        "project": {
                            "path": todo.project_path,
                            "path_with_namespace": todo.project_namespace,
                        },
                        "target": {
                            "iid": todo.target_iid,
                            "title": todo.target_title,
                            "state": "opened",
                            "draft": false,
                            "user_notes_count": todo.notes_count,
                        },
                    }))
                })
                .collect();
            return Some(HttpResponse::json_ok(&Value::Array(items)));
        }

        if method == "POST" && trimmed == "todos/mark_as_done" {
            let mut state = self.lock_state();
            for todo in self.gitlab_todos() {
                state.gitlab_done.insert(todo.id);
            }
            state.bump();
            return Some(HttpResponse::no_content());
        }

        if method == "POST"
            && let Some(id_str) = trimmed
                .strip_prefix("todos/")
                .and_then(|s| s.strip_suffix("/mark_as_done"))
        {
            if let Ok(todo_id) = id_str.parse::<u64>() {
                let mut state = self.lock_state();
                state.gitlab_done.insert(todo_id);
                state.bump();
                return Some(HttpResponse::json_ok(&json!({
                    "id": todo_id,
                    "state": "done",
                })));
            }
            return Some(HttpResponse::json_ok(&json!({ "state": "done" })));
        }

        if method == "GET"
            && let Some(proj_rest) = trimmed.strip_prefix("projects/")
        {
            let segs: Vec<&str> = proj_rest.split('/').collect();
            if segs.len() == 3 {
                let project = percent_decode(segs[0], false);
                let resource = segs[1];
                let iid: u64 = segs[2].parse().unwrap_or(1);
                if resource == "merge_requests" {
                    let matched = self
                        .gitlab_todos()
                        .into_iter()
                        .find(|t| t.target_iid == iid);
                    let (title, web_url, author_u, author_n, notes) = matched.map_or_else(
                        || {
                            (
                                format!("MR !{iid} in {project}"),
                                format!(
                                    "https://gitlab.example.com/{project}/-/merge_requests/{iid}"
                                ),
                                username,
                                name,
                                2,
                            )
                        },
                        |t| {
                            (
                                t.target_title.to_string(),
                                t.target_url.to_string(),
                                t.author_username,
                                t.author_name,
                                t.notes_count,
                            )
                        },
                    );
                    return Some(HttpResponse::json_ok(&json!({
                        "id": 50_000 + iid,
                        "iid": iid,
                        "title": title,
                        "state": "opened",
                        "draft": false,
                        "web_url": web_url,
                        "author": { "username": author_u, "name": author_n },
                        "user_notes_count": notes,
                        "updated_at": iso_minutes_ago(now, 5),
                    })));
                }
                if resource == "issues" {
                    return Some(HttpResponse::json_ok(&json!({
                        "id": 60_000 + iid,
                        "iid": iid,
                        "title": format!("Issue #{iid} in {project}"),
                        "state": "opened",
                        "web_url": format!("https://gitlab.example.com/{project}/-/issues/{iid}"),
                        "author": { "username": username, "name": name },
                        "user_notes_count": 3,
                        "updated_at": iso_minutes_ago(now, 15),
                    })));
                }
            }
        }

        None
    }
}

// ============================================================================
// 3. Bitbucket Data Center (/bbdc/... and unprefixed /rest/api/1.0/... + /plugins/servlet/...)
// ============================================================================

impl DemoState {
    fn bbdc_user(&self) -> (u64, &'static str, &'static str) {
        match self.profile {
            DemoProfile::Gnome => (401, "alice-dev", "Alice Chen"),
            DemoProfile::Kde | DemoProfile::Unified => (401, "elena", "Elena Vance"),
            DemoProfile::Windows => (401, "alice", "Alice Vance"),
        }
    }

    fn bbdc_pr_742(&self, now: DateTime<Utc>, self_approved: bool) -> Value {
        let (_, username, display_name) = self.bbdc_user();
        let (author_name, author_display, reviewers) = match self.profile {
            DemoProfile::Windows => (
                "klaus",
                "Klaus Weber",
                json!([
                    {
                        "user": { "name": "elena", "slug": "elena", "displayName": "Elena Vance" },
                        "status": "APPROVED",
                        "approved": true,
                    },
                    {
                        "user": { "name": "stefan", "slug": "stefan", "displayName": "Stefan Lindner" },
                        "status": if self_approved { "APPROVED" } else { "UNAPPROVED" },
                        "approved": self_approved,
                    },
                ]),
            ),
            DemoProfile::Kde | DemoProfile::Gnome | DemoProfile::Unified => (
                "david",
                "David Edmundson",
                json!([
                    {
                        "user": { "name": "marcus", "slug": "marcus", "displayName": "Marcus Chen" },
                        "status": "APPROVED",
                        "approved": true,
                    },
                    {
                        "user": { "name": "linnea", "slug": "linnea", "displayName": "Linnea Holm" },
                        "status": "NEEDS_WORK",
                        "approved": false,
                    },
                    {
                        "user": { "name": username, "slug": username, "displayName": display_name },
                        "status": if self_approved { "APPROVED" } else { "UNAPPROVED" },
                        "approved": self_approved,
                    },
                ]),
            ),
        };

        json!({
            "id": 742,
            "title": "fix: stop Frankfurt microservice from only working on Tuesdays",
            "description": "Turns out someone hardcoded dayOfWeek == 2 during a 2017 hackathon and left a comment saying 'TODO: remove before prod'.",
            "state": "OPEN",
            "createdDate": epoch_ms_minutes_ago(now, 180),
            "updatedDate": epoch_ms_minutes_ago(now, 24),
            "toRef": {
                "repository": {
                    "slug": "legacy-bus",
                    "project": { "key": "FORGE" },
                    "links": {
                        "self": [{
                            "href": "https://bitbucket.example.com/projects/FORGE/repos/legacy-bus",
                        }],
                    },
                },
            },
            "author": {
                "user": {
                    "name": author_name,
                    "slug": author_name,
                    "displayName": author_display,
                },
            },
            "reviewers": reviewers,
            "links": {
                "self": [{
                    "href": "https://bitbucket.example.com/projects/FORGE/repos/legacy-bus/pull-requests/742",
                }],
            },
        })
    }

    fn route_bitbucket_dc(&self, req: &HttpRequest, now: DateTime<Utc>) -> Option<HttpResponse> {
        let method = req.method.as_str();
        let path = req.path.as_str();
        let normalized = path.strip_prefix("/bbdc").unwrap_or(path);
        let (uid, username, display_name) = self.bbdc_user();

        let attach_headers = |resp: HttpResponse| {
            resp.with_header("X-AUSERNAME", username)
                .with_header("X-AUSERID", uid.to_string())
        };

        if let Some(rest) = normalized.strip_prefix("/rest/api/1.0/") {
            let trimmed = rest.trim_end_matches('/');
            if method == "GET" && trimmed == "application-properties" {
                return Some(attach_headers(HttpResponse::json_ok(&json!({
                    "version": "9.4.1",
                    "displayName": "Bitbucket",
                }))));
            }
            if method == "GET" && trimmed == "users" {
                return Some(attach_headers(HttpResponse::json_ok(&json!({
                    "values": [{
                        "id": uid,
                        "name": username,
                        "slug": username,
                        "displayName": display_name,
                    }],
                    "isLastPage": true,
                    "size": 1,
                    "start": 0,
                    "limit": 25,
                }))));
            }
            if method == "GET"
                && let Some(slug) = trimmed.strip_prefix("users/")
                && !slug.contains('/')
            {
                return Some(attach_headers(HttpResponse::json_ok(&json!({
                    "id": uid,
                    "name": slug,
                    "slug": slug,
                    "displayName": if slug == username { display_name } else { slug },
                }))));
            }
            if method == "GET" && trimmed == "inbox/pull-requests" {
                let approved = self
                    .lock_state()
                    .bbdc_approved
                    .get(&742)
                    .copied()
                    .unwrap_or(false);
                let pr = self.bbdc_pr_742(now, approved);
                return Some(attach_headers(HttpResponse::json_ok(&json!({
                    "values": [pr],
                    "isLastPage": true,
                    "size": 1,
                    "start": 0,
                    "limit": 25,
                }))));
            }

            // `/projects/{key}/repos/{slug}/pull-requests/{id}[/approve]`
            let segs: Vec<&str> = trimmed.split('/').collect();
            if segs.len() >= 6
                && segs[0] == "projects"
                && segs[2] == "repos"
                && segs[4] == "pull-requests"
            {
                let pr_id: u64 = segs[5].parse().unwrap_or(742);
                if segs.len() == 6 && method == "GET" {
                    let approved = self
                        .lock_state()
                        .bbdc_approved
                        .get(&pr_id)
                        .copied()
                        .unwrap_or(false);
                    return Some(attach_headers(HttpResponse::json_ok(
                        &self.bbdc_pr_742(now, approved),
                    )));
                }
                if segs.len() == 7 && segs[6] == "approve" {
                    if method == "POST" {
                        let mut state = self.lock_state();
                        state.bbdc_approved.insert(pr_id, true);
                        state.bump();
                        return Some(attach_headers(HttpResponse::json_ok(&json!({
                            "status": "APPROVED",
                            "approved": true,
                        }))));
                    }
                    if method == "DELETE" {
                        let mut state = self.lock_state();
                        state.bbdc_approved.insert(pr_id, false);
                        state.bump();
                        return Some(attach_headers(HttpResponse::json_ok(&json!({
                            "status": "UNAPPROVED",
                            "approved": false,
                        }))));
                    }
                }
            }
        }

        if let Some(servlet) = normalized.strip_prefix("/plugins/servlet/") {
            if method == "GET" && servlet.trim_end_matches('/') == "applinks/whoami" {
                return Some(attach_headers(HttpResponse::text_ok(username)));
            }
            if method == "GET" {
                return Some(attach_headers(HttpResponse::json_ok(&json!({
                    "status": "ok",
                    "product": "bitbucket-dc",
                    "servlet": servlet,
                    "user": username,
                }))));
            }
        }

        None
    }
}

// ============================================================================
// 4. Sentry API v0 (/api/0/...)
// ============================================================================

impl DemoState {
    fn sentry_user(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self.profile {
            DemoProfile::Gnome => ("42", "alice-dev", "Alice Chen", "alice@prod-ops.dev"),
            DemoProfile::Kde | DemoProfile::Unified => {
                ("42", "elena", "Elena Vance", "elena@prod-ops.dev")
            }
            DemoProfile::Windows => ("303", "alice", "Alice Vance", "alice@compiler.club"),
        }
    }

    fn sentry_issues(&self) -> Vec<SentryIssueSpec> {
        match self.profile {
            DemoProfile::Gnome => vec![SentryIssueSpec {
                id: "90404",
                short_id: "BILL-404",
                title: "NullPointerException: 'undefined' is not a function (again)",
                culprit: "billing::checkout::apply_tiny_css_tweak",
                level: "fatal",
                count: "4040",
                user_count: 418,
                last_seen_mins_ago: 11,
                first_seen_mins_ago: 185,
                project_slug: "billing-service",
            }],
            DemoProfile::Kde => vec![
                SentryIssueSpec {
                    id: "88999",
                    short_id: "AUTH-999",
                    title: "DatabasePoolExhausted: someone ran SELECT * FROM users without LIMIT",
                    culprit: "auth_gateway::admin::export_quick_csv",
                    level: "fatal",
                    count: "2048",
                    user_count: 404,
                    last_seen_mins_ago: 8,
                    first_seen_mins_ago: 120,
                    project_slug: "auth-gateway",
                },
                SentryIssueSpec {
                    id: "88994",
                    short_id: "AUTH-974",
                    title: "RedisTimeout: cache stampede triggered by marketing newsletter",
                    culprit: "auth_gateway::session::hydrate_profile",
                    level: "error",
                    count: "128",
                    user_count: 42,
                    last_seen_mins_ago: 68,
                    first_seen_mins_ago: 240,
                    project_slug: "auth-gateway",
                },
            ],
            DemoProfile::Windows => vec![SentryIssueSpec {
                id: "5501",
                short_id: "BILL-404",
                title: "NullPointerException: 'undefined' is not a function (again)",
                culprit: r#"Triggered 9,842 times since @intern-chad merged "tiny CSS tweak"."#,
                level: "fatal",
                count: "9842",
                user_count: 412,
                last_seen_mins_ago: 8,
                first_seen_mins_ago: 120,
                project_slug: "billing-service",
            }],
            DemoProfile::Unified => vec![
                SentryIssueSpec {
                    id: "90404",
                    short_id: "BILL-404",
                    title: "NullPointerException: 'undefined' is not a function (again)",
                    culprit: "billing::checkout::apply_tiny_css_tweak",
                    level: "fatal",
                    count: "4040",
                    user_count: 418,
                    last_seen_mins_ago: 8,
                    first_seen_mins_ago: 185,
                    project_slug: "billing-service",
                },
                SentryIssueSpec {
                    id: "88999",
                    short_id: "AUTH-999",
                    title: "DatabasePoolExhausted: someone ran SELECT * FROM users without LIMIT",
                    culprit: "auth_gateway::admin::export_quick_csv",
                    level: "fatal",
                    count: "2048",
                    user_count: 404,
                    last_seen_mins_ago: 14,
                    first_seen_mins_ago: 150,
                    project_slug: "auth-gateway",
                },
            ],
        }
    }

    fn serialize_sentry_issue(issue: &SentryIssueSpec, status: &str, now: DateTime<Utc>) -> Value {
        json!({
            "id": issue.id,
            "shortId": issue.short_id,
            "title": issue.title,
            "culprit": issue.culprit,
            "permalink": format!("https://sentry.io/organizations/prod-ops/issues/{}/", issue.id),
            "level": issue.level,
            "status": status,
            "count": issue.count,
            "userCount": issue.user_count,
            "lastSeen": iso_minutes_ago(now, issue.last_seen_mins_ago),
            "firstSeen": iso_minutes_ago(now, issue.first_seen_mins_ago),
            "project": { "slug": issue.project_slug },
        })
    }

    fn route_sentry(&self, req: &HttpRequest, now: DateTime<Utc>) -> Option<HttpResponse> {
        let method = req.method.as_str();
        let trimmed = req.path.trim_end_matches('/');

        if trimmed != "/api/0" && !trimmed.starts_with("/api/0/") {
            return None;
        }

        let (uid, username, name, email) = self.sentry_user();
        let sub = trimmed.strip_prefix("/api/0").unwrap_or("");

        if method == "GET" && sub.is_empty() {
            return Some(HttpResponse::json_ok(&json!({
                "version": "24.12.0",
                "user": {
                    "id": uid,
                    "username": username,
                    "name": name,
                    "email": email,
                },
            })));
        }

        if method == "GET" && sub == "/users/me" {
            return Some(HttpResponse::json_ok(&json!({
                "id": uid,
                "username": username,
                "name": name,
                "email": email,
            })));
        }

        if method == "GET" && sub == "/organizations" {
            return Some(HttpResponse::json_ok(&json!([
                {
                    "slug": "prod-ops",
                    "name": "Prod Ops",
                    "links": {
                        "regionUrl": self.base_url,
                        "organizationUrl": "https://sentry.io/organizations/prod-ops/",
                    },
                }
            ])));
        }

        if let Some(org_rest) = sub.strip_prefix("/organizations/") {
            let segs: Vec<&str> = org_rest.split('/').collect();
            if segs.len() == 2 && segs[1] == "issues" && method == "GET" {
                let only_unresolved = req
                    .query_param("query")
                    .is_some_and(|q| q.contains("is:unresolved"));
                let state = self.lock_state();
                let issues: Vec<Value> = self
                    .sentry_issues()
                    .iter()
                    .filter(|i| !state.sentry_deleted.contains(i.id))
                    .filter_map(|i| {
                        let status = state
                            .sentry_status
                            .get(i.id)
                            .map_or("unresolved", String::as_str);
                        if only_unresolved && status != "unresolved" {
                            return None;
                        }
                        Some(Self::serialize_sentry_issue(i, status, now))
                    })
                    .collect();
                return Some(HttpResponse::json_ok(&Value::Array(issues)));
            }

            if segs.len() == 3 && segs[1] == "issues" {
                let issue_id = segs[2];
                match method {
                    "GET" => {
                        let state = self.lock_state();
                        if state.sentry_deleted.contains(issue_id) {
                            return Some(HttpResponse::not_found(&req.path));
                        }
                        if let Some(issue) =
                            self.sentry_issues().into_iter().find(|i| i.id == issue_id)
                        {
                            let status = state
                                .sentry_status
                                .get(issue.id)
                                .map_or("unresolved", String::as_str);
                            return Some(HttpResponse::json_ok(&Self::serialize_sentry_issue(
                                &issue, status, now,
                            )));
                        }
                        return Some(HttpResponse::not_found(&req.path));
                    }
                    "PUT" => {
                        let parsed: Value =
                            serde_json::from_slice(&req.body).unwrap_or(Value::Null);
                        let new_status = parsed
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("resolved")
                            .to_string();
                        let mut state = self.lock_state();
                        state
                            .sentry_status
                            .insert(issue_id.to_string(), new_status.clone());
                        state.bump();
                        return Some(HttpResponse::json_ok(&json!({
                            "id": issue_id,
                            "status": new_status,
                        })));
                    }
                    "DELETE" => {
                        let mut state = self.lock_state();
                        state.sentry_deleted.insert(issue_id.to_string());
                        state.bump();
                        return Some(HttpResponse::no_content());
                    }
                    _ => {}
                }
            }
        }

        None
    }
}

// ============================================================================
// 5. Gotify Push Relay (/gotify/... AND unprefixed root /current/user, /application, /message)
// ============================================================================

impl DemoState {
    fn gotify_meta(&self) -> (u64, &'static str, &'static str, u64, &'static str) {
        match self.profile {
            DemoProfile::Gnome | DemoProfile::Unified => {
                (7, "homelab-ops", "2.6.1", 12, "Homelab Rack")
            }
            DemoProfile::Kde => (7, "homelab-ops", "2.6.1", 3, "Homelab Rack"),
            DemoProfile::Windows => (404, "homelab-rack", "2.6.0", 1, "Homelab Rack"),
        }
    }

    fn gotify_messages(&self) -> Vec<GotifyMessageSpec> {
        match self.profile {
            DemoProfile::Gnome => vec![GotifyMessageSpec {
                id: 7710,
                appid: 12,
                title: "Living room NAS hit 82°C — free space heater mode activated".to_string(),
                message: "Proxmox fans are audible from the stairwell. Please remove the cat from the exhaust vent.".to_string(),
                priority: 9,
                minutes_ago: 19,
                click_url: Some("https://homelab.example.com/alerts/thermal-82".to_string()),
            }],
            DemoProfile::Kde => vec![
                GotifyMessageSpec {
                    id: 501,
                    appid: 3,
                    title: "Cat walked across mechanical keyboard and force-pushed to main".to_string(),
                    message: "Commit message: 'asdfghjkl;;;;;;;'. Branch protection was temporarily disabled 'for 5 minutes'.".to_string(),
                    priority: 9,
                    minutes_ago: 14,
                    click_url: None,
                },
                GotifyMessageSpec {
                    id: 502,
                    appid: 3,
                    title: "UPS switched to battery during microwave + kettle concurrency bug".to_string(),
                    message: "Estimated runtime: 14 minutes. Kitchen circuit breaker remains undefeated.".to_string(),
                    priority: 4,
                    minutes_ago: 95,
                    click_url: None,
                },
            ],
            DemoProfile::Windows => vec![GotifyMessageSpec {
                id: 701,
                appid: 1,
                title: "Living room NAS hit 82°C — free space heater mode activated".to_string(),
                message: "Proxmox fans audible from the stairwell. Please remove the cat from the exhaust vent.".to_string(),
                priority: 9,
                minutes_ago: 12,
                click_url: None,
            }],
            DemoProfile::Unified => vec![
                GotifyMessageSpec {
                    id: 7710,
                    appid: 12,
                    title: "Living room NAS hit 82°C — free space heater mode activated".to_string(),
                    message: "Proxmox fans are audible from the stairwell. Please remove the cat from the exhaust vent.".to_string(),
                    priority: 9,
                    minutes_ago: 12,
                    click_url: Some("https://homelab.example.com/alerts/thermal-82".to_string()),
                },
                GotifyMessageSpec {
                    id: 501,
                    appid: 12,
                    title: "Cat walked across mechanical keyboard and force-pushed to main".to_string(),
                    message: "Commit message: 'asdfghjkl;;;;;;;'. Branch protection was temporarily disabled 'for 5 minutes'.".to_string(),
                    priority: 8,
                    minutes_ago: 28,
                    click_url: None,
                },
            ],
        }
    }

    fn serialize_gotify_message(msg: &GotifyMessageSpec, now: DateTime<Utc>) -> Value {
        let mut obj = json!({
            "id": msg.id,
            "appid": msg.appid,
            "title": msg.title,
            "message": msg.message,
            "priority": msg.priority,
            "date": iso_minutes_ago(now, msg.minutes_ago),
        });
        if let Some(url) = &msg.click_url
            && let Some(map) = obj.as_object_mut()
        {
            map.insert(
                "extras".to_string(),
                json!({
                    "client::notification": {
                        "click": { "url": url },
                    },
                }),
            );
        }
        obj
    }

    fn route_gotify(&self, req: &HttpRequest, now: DateTime<Utc>) -> Option<HttpResponse> {
        let method = req.method.as_str();
        let trimmed = req.path.trim_end_matches('/');
        let sub = trimmed.strip_prefix("/gotify").unwrap_or(trimmed);
        let (uid, uname, version, app_id, app_name) = self.gotify_meta();

        match (method, sub) {
            ("GET", "/current/user") => Some(HttpResponse::json_ok(&json!({
                "id": uid,
                "name": uname,
            }))),
            ("GET", "/version") => Some(HttpResponse::json_ok(&json!({
                "version": version,
            }))),
            ("GET", "/application") => Some(HttpResponse::json_ok(&json!([
                { "id": app_id, "name": app_name }
            ]))),
            ("GET", "/message") => {
                let state = self.lock_state();
                let mut messages: Vec<Value> = self
                    .gotify_messages()
                    .iter()
                    .chain(state.gotify_extra.iter())
                    .filter(|m| !state.gotify_deleted.contains(&m.id))
                    .map(|m| Self::serialize_gotify_message(m, now))
                    .collect();
                let size = messages.len();
                if let Some(limit) = req
                    .query_param("limit")
                    .and_then(|s| s.parse::<usize>().ok())
                {
                    messages.truncate(limit);
                }
                Some(HttpResponse::json_ok(&json!({
                    "messages": messages,
                    "paging": {
                        "since": 0,
                        "size": size,
                        "limit": 100,
                    },
                })))
            }
            ("POST", "/message") => {
                let parsed: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
                let title = parsed
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Demo Alert")
                    .to_string();
                let message = parsed
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let priority = parsed.get("priority").and_then(Value::as_i64).unwrap_or(5);
                let mut state = self.lock_state();
                let id = state.gotify_next_id;
                state.gotify_next_id = state.gotify_next_id.saturating_add(1);
                let spec = GotifyMessageSpec {
                    id,
                    appid: app_id,
                    title,
                    message,
                    priority,
                    minutes_ago: 0,
                    click_url: None,
                };
                let body = Self::serialize_gotify_message(&spec, now);
                state.gotify_extra.push(spec);
                state.bump();
                Some(HttpResponse::json_ok(&body))
            }
            ("DELETE", "/message") => {
                let mut state = self.lock_state();
                for msg in self.gotify_messages() {
                    state.gotify_deleted.insert(msg.id);
                }
                state.gotify_extra.clear();
                state.bump();
                Some(HttpResponse::json_ok(&json!({})))
            }
            ("DELETE", p) if p.starts_with("/message/") => {
                let id_str = p.trim_start_matches("/message/");
                if let Ok(msg_id) = id_str.parse::<u64>() {
                    let mut state = self.lock_state();
                    state.gotify_deleted.insert(msg_id);
                    state.bump();
                }
                Some(HttpResponse::json_ok(&json!({})))
            }
            _ => None,
        }
    }
}

// ============================================================================
// 6. Atom 1.0 & RSS 2.0 Feeds
// ============================================================================

impl DemoState {
    fn feed_entries(&self) -> Vec<FeedEntrySpec> {
        match self.profile {
            DemoProfile::Gnome => vec![FeedEntrySpec {
                id: "urn:forgecue:demo:rust-2-0",
                title: "Announcing Rust 2.0: borrow checker now critiques your variable names",
                link: "https://devdispatch.example.com/posts/rust-2-0",
                summary: "Variables named 'tmp2' or 'data_final_v3' now fail to compile with helpful life advice.",
                minutes_ago: 47,
                categories: &["rust", "compiler"],
            }],
            DemoProfile::Windows => vec![FeedEntrySpec {
                id: "urn:devdispatch:rust-2-variable-names",
                title: "Announcing Rust 2.0: borrow checker now critiques your variable names",
                link: "https://devdispatch.example.dev/posts/rust-2-variable-names",
                summary: "Variables named 'tmp2' or 'data_final_v3' are now hard compiler errors.",
                minutes_ago: 40,
                categories: &["rust", "compiler-therapy"],
            }],
            DemoProfile::Kde => vec![
                FeedEntrySpec {
                    id: "urn:forgecue:demo:smolgpt-0-9",
                    title: "SmolGPT-12-Params v0.9 released (beats AGI on vibes benchmark)",
                    link: "https://devdispatch.example.com/posts/smolgpt-0-9",
                    summary: "Trained on 3 markdown files and pure optimism. Runs on a smart toaster with 4-bit quantization.",
                    minutes_ago: 42,
                    categories: &["AI", "Benchmarks"],
                },
                FeedEntrySpec {
                    id: "urn:forgecue:demo:rfc-9999",
                    title: "RFC 9999: Deprecating timezones in favor of vibes-based UTC",
                    link: "https://devdispatch.example.com/posts/rfc-9999",
                    summary: "Daylight Saving Time has been marked wontfix following 14,000 duplicate bug reports.",
                    minutes_ago: 150,
                    categories: &["Standards", "Timezones"],
                },
            ],
            DemoProfile::Unified => vec![
                FeedEntrySpec {
                    id: "urn:forgecue:demo:rust-2-0",
                    title: "Announcing Rust 2.0: borrow checker now critiques your variable names",
                    link: "https://devdispatch.example.com/posts/rust-2-0",
                    summary: "Variables named 'tmp2' or 'data_final_v3' now fail to compile with helpful life advice.",
                    minutes_ago: 40,
                    categories: &["rust", "compiler"],
                },
                FeedEntrySpec {
                    id: "urn:forgecue:demo:smolgpt-0-9",
                    title: "SmolGPT-12-Params v0.9 released (beats AGI on vibes benchmark)",
                    link: "https://devdispatch.example.com/posts/smolgpt-0-9",
                    summary: "Trained on 3 markdown files and pure optimism. Runs on a smart toaster with 4-bit quantization.",
                    minutes_ago: 95,
                    categories: &["AI", "Benchmarks"],
                },
            ],
        }
    }

    fn route_feeds(&self, req: &HttpRequest, now: DateTime<Utc>) -> Option<HttpResponse> {
        if req.method != "GET" {
            return None;
        }
        let is_atom = matches!(
            req.path.as_str(),
            "/releases.atom" | "/feed.xml" | "/feed.atom"
        );
        let is_rss = matches!(req.path.as_str(), "/rss.xml" | "/feed.rss");
        if !is_atom && !is_rss {
            return None;
        }

        let version = self.lock_state().version;
        let kind = if is_atom { "atom" } else { "rss" };
        let etag = format!(
            r#"W/"forgecue-feed-{}-{}-v{version}""#,
            kind,
            self.profile.as_str()
        );
        if req.if_none_match_matches(&etag) {
            return Some(HttpResponse::not_modified(&etag));
        }

        let entries = self.feed_entries();
        if is_atom {
            let xml = render_atom_feed(&entries, now);
            Some(
                HttpResponse::xml_ok("application/atom+xml; charset=utf-8", xml)
                    .with_header("ETag", etag),
            )
        } else {
            let xml = render_rss_feed(&entries, now);
            Some(
                HttpResponse::xml_ok("application/rss+xml; charset=utf-8", xml)
                    .with_header("ETag", etag),
            )
        }
    }
}

fn render_atom_feed(entries: &[FeedEntrySpec], now: DateTime<Utc>) -> String {
    let feed_updated = entries.first().map_or_else(
        || iso_minutes_ago(now, 40),
        |e| iso_minutes_ago(now, e.minutes_ago),
    );
    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <feed xmlns=\"http://www.w3.org/2005/Atom\">\n\
           <title>Dev Dispatch</title>\n\
           <id>urn:forgecue:demo:dev-dispatch</id>\n\
           <updated>{feed_updated}</updated>\n\
           <link href=\"https://devdispatch.example.com/\" rel=\"alternate\"/>\n"
    );
    for entry in entries {
        let updated = iso_minutes_ago(now, entry.minutes_ago);
        let _ = writeln!(xml, "  <entry>");
        let _ = writeln!(xml, "    <title>{}</title>", xml_escape(entry.title));
        let _ = writeln!(xml, "    <id>{}</id>", xml_escape(entry.id));
        let _ = writeln!(xml, "    <updated>{updated}</updated>");
        let _ = writeln!(xml, "    <author><name>Dev Dispatch</name></author>");
        let _ = writeln!(
            xml,
            "    <link href=\"{}\" rel=\"alternate\"/>",
            xml_escape(entry.link)
        );
        let _ = writeln!(xml, "    <summary>{}</summary>", xml_escape(entry.summary));
        for cat in entry.categories {
            let _ = writeln!(xml, "    <category term=\"{}\"/>", xml_escape(cat));
        }
        let _ = writeln!(xml, "  </entry>");
    }
    xml.push_str("</feed>\n");
    xml
}

fn render_rss_feed(entries: &[FeedEntrySpec], now: DateTime<Utc>) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <rss version=\"2.0\">\n\
           <channel>\n\
             <title>Dev Dispatch</title>\n\
             <link>https://devdispatch.example.com/</link>\n\
             <description>ForgeCue demo syndication feed</description>\n",
    );
    for entry in entries {
        let pub_date = (now - Duration::minutes(entry.minutes_ago)).to_rfc2822();
        let _ = writeln!(xml, "    <item>");
        let _ = writeln!(xml, "      <title>{}</title>", xml_escape(entry.title));
        let _ = writeln!(
            xml,
            "      <guid isPermaLink=\"false\">{}</guid>",
            xml_escape(entry.id)
        );
        let _ = writeln!(xml, "      <link>{}</link>", xml_escape(entry.link));
        let _ = writeln!(xml, "      <pubDate>{pub_date}</pubDate>");
        let _ = writeln!(
            xml,
            "      <description>{}</description>",
            xml_escape(entry.summary)
        );
        for cat in entry.categories {
            let _ = writeln!(xml, "      <category>{}</category>", xml_escape(cat));
        }
        let _ = writeln!(xml, "    </item>");
    }
    xml.push_str("  </channel>\n</rss>\n");
    xml
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn iso_minutes_ago(now: DateTime<Utc>, minutes: i64) -> String {
    (now - Duration::minutes(minutes)).to_rfc3339()
}

fn epoch_ms_minutes_ago(now: DateTime<Utc>, minutes: i64) -> i64 {
    (now - Duration::minutes(minutes)).timestamp_millis()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use std::collections::HashMap;

    use super::*;

    fn req(method: &str, path: &str, body: Vec<u8>) -> HttpRequest {
        HttpRequest {
            method: method.to_string(),
            path: path.to_string(),
            query: Vec::new(),
            headers: HashMap::new(),
            body,
        }
    }

    #[test]
    fn xml_escape_escapes_all_reserved_entities() {
        assert_eq!(
            xml_escape(r#"<tag attr="a" & 'b'>"#),
            "&lt;tag attr=&quot;a&quot; &amp; &apos;b&apos;&gt;"
        );
    }

    #[test]
    fn single_node_graphql_and_additional_mutations_work() {
        let state = DemoState::new(
            DemoProfile::Windows,
            "http://127.0.0.1:4242".to_string(),
            4242,
        );

        // Unindexed GraphQL variables
        let gql = state.route(&req(
            "POST",
            "/graphql",
            br#"{"variables":{"owner":"compiler-club","name":"borrow-therapy","number":1337}}"#
                .to_vec(),
        ));
        assert_eq!(gql.status, 200);
        let parsed: Value = serde_json::from_slice(&gql.body).expect("json");
        assert_eq!(
            parsed["data"]["repository"]["pullRequest"]["reviewDecision"],
            "CHANGES_REQUESTED"
        );

        // Bitbucket DC approve / unapprove mutation
        let approve = state.route(&req(
            "POST",
            "/bbdc/rest/api/1.0/projects/FORGE/repos/legacy-bus/pull-requests/742/approve",
            Vec::new(),
        ));
        assert_eq!(approve.status, 200);
        let unapprove = state.route(&req(
            "DELETE",
            "/rest/api/1.0/projects/FORGE/repos/legacy-bus/pull-requests/742/approve",
            Vec::new(),
        ));
        assert_eq!(unapprove.status, 200);

        // GitHub PUT /notifications marks all read
        let mark_all = state.route(&req("PUT", "/notifications", Vec::new()));
        assert_eq!(mark_all.status, 205);

        // GitLab bulk mark_as_done
        let gl_all = state.route(&req("POST", "/api/v4/todos/mark_as_done", Vec::new()));
        assert_eq!(gl_all.status, 204);

        // Sentry DELETE removes issue
        let sentry_del = state.route(&req(
            "DELETE",
            "/api/0/organizations/prod-ops/issues/5501/",
            Vec::new(),
        ));
        assert_eq!(sentry_del.status, 204);
        let sentry_get = state.route(&req(
            "GET",
            "/api/0/organizations/prod-ops/issues/5501/",
            Vec::new(),
        ));
        assert_eq!(sentry_get.status, 404);

        // Gotify bulk DELETE clears messages
        let gotify_clear = state.route(&req("DELETE", "/message", Vec::new()));
        assert_eq!(gotify_clear.status, 200);
        let gotify_list = state.route(&req("GET", "/gotify/message", Vec::new()));
        let gotify_json: Value = serde_json::from_slice(&gotify_list.body).expect("json");
        assert_eq!(
            gotify_json["messages"].as_array().expect("messages").len(),
            0
        );
    }
}
