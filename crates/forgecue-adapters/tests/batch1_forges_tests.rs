//! Contract tests for Class A Forge & Review adapters:
//! Gitee, GitCode, Hugging Face Hub, and Gerrit Code Review.
#![allow(clippy::expect_used)]

use base64::Engine as _;
use chrono::{Timelike as _, Utc};
use forgecue_adapters::{
    AuthVerifyRequest, ForgeAdapter, ForgeHttpClient, GerritAdapter, GitCodeAdapter, GiteeAdapter,
    HuggingFaceAdapter, ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth,
    RetryPolicy, UrlResolveIntent, default_registry,
};
use forgecue_models::{
    Account, AccountId, AuthMethod, ErrorKind, ForgeKind, NotificationReason, PlatformKind,
    SubjectState, SubjectType, UserType,
};
use secrecy::SecretString;
use serde_json::json;
use tokio_util::sync::CancellationToken;
use url::Url;
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn fast_http() -> ForgeHttpClient {
    ForgeHttpClient::new(RetryPolicy {
        max_retries: 1,
        base_delay: std::time::Duration::from_millis(10),
        max_delay: std::time::Duration::from_millis(50),
    })
    .expect("http client")
}

fn default_list_opts() -> ListNotificationsOptions {
    ListNotificationsOptions {
        fetch_all_pages: true,
        fetch_read: false,
        participating: false,
        max_pages: 5,
        if_none_match: None,
        if_modified_since: None,
    }
}

fn make_account(
    forge: ForgeKind,
    hostname: &str,
    info: forgecue_adapters::AuthenticatedAccountInfo,
    username: Option<String>,
) -> Account {
    Account {
        id: AccountId::generate(
            &forge,
            hostname,
            &info.user.id,
            AuthMethod::PersonalAccessToken,
        ),
        forge,
        method: AuthMethod::PersonalAccessToken,
        platform: info.platform,
        hostname: hostname.to_string(),
        version: info.version,
        client_id: None,
        username,
        cli_identity: None,
        user: info.user,
        scopes: info.scopes,
        credential_generation: 1,
        position: 0,
        created_at: Utc::now(),
        last_refreshed_at: None,
        delivery_policy: None,
    }
}

#[test]
fn default_registry_registers_batch1_forge_adapters() {
    let reg = default_registry(&fast_http());
    for kind in [
        ForgeKind::Gitee,
        ForgeKind::GitCode,
        ForgeKind::HuggingFace,
        ForgeKind::Gerrit,
    ] {
        let adapter = reg.get(&kind).expect("registered adapter");
        assert_eq!(adapter.forge_kind(), kind);
    }
}

