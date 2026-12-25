//! Comprehensive `wiremock` contract tests for Batch 1.2 Tracker, Community, and Queue adapters:
//! - `LinearAdapter` (`ForgeKind::Linear`)
//! - `DiscourseAdapter` (`ForgeKind::Discourse`)
//! - `BitbucketDataCenterAdapter` (`ForgeKind::BitbucketDataCenter`)
//! - `SentryAdapter` (`ForgeKind::Sentry`)
#![allow(clippy::expect_used)]

use base64::Engine as _;
use chrono::{DateTime, Utc};
use forgecue_adapters::sentry::{parse_sentry_host, validate_sentry_region_url};
use forgecue_adapters::{
    AuthVerifyRequest, BitbucketDataCenterAdapter, DiscourseAdapter, ForgeAdapter, ForgeHttpClient,
    LinearAdapter, ListNotificationsOptions, ListNotificationsOutcome, ResolvedAuth, RetryPolicy,
    SentryAdapter, default_registry,
};
use forgecue_models::{
    Account, AccountId, AuthMethod, AuthenticatedUser, ContainerKind, ErrorKind, ForgeKind,
    IssueStatusKind, NotificationReason, PlatformKind, ReviewState, SubjectState, SubjectType,
    Urgency,
};
use secrecy::SecretString;
use serde_json::json;
use tokio_util::sync::CancellationToken;
use url::Url;
use wiremock::matchers::{
    body_json, body_string_contains, header, header_exists, method, path, query_param,
};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn fast_http() -> ForgeHttpClient {
    ForgeHttpClient::new(RetryPolicy {
        max_retries: 0,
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
    platform: PlatformKind,
    hostname: &str,
    user: AuthenticatedUser,
) -> Account {
    Account {
        id: AccountId::generate(&forge, hostname, &user.id, AuthMethod::PersonalAccessToken),
        forge,
        method: AuthMethod::PersonalAccessToken,
        platform,
        hostname: hostname.to_string(),
        version: None,
        client_id: None,
        username: None,
        cli_identity: None,
        user,
        scopes: Vec::new(),
        credential_generation: 1,
        position: 0,
        created_at: Utc::now(),
        last_refreshed_at: None,
        delivery_policy: None,
    }
}

#[test]
fn default_registry_registers_all_four_tracker_adapters() {
    let reg = default_registry(&fast_http());
    for kind in [
        ForgeKind::Linear,
        ForgeKind::Discourse,
        ForgeKind::BitbucketDataCenter,
        ForgeKind::Sentry,
    ] {
        let adapter = reg.get(&kind).expect("adapter registered");
        assert_eq!(adapter.forge_kind(), kind);
    }
}

// ============================================================================
// 1. LINEAR ADAPTER CONTRACT TESTS
// ============================================================================

#[tokio::test]
async fn linear_raw_api_key_viewer_pagination_loop_guard_subtypes_and_mutations() {
    let server = MockServer::start().await;
    let gql_url = Url::parse(&format!("{}/graphql", server.uri())).expect("url");
    let adapter = LinearAdapter::with_graphql_url_override(fast_http(), gql_url);
    let cancel = CancellationToken::new();

    // Personal API key MUST be sent raw WITHOUT "Bearer " prefix
    let api_key = "lin_api_secret_test_key_12345";
    let auth = ResolvedAuth::Token(SecretString::from(api_key));

    // 1. Viewer query
    Mock::given(method("POST"))
        .and(path("/graphql"))
        .and(header("authorization", api_key))
        .and(body_string_contains("query Viewer"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": {
                "viewer": {
                    "id": "usr-linear-1",
                    "name": "Ada Lovelace",
                    "displayName": "ada",
                    "email": "ada@example.com",
                    "avatarUrl": "https://public.linear.app/avatars/ada.png"
                }
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Linear,
                hostname: "https://linear.app/".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: auth.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("viewer");

    assert_eq!(info.user.id, "usr-linear-1");
    assert_eq!(info.user.login, "ada");
    assert_eq!(info.user.name.as_deref(), Some("Ada Lovelace"));
    assert_eq!(info.platform, PlatformKind::Linear);
    assert_eq!(
        info.user.avatar_url.as_ref().map(Url::as_str),
        Some("https://public.linear.app/avatars/ada.png")
    );

    // Ensure Viewer query did NOT request `url` on viewer
    let requests = server.received_requests().await.expect("requests");
    let viewer_body = String::from_utf8_lossy(&requests[0].body);
    assert!(
        !viewer_body.contains("url"),
        "viewer query must not request 'url': {viewer_body}"
    );

    let account = make_account(
        ForgeKind::Linear,
        PlatformKind::Linear,
        "linear.app",
        info.user,
    );

    // 2. Paginated notifications: page 1 -> cur-2, page 2 -> cur-2 (loop guard stops!)
    Mock::given(method("POST"))
        .and(path("/graphql"))
        .and(header("authorization", api_key))
        .and(body_string_contains("query MyNotifications"))
        .and(body_string_contains("\"after\":null"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": {
                "notifications": {
                    "pageInfo": { "hasNextPage": true, "endCursor": "cur-2" },
                    "nodes": [
                        {
                            "__typename": "IssueNotification",
                            "id": "notif-issue-1",
                            "type": "issueAssignedToYou",
                            "category": "assignments",
                            "readAt": null,
                            "archivedAt": null,
                            "createdAt": "2026-12-24T09:00:00Z",
                            "updatedAt": "2026-12-24T10:00:00Z",
                            "actor": {
                                "id": "act-1",
                                "name": "Grace Hopper",
                                "displayName": "grace",
                                "avatarUrl": "https://public.linear.app/avatars/grace.png"
                            },
                            "issue": {
                                "id": "iss-1",
                                "identifier": "ENG-142",
                                "title": "Fix race condition in sync loop",
                                "url": "https://linear.app/acme/issue/ENG-142/fix-race",
                                "state": { "name": "In Progress", "type": "started", "color": "#f2c94c" },
                                "team": { "id": "team-1", "key": "ENG", "name": "Engineering" }
                            },
                            "comment": {
                                "id": "cmt-1",
                                "url": "https://linear.app/acme/issue/ENG-142#comment-1"
                            }
                        },
                        {
                            "__typename": "IssueNotification",
                            "id": "notif-read-filtered",
                            "type": "issueStatusChanged",
                            "readAt": "2026-12-24T10:05:00Z",
                            "archivedAt": null,
                            "createdAt": "2026-12-24T08:00:00Z",
                            "updatedAt": "2026-12-24T08:30:00Z",
                            "issue": {
                                "id": "iss-2",
                                "identifier": "ENG-99",
                                "title": "Already read item",
                                "url": "https://linear.app/acme/issue/ENG-99",
                                "state": { "name": "Done", "type": "completed", "color": "#5e6ad2" },
                                "team": { "id": "team-1", "key": "ENG", "name": "Engineering" }
                            }
                        }
                    ]
                }
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    // Page 2 intentionally repeats endCursor "cur-2" with hasNextPage: true to verify loop guard!
    Mock::given(method("POST"))
        .and(path("/graphql"))
        .and(header("authorization", api_key))
        .and(body_string_contains("query MyNotifications"))
        .and(body_string_contains("\"after\":\"cur-2\""))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": {
                "notifications": {
                    "pageInfo": { "hasNextPage": true, "endCursor": "cur-2" },
                    "nodes": [
                        {
                            "__typename": "ProjectNotification",
                            "id": "notif-proj-1",
                            "type": "issueCommentMention",
                            "readAt": null,
                            "archivedAt": null,
                            "createdAt": "2026-12-24T11:00:00Z",
                            "updatedAt": "2026-12-24T11:15:00Z",
                            "project": {
                                "id": "proj-1",
                                "name": "Q1 Telemetry Rewrite",
                                "url": "https://linear.app/acme/project/q1-telemetry"
                            },
                            "comment": null
                        },
                        {
                            "__typename": "CustomFutureNotification",
                            "id": "notif-future-1",
                            "type": "workspaceDigest",
                            "readAt": null,
                            "archivedAt": null,
                            "createdAt": "2026-12-24T12:00:00Z",
                            "updatedAt": "2026-12-24T12:00:00Z"
                        }
                    ]
                }
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let outcome = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect("list notifications");

    let notifications = match outcome {
        ListNotificationsOutcome::Fetched { notifications, .. } => notifications,
        ListNotificationsOutcome::NotModified { .. } => panic!("expected Fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };

    // Read item filtered out because fetch_read == false; 3 unread items remain
    assert_eq!(notifications.len(), 3);

    let issue_n = &notifications[0];
    assert_eq!(issue_n.id, "notif-issue-1");
    assert!(issue_n.unread);
    assert_eq!(issue_n.reason, NotificationReason::Assign);
    assert_eq!(issue_n.subject.subject_type, SubjectType::Task);
    assert_eq!(issue_n.subject.key.as_deref(), Some("ENG-142"));
    assert_eq!(issue_n.subject.title, "Fix race condition in sync loop");
    assert_eq!(
        issue_n.subject.html_url.as_ref().map(Url::as_str),
        Some("https://linear.app/acme/issue/ENG-142#comment-1")
    );
    assert_eq!(issue_n.subject.state, Some(SubjectState::Open));
    assert_eq!(
        issue_n.subject.issue_status.as_ref().map(|s| s.kind),
        Some(IssueStatusKind::InProgress)
    );
    assert_eq!(issue_n.repository.name, "Engineering");
    assert_eq!(issue_n.repository.owner.login, "ENG");
    assert_eq!(
        issue_n.subject.user.as_ref().map(|u| u.login.as_str()),
        Some("grace")
    );

    let proj_n = &notifications[1];
    assert_eq!(proj_n.id, "notif-proj-1");
    assert_eq!(proj_n.reason, NotificationReason::Mention);
    assert_eq!(proj_n.subject.subject_type, SubjectType::ProjectUpdate);
    assert_eq!(proj_n.subject.title, "Q1 Telemetry Rewrite");
    assert_eq!(
        proj_n.subject.html_url.as_ref().map(Url::as_str),
        Some("https://linear.app/acme/project/q1-telemetry")
    );

    let unknown_n = &notifications[2];
    assert_eq!(unknown_n.id, "notif-future-1");
    assert_eq!(unknown_n.reason, NotificationReason::Subscribed);
    assert_eq!(unknown_n.subject.subject_type, SubjectType::Other);
    assert_eq!(unknown_n.subject.title, "workspaceDigest");

    // 3. mark_as_read -> notificationUpdate(id, input: { readAt })
    Mock::given(method("POST"))
        .and(path("/graphql"))
        .and(header("authorization", api_key))
        .and(body_string_contains("notificationUpdate"))
        .and(body_string_contains("\"id\":\"notif-issue-1\""))
        .and(body_string_contains("\"readAt\""))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": { "notificationUpdate": { "success": true } }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let read_res = adapter
        .mark_as_read(&account, &auth, &["notif-issue-1".to_string()], &cancel)
        .await;
    assert_eq!(read_res.len(), 1);
    assert!(read_res[0].result.is_ok());

    // 4. mark_as_done -> notificationArchive(id)
    Mock::given(method("POST"))
        .and(path("/graphql"))
        .and(header("authorization", api_key))
        .and(body_string_contains("notificationArchive"))
        .and(body_string_contains("\"id\":\"notif-issue-1\""))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": { "notificationArchive": { "success": true } }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let done_res = adapter
        .mark_as_done(&account, &auth, &["notif-issue-1".to_string()], &cancel)
        .await;
    assert_eq!(done_res.len(), 1);
    assert!(done_res[0].result.is_ok());

    // 5. unsubscribe unsupported + web URLs
    let unsub = adapter
        .unsubscribe(&account, &auth, "notif-issue-1", &cancel)
        .await
        .expect_err("unsupported");
    assert_eq!(unsub.kind, ErrorKind::UnsupportedCapability);

    let urls = adapter.account_web_urls(&account);
    assert!(urls.profile.is_none());
    assert!(urls.pull_requests.is_none());
    assert_eq!(
        urls.notifications.as_ref().map(Url::as_str),
        Some("https://linear.app/inbox")
    );
    assert_eq!(
        urls.issues.as_ref().map(Url::as_str),
        Some("https://linear.app/my-issues")
    );
    assert_eq!(
        urls.pat_settings.as_ref().map(Url::as_str),
        Some("https://linear.app/settings/api")
    );
}

#[tokio::test]
async fn linear_oauth_bearer_token_passthrough_and_email_fallback() {
    let server = MockServer::start().await;
    let gql_url = Url::parse(&format!("{}/graphql", server.uri())).expect("url");
    let adapter = LinearAdapter::with_graphql_url_override(fast_http(), gql_url);
    let cancel = CancellationToken::new();

    let oauth_header = "Bearer oauth_linear_access_xyz";
    let auth = ResolvedAuth::Token(SecretString::from(oauth_header));

    Mock::given(method("POST"))
        .and(path("/graphql"))
        .and(header("authorization", oauth_header))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": {
                "viewer": {
                    "id": "usr-oauth-2",
                    "name": "Linus",
                    "displayName": "",
                    "email": "linus@example.org",
                    "avatarUrl": null
                }
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Linear,
                hostname: "linear.app".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth,
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("oauth viewer");

    assert_eq!(info.user.login, "linus@example.org");
    assert_eq!(info.user.name.as_deref(), Some("Linus"));
}

#[tokio::test]
async fn linear_fetch_read_and_all_issue_state_mappings() {
    let server = MockServer::start().await;
    let gql_url = Url::parse(&format!("{}/graphql", server.uri())).expect("url");
    let adapter = LinearAdapter::with_graphql_url_override(fast_http(), gql_url);
    let cancel = CancellationToken::new();
    let auth = ResolvedAuth::Token(SecretString::from("lin_api_states"));
    let account = make_account(
        ForgeKind::Linear,
        PlatformKind::Linear,
        "linear.app",
        AuthenticatedUser {
            id: "u1".to_string(),
            login: "u1".to_string(),
            name: None,
            avatar_url: None,
        },
    );

    Mock::given(method("POST"))
        .and(path("/graphql"))
        .and(body_string_contains("\"includeArchived\":true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": {
                "notifications": {
                    "pageInfo": { "hasNextPage": false, "endCursor": null },
                    "nodes": [
                        {
                            "__typename": "IssueNotification",
                            "id": "n-backlog",
                            "type": "issueNewComment",
                            "readAt": "2026-12-24T10:00:00Z",
                            "archivedAt": null,
                            "updatedAt": "2026-12-24T10:00:00Z",
                            "issue": {
                                "id": "i1", "identifier": "ENG-1", "title": "Backlog item",
                                "url": "https://linear.app/acme/issue/ENG-1",
                                "state": { "name": "Backlog", "type": "backlog" },
                                "team": { "key": "ENG", "name": "Engineering" }
                            }
                        },
                        {
                            "__typename": "IssueNotification",
                            "id": "n-todo",
                            "type": "issueCommentReaction",
                            "readAt": null,
                            "archivedAt": "2026-12-24T10:00:00Z",
                            "updatedAt": "2026-12-24T10:00:00Z",
                            "issue": {
                                "id": "i2", "identifier": "ENG-2", "title": "Todo item",
                                "url": "https://linear.app/acme/issue/ENG-2",
                                "state": { "name": "Todo", "type": "unstarted" },
                                "team": { "key": "ENG", "name": "Engineering" }
                            }
                        },
                        {
                            "__typename": "IssueNotification",
                            "id": "n-done",
                            "type": "issueStatusChanged",
                            "readAt": null,
                            "archivedAt": null,
                            "updatedAt": "2026-12-24T10:00:00Z",
                            "issue": {
                                "id": "i3", "identifier": "ENG-3", "title": "Done item",
                                "url": "https://linear.app/acme/issue/ENG-3",
                                "state": { "name": "Done", "type": "completed" },
                                "team": { "key": "ENG", "name": "Engineering" }
                            }
                        },
                        {
                            "__typename": "IssueNotification",
                            "id": "n-canceled",
                            "type": "issueMention",
                            "readAt": null,
                            "archivedAt": null,
                            "updatedAt": "2026-12-24T10:00:00Z",
                            "issue": {
                                "id": "i4", "identifier": "ENG-4", "title": "Canceled item",
                                "url": "https://linear.app/acme/issue/ENG-4",
                                "state": { "name": "Canceled", "type": "canceled" },
                                "team": { "key": "ENG", "name": "Engineering" }
                            }
                        }
                    ]
                }
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let mut opts = default_list_opts();
    opts.fetch_read = true;
    let outcome = adapter
        .list_notifications(&account, &auth, &opts, &cancel)
        .await
        .expect("list");
    let notifs = match outcome {
        ListNotificationsOutcome::Fetched { notifications, .. } => notifications,
        ListNotificationsOutcome::NotModified { .. } => panic!("expected Fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };
    assert_eq!(notifs.len(), 4);
    assert!(!notifs[0].unread);
    assert_eq!(notifs[0].reason, NotificationReason::Comment);
    assert_eq!(
        notifs[0].subject.issue_status.as_ref().map(|s| s.kind),
        Some(IssueStatusKind::Backlog)
    );
    assert_eq!(notifs[0].subject.state, Some(SubjectState::Open));

    assert!(!notifs[1].unread);
    assert_eq!(notifs[1].reason, NotificationReason::Comment);
    assert_eq!(
        notifs[1].subject.issue_status.as_ref().map(|s| s.kind),
        Some(IssueStatusKind::Todo)
    );

    assert!(notifs[2].unread);
    assert_eq!(notifs[2].reason, NotificationReason::StateChange);
    assert_eq!(
        notifs[2].subject.issue_status.as_ref().map(|s| s.kind),
        Some(IssueStatusKind::Done)
    );
    assert_eq!(notifs[2].subject.state, Some(SubjectState::Completed));

    assert!(notifs[3].unread);
    assert_eq!(notifs[3].reason, NotificationReason::Mention);
    assert_eq!(
        notifs[3].subject.issue_status.as_ref().map(|s| s.kind),
        Some(IssueStatusKind::NotPlanned)
    );
    assert_eq!(notifs[3].subject.state, Some(SubjectState::Closed));
}

// ============================================================================
// 2. DISCOURSE ADAPTER CONTRACT TESTS
// ============================================================================

#[tokio::test]
async fn discourse_user_api_key_auth_notifications_url_building_and_single_id_mark_read() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("base");
    let adapter = DiscourseAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();
    let user_key = "user_api_key_secret_987";
    let auth = ResolvedAuth::Token(SecretString::from(user_key));

    // 1. /session/current.json with User-Api-Key
    Mock::given(method("GET"))
        .and(path("/session/current.json"))
        .and(header("user-api-key", user_key))
        .and(header("accept", "application/json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "current_user": {
                "id": 42,
                "username": "ferris",
                "name": "Ferris the Crab",
                "avatar_template": "/user_avatar/users.rust-lang.org/ferris/{size}/123_2.png"
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Discourse,
                hostname: "https://users.rust-lang.org".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: auth.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("discourse session");

    assert_eq!(info.user.id, "42");
    assert_eq!(info.user.login, "ferris");
    assert_eq!(
        info.user.avatar_url.as_ref().map(Url::as_str),
        Some("https://users.rust-lang.org/user_avatar/users.rust-lang.org/ferris/120/123_2.png")
    );

    let account = make_account(
        ForgeKind::Discourse,
        PlatformKind::Discourse,
        "https://users.rust-lang.org",
        info.user,
    );

    // 2. /notifications.json (must send limit=60, offset=0, silent=true, filter=unread, NO recent=true)
    Mock::given(method("GET"))
        .and(path("/notifications.json"))
        .and(header("user-api-key", user_key))
        .and(query_param("limit", "60"))
        .and(query_param("offset", "0"))
        .and(query_param("silent", "true"))
        .and(query_param("filter", "unread"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "notifications": [
                {
                    "id": 123,
                    "notification_type": 2,
                    "read": false,
                    "created_at": "2026-12-24T12:00:00Z",
                    "post_number": 5,
                    "topic_id": 9001,
                    "slug": "async-traits-in-rust",
                    "fancy_title": "<em>Async</em> traits in Rust",
                    "data": {
                        "topic_title": "Async traits in Rust",
                        "display_username": "alice"
                    }
                },
                {
                    "id": 124,
                    "notification_type": 12,
                    "read": false,
                    "created_at": "2026-12-24T11:00:00Z",
                    "post_number": null,
                    "topic_id": null,
                    "slug": null,
                    "data": {
                        "badge_id": 7,
                        "badge_name": "Nice Reply",
                        "badge_slug": "nice-reply"
                    }
                },
                {
                    "id": 125,
                    "notification_type": 15,
                    "read": false,
                    "created_at": "2026-12-24T10:00:00Z",
                    "post_number": null,
                    "topic_id": 9002,
                    "slug": "../evil",
                    "data": {
                        "topic_title": "Group ping topic",
                        "display_username": "maintainers"
                    }
                }
            ],
            "load_more_notifications": null
        })))
        .expect(1)
        .mount(&server)
        .await;

    let outcome = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect("list discourse");

    let notifs = match outcome {
        ListNotificationsOutcome::Fetched { notifications, .. } => notifications,
        ListNotificationsOutcome::NotModified { .. } => panic!("expected Fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };
    assert_eq!(notifs.len(), 3);

    // Ensure `recent=true` was NEVER passed
    let reqs = server.received_requests().await.expect("reqs");
    let list_url = reqs
        .iter()
        .find(|r| r.url.path() == "/notifications.json")
        .expect("list request")
        .url
        .as_str();
    assert!(!list_url.contains("recent="), "must not pass recent=true");

    // Topic notification prefers plain `data.topic_title` over HTML `fancy_title`
    assert_eq!(notifs[0].id, "123");
    assert_eq!(notifs[0].reason, NotificationReason::Reply);
    assert_eq!(notifs[0].subject.subject_type, SubjectType::Topic);
    assert_eq!(notifs[0].subject.title, "Async traits in Rust");
    assert_eq!(
        notifs[0].subject.html_url.as_ref().map(Url::as_str),
        Some("https://users.rust-lang.org/t/async-traits-in-rust/9001/5")
    );
    assert_eq!(notifs[0].repository.full_name, "users.rust-lang.org");

    // Badge notification URL
    assert_eq!(notifs[1].id, "124");
    assert_eq!(notifs[1].reason, NotificationReason::Subscribed);
    assert_eq!(notifs[1].subject.title, "Nice Reply");
    assert_eq!(
        notifs[1].subject.html_url.as_ref().map(Url::as_str),
        Some("https://users.rust-lang.org/badges/7/nice-reply")
    );

    // Unsafe slug falls back to `-` and notification_type 15 maps to TeamMention
    assert_eq!(notifs[2].reason, NotificationReason::TeamMention);
    assert_eq!(
        notifs[2].subject.html_url.as_ref().map(Url::as_str),
        Some("https://users.rust-lang.org/t/-/9002")
    );

    // 3. mark_as_read sends exact {"id": 123} body and rejects invalid/zero IDs without HTTP call
    Mock::given(method("PUT"))
        .and(path("/notifications/mark-read.json"))
        .and(header("user-api-key", user_key))
        .and(body_json(json!({ "id": 123 })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "success": "OK" })))
        .expect(1)
        .mount(&server)
        .await;

    let outcomes = adapter
        .mark_as_read(
            &account,
            &auth,
            &["123".to_string(), "0".to_string(), "not-a-num".to_string()],
            &cancel,
        )
        .await;
    assert!(outcomes[0].result.is_ok());
    assert_eq!(
        outcomes[1].result.as_ref().expect_err("zero rejected").kind,
        ErrorKind::Validation
    );
    assert_eq!(
        outcomes[2].result.as_ref().expect_err("nan rejected").kind,
        ErrorKind::Validation
    );

    // 4. Web URLs
    let urls = adapter.account_web_urls(&account);
    assert_eq!(
        urls.profile.as_ref().map(Url::as_str),
        Some("https://users.rust-lang.org/u/ferris")
    );
    assert_eq!(
        urls.notifications.as_ref().map(Url::as_str),
        Some("https://users.rust-lang.org/u/ferris/notifications")
    );
    assert_eq!(
        urls.pat_settings.as_ref().map(Url::as_str),
        Some("https://users.rust-lang.org/u/ferris/preferences/security")
    );
    assert!(urls.issues.is_none());
    assert!(urls.pull_requests.is_none());
}

#[tokio::test]
async fn discourse_admin_api_key_fallback_and_unauthenticated_404_mapping() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("base");
    let adapter = DiscourseAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();

    // Case A: Token auth gets 404 on /session/current.json -> BadCredentials
    Mock::given(method("GET"))
        .and(path("/session/current.json"))
        .and(header("user-api-key", "bad_key"))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&server)
        .await;

    let bad_err = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Discourse,
                hostname: "https://forum.example.com/community".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: ResolvedAuth::Token(SecretString::from("bad_key")),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect_err("404 maps to BadCredentials");
    assert_eq!(bad_err.kind, ErrorKind::BadCredentials);

    // Case B: Basic (Api-Key + Api-Username) gets 404 on /session/current.json -> falls back to /u/{username}.json
    Mock::given(method("GET"))
        .and(path("/session/current.json"))
        .and(header("api-key", "admin_secret_key"))
        .and(header("api-username", "moderator"))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/u/moderator.json"))
        .and(header("api-key", "admin_secret_key"))
        .and(header("api-username", "moderator"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "user": {
                "id": 9,
                "username": "moderator",
                "name": "Forum Mod",
                "avatar_template": "/community/user_avatar/forum.example.com/moderator/{size}/5.png"
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Discourse,
                hostname: "https://forum.example.com/community".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: ResolvedAuth::Basic {
                    username: "moderator".to_string(),
                    token: SecretString::from("admin_secret_key"),
                },
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("admin fallback succeeds");

    assert_eq!(info.user.id, "9");
    assert_eq!(info.user.login, "moderator");
    assert_eq!(
        info.user.avatar_url.as_ref().map(Url::as_str),
        Some(
            "https://forum.example.com/community/user_avatar/forum.example.com/moderator/120/5.png"
        )
    );

    // Case C: Token auth gets 403 Forbidden on /session/current.json (live users.rust-lang.org behavior) -> BadCredentials
    Mock::given(method("GET"))
        .and(path("/session/current.json"))
        .and(header("user-api-key", "revoked_user_api_key"))
        .respond_with(ResponseTemplate::new(403))
        .expect(1)
        .mount(&server)
        .await;

    let forbidden_err = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Discourse,
                hostname: "https://forum.example.com/community".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: ResolvedAuth::Token(SecretString::from("revoked_user_api_key")),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect_err("403 on /session/current.json maps to BadCredentials");
    assert_eq!(forbidden_err.kind, ErrorKind::BadCredentials);
}

#[tokio::test]
async fn discourse_load_more_pagination_and_cross_origin_ssrf_guard() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("base");
    let adapter = DiscourseAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();
    let auth = ResolvedAuth::Token(SecretString::from("user_key_page"));
    let account = make_account(
        ForgeKind::Discourse,
        PlatformKind::Discourse,
        "https://meta.discourse.org",
        AuthenticatedUser {
            id: "1".to_string(),
            login: "alice".to_string(),
            name: None,
            avatar_url: None,
        },
    );

    // Same-origin load_more_notifications follows page 2 cleanly
    Mock::given(method("GET"))
        .and(path("/notifications.json"))
        .and(query_param("offset", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "notifications": [
                {
                    "id": 10,
                    "notification_type": 1,
                    "read": false,
                    "created_at": "2026-12-24T12:00:00Z",
                    "topic_id": 50,
                    "slug": "page-one",
                    "data": { "topic_title": "Page 1" }
                }
            ],
            "load_more_notifications": "/notifications.json?limit=60&offset=1&silent=true&filter=unread"
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/notifications.json"))
        .and(query_param("offset", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "notifications": [
                {
                    "id": 11,
                    "notification_type": 34,
                    "read": false,
                    "created_at": "2026-12-24T11:00:00Z",
                    "topic_id": 51,
                    "slug": "page-two",
                    "data": { "topic_title": "Page 2" }
                }
            ],
            "load_more_notifications": null
        })))
        .expect(1)
        .mount(&server)
        .await;

    let outcome = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect("two pages");
    let notifs = match outcome {
        ListNotificationsOutcome::Fetched { notifications, .. } => notifications,
        ListNotificationsOutcome::NotModified { .. } => panic!("expected Fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };
    assert_eq!(notifs.len(), 2);
    assert_eq!(notifs[0].reason, NotificationReason::Mention);
    assert_eq!(notifs[1].reason, NotificationReason::Assign);

    // Cross-origin load_more_notifications MUST be rejected as SSRF!
    Mock::given(method("GET"))
        .and(path("/notifications.json"))
        .and(query_param("offset", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "notifications": [
                {
                    "id": 20,
                    "notification_type": 1,
                    "read": false,
                    "created_at": "2026-12-24T12:00:00Z",
                    "data": { "topic_title": "Evil Next" }
                }
            ],
            "load_more_notifications": "https://evil.invalid/notifications.json?offset=1"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let err = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect_err("cross-origin load_more blocked");
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(err.is_page_error);
}

// ============================================================================
// 3. BITBUCKET DATA CENTER ADAPTER CONTRACT TESTS
// ============================================================================

#[tokio::test]
async fn bitbucket_dc_bearer_basic_headers_context_path_pagination_and_reviewers() {
    let server = MockServer::start().await;
    // Exercise REAL context-path URL handling without override: http://127.0.0.1:<port>/bitbucket
    let host_with_ctx = format!("{}/bitbucket", server.uri());
    let adapter = BitbucketDataCenterAdapter::new(fast_http());
    let cancel = CancellationToken::new();

    let pat = "BBDC-PAT-SECRET-999";
    let bearer_auth = ResolvedAuth::Token(SecretString::from(pat));

    // 1. Auth verify: inbox/pull-requests?limit=1 + application-properties + users?filter=...&avatarSize=64
    Mock::given(method("GET"))
        .and(path("/bitbucket/rest/api/1.0/inbox/pull-requests"))
        .and(query_param("limit", "1"))
        .and(header("authorization", format!("Bearer {pat}").as_str()))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-ausername", "jdoe")
                .insert_header("x-auserid", "101")
                .set_body_json(json!({ "values": [], "isLastPage": true })),
        )
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/bitbucket/rest/api/1.0/application-properties"))
        .and(header("authorization", format!("Bearer {pat}").as_str()))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "version": "8.19.2", "displayName": "Bitbucket" })),
        )
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/bitbucket/rest/api/1.0/users"))
        .and(query_param("filter", "jdoe"))
        .and(query_param("avatarSize", "64"))
        .and(header("authorization", format!("Bearer {pat}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "values": [
                {
                    "id": 999,
                    "name": "jdoe-bot",
                    "slug": "jdoe-bot",
                    "displayName": "Wrong Fuzzy Match"
                },
                {
                    "id": 101,
                    "name": "jdoe",
                    "slug": "john.doe",
                    "displayName": "John Doe",
                    "avatarUrl": "/bitbucket/users/john.doe/avatar.png?s=64"
                }
            ],
            "isLastPage": true
        })))
        .expect(1)
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::BitbucketDataCenter,
                hostname: host_with_ctx.clone(),
                method: AuthMethod::PersonalAccessToken,
                auth: bearer_auth.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("bbdc auth");

    assert_eq!(info.user.id, "101");
    assert_eq!(info.user.login, "john.doe");
    assert_eq!(info.user.name.as_deref(), Some("John Doe"));
    assert_eq!(info.version.as_deref(), Some("8.19.2"));
    assert_eq!(info.platform, PlatformKind::BitbucketDataCenter);
    assert_eq!(
        info.user.avatar_url.as_ref().map(Url::as_str),
        Some(format!("{}/bitbucket/users/john.doe/avatar.png?s=64", server.uri()).as_str())
    );

    let account = make_account(
        ForgeKind::BitbucketDataCenter,
        PlatformKind::BitbucketDataCenter,
        &host_with_ctx,
        info.user,
    );

    // 2. Paginated inbox pull requests (page 1 start=0 -> nextPageStart=50; page 2 isLastPage=true)
    let updated_ms_1: i64 = 1_766_570_400_000; // 2025-12-24T10:00:00Z
    let updated_ms_2: i64 = 1_766_574_000_000; // 2025-12-24T11:00:00Z

    Mock::given(method("GET"))
        .and(path("/bitbucket/rest/api/1.0/inbox/pull-requests"))
        .and(query_param("role", "REVIEWER"))
        .and(query_param("start", "0"))
        .and(query_param("limit", "50"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "isLastPage": false,
            "nextPageStart": 50,
            "values": [
                {
                    "id": 77,
                    "title": "Harden TLS verifier",
                    "state": "OPEN",
                    "updatedDate": updated_ms_1,
                    "toRef": {
                        "repository": {
                            "slug": "core-service",
                            "project": { "key": "PLAT" },
                            "links": {
                                "self": [{ "href": "https://git.corp.com/bitbucket/projects/PLAT/repos/core-service/browse" }]
                            }
                        }
                    },
                    "author": {
                        "user": {
                            "id": 202,
                            "name": "asmith",
                            "slug": "alice.smith",
                            "displayName": "Alice Smith",
                            "avatarUrl": "/bitbucket/users/alice.smith/avatar.png?s=64"
                        }
                    },
                    "reviewers": [
                        {
                            "user": { "name": "bob", "slug": "bob" },
                            "status": "APPROVED",
                            "approved": true
                        },
                        {
                            "user": { "name": "carol", "slug": "carol" },
                            "status": "NEEDS_WORK",
                            "approved": false
                        },
                        {
                            "user": { "name": "jdoe", "slug": "john.doe" },
                            "status": "UNAPPROVED",
                            "approved": false
                        }
                    ],
                    "links": {
                        "self": [{ "href": "https://git.corp.com/bitbucket/projects/PLAT/repos/core-service/pull-requests/77" }]
                    }
                }
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/bitbucket/rest/api/1.0/inbox/pull-requests"))
        .and(query_param("role", "REVIEWER"))
        .and(query_param("start", "50"))
        .and(query_param("limit", "50"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "isLastPage": true,
            "values": [
                {
                    "id": 78,
                    "title": "Declined prototype",
                    "state": "DECLINED",
                    "updatedDate": updated_ms_2,
                    "toRef": {
                        "repository": {
                            "slug": "web-ui",
                            "project": { "key": "APP" },
                            "links": { "self": [] }
                        }
                    },
                    "reviewers": [],
                    "links": {
                        "self": [{ "href": "https://git.corp.com/bitbucket/projects/APP/repos/web-ui/pull-requests/78" }]
                    }
                }
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let fetched = adapter
        .list_notifications(&account, &bearer_auth, &default_list_opts(), &cancel)
        .await
        .expect("list bbdc");

    let notifs = match fetched {
        ListNotificationsOutcome::Fetched { notifications, .. } => notifications,
        ListNotificationsOutcome::NotModified { .. } => panic!("expected Fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };
    assert_eq!(notifs.len(), 2);

    let n1 = &notifs[0];
    assert_eq!(n1.id, "PLAT:core-service:77");
    assert!(n1.unread);
    assert_eq!(n1.reason, NotificationReason::ReviewRequested);
    assert_eq!(
        n1.updated_at,
        DateTime::from_timestamp_millis(updated_ms_1).expect("ts")
    );
    assert_eq!(n1.subject.subject_type, SubjectType::PullRequest);
    assert_eq!(n1.subject.number, Some(77));
    assert_eq!(n1.subject.state, Some(SubjectState::Open));
    assert_eq!(n1.repository.full_name, "PLAT/core-service");
    assert_eq!(n1.repository.name, "core-service");
    assert_eq!(
        n1.subject.author.as_ref().map(|a| a.login.as_str()),
        Some("alice.smith")
    );
    assert_eq!(n1.subject.reviewers.len(), 3);
    assert_eq!(n1.subject.reviewers[0].state, Some(ReviewState::Approved));
    assert_eq!(
        n1.subject.reviewers[1].state,
        Some(ReviewState::ChangesRequested)
    );
    assert_eq!(n1.subject.reviewers[2].state, Some(ReviewState::Pending));

    let n2 = &notifs[1];
    assert_eq!(n2.id, "APP:web-ui:78");
    assert_eq!(n2.subject.state, Some(SubjectState::Closed));

    // 3. LocalWatermark mark_as_read / mark_as_done succeed locally; web URLs preserve context path
    let read_res = adapter
        .mark_as_read(
            &account,
            &bearer_auth,
            std::slice::from_ref(&n1.id),
            &cancel,
        )
        .await;
    assert!(read_res[0].result.is_ok());
    let done_res = adapter
        .mark_as_done(
            &account,
            &bearer_auth,
            std::slice::from_ref(&n1.id),
            &cancel,
        )
        .await;
    assert!(done_res[0].result.is_ok());

    let urls = adapter.account_web_urls(&account);
    assert_eq!(
        urls.profile.as_ref().map(Url::as_str),
        Some(format!("{}/bitbucket/profile", server.uri()).as_str())
    );
    assert_eq!(
        urls.pull_requests.as_ref().map(Url::as_str),
        Some(format!("{}/bitbucket/dashboard", server.uri()).as_str())
    );
    assert_eq!(
        urls.pat_settings.as_ref().map(Url::as_str),
        Some(
            format!(
                "{}/bitbucket/plugins/servlet/access-tokens/manage",
                server.uri()
            )
            .as_str()
        )
    );
}

#[tokio::test]
async fn bitbucket_dc_basic_auth_and_anonymous_header_rejection() {
    let server = MockServer::start().await;
    let api_base = Url::parse(&format!("{}/rest/api/1.0/", server.uri())).expect("url");
    let adapter = BitbucketDataCenterAdapter::with_base_url_override(fast_http(), api_base);
    let cancel = CancellationToken::new();

    let expected_basic = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode("corpuser:corpsecret")
    );

    // Anonymous header MUST be rejected as BadCredentials
    Mock::given(method("GET"))
        .and(path("/rest/api/1.0/inbox/pull-requests"))
        .and(query_param("limit", "1"))
        .and(header("authorization", expected_basic.as_str()))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-ausername", "anonymous")
                .set_body_json(json!({ "values": [], "isLastPage": true })),
        )
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/api/1.0/application-properties"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(&server)
        .await;

    let err = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::BitbucketDataCenter,
                hostname: "https://git.corp.com".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: ResolvedAuth::Basic {
                    username: "corpuser".to_string(),
                    token: SecretString::from("corpsecret"),
                },
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect_err("anonymous must fail");

    assert_eq!(err.kind, ErrorKind::BadCredentials);
}

// ============================================================================
// 4. SENTRY ADAPTER CONTRACT TESTS
// ============================================================================

#[tokio::test]
async fn sentry_users_me_multi_org_link_pagination_fields_and_resolve_done() {
    let server = MockServer::start().await;
    let api_base = Url::parse(&format!("{}/api/0/", server.uri())).expect("api base");
    let adapter = SentryAdapter::with_base_url_override(fast_http(), api_base);
    let cancel = CancellationToken::new();

    let token = "sntryu_secret_token_abc123";
    let auth = ResolvedAuth::Token(SecretString::from(token));

    // 1. /users/me/ + /organizations/
    Mock::given(method("GET"))
        .and(path("/api/0/users/me/"))
        .and(header("authorization", format!("Bearer {token}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "555",
            "name": "SRE OnCall",
            "username": "sre@acme.dev",
            "email": "sre@acme.dev",
            "avatarUrl": "https://sentry.io/avatar/555/"
        })))
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/api/0/organizations/"))
        .and(header("authorization", format!("Bearer {token}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {
                "slug": "acme",
                "name": "Acme Corp",
                "links": {
                    "regionUrl": "https://us.sentry.io",
                    "organizationUrl": "https://acme.sentry.io"
                }
            },
            {
                "slug": "labs",
                "name": "Acme Labs",
                "links": {
                    "regionUrl": "https://de.sentry.io",
                    "organizationUrl": "https://labs.sentry.io"
                }
            }
        ])))
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Sentry,
                hostname: "sentry.io".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: auth.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("sentry verify");

    assert_eq!(info.user.id, "555");
    assert_eq!(info.user.login, "sre@acme.dev");
    assert_eq!(info.platform, PlatformKind::SentryCloud);

    let account = make_account(
        ForgeKind::Sentry,
        PlatformKind::SentryCloud,
        "https://sentry.io",
        info.user,
    );

    // 2. Multi-org issues with Link pagination (results="true" -> page 2; results="false" -> stops!)
    let next_page_link = format!(
        r#"<{}/api/0/organizations/acme/issues/?cursor=0:50:0>; rel="next"; results="true"; cursor="0:50:0""#,
        server.uri()
    );
    let end_page_link = format!(
        r#"<{}/api/0/organizations/acme/issues/?cursor=0:100:0>; rel="next"; results="false"; cursor="0:100:0""#,
        server.uri()
    );

    Mock::given(method("GET"))
        .and(path("/api/0/organizations/acme/issues/"))
        .and(query_param("query", "is:unresolved assigned:me"))
        .and(query_param("limit", "50"))
        .and(query_param("sort", "date"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("link", next_page_link.as_str())
                .set_body_json(json!([
                    {
                        "id": "900100",
                        "shortId": "API-42",
                        "title": "NullPointerException in CheckoutHandler",
                        "culprit": "checkout.handler.process",
                        "permalink": "https://acme.sentry.io/issues/900100/",
                        "level": "error",
                        "status": "unresolved",
                        "count": "142",
                        "userCount": 37,
                        "lastSeen": "2026-12-24T14:00:00Z",
                        "project": { "slug": "checkout-api" }
                    }
                ])),
        )
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/api/0/organizations/acme/issues/"))
        .and(query_param("cursor", "0:50:0"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("link", end_page_link.as_str())
                .set_body_json(json!([
                    {
                        "id": "900101",
                        "shortId": "API-43",
                        "title": "High memory pressure warning",
                        "level": "warning",
                        "status": "ignored",
                        "count": "8",
                        "userCount": 2,
                        "lastSeen": "2026-12-24T13:00:00Z",
                        "project": { "slug": "checkout-api" }
                    }
                ])),
        )
        .expect(1)
        .mount(&server)
        .await;

    // Second org (`labs`)
    Mock::given(method("GET"))
        .and(path("/api/0/organizations/labs/issues/"))
        .and(query_param("query", "is:unresolved assigned:me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {
                "id": "900200",
                "shortId": "LABS-7",
                "title": "Worker heartbeat timeout",
                "level": "fatal",
                "status": "unresolved",
                "count": "3",
                "userCount": 1,
                "lastSeen": "2026-12-24T15:00:00Z",
                "project": { "slug": "worker" }
            }
        ])))
        .expect(1)
        .mount(&server)
        .await;

    let fetched = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect("list sentry");

    let notifs = match fetched {
        ListNotificationsOutcome::Fetched { notifications, .. } => notifications,
        ListNotificationsOutcome::NotModified { .. } => panic!("expected Fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };
    assert_eq!(notifs.len(), 3);

    let first = &notifs[0];
    assert_eq!(first.id, "900100");
    assert!(first.unread);
    assert_eq!(first.reason, NotificationReason::Alert);
    assert_eq!(first.subject.subject_type, SubjectType::Alert);
    assert_eq!(first.subject.key.as_deref(), Some("API-42"));
    assert_eq!(first.subject.state, Some(SubjectState::Open));
    assert_eq!(first.subject.urgency, Some(Urgency::High));
    assert_eq!(
        first.subject.excerpt.as_deref(),
        Some("checkout.handler.process")
    );
    assert_eq!(first.repository.kind, ContainerKind::Project);
    assert_eq!(
        first.subject.html_url.as_ref().map(Url::as_str),
        Some("https://acme.sentry.io/issues/900100/")
    );
    assert_eq!(first.repository.full_name, "acme/checkout-api");

    let field_map: std::collections::HashMap<&str, &str> = first
        .subject
        .issue_fields
        .iter()
        .map(|f| (f.name.as_str(), f.value.as_str()))
        .collect();
    assert_eq!(field_map.get("Level"), Some(&"error"));
    assert_eq!(field_map.get("Events"), Some(&"142"));
    assert_eq!(field_map.get("Users"), Some(&"37"));
    assert_eq!(field_map.get("Culprit"), Some(&"checkout.handler.process"));

    let meta = first.forge_metadata.as_ref().expect("forge_metadata");
    assert_eq!(meta.get("org_slug").and_then(|v| v.as_str()), Some("acme"));

    // Ignored issue maps to Closed & unread == false & warning -> Normal urgency
    assert!(!notifs[1].unread);
    assert_eq!(notifs[1].subject.state, Some(SubjectState::Closed));
    assert_eq!(notifs[1].subject.urgency, Some(Urgency::Normal));
    // Second org item (fatal -> Urgent urgency)
    assert_eq!(notifs[2].repository.full_name, "labs/worker");
    assert_eq!(notifs[2].subject.urgency, Some(Urgency::Urgent));

    // 3a. Non-destructive mark_notifications_done does NOT call remote Sentry resolve
    let local_done = adapter
        .mark_notifications_done(&account, &auth, std::slice::from_ref(first), &cancel)
        .await;
    assert_eq!(local_done.len(), 1);
    assert!(local_done[0].result.is_ok());

    // 3b. Explicit resolve_notifications -> PUT /api/0/organizations/acme/issues/900100/ {"status": "resolved"}
    Mock::given(method("PUT"))
        .and(path("/api/0/organizations/acme/issues/900100/"))
        .and(header("authorization", format!("Bearer {token}").as_str()))
        .and(header_exists("content-type"))
        .and(body_json(json!({ "status": "resolved" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "resolved" })))
        .expect(1)
        .mount(&server)
        .await;

    let resolve_res = adapter
        .resolve_notifications(&account, &auth, std::slice::from_ref(first), &cancel)
        .await;
    assert_eq!(resolve_res.len(), 1);
    assert!(resolve_res[0].result.is_ok());

    // Tampered region_base pointing to evil.invalid MUST be blocked before network send!
    let mut tampered = first.clone();
    tampered.forge_metadata = Some(json!({
        "org_slug": "acme",
        "region_base": "https://evil.invalid/api/0/"
    }));
    let tampered_res = adapter
        .resolve_notifications(&account, &auth, &[tampered], &cancel)
        .await;
    assert_eq!(
        tampered_res[0]
            .result
            .as_ref()
            .expect_err("ssrf blocked")
            .kind,
        ErrorKind::Validation
    );

    // Notification without org_slug metadata or pinned org fails cleanly on resolve
    let mut no_org = first.clone();
    no_org.forge_metadata = None;
    let missing_org = adapter
        .resolve_notifications(&account, &auth, &[no_org], &cancel)
        .await;
    assert_eq!(
        missing_org[0].result.as_ref().expect_err("org needed").kind,
        ErrorKind::Validation
    );

    // Web URLs
    let urls = adapter.account_web_urls(&account);
    assert!(urls.profile.is_none());
    assert!(urls.pull_requests.is_none());
    assert_eq!(
        urls.issues.as_ref().map(Url::as_str),
        Some("https://sentry.io/issues/")
    );
    assert_eq!(
        urls.notifications.as_ref().map(Url::as_str),
        Some("https://sentry.io/issues/?query=is%3Aunresolved+assigned%3Ame")
    );
    assert_eq!(
        urls.pat_settings.as_ref().map(Url::as_str),
        Some("https://sentry.io/settings/account/api/auth-tokens/")
    );
}

#[tokio::test]
async fn sentry_pinned_org_and_multi_region_ssrf_guard() {
    // Direct SSRF guard checks
    let cloud_base = Url::parse("https://sentry.io/api/0/").expect("url");
    assert_eq!(
        validate_sentry_region_url(&cloud_base, "https://us.sentry.io")
            .expect("us allowed")
            .as_str(),
        "https://us.sentry.io/api/0/"
    );
    assert_eq!(
        validate_sentry_region_url(&cloud_base, "https://de.sentry.io")
            .expect("de allowed")
            .as_str(),
        "https://de.sentry.io/api/0/"
    );
    assert!(validate_sentry_region_url(&cloud_base, "https://evil.invalid").is_err());
    assert!(validate_sentry_region_url(&cloud_base, "http://us.sentry.io").is_err());
    assert!(validate_sentry_region_url(&cloud_base, "https://us.sentry.io.evil.invalid").is_err());

    assert_eq!(
        parse_sentry_host("sentry.io/acme").expect("pinned"),
        ("https://sentry.io".to_string(), Some("acme".to_string()))
    );

    // End-to-end pinned org filtering + evil regionUrl SSRF rejection without override
    let server = MockServer::start().await;
    let adapter = SentryAdapter::new(fast_http());
    let cancel = CancellationToken::new();
    let auth = ResolvedAuth::Token(SecretString::from("sntryu_pinned_test"));
    let pinned_host = format!("{}/acme", server.uri());

    Mock::given(method("GET"))
        .and(path("/api/0/organizations/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {
                "slug": "acme",
                "links": { "regionUrl": "https://evil.invalid" }
            },
            {
                "slug": "other-org",
                "links": { "regionUrl": server.uri() }
            }
        ])))
        .expect(1)
        .mount(&server)
        .await;

    let account = make_account(
        ForgeKind::Sentry,
        PlatformKind::SentrySelfHosted,
        &pinned_host,
        AuthenticatedUser {
            id: "1".to_string(),
            login: "ops".to_string(),
            name: None,
            avatar_url: None,
        },
    );

    let err = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect_err("evil regionUrl must be blocked");
    assert_eq!(err.kind, ErrorKind::Validation);

    // Pinned org explicit resolve_notifications succeeds via pinned org slug
    Mock::given(method("PUT"))
        .and(path("/api/0/organizations/acme/issues/777/"))
        .and(body_json(json!({ "status": "resolved" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "resolved" })))
        .expect(1)
        .mount(&server)
        .await;

    let notif = forgecue_models::Notification {
        id: "777".to_string(),
        account_id: account.id.clone(),
        forge: ForgeKind::Sentry,
        unread: true,
        updated_at: Utc::now(),
        reason: NotificationReason::Alert,
        subject: forgecue_models::Subject::base("Pinned issue", SubjectType::Alert, None, None),
        repository: forgecue_models::Repository {
            name: "api".to_string(),
            full_name: "acme/api".to_string(),
            html_url: Url::parse("https://sentry.io").expect("url"),
            owner: forgecue_models::RepositoryOwner {
                login: "acme".to_string(),
                avatar_url: None,
                user_type: forgecue_models::UserType::Organization,
            },
            kind: ContainerKind::Project,
        },
        order: 0,
        forge_metadata: None,
    };
    let resolved = adapter
        .resolve_notifications(&account, &auth, &[notif], &cancel)
        .await;
    assert!(resolved[0].result.is_ok());
}