#[tokio::test]
async fn gitee_adapter_auth_pagination_mark_read_205_errors_and_security() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/api/v5/", server.uri())).expect("base url");
    let adapter = GiteeAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();
    let auth = ResolvedAuth::Token(SecretString::from("gitee_secret_token_abc123"));

    // 1. Authenticated user via Bearer header (never access_token query param)
    Mock::given(method("GET"))
        .and(path("/api/v5/user"))
        .and(header("authorization", "Bearer gitee_secret_token_abc123"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 9001,
            "login": "linus_cn",
            "name": "Linus CN",
            "avatar_url": "https://gitee.com/assets/avatar.png",
            "html_url": "https://gitee.com/linus_cn"
        })))
        .mount(&server)
        .await;

    let cloud_info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Gitee,
                hostname: "gitee.com".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: auth.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("cloud user");
    assert_eq!(cloud_info.user.id, "9001");
    assert_eq!(cloud_info.user.login, "linus_cn");
    assert_eq!(cloud_info.platform, PlatformKind::GiteeCloud);

    let ent_info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Gitee,
                hostname: "https://gitee.enterprise.corp".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: auth.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("enterprise user");
    assert_eq!(ent_info.platform, PlatformKind::GiteeEnterprise);

    let account = make_account(ForgeKind::Gitee, "gitee.com", cloud_info, None);

    // 2. Paginated { total_count, list } across 2 pages
    Mock::given(method("GET"))
        .and(path("/api/v5/notifications/threads"))
        .and(header("authorization", "Bearer gitee_secret_token_abc123"))
        .and(query_param("page", "1"))
        .and(query_param("per_page", "100"))
        .and(query_param("unread", "true"))
        .and(query_param("participating", "true"))
        .and(query_param("type", "all"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "total_count": 2,
            "list": [
                {
                    "id": 101,
                    "content": "Alice mentioned you",
                    "type": "referer",
                    "unread": true,
                    "updated_at": "2026-12-24T08:00:00+08:00",
                    "url": "https://gitee.com/api/v5/notifications/threads/101",
                    "html_url": "https://gitee.com/acme/core/pulls/42",
                    "actor": {
                        "login": "alice",
                        "name": "Alice",
                        "avatar_url": "https://gitee.com/avatars/alice.png",
                        "html_url": "https://gitee.com/alice",
                        "type": "User"
                    },
                    "repository": {
                        "name": "core",
                        "full_name": "acme/core",
                        "html_url": "https://gitee.com/acme/core",
                        "owner": {
                            "login": "acme",
                            "avatar_url": "https://gitee.com/avatars/acme.png"
                        }
                    },
                    "subject": {
                        "title": "Fix zero-copy parser",
                        "url": "https://gitee.com/api/v5/repos/acme/core/pulls/42",
                        "latest_comment_url": null,
                        "type": "PullRequest"
                    }
                }
            ]
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/api/v5/notifications/threads"))
        .and(query_param("page", "2"))
        .and(query_param("per_page", "100"))
        .and(query_param("unread", "true"))
        .and(query_param("participating", "true"))
        .and(query_param("type", "all"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "total_count": 2,
            "list": [
                {
                    "id": 102,
                    "content": "Fallback title from content",
                    "type": "event",
                    "unread": true,
                    "updated_at": "2026-12-24T09:00:00+08:00",
                    "html_url": "https://gitee.com/acme/core/issues/I9XYZ",
                    "repository": {
                        "name": "core",
                        "full_name": "acme/core",
                        "html_url": "https://gitee.com/acme/core"
                    },
                    "subject": null
                }
            ]
        })))
        .mount(&server)
        .await;

    let mut opts = default_list_opts();
    opts.participating = true;
    let outcome = adapter
        .list_notifications(&account, &auth, &opts, &cancel)
        .await
        .expect("list notifications");

    let notifications = match outcome {
        ListNotificationsOutcome::Fetched { notifications, .. } => notifications,
        ListNotificationsOutcome::NotModified { .. } => panic!("expected fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };
    assert_eq!(notifications.len(), 2);
    assert_eq!(notifications[0].id, "101");
    assert_eq!(notifications[0].reason, NotificationReason::Mention);
    assert_eq!(
        notifications[0].subject.subject_type,
        SubjectType::PullRequest
    );
    assert_eq!(notifications[0].subject.number, Some(42));
    assert_eq!(
        notifications[0]
            .subject
            .user
            .as_ref()
            .map(|u| u.login.as_str()),
        Some("alice")
    );
    assert_eq!(notifications[1].id, "102");
    assert_eq!(notifications[1].reason, NotificationReason::Subscribed);
    assert_eq!(
        notifications[1].subject.title,
        "Fallback title from content"
    );

    // Verify resolve_notification_url
    let resolved = adapter
        .resolve_notification_url(
            &account,
            &auth,
            &notifications[0],
            UrlResolveIntent::Open,
            &cancel,
        )
        .await
        .expect("resolve url");
    assert_eq!(resolved.as_str(), "https://gitee.com/acme/core/pulls/42");

    // 3. Single PATCH returning HTTP 205 Reset Content (empty body)
    Mock::given(method("PATCH"))
        .and(path("/api/v5/notifications/threads/101"))
        .and(header("authorization", "Bearer gitee_secret_token_abc123"))
        .respond_with(ResponseTemplate::new(205))
        .expect(1)
        .mount(&server)
        .await;

    let single_res = adapter
        .mark_as_read(&account, &auth, &["101".to_string()], &cancel)
        .await;
    assert_eq!(single_res.len(), 1);
    assert!(single_res[0].result.is_ok());

    // 4. Batch PUT with {"ids": "101,102"} returning HTTP 205 Reset Content
    Mock::given(method("PUT"))
        .and(path("/api/v5/notifications/threads"))
        .and(header("content-type", "application/json"))
        .and(body_json(json!({ "ids": "101,102" })))
        .respond_with(ResponseTemplate::new(205))
        .expect(1)
        .mount(&server)
        .await;

    let batch_res = adapter
        .mark_as_done(
            &account,
            &auth,
            &["101".to_string(), "102".to_string()],
            &cancel,
        )
        .await;
    assert_eq!(batch_res.len(), 2);
    assert!(batch_res.iter().all(|o| o.result.is_ok()));

    // 5. Path traversal rejection on both single and batch
    let trav_single = adapter
        .mark_as_read(
            &account,
            &auth,
            &["../../repos/victim".to_string()],
            &cancel,
        )
        .await;
    assert_eq!(
        trav_single[0]
            .result
            .as_ref()
            .expect_err("must reject")
            .kind,
        ErrorKind::Validation
    );

    let trav_batch = adapter
        .mark_as_read(
            &account,
            &auth,
            &["../evil".to_string(), "102?x=1".to_string()],
            &cancel,
        )
        .await;
    assert!(
        trav_batch
            .iter()
            .all(|o| o.result.as_ref().expect_err("invalid").kind == ErrorKind::Validation)
    );

    // 6. HTTP 401 -> BadCredentials
    let bad_auth = ResolvedAuth::Token(SecretString::from("expired_token"));
    Mock::given(method("GET"))
        .and(path("/api/v5/user"))
        .and(header("authorization", "Bearer expired_token"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let err = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Gitee,
                hostname: "gitee.com".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: bad_auth,
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect_err("401");
    assert_eq!(err.kind, ErrorKind::BadCredentials);

    // 7. Unsubscribe unsupported & account_web_urls
    let unsub = adapter.unsubscribe(&account, &auth, "101", &cancel).await;
    assert_eq!(
        unsub.expect_err("unsupported").kind,
        ErrorKind::UnsupportedCapability
    );

    let urls = adapter.account_web_urls(&account);
    assert_eq!(
        urls.profile.as_ref().map(Url::as_str),
        Some("https://gitee.com/linus_cn")
    );
    assert_eq!(
        urls.pat_settings.as_ref().map(Url::as_str),
        Some("https://gitee.com/profile/personal_access_tokens")
    );
    assert_eq!(
        urls.issues.as_ref().map(Url::as_str),
        Some("https://gitee.com/dashboard/issues")
    );
    assert_eq!(
        urls.pull_requests.as_ref().map(Url::as_str),
        Some("https://gitee.com/dashboard/pull_requests")
    );
    assert_eq!(
        urls.notifications.as_ref().map(Url::as_str),
        Some("https://gitee.com/notifications")
    );
}

#[tokio::test]
async fn gitcode_adapter_auth_pagination_html_strip_local_read_only_and_repo_batching() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/api/v5/", server.uri())).expect("base url");
    let adapter = GitCodeAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();
    let auth = ResolvedAuth::Token(SecretString::from("gitcode_pat_xyz789"));

    // 1. 24-hex string user ID
    Mock::given(method("GET"))
        .and(path("/api/v5/user"))
        .and(header("authorization", "Bearer gitcode_pat_xyz789"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "5f8d0d55b54764421b7156c9",
            "login": "dev_gc",
            "name": "GitCode Dev",
            "avatar_url": "https://cdn.gitcode.com/avatars/dev.png",
            "html_url": "https://gitcode.com/dev_gc"
        })))
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::GitCode,
                hostname: "gitcode.com".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: auth.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("gitcode user");
    assert_eq!(info.user.id, "5f8d0d55b54764421b7156c9");
    assert_eq!(info.user.login, "dev_gc");
    assert_eq!(info.platform, PlatformKind::GitCode);

    let account = make_account(ForgeKind::GitCode, "gitcode.com", info, None);

    // 2. Paginated { total, list } with repo items + system item (repository: null) + HTML content
    Mock::given(method("GET"))
        .and(path("/api/v5/notifications"))
        .and(query_param("page", "1"))
        .and(query_param("per_page", "100"))
        .and(query_param("state", "unread"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "total": 4,
            "list": [
                {
                    "id": "n-1",
                    "content": "<a href=\"/bob\">Bob</a> opened <b>PR #18</b> &amp; requested review",
                    "type": "pull_request",
                    "unread": true,
                    "created_at": "2026-12-24T11:30:00Z",
                    "html_url": "https://gitcode.com/org-a/repo-1/merge_requests/18",
                    "actor": { "id": "u1", "login": "bob", "avatar_url": "https://cdn.gitcode.com/bob.png" },
                    "repository": {
                        "id": "r1",
                        "full_name": "org-a/repo-1",
                        "human_name": "Org A / Repo 1",
                        "url": "https://gitcode.com/org-a/repo-1"
                    }
                },
                {
                    "id": "n-2",
                    "content": "Mentioned in <i>issue #9</i>",
                    "type": "mention",
                    "unread": true,
                    "created_at": "2026-12-24T11:35:00Z",
                    "html_url": "https://gitcode.com/org-a/repo-1/issues/9",
                    "repository": {
                        "id": "r1",
                        "full_name": "org-a/repo-1",
                        "url": "https://gitcode.com/org-a/repo-1"
                    }
                }
            ]
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/api/v5/notifications"))
        .and(query_param("page", "2"))
        .and(query_param("per_page", "100"))
        .and(query_param("state", "unread"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "total": 4,
            "list": [
                {
                    "id": "n-3",
                    "content": "CI pipeline failed on main",
                    "type": "pipeline_alert",
                    "unread": true,
                    "created_at": "2026-12-24T11:40:00Z",
                    "html_url": "https://gitcode.com/org-b/repo-2/pipelines/55",
                    "repository": {
                        "id": "r2",
                        "full_name": "org-b/repo-2",
                        "url": "https://gitcode.com/org-b/repo-2"
                    }
                },
                {
                    "id": "sys-1",
                    "content": "<p>Scheduled maintenance</p><p>tonight</p>",
                    "type": "system",
                    "unread": true,
                    "created_at": "2026-12-24T12:00:00Z",
                    "html_url": "https://gitcode.com/notifications",
                    "repository": null
                }
            ]
        })))
        .mount(&server)
        .await;

    let fetched = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect("list gitcode");
    let items = match fetched {
        ListNotificationsOutcome::Fetched { notifications, .. } => notifications,
        ListNotificationsOutcome::NotModified { .. } => panic!("expected fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };
    assert_eq!(items.len(), 4);

    // HTML stripped & created_at parsed
    assert_eq!(
        items[0].subject.title,
        "Bob opened PR #18 & requested review"
    );
    assert_eq!(items[0].subject.subject_type, SubjectType::PullRequest);
    assert_eq!(items[0].subject.number, Some(18));
    assert_eq!(
        items[0].updated_at.to_rfc3339(),
        "2026-12-24T11:30:00+00:00"
    );
    assert!(items[0].forge_metadata.is_none());

    assert_eq!(items[1].reason, NotificationReason::Mention);
    assert_eq!(items[1].subject.title, "Mentioned in issue #9");

    assert_eq!(items[2].subject.subject_type, SubjectType::WorkflowRun);
    assert_eq!(items[2].reason, NotificationReason::CiActivity);

    // System notification has repository = "gitcode" + local_read_only metadata
    assert_eq!(items[3].repository.full_name, "gitcode");
    assert_eq!(items[3].subject.title, "Scheduled maintenance tonight");
    assert_eq!(items[3].subject.subject_type, SubjectType::Message);
    assert_eq!(items[3].reason, NotificationReason::Broadcast);
    assert_eq!(
        items[3]
            .forge_metadata
            .as_ref()
            .and_then(|m| m.get("local_read_only"))
            .and_then(serde_json::Value::as_bool),
        Some(true)
    );

    // 3. Repo-grouped mark_notifications_read (batches org-a/repo-1 and org-b/repo-2, skips sys-1)
    Mock::given(method("PUT"))
        .and(path("/api/v5/repos/org-a/repo-1/notifications"))
        .and(query_param("ids", "n-1,n-2"))
        .and(header("authorization", "Bearer gitcode_pat_xyz789"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("PUT"))
        .and(path("/api/v5/repos/org-b/repo-2/notifications"))
        .and(query_param("ids", "n-3"))
        .and(header("authorization", "Bearer gitcode_pat_xyz789"))
        .respond_with(ResponseTemplate::new(200))
        .expect(2)
        .mount(&server)
        .await;

    let outcomes = adapter
        .mark_notifications_read(&account, &auth, &items, &cancel)
        .await;
    assert_eq!(outcomes.len(), 4);
    assert!(outcomes.iter().all(|o| o.result.is_ok()));

    // 4. Bare mark_as_read without repo context returns UnsupportedCapability
    let bare_read = adapter
        .mark_as_read(&account, &auth, &["n-1".to_string()], &cancel)
        .await;
    assert_eq!(
        bare_read[0].result.as_ref().expect_err("unsupported").kind,
        ErrorKind::UnsupportedCapability
    );

    // 4b. mark_notifications_done delegates to repo-grouped mark_notifications_read
    let done_outcomes = adapter
        .mark_notifications_done(&account, &auth, &items[2..4], &cancel)
        .await;
    assert_eq!(done_outcomes.len(), 2);
    assert!(done_outcomes.iter().all(|o| o.result.is_ok()));

    // 4c. Path traversal rejection on GitCode notification ID
    let mut evil_notif = items[0].clone();
    evil_notif.id = "../../evil".to_string();
    let evil_outcomes = adapter
        .mark_notifications_read(&account, &auth, &[evil_notif], &cancel)
        .await;
    assert_eq!(
        evil_outcomes[0]
            .result
            .as_ref()
            .expect_err("traversal")
            .kind,
        ErrorKind::Validation
    );

    // 4d. Unsubscribe unsupported
    assert_eq!(
        adapter
            .unsubscribe(&account, &auth, "n-1", &cancel)
            .await
            .expect_err("unsupported")
            .kind,
        ErrorKind::UnsupportedCapability
    );

    // 5. Account web URLs
    let urls = adapter.account_web_urls(&account);
    assert_eq!(
        urls.settings.as_ref().map(Url::as_str),
        Some("https://gitcode.com/setting/token-classic")
    );
    assert_eq!(
        urls.notifications.as_ref().map(Url::as_str),
        Some("https://gitcode.com/notifications")
    );
}

#[tokio::test]
async fn huggingface_adapter_whoami_variants_pagination_read_and_done() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/api/", server.uri())).expect("base url");
    let adapter = HuggingFaceAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();
    let auth = ResolvedAuth::Token(SecretString::from("hf_test_token_12345"));

    // 1. /api/whoami-v2 with relative avatarUrl normalization
    Mock::given(method("GET"))
        .and(path("/api/whoami-v2"))
        .and(header("authorization", "Bearer hf_test_token_12345"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "65a1b2c3d4e5f60718293a4b",
            "name": "ml_researcher",
            "fullname": "ML Researcher",
            "avatarUrl": "/avatars/ml_researcher.png"
        })))
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::HuggingFace,
                hostname: "huggingface.co".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: auth.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("whoami");
    assert_eq!(info.user.login, "ml_researcher");
    assert_eq!(
        info.user.avatar_url.as_ref().map(Url::as_str),
        Some("https://huggingface.co/avatars/ml_researcher.png")
    );
    assert_eq!(info.platform, PlatformKind::HuggingFaceHub);

    let account = make_account(ForgeKind::HuggingFace, "huggingface.co", info, None);

    // 2. 0-indexed pagination across p=0 and p=1 covering ALL 4 variants (repo model/dataset/space, paper, post, community_blog)
    Mock::given(method("GET"))
        .and(path("/api/notifications"))
        .and(query_param("p", "0"))
        .and(query_param("readStatus", "unread"))
        .and(query_param("mention", "all"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "start": 0,
            "count": { "view": 6, "unread": 6, "all": 12 },
            "notifications": [
                {
                    "type": "repo",
                    "read": false,
                    "updatedAt": "2026-12-24T10:00:00.000Z",
                    "mentioned": true,
                    "repo": { "name": "meta-llama/Llama-3", "type": "model" },
                    "discussion": {
                        "num": 42,
                        "title": "Add quantized weights",
                        "status": "open",
                        "id": "676000000000000000000001",
                        "isPullRequest": true,
                        "participating": [{ "user": "alice", "avatar": "/avatars/alice.png" }]
                    }
                },
                {
                    "type": "repo",
                    "read": false,
                    "updatedAt": "2026-12-24T10:05:00.000Z",
                    "repo": { "name": "open-data/benchmarks", "type": "dataset" },
                    "discussion": {
                        "num": 7,
                        "title": "Clarify split licensing",
                        "status": "draft",
                        "id": "676000000000000000000002",
                        "isPullRequest": false,
                        "participating": [{ "user": "bob", "avatar": "https://cdn-avatars.huggingface.co/bob.jpg" }]
                    }
                },
                {
                    "type": "repo",
                    "read": false,
                    "updatedAt": "2026-12-24T10:10:00.000Z",
                    "repo": { "name": "gradio/chat-demo", "type": "space" },
                    "discussion": {
                        "num": 3,
                        "title": "Upgrade SDK version",
                        "status": "merged",
                        "id": "676000000000000000000003",
                        "isPullRequest": true,
                        "participating": []
                    }
                }
            ]
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/api/notifications"))
        .and(query_param("p", "1"))
        .and(query_param("readStatus", "unread"))
        .and(query_param("mention", "all"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "start": 3,
            "count": { "view": 6, "unread": 6, "all": 12 },
            "notifications": [
                {
                    "type": "paper",
                    "read": false,
                    "updatedAt": "2026-12-24T10:15:00.000Z",
                    "paper": { "_id": "2401.12345", "title": "Efficient Attention Kernels" },
                    "paperDiscussion": {
                        "id": "676000000000000000000004",
                        "paperId": "2401.12345",
                        "participating": [{ "user": "carol", "avatar": "/avatars/carol.png" }]
                    }
                },
                {
                    "type": "post",
                    "read": false,
                    "updatedAt": "2026-12-24T10:20:00.000Z",
                    "post": {
                        "id": "676000000000000000000005",
                        "slug": "99887766",
                        "authorName": "dave",
                        "title": "New benchmark results",
                        "participating": [{ "user": "eve", "avatar": null }]
                    }
                },
                {
                    "type": "community_blog",
                    "read": false,
                    "updatedAt": "2026-12-24T10:25:00.000Z",
                    "blog": {
                        "id": "676000000000000000000006",
                        "slug": "rust-candle-guide",
                        "title": "Running models in Rust with Candle",
                        "authorName": "frank",
                        "participating": []
                    }
                }
            ]
        })))
        .mount(&server)
        .await;

    let fetched = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect("list hf");
    let items = match fetched {
        ListNotificationsOutcome::Fetched { notifications, .. } => notifications,
        ListNotificationsOutcome::NotModified { .. } => panic!("expected fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };
    assert_eq!(items.len(), 6);

    // Repo model PR
    assert_eq!(items[0].id, "676000000000000000000001");
    assert_eq!(items[0].subject.subject_type, SubjectType::PullRequest);
    assert_eq!(items[0].subject.state, Some(SubjectState::Open));
    assert_eq!(items[0].subject.number, Some(42));
    assert_eq!(items[0].reason, NotificationReason::Mention);
    assert_eq!(
        items[0].subject.html_url.as_ref().map(Url::as_str),
        Some("https://huggingface.co/meta-llama/Llama-3/discussions/42")
    );
    assert_eq!(
        items[0]
            .subject
            .user
            .as_ref()
            .and_then(|u| u.avatar_url.as_ref())
            .map(Url::as_str),
        Some("https://huggingface.co/avatars/alice.png")
    );

    // Repo dataset discussion
    assert_eq!(items[1].subject.subject_type, SubjectType::Discussion);
    assert_eq!(items[1].subject.state, Some(SubjectState::Draft));
    assert_eq!(
        items[1].subject.html_url.as_ref().map(Url::as_str),
        Some("https://huggingface.co/datasets/open-data/benchmarks/discussions/7")
    );

    // Repo space PR
    assert_eq!(items[2].subject.subject_type, SubjectType::PullRequest);
    assert_eq!(items[2].subject.state, Some(SubjectState::Merged));
    assert_eq!(
        items[2].subject.html_url.as_ref().map(Url::as_str),
        Some("https://huggingface.co/spaces/gradio/chat-demo/discussions/3")
    );

    // Paper
    assert_eq!(items[3].id, "676000000000000000000004");
    assert_eq!(items[3].subject.subject_type, SubjectType::Discussion);
    assert_eq!(
        items[3].subject.html_url.as_ref().map(Url::as_str),
        Some("https://huggingface.co/papers/2401.12345")
    );

    // Post
    assert_eq!(items[4].id, "676000000000000000000005");
    assert_eq!(items[4].subject.subject_type, SubjectType::Discussion);
    assert_eq!(
        items[4].subject.html_url.as_ref().map(Url::as_str),
        Some("https://huggingface.co/posts/dave/99887766")
    );

    // Community blog
    assert_eq!(items[5].id, "676000000000000000000006");
    assert_eq!(items[5].subject.subject_type, SubjectType::Discussion);
    assert_eq!(
        items[5].subject.html_url.as_ref().map(Url::as_str),
        Some("https://huggingface.co/blog/frank/rust-candle-guide")
    );

    // 3. POST /api/notifications/mark-as-read
    Mock::given(method("POST"))
        .and(path("/api/notifications/mark-as-read"))
        .and(header("content-type", "application/json"))
        .and(body_json(json!({
            "discussionIds": ["676000000000000000000001", "676000000000000000000002"],
            "read": true
        })))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;

    let read_res = adapter
        .mark_as_read(
            &account,
            &auth,
            &[
                "676000000000000000000001".to_string(),
                "676000000000000000000002".to_string(),
            ],
            &cancel,
        )
        .await;
    assert!(read_res.iter().all(|o| o.result.is_ok()));

    // 4. DELETE /api/notifications
    Mock::given(method("DELETE"))
        .and(path("/api/notifications"))
        .and(header("content-type", "application/json"))
        .and(body_json(json!({
            "discussionIds": ["676000000000000000000003"]
        })))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;

    let done_res = adapter
        .mark_as_done(
            &account,
            &auth,
            &["676000000000000000000003".to_string()],
            &cancel,
        )
        .await;
    assert!(done_res.iter().all(|o| o.result.is_ok()));

    // 4b. Path traversal rejection & unsubscribe unsupported
    let bad_hf = adapter
        .mark_as_read(&account, &auth, &["../evil".to_string()], &cancel)
        .await;
    assert_eq!(
        bad_hf[0].result.as_ref().expect_err("traversal").kind,
        ErrorKind::Validation
    );
    assert_eq!(
        adapter
            .unsubscribe(&account, &auth, "676000000000000000000001", &cancel)
            .await
            .expect_err("unsupported")
            .kind,
        ErrorKind::UnsupportedCapability
    );

    // 5. Account web URLs
    let urls = adapter.account_web_urls(&account);
    assert_eq!(
        urls.profile.as_ref().map(Url::as_str),
        Some("https://huggingface.co/ml_researcher")
    );
    assert_eq!(
        urls.settings.as_ref().map(Url::as_str),
        Some("https://huggingface.co/settings/tokens")
    );
    assert!(urls.issues.is_none());
    assert!(urls.pull_requests.is_none());
    assert_eq!(
        urls.notifications.as_ref().map(Url::as_str),
        Some("https://huggingface.co/notifications")
    );
    assert_eq!(
        urls.pat_settings.as_ref().map(Url::as_str),
        Some("https://huggingface.co/settings/tokens")
    );
}

#[tokio::test]
async fn gerrit_adapter_xssi_pagination_timestamps_attention_delete_auth_and_context_path() {
    let server = MockServer::start().await;
    let context_base = Url::parse(&format!("{}/r/", server.uri())).expect("base url");
    let adapter = GerritAdapter::with_base_url_override(fast_http(), context_base);
    let cancel = CancellationToken::new();

    let basic_auth = ResolvedAuth::Basic {
        username: "jdoe".to_string(),
        token: SecretString::from("http_pass_secret"),
    };
    let expected_basic = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode("jdoe:http_pass_secret")
    );

    // 1. XSSI-prefixed /r/a/accounts/self and /r/a/config/server/version
    Mock::given(method("GET"))
        .and(path("/r/a/accounts/self"))
        .and(header("authorization", expected_basic.as_str()))
        .and(header("accept", "application/json"))
        .respond_with(ResponseTemplate::new(200).set_body_string(format!(
            ")]}}'\n{}",
            json!({
                "_account_id": 1_000_042,
                "name": "Jane Doe",
                "display_name": "Jane D.",
                "username": "jdoe",
                "email": "jdoe@corp.example",
                "avatars": [
                    { "url": "https://avatars.corp.example/jdoe-32.png", "height": 32, "width": 32 },
                    { "url": "https://avatars.corp.example/jdoe-128.png", "height": 128, "width": 128 },
                    { "url": "javascript:alert(1)", "height": 512, "width": 512 }
                ]
            })
        )))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/r/a/config/server/version"))
        .and(header("authorization", expected_basic.as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_string(")]}'\n\"3.10.2\"\n"))
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Gerrit,
                hostname: "https://gerrit.corp.example/r".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: basic_auth.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("gerrit user");

    assert_eq!(info.user.id, "1000042");
    assert_eq!(info.user.login, "jdoe");
    assert_eq!(info.user.name.as_deref(), Some("Jane D."));
    assert_eq!(
        info.user.avatar_url.as_ref().map(Url::as_str),
        Some("https://avatars.corp.example/jdoe-128.png")
    );
    assert_eq!(info.version.as_deref(), Some("3.10.2"));
    assert_eq!(info.platform, PlatformKind::Gerrit);

    // Also verify Bearer OAuth2 auth works on /r/a/accounts/self
    let bearer_auth = ResolvedAuth::Token(SecretString::from("gerrit_oauth2_bearer_tok"));
    Mock::given(method("GET"))
        .and(path("/r/a/accounts/self"))
        .and(header("authorization", "Bearer gerrit_oauth2_bearer_tok"))
        .respond_with(ResponseTemplate::new(200).set_body_string(format!(
            ")]}}'\r\n{}",
            json!({
                "_account_id": 1_000_042,
                "username": "jdoe",
                "name": "Jane Doe"
            })
        )))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/r/a/config/server/version"))
        .and(header("authorization", "Bearer gerrit_oauth2_bearer_tok"))
        .respond_with(ResponseTemplate::new(200).set_body_string("\"3.13.0\""))
        .mount(&server)
        .await;

    let bearer_info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Gerrit,
                hostname: "https://gerrit.corp.example/r".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: bearer_auth,
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("bearer user");
    assert_eq!(bearer_info.version.as_deref(), Some("3.13.0"));

    let account = make_account(
        ForgeKind::Gerrit,
        "https://gerrit.corp.example/r",
        info,
        Some("jdoe".to_string()),
    );

    // 2. XSSI-prefixed /r/a/changes/ with _more_changes pagination (S=0 -> S=1)
    Mock::given(method("GET"))
        .and(path("/r/a/changes/"))
        .and(query_param("q", "attention:self is:open"))
        .and(query_param("n", "50"))
        .and(query_param("S", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_string(format!(
            ")]}}'\n{}",
            json!([
                {
                    "id": "platform%2Fcore~main~Ideadbeef1234",
                    "project": "platform/core",
                    "branch": "main",
                    "subject": "Refactor scheduler lock",
                    "status": "NEW",
                    "updated": "2026-12-24 10:15:30.123456789",
                    "_number": 1756,
                    "work_in_progress": false,
                    "submittable": true,
                    "total_comment_count": 7,
                    "current_revision": "abcdef1234567890",
                    "owner": {
                        "_account_id": 2001,
                        "username": "author_a",
                        "name": "Author A"
                    },
                    "attention_set": {
                        "1000042": {
                            "last_update": "2026-12-24 10:15:30.123456789",
                            "reason": "Reviewer was added",
                            "reason_account": {
                                "_account_id": 2002,
                                "username": "reviewer_b",
                                "name": "Reviewer B"
                            }
                        }
                    },
                    "_more_changes": true
                }
            ])
        )))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/r/a/changes/"))
        .and(query_param("q", "attention:self is:open"))
        .and(query_param("n", "50"))
        .and(query_param("S", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_string(format!(
            ")]}}'\n{}",
            json!([
                {
                    "id": "tools~main~Icafe9999",
                    "project": "tools",
                    "subject": "WIP: experiment",
                    "status": "NEW",
                    "updated": "2026-12-24 11:00:00.000000000",
                    "_number": 1757,
                    "work_in_progress": true,
                    "total_comment_count": 1,
                    "owner": {
                        "_account_id": 2003,
                        "username": "owner_c"
                    },
                    "_more_changes": false
                }
            ])
        )))
        .mount(&server)
        .await;

    let fetched = adapter
        .list_notifications(&account, &basic_auth, &default_list_opts(), &cancel)
        .await
        .expect("list gerrit");
    let items = match fetched {
        ListNotificationsOutcome::Fetched { notifications, .. } => notifications,
        ListNotificationsOutcome::NotModified { .. } => panic!("expected fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };
    assert_eq!(items.len(), 2);

    assert_eq!(items[0].id, "1756");
    assert_eq!(items[0].subject.subject_type, SubjectType::ChangeList);
    assert_eq!(items[0].subject.number, Some(1756));
    assert_eq!(
        items[0].subject.identifier(&ForgeKind::Gerrit).as_deref(),
        Some("CL 1756")
    );
    assert_eq!(items[0].subject.state, Some(SubjectState::Open));
    assert_eq!(items[0].subject.comment_count, Some(7));
    assert_eq!(items[0].reason, NotificationReason::AttentionRequested);
    assert_eq!(items[0].updated_at.nanosecond(), 123_456_789);
    assert_eq!(
        items[0].subject.html_url.as_ref().map(Url::as_str),
        Some("https://gerrit.corp.example/r/c/platform/core/+/1756")
    );
    assert_eq!(items[0].repository.name, "core");
    assert_eq!(items[0].repository.full_name, "platform/core");
    assert_eq!(
        items[0].repository.html_url.as_str(),
        "https://gerrit.corp.example/r/q/project:platform%2Fcore"
    );
    assert_eq!(
        items[0].subject.author.as_ref().map(|u| u.login.as_str()),
        Some("author_a")
    );
    assert_eq!(
        items[0].subject.user.as_ref().map(|u| u.login.as_str()),
        Some("reviewer_b")
    );
    assert_eq!(
        items[0]
            .forge_metadata
            .as_ref()
            .and_then(|m| m.get("change_id"))
            .and_then(serde_json::Value::as_str),
        Some("platform%2Fcore~main~Ideadbeef1234")
    );

    // Second change: WIP -> Draft, user falls back to owner
    assert_eq!(items[1].id, "1757");
    assert_eq!(items[1].subject.state, Some(SubjectState::Draft));
    assert_eq!(
        items[1].subject.user.as_ref().map(|u| u.login.as_str()),
        Some("owner_c")
    );
    assert_eq!(items[1].repository.owner.user_type, UserType::Organization);

    // 3. mark_as_done and mark_as_read both POST /r/a/changes/{id}/attention/self/delete -> 204
    Mock::given(method("POST"))
        .and(path("/r/a/changes/1756/attention/self/delete"))
        .and(header("authorization", expected_basic.as_str()))
        .and(header("content-type", "application/json"))
        .and(body_json(json!({
            "reason": "Removed from attention set in ForgeCue",
            "notify": "NONE"
        })))
        .respond_with(ResponseTemplate::new(204))
        .expect(2)
        .mount(&server)
        .await;

    let done_res = adapter
        .mark_as_done(&account, &basic_auth, &["1756".to_string()], &cancel)
        .await;
    assert!(done_res[0].result.is_ok());

    let read_res = adapter
        .mark_as_read(&account, &basic_auth, &["1756".to_string()], &cancel)
        .await;
    assert!(read_res[0].result.is_ok());

    // 4. Path traversal rejected & unsubscribe unsupported
    let bad = adapter
        .mark_as_done(&account, &basic_auth, &["../1756".to_string()], &cancel)
        .await;
    assert_eq!(
        bad[0].result.as_ref().expect_err("traversal").kind,
        ErrorKind::Validation
    );
    assert_eq!(
        adapter
            .unsubscribe(&account, &basic_auth, "1756", &cancel)
            .await
            .expect_err("unsupported")
            .kind,
        ErrorKind::UnsupportedCapability
    );

    // 5. Account web URLs preserve context path `/r`
    let urls = adapter.account_web_urls(&account);
    assert_eq!(
        urls.profile.as_ref().map(Url::as_str),
        Some("https://gerrit.corp.example/r/dashboard/self")
    );
    assert_eq!(
        urls.settings.as_ref().map(Url::as_str),
        Some("https://gerrit.corp.example/r/settings/#HTTPCredentials")
    );
    assert!(urls.issues.is_none());
    assert_eq!(
        urls.pull_requests.as_ref().map(Url::as_str),
        Some("https://gerrit.corp.example/r/dashboard/self")
    );
    assert_eq!(
        urls.notifications.as_ref().map(Url::as_str),
        Some("https://gerrit.corp.example/r/dashboard/self")
    );
    assert_eq!(
        urls.pat_settings.as_ref().map(Url::as_str),
        Some("https://gerrit.corp.example/r/settings/#HTTPCredentials")
    );
}

#[tokio::test]
async fn huggingface_oauth_token_without_notification_access_returns_missing_scopes() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/api/", server.uri())).expect("base url");
    let adapter = HuggingFaceAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();
    let auth = ResolvedAuth::Token(SecretString::from("hf_oauth_cli_token"));

    Mock::given(method("GET"))
        .and(path("/api/whoami-v2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "6656bb14db76d607b9791d98",
            "name": "researcher",
            "fullname": "Researcher",
            "auth": { "type": "oauth" }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/notifications"))
        .and(query_param("p", "0"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "error": "Invalid username or password."
        })))
        .mount(&server)
        .await;

    let err = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::HuggingFace,
                hostname: "huggingface.co".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth,
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect_err("oauth token lacking notifications scope must fail fast");
    assert_eq!(err.kind, ErrorKind::MissingScopes);
    assert!(err.message.contains("hf_..."));
}
