//! Comprehensive Forge Adapter Contract Tests backed by real local `wiremock` servers.
#![allow(clippy::expect_used)]

mod common;

use chrono::Utc;
use common::{default_list_opts, fast_http};
use forgecue_adapters::{
    AuthVerifyRequest, BitbucketAdapter, DeviceFlowPollOutcome, ForgeAdapter, GitHubAdapter,
    GitHubScopePreset, GitLabAdapter, GiteaAdapter, ListNotificationsOutcome, ResolvedAuth,
    UrlResolveIntent, poll_device_flow_once, start_device_flow,
};
use forgecue_models::{
    Account, AccountId, AuthMethod, CheckStatus, ErrorKind, ForgeKind, NotificationReason,
    PlatformKind, ReviewDecision, ReviewRequestType, SubjectState, SubjectType,
};
use secrecy::SecretString;
use serde_json::json;
use tokio_util::sync::CancellationToken;
use url::Url;
use wiremock::matchers::{header, header_exists, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn github_adapter_full_contract_rest_graphql_etag_sso_actions_and_urls() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("base url");
    let adapter = GitHubAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();
    let auth = ResolvedAuth::Token(SecretString::from(
        "ghp_1234567890abcdef1234567890abcdef1234",
    ));

    // 1. /user verification
    Mock::given(method("GET"))
        .and(path("/user"))
        .and(header(
            "authorization",
            "token ghp_1234567890abcdef1234567890abcdef1234",
        ))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-oauth-scopes", "notifications, read:user, repo")
                .set_body_json(json!({
                    "id": 42,
                    "login": "octocat",
                    "name": "The Octocat",
                    "avatar_url": "https://avatars.githubusercontent.com/u/42"
                })),
        )
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::GitHub,
                hostname: "github.com".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: auth.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("fetch user");
    assert_eq!(info.user.login, "octocat");
    assert_eq!(info.scopes, vec!["notifications", "read:user", "repo"]);

    let account = Account {
        id: AccountId::generate(
            &ForgeKind::GitHub,
            "github.com",
            &info.user.id,
            AuthMethod::PersonalAccessToken,
        ),
        forge: ForgeKind::GitHub,
        method: AuthMethod::PersonalAccessToken,
        platform: info.platform,
        hostname: "github.com".to_string(),
        version: info.version,
        client_id: None,
        username: None,
        cli_identity: None,
        user: info.user,
        scopes: info.scopes,
        credential_generation: 1,
        position: 0,
        created_at: Utc::now(),
        last_refreshed_at: None,
        delivery_policy: None,
    };

    // 2. /notifications returning 1 PR + ETag + X-Poll-Interval + X-GitHub-SSO partial-results
    Mock::given(method("GET"))
        .and(path("/notifications"))
        .and(query_param("participating", "false"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("etag", "\"v1-etag\"")
                .insert_header("x-poll-interval", "90")
                .insert_header("x-github-sso", "partial-results; organizations=12345")
                .set_body_json(json!([
                    {
                        "id": "999",
                        "unread": true,
                        "updated_at": "2026-12-24T10:00:00Z",
                        "reason": "review_requested",
                        "subject": {
                            "title": "Add Rust shared core",
                            "type": "PullRequest",
                            "url": format!("{}/repos/forgecue/core/pulls/7", server.uri()),
                            "latest_comment_url": null
                        },
                        "repository": {
                            "name": "core",
                            "full_name": "forgecue/core",
                            "html_url": "https://github.com/forgecue/core",
                            "owner": {
                                "login": "forgecue",
                                "avatar_url": "https://avatars.githubusercontent.com/u/1",
                                "type": "Organization"
                            }
                        }
                    }
                ])),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let fetched = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect("list notifications");

    let (notifications, etag) = match fetched {
        ListNotificationsOutcome::Fetched {
            notifications,
            etag,
            poll_interval_secs,
            sso_required,
            ..
        } => {
            assert_eq!(poll_interval_secs, Some(90));
            assert!(sso_required);
            assert_eq!(notifications.len(), 1);
            assert_eq!(notifications[0].subject.number, Some(7));
            (notifications, etag)
        }
        ListNotificationsOutcome::NotModified { .. } => panic!("expected Fetched"),
        _ => panic!("unexpected ListNotificationsOutcome"),
    };
    assert_eq!(etag.as_deref(), Some("\"v1-etag\""));

    // 3. Conditional request with If-None-Match -> HTTP 304 NotModified
    Mock::given(method("GET"))
        .and(path("/notifications"))
        .and(header("if-none-match", "\"v1-etag\""))
        .respond_with(ResponseTemplate::new(304).insert_header("x-poll-interval", "120"))
        .mount(&server)
        .await;

    let mut cond_opts = default_list_opts();
    cond_opts.if_none_match = etag;
    let cond_res = adapter
        .list_notifications(&account, &auth, &cond_opts, &cancel)
        .await
        .expect("304 check");
    assert!(matches!(
        cond_res,
        ListNotificationsOutcome::NotModified {
            poll_interval_secs: Some(120),
            ..
        }
    ));

    // 4. GraphQL merged enrichment for the PR
    Mock::given(method("POST"))
        .and(path("/graphql"))
        .and(header_exists("graphql-features"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": {
                "node0": {
                    "pullRequest": {
                        "__typename": "PullRequest",
                        "number": 7,
                        "title": "Add Rust shared core",
                        "url": "https://github.com/forgecue/core/pull/7",
                        "state": "OPEN",
                        "merged": false,
                        "isDraft": false,
                        "isInMergeQueue": false,
                        "reviewDecision": "REVIEW_REQUIRED",
                        "author": {
                            "login": "alice",
                            "htmlUrl": "https://github.com/alice",
                            "avatarUrl": "https://avatars.githubusercontent.com/u/10",
                            "type": "User"
                        },
                        "comments": { "totalCount": 3, "nodes": [] },
                        "reviewRequests": {
                            "nodes": [
                                { "requestedReviewer": { "__typename": "User", "login": "octocat" } },
                                { "requestedReviewer": { "__typename": "Team" } }
                            ]
                        },
                        "reviews": { "totalCount": 0, "nodes": [] },
                        "reviewThreads": { "nodes": [] },
                        "labels": {
                            "totalCount": 1,
                            "nodes": [{ "name": "core", "color": "0e8a16" }]
                        },
                        "closingIssuesReferences": { "nodes": [] },
                        "stackEntry": { "position": 1, "stack": { "size": 3 } },
                        "reactions": { "totalCount": 2 },
                        "reactionGroups": [
                            { "content": "ROCKET", "reactors": { "totalCount": 2 } }
                        ],
                        "statusCheckRollup": {
                            "state": "SUCCESS",
                            "contexts": {
                                "checkRunCountsByState": [{ "state": "SUCCESS", "count": 4 }],
                                "statusContextCountsByState": []
                            }
                        }
                    }
                }
            }
        })))
        .mount(&server)
        .await;

    let enriched = adapter
        .enrich_notifications(&account, &auth, notifications, &cancel)
        .await
        .expect("enrich");
    let pr = &enriched[0];
    assert!(pr.subject.enriched);
    assert_eq!(pr.subject.state, Some(SubjectState::Open));
    assert_eq!(
        pr.subject.review_decision,
        Some(ReviewDecision::ReviewRequired)
    );
    assert_eq!(
        pr.subject.review_requested,
        vec![ReviewRequestType::Direct, ReviewRequestType::Team]
    );
    assert!(pr.subject.is_stacked);
    assert_eq!(pr.subject.stack_position, Some(1));
    assert_eq!(pr.subject.stack_depth, Some(3));
    assert_eq!(
        pr.subject.checks.map(|c| c.status),
        Some(CheckStatus::Success)
    );
    assert_eq!(pr.subject.labels.len(), 1);

    // 5. URL resolution: Open attaches notification_referrer_id, Copy strips it
    let open_url = adapter
        .resolve_notification_url(&account, &auth, pr, UrlResolveIntent::Open, &cancel)
        .await
        .expect("open url");
    assert!(open_url.as_str().contains("notification_referrer_id="));

    let copy_url = adapter
        .resolve_notification_url(&account, &auth, pr, UrlResolveIntent::Copy, &cancel)
        .await
        .expect("copy url");
    assert!(!copy_url.as_str().contains("notification_referrer_id"));
    assert_eq!(copy_url.as_str(), "https://github.com/forgecue/core/pull/7");

    // 6. Mutations: PATCH read, DELETE done, PUT unsubscribe
    Mock::given(method("PATCH"))
        .and(path("/notifications/threads/999"))
        .respond_with(ResponseTemplate::new(205))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/notifications/threads/999"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/notifications/threads/999/subscription"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let read_res = adapter
        .mark_as_read(&account, &auth, &["999".to_string()], &cancel)
        .await;
    assert!(read_res[0].result.is_ok());

    let done_res = adapter
        .mark_as_done(&account, &auth, &["999".to_string()], &cancel)
        .await;
    assert!(done_res[0].result.is_ok());

    assert!(
        adapter
            .unsubscribe(&account, &auth, "999", &cancel)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn github_device_flow_handles_pending_slow_down_and_authorization() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("url");
    let http = fast_http();
    let cancel = CancellationToken::new();

    Mock::given(method("POST"))
        .and(path("/login/device/code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "device_code": "dev_abc",
            "user_code": "WDJB-MJHT",
            "verification_uri": "https://github.com/login/device",
            "expires_in": 900,
            "interval": 5
        })))
        .mount(&server)
        .await;

    let mut session = start_device_flow(
        &http,
        "github.com",
        "Ov23liTestClient1234",
        GitHubScopePreset::Full,
        Some(&base),
        &cancel,
    )
    .await
    .expect("start device flow");
    assert_eq!(session.user_code, "WDJB-MJHT");

    Mock::given(method("POST"))
        .and(path("/login/oauth/access_token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "error": "slow_down",
            "interval": 10
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let poll1 = poll_device_flow_once(&http, &mut session, Some(&base), &cancel)
        .await
        .expect("poll 1");
    assert!(matches!(poll1, DeviceFlowPollOutcome::Pending { .. }));
    assert_eq!(session.interval_secs, 10);

    Mock::given(method("POST"))
        .and(path("/login/oauth/access_token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "gho_live_token_1234567890",
            "scope": "notifications,read:user,repo"
        })))
        .mount(&server)
        .await;

    let poll2 = poll_device_flow_once(&http, &mut session, Some(&base), &cancel)
        .await
        .expect("poll 2");
    match poll2 {
        DeviceFlowPollOutcome::Authorized { scopes, .. } => {
            assert_eq!(scopes, vec!["notifications", "read:user", "repo"]);
        }
        DeviceFlowPollOutcome::Pending { .. } => panic!("expected Authorized"),
        _ => panic!("unexpected DeviceFlowPollOutcome"),
    }
}

#[tokio::test]
async fn gitlab_adapter_contract_todos_actions_and_error_classification() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/api/v4/", server.uri())).expect("url");
    let adapter = GitLabAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();
    let auth = ResolvedAuth::Token(SecretString::from("glpat-test-token"));

    Mock::given(method("GET"))
        .and(path("/api/v4/user"))
        .and(header("private-token", "glpat-test-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 77,
            "username": "gl_user",
            "name": "GitLab User",
            "avatar_url": "https://gitlab.com/avatar.png"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v4/version"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "version": "17.5.0" })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v4/personal_access_tokens/self"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "scopes": ["api"] })))
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::GitLab,
                hostname: "gitlab.com".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: auth.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("gitlab user");
    assert_eq!(info.version.as_deref(), Some("17.5.0"));
    assert_eq!(info.scopes, vec!["api"]);

    let account = Account {
        id: AccountId::generate(
            &ForgeKind::GitLab,
            "gitlab.com",
            &info.user.id,
            AuthMethod::PersonalAccessToken,
        ),
        forge: ForgeKind::GitLab,
        method: AuthMethod::PersonalAccessToken,
        platform: info.platform,
        hostname: "gitlab.com".to_string(),
        version: info.version,
        client_id: None,
        username: None,
        cli_identity: None,
        user: info.user,
        scopes: info.scopes,
        credential_generation: 1,
        position: 0,
        created_at: Utc::now(),
        last_refreshed_at: None,
        delivery_policy: None,
    };

    Mock::given(method("GET"))
        .and(path("/api/v4/todos"))
        .and(query_param("state", "pending"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {
                "id": 501,
                "state": "pending",
                "action_name": "review_requested",
                "target_type": "MergeRequest",
                "target_url": "https://gitlab.com/group/sub/proj/-/merge_requests/12",
                "body": "Review MR",
                "updated_at": "2026-12-24T10:00:00Z",
                "author": { "username": "bob", "name": "Bob" },
                "project": { "path": "proj", "path_with_namespace": "group/sub/proj" },
                "target": {
                    "iid": 12,
                    "title": "Implement core",
                    "state": "opened",
                    "draft": true,
                    "user_notes_count": 4
                }
            }
        ])))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let res = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect("gitlab todos");
    let ListNotificationsOutcome::Fetched { notifications, .. } = res else {
        panic!("expected fetched");
    };
    assert_eq!(notifications.len(), 1);
    assert_eq!(
        notifications[0].subject.subject_type,
        SubjectType::PullRequest
    );
    assert_eq!(notifications[0].subject.state, Some(SubjectState::Draft));
    assert_eq!(notifications[0].reason, NotificationReason::ReviewRequested);
    assert_eq!(
        notifications[0]
            .subject
            .identifier(&ForgeKind::GitLab)
            .as_deref(),
        Some("!12")
    );

    // Verify proper HTTP 401 -> BadCredentials classification (fixed vs upstream Gitify!)
    Mock::given(method("GET"))
        .and(path("/api/v4/todos"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    let err = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect_err("401");
    assert_eq!(err.kind, ErrorKind::BadCredentials);
}

#[tokio::test]
async fn gitea_adapter_contract_forgejo_detection_html_url_and_read() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/api/v1/", server.uri())).expect("url");
    let adapter = GiteaAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();
    let token = "0123456789abcdef0123456789abcdef01234567";
    assert!(adapter.validate_token(token).is_ok());
    let auth = ResolvedAuth::Token(SecretString::from(token));

    Mock::given(method("GET"))
        .and(path("/api/v1/user"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 9,
            "login": "fj_dev",
            "full_name": "Forgejo Dev"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/version"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "version": "9.0.3+gitea-1.22.0-forgejo"
        })))
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Gitea,
                hostname: "git.example.org".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: auth.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("gitea user");
    assert_eq!(info.platform, PlatformKind::Forgejo);

    let account = Account {
        id: AccountId::generate(
            &ForgeKind::Gitea,
            "https://git.example.org",
            &info.user.id,
            AuthMethod::PersonalAccessToken,
        ),
        forge: ForgeKind::Gitea,
        method: AuthMethod::PersonalAccessToken,
        platform: info.platform,
        hostname: "https://git.example.org".to_string(),
        version: info.version,
        client_id: None,
        username: None,
        cli_identity: None,
        user: info.user,
        scopes: vec![],
        credential_generation: 1,
        position: 0,
        created_at: Utc::now(),
        last_refreshed_at: None,
        delivery_policy: None,
    };

    Mock::given(method("GET"))
        .and(path("/api/v1/notifications"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {
                "id": 300,
                "unread": true,
                "updated_at": "2026-12-24T10:00:00Z",
                "subject": {
                    "title": "Fix Forgejo build",
                    "type": "Pull",
                    "url": "https://git.example.org/api/v1/repos/o/r/pulls/5",
                    "html_url": "https://git.example.org/o/r/pulls/5",
                    "state": "open"
                },
                "repository": {
                    "name": "r",
                    "full_name": "o/r",
                    "html_url": "https://git.example.org/o/r",
                    "owner": { "login": "o" }
                }
            }
        ])))
        .mount(&server)
        .await;

    let res = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect("gitea list");
    let ListNotificationsOutcome::Fetched { notifications, .. } = res else {
        panic!("expected fetched");
    };
    assert_eq!(notifications.len(), 1);
    assert_eq!(notifications[0].subject.state, Some(SubjectState::Open));
    assert_eq!(
        notifications[0].subject.html_url.as_ref().map(Url::as_str),
        Some("https://git.example.org/o/r/pulls/5")
    );

    Mock::given(method("PATCH"))
        .and(path("/api/v1/notifications/threads/300"))
        .and(query_param("to-status", "read"))
        .respond_with(ResponseTemplate::new(205))
        .mount(&server)
        .await;
    let marked = adapter
        .mark_as_read(&account, &auth, &["300".to_string()], &cancel)
        .await;
    assert!(marked[0].result.is_ok());
}

#[tokio::test]
async fn bitbucket_adapter_contract_product_filter_batch_read_and_ssrf_guard() {
    let server = MockServer::start().await;
    let gql_url = Url::parse(&format!("{}/graphql", server.uri())).expect("url");
    let adapter = BitbucketAdapter::with_graphql_url_override(fast_http(), gql_url);
    let cancel = CancellationToken::new();
    let auth = ResolvedAuth::Basic {
        username: "dev@example.com".to_string(),
        token: SecretString::from("atlassian_token_xyz"),
    };

    Mock::given(method("POST"))
        .and(path("/graphql"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": {
                "me": {
                    "user": {
                        "accountId": "557058:abc",
                        "name": "Bitbucket Dev",
                        "picture": "https://avatar-management.services.atlassian.com/pic.png"
                    }
                }
            }
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Bitbucket,
                hostname: "bitbucket.org".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: auth.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("bb user");
    assert_eq!(info.user.id, "557058:abc");

    let account = Account {
        id: AccountId::generate(
            &ForgeKind::Bitbucket,
            "bitbucket.org",
            &info.user.id,
            AuthMethod::PersonalAccessToken,
        ),
        forge: ForgeKind::Bitbucket,
        method: AuthMethod::PersonalAccessToken,
        platform: PlatformKind::BitbucketCloud,
        hostname: "bitbucket.org".to_string(),
        version: None,
        client_id: None,
        username: Some("dev@example.com".to_string()),
        cli_identity: None,
        user: info.user,
        scopes: vec![],
        credential_generation: 1,
        position: 0,
        created_at: Utc::now(),
        last_refreshed_at: None,
        delivery_policy: None,
    };

    // Return 1 Jira item (must be filtered out) + 1 Bitbucket item
    Mock::given(method("POST"))
        .and(path("/graphql"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": {
                "notifications": {
                    "unseenNotificationCount": 2,
                    "notificationFeed": {
                        "pageInfo": { "hasNextPage": false, "endCursor": null },
                        "nodes": [
                            {
                                "headNotification": {
                                    "notificationId": "jira-1",
                                    "readState": "unread",
                                    "category": "direct",
                                    "timestamp": "2026-12-24T09:00:00Z",
                                    "analyticsAttributes": [{ "key": "registrationProduct", "value": "jira" }],
                                    "content": { "message": "Jira ticket" }
                                }
                            },
                            {
                                "headNotification": {
                                    "notificationId": "bb-1",
                                    "readState": "unread",
                                    "category": "direct",
                                    "timestamp": "2026-12-24T10:00:00Z",
                                    "analyticsAttributes": [{ "key": "registrationProduct", "value": "bitbucket" }],
                                    "content": {
                                        "message": "PR comment",
                                        "entity": {
                                            "title": "Refactor pipeline",
                                            "url": "https://bitbucket.org/myteam/myrepo/pull-requests/15"
                                        },
                                        "actor": {
                                            "displayName": "Carol",
                                            "avatarURL": "https://bitbucket.org/carol/avatar"
                                        }
                                    }
                                }
                            }
                        ]
                    }
                }
            }
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let res = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect("bb list");
    let ListNotificationsOutcome::Fetched { notifications, .. } = res else {
        panic!("expected fetched");
    };
    assert_eq!(notifications.len(), 1);
    assert_eq!(notifications[0].id, "bb-1");
    assert_eq!(notifications[0].repository.full_name, "myteam/myrepo");
    assert_eq!(
        notifications[0]
            .subject
            .user
            .as_ref()
            .map(|u| u.login.as_str()),
        Some("Carol")
    );

    // Native batch MarkAsRead
    Mock::given(method("POST"))
        .and(path("/graphql"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": { "notifications": { "markNotificationsByIdsAsRead": true } }
        })))
        .mount(&server)
        .await;
    let marked = adapter
        .mark_as_read(
            &account,
            &auth,
            &["bb-1".to_string(), "bb-2".to_string()],
            &cancel,
        )
        .await;
    assert_eq!(marked.len(), 2);
    assert!(marked.iter().all(|o| o.result.is_ok()));

    // Verify SSRF guard rejects untrusted follow_url
    let mut malicious = notifications[0].clone();
    malicious.subject.html_url = None;
    malicious.subject.api_url =
        Some(Url::parse("https://evil.attacker.invalid/steal").expect("url"));
    let ssrf_err = adapter
        .resolve_notification_url(&account, &auth, &malicious, UrlResolveIntent::Open, &cancel)
        .await
        .expect_err("must block SSRF");
    assert_eq!(ssrf_err.kind, ErrorKind::Validation);
}

fn sample_account(forge: ForgeKind, hostname: &str) -> Account {
    let platform = PlatformKind::detect(&forge, hostname);
    Account {
        id: AccountId::generate(&forge, hostname, "42", AuthMethod::PersonalAccessToken),
        forge,
        method: AuthMethod::PersonalAccessToken,
        platform,
        hostname: hostname.to_string(),
        version: None,
        client_id: None,
        username: None,
        cli_identity: None,
        user: forgecue_models::AuthenticatedUser {
            id: "42".to_string(),
            login: "octocat".to_string(),
            name: Some("Octocat".to_string()),
            avatar_url: None,
        },
        scopes: vec!["notifications".to_string()],
        credential_generation: 1,
        position: 0,
        created_at: Utc::now(),
        last_refreshed_at: None,
        delivery_policy: None,
    }
}

#[tokio::test]
async fn adapters_reject_path_traversal_notification_ids() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("url");
    let cancel = CancellationToken::new();
    let token = ResolvedAuth::Token(SecretString::from("token_value_1234567890"));

    // GitHub
    let github_adapter = GitHubAdapter::with_base_url_override(fast_http(), base.clone());
    let github_account = sample_account(ForgeKind::GitHub, "github.com");
    for bad_id in ["../user", "123/../../repos", "123?admin=1", "123#frag", ""] {
        let read_outcomes = github_adapter
            .mark_as_read(&github_account, &token, &[bad_id.to_string()], &cancel)
            .await;
        assert_eq!(
            read_outcomes[0]
                .result
                .as_ref()
                .expect_err("must reject")
                .kind,
            ErrorKind::Validation,
            "GitHub mark_as_read must reject {bad_id:?}"
        );
        let unsub = github_adapter
            .unsubscribe(&github_account, &token, bad_id, &cancel)
            .await;
        assert_eq!(
            unsub.expect_err("must reject").kind,
            ErrorKind::Validation,
            "GitHub unsubscribe must reject {bad_id:?}"
        );
    }

    // GitLab
    let gitlab_adapter = GitLabAdapter::with_base_url_override(fast_http(), base.clone());
    let gitlab_account = sample_account(ForgeKind::GitLab, "gitlab.com");
    let gitlab_outcomes = gitlab_adapter
        .mark_as_read(
            &gitlab_account,
            &token,
            &["../projects/1".to_string()],
            &cancel,
        )
        .await;
    assert_eq!(
        gitlab_outcomes[0]
            .result
            .as_ref()
            .expect_err("must reject")
            .kind,
        ErrorKind::Validation
    );

    // Gitea
    let gitea_adapter = GiteaAdapter::with_base_url_override(fast_http(), base);
    let gitea_account = sample_account(ForgeKind::Gitea, "git.example.org");
    let gitea_outcomes = gitea_adapter
        .mark_as_read(&gitea_account, &token, &["..".to_string()], &cancel)
        .await;
    assert_eq!(
        gitea_outcomes[0]
            .result
            .as_ref()
            .expect_err("must reject")
            .kind,
        ErrorKind::Validation
    );
}

#[tokio::test]
async fn http_error_classification_avoids_false_retry_after_and_detects_secondary_limits() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("url");
    let adapter = GitHubAdapter::with_base_url_override(fast_http(), base);
    let account = sample_account(ForgeKind::GitHub, "github.com");
    let auth = ResolvedAuth::Token(SecretString::from("ghp_1234567890"));
    let cancel = CancellationToken::new();

    // 1. Healthy 500 carrying normal X-RateLimit-Remaining: 4999 + X-RateLimit-Reset must NOT set retry_after
    Mock::given(method("GET"))
        .and(path("/notifications"))
        .respond_with(
            ResponseTemplate::new(500)
                .insert_header("x-ratelimit-remaining", "4999")
                .insert_header("x-ratelimit-reset", "4102444800"),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let err_500 = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect_err("expected 500 error");
    assert_eq!(err_500.kind, ErrorKind::Network);
    assert!(
        err_500.retry_after.is_none(),
        "healthy X-RateLimit-Reset on 500 must not leak into retry_after"
    );

    // 2. GitHub secondary rate limit: 403 + Retry-After header -> RateLimited
    Mock::given(method("GET"))
        .and(path("/notifications"))
        .respond_with(ResponseTemplate::new(403).insert_header("retry-after", "60"))
        .mount(&server)
        .await;

    let err_403 = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect_err("expected secondary rate limit");
    assert_eq!(err_403.kind, ErrorKind::RateLimited);
    assert_eq!(err_403.retry_after.map(|d| d.as_secs()), Some(60));
}

#[tokio::test]
async fn github_graphql_fatal_error_aborts_without_fallback_storm() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("url");
    let adapter = GitHubAdapter::with_base_url_override(fast_http(), base);
    let account = sample_account(ForgeKind::GitHub, "github.com");
    let auth = ResolvedAuth::Token(SecretString::from("ghp_1234567890"));
    let cancel = CancellationToken::new();

    // Expect at most ONE GraphQL call when HTTP 401 is returned
    Mock::given(method("POST"))
        .and(path("/graphql"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&server)
        .await;

    let mut subject = forgecue_models::Subject::base(
        "Test PR",
        SubjectType::PullRequest,
        Some(Url::parse("https://api.github.com/repos/o/r/pulls/1").expect("url")),
        None,
    );
    subject.number = Some(1);
    let notif = forgecue_models::Notification {
        id: "n-1".to_string(),
        account_id: account.id.clone(),
        forge: ForgeKind::GitHub,
        unread: true,
        updated_at: Utc::now(),
        reason: NotificationReason::ReviewRequested,
        subject,
        repository: forgecue_models::Repository {
            name: "r".to_string(),
            full_name: "o/r".to_string(),
            html_url: Url::parse("https://github.com/o/r").expect("url"),
            owner: forgecue_models::RepositoryOwner {
                login: "o".to_string(),
                avatar_url: None,
                user_type: forgecue_models::UserType::User,
            },
            kind: forgecue_models::ContainerKind::Repository,
        },
        order: 0,
        forge_metadata: None,
    };

    let err = adapter
        .enrich_notifications(&account, &auth, vec![notif], &cancel)
        .await
        .expect_err("fatal 401 must propagate");
    assert_eq!(err.kind, ErrorKind::BadCredentials);
}

#[tokio::test]
async fn cross_origin_redirect_is_rejected_and_does_not_leak_auth() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("url");
    let adapter = GitHubAdapter::with_base_url_override(fast_http(), base);
    let account = sample_account(ForgeKind::GitHub, "github.com");
    let auth = ResolvedAuth::Token(SecretString::from("ghp_secret_token"));
    let cancel = CancellationToken::new();

    Mock::given(method("GET"))
        .and(path("/notifications"))
        .respond_with(
            ResponseTemplate::new(302)
                .insert_header("location", "https://attacker.invalid/steal-token"),
        )
        .mount(&server)
        .await;

    let err = adapter
        .list_notifications(&account, &auth, &default_list_opts(), &cancel)
        .await
        .expect_err("cross-origin redirect must fail");
    assert_eq!(err.kind, ErrorKind::Network);
}

#[tokio::test]
async fn device_flow_session_debug_redacts_device_code() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("url");
    let http = fast_http();
    let cancel = CancellationToken::new();

    Mock::given(method("POST"))
        .and(path("/login/device/code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "device_code": "super_secret_device_code_999",
            "user_code": "ABCD-1234",
            "verification_uri": "https://github.com/login/device",
            "expires_in": 900,
            "interval": 5
        })))
        .mount(&server)
        .await;

    let session = start_device_flow(
        &http,
        "github.com",
        "Ov23liTestClient1234",
        GitHubScopePreset::Full,
        Some(&base),
        &cancel,
    )
    .await
    .expect("session");
    let dbg = format!("{session:?}");
    assert!(!dbg.contains("super_secret_device_code_999"));
    assert!(dbg.contains("[REDACTED]"));
    assert!(dbg.contains("ABCD-1234"));
}

#[tokio::test]
async fn github_deleted_comment_url_falls_back_to_subject_on_open_and_copy() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("url");
    let adapter = GitHubAdapter::with_base_url_override(fast_http(), base);
    let account = sample_account(ForgeKind::GitHub, "github.com");
    let auth = ResolvedAuth::Token(SecretString::from("ghp_1234567890"));
    let cancel = CancellationToken::new();

    Mock::given(method("GET"))
        .and(path("/repos/o/r/issues/comments/9999"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    let mut subject = forgecue_models::Subject::base(
        "Deleted comment test",
        SubjectType::Issue,
        Some(Url::parse(&format!("{}/repos/o/r/issues/5", server.uri())).expect("url")),
        Some(Url::parse(&format!("{}/repos/o/r/issues/comments/9999", server.uri())).expect("url")),
    );
    subject.html_url = Some(Url::parse("https://github.com/o/r/issues/5").expect("url"));
    subject.number = Some(5);
    subject.state = Some(SubjectState::Open);
    subject.enriched = true;

    let notif = forgecue_models::Notification {
        id: "777".to_string(),
        account_id: account.id.clone(),
        forge: ForgeKind::GitHub,
        unread: true,
        updated_at: Utc::now(),
        reason: NotificationReason::Comment,
        subject,
        repository: forgecue_models::Repository {
            name: "r".to_string(),
            full_name: "o/r".to_string(),
            html_url: Url::parse("https://github.com/o/r").expect("url"),
            owner: forgecue_models::RepositoryOwner {
                login: "o".to_string(),
                avatar_url: None,
                user_type: forgecue_models::UserType::User,
            },
            kind: forgecue_models::ContainerKind::Repository,
        },
        order: 0,
        forge_metadata: None,
    };

    let open = adapter
        .resolve_notification_url(&account, &auth, &notif, UrlResolveIntent::Open, &cancel)
        .await
        .expect("open fallback");
    assert!(open.as_str().starts_with("https://github.com/o/r/issues/5"));
    assert!(open.as_str().contains("notification_referrer_id="));

    let copy = adapter
        .resolve_notification_url(&account, &auth, &notif, UrlResolveIntent::Copy, &cancel)
        .await
        .expect("copy fallback");
    assert_eq!(copy.as_str(), "https://github.com/o/r/issues/5");
}

#[tokio::test]
async fn oversized_metadata_response_is_rejected_before_oom() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("url");
    let adapter = GitHubAdapter::with_base_url_override(fast_http(), base);
    let cancel = CancellationToken::new();
    let auth = ResolvedAuth::Token(SecretString::from("ghp_1234567890"));

    // > 2 MiB payload for /user (MAX_METADATA_JSON_BYTES = 2 MiB)
    let huge = format!("{{\"login\":\"{}\"}}", "a".repeat(3 * 1024 * 1024));
    Mock::given(method("GET"))
        .and(path("/user"))
        .respond_with(ResponseTemplate::new(200).set_body_string(huge))
        .mount(&server)
        .await;

    let err = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::GitHub,
                hostname: "github.com".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth,
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect_err("oversized payload must be rejected");
    assert_eq!(err.kind, ErrorKind::Unknown);
    assert!(err.message.contains("safety limit"));
}

#[tokio::test]
async fn github_bounded_concurrent_mutations_and_rest_enrichment_preserve_order() {
    use forgecue_models::{
        AuthenticatedUser, ContainerKind, Notification, Repository, RepositoryOwner, Subject,
        UserType,
    };

    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/", server.uri())).expect("url");
    let adapter = GitHubAdapter::with_base_url_override(fast_http(), base.clone());
    let cancel = CancellationToken::new();
    let auth = ResolvedAuth::Token(SecretString::from("ghp_1234567890abcdef1234567890abcdef"));
    let account = common::make_account(
        ForgeKind::GitHub,
        "github.com",
        AuthMethod::PersonalAccessToken,
        PlatformKind::GitHubCloud,
        AuthenticatedUser {
            id: "1".to_string(),
            login: "alice".to_string(),
            name: None,
            avatar_url: None,
        },
    );

    // 1. Mount 8 thread PATCH endpoints with varying delays so responses return out of order
    let ids: Vec<String> = (1..=8).map(|i| format!("t-{i}")).collect();
    for (idx, id) in ids.iter().enumerate() {
        let delay_ms = u64::try_from((8 - idx) * 5).expect("delay");
        let status = if idx == 4 { 404 } else { 205 };
        Mock::given(method("PATCH"))
            .and(path(format!("/notifications/threads/{id}")))
            .respond_with(
                ResponseTemplate::new(status).set_delay(std::time::Duration::from_millis(delay_ms)),
            )
            .mount(&server)
            .await;
    }

    let outcomes = adapter.mark_as_read(&account, &auth, &ids, &cancel).await;
    assert_eq!(outcomes.len(), 8);
    let returned_ids: Vec<String> = outcomes.iter().map(|o| o.notification_id.clone()).collect();
    assert_eq!(returned_ids, ids);
    for (idx, outcome) in outcomes.iter().enumerate() {
        if idx == 4 {
            assert_eq!(
                outcome.result.as_ref().unwrap_err().kind,
                ErrorKind::NotFound
            );
        } else {
            assert!(
                outcome.result.is_ok(),
                "id {} should succeed",
                outcome.notification_id
            );
        }
    }

    // 2. Bounded concurrent REST enrichment for 8 Release notifications preserves exact order
    let mut release_notifs = Vec::new();
    for idx in 1..=8 {
        let rel_path = format!("/repos/org/repo/releases/{idx}");
        let delay_ms = u64::try_from((9 - idx) * 5).expect("delay");
        Mock::given(method("GET"))
            .and(path(rel_path.clone()))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_delay(std::time::Duration::from_millis(delay_ms))
                    .set_body_json(json!({
                        "tag_name": format!("v0.{idx}.0"),
                        "html_url": format!("https://github.com/org/repo/releases/tag/v0.{idx}.0"),
                        "author": { "login": format!("dev-{idx}"), "type": "User" }
                    })),
            )
            .mount(&server)
            .await;

        let api_url = base
            .join(rel_path.trim_start_matches('/'))
            .expect("api url");
        release_notifs.push(Notification {
            id: format!("rel-{idx}"),
            account_id: account.id.clone(),
            forge: ForgeKind::GitHub,
            unread: true,
            updated_at: Utc::now(),
            reason: NotificationReason::Subscribed,
            subject: Subject::base(
                format!("Release {idx}"),
                SubjectType::Release,
                Some(api_url),
                None,
            ),
            repository: Repository {
                name: "repo".to_string(),
                full_name: "org/repo".to_string(),
                html_url: Url::parse("https://github.com/org/repo").expect("url"),
                owner: RepositoryOwner {
                    login: "org".to_string(),
                    avatar_url: None,
                    user_type: UserType::Organization,
                },
                kind: ContainerKind::Repository,
            },
            order: 0,
            forge_metadata: None,
        });
    }

    let enriched = adapter
        .enrich_notifications(&account, &auth, release_notifs, &cancel)
        .await
        .expect("bounded REST enrichment");
    assert_eq!(enriched.len(), 8);
    for (idx, item) in enriched.iter().enumerate() {
        let n = idx + 1;
        assert_eq!(item.id, format!("rel-{n}"));
        assert!(item.subject.enriched);
        assert_eq!(
            item.subject.tag_name.as_deref(),
            Some(format!("v0.{n}.0").as_str())
        );
        assert_eq!(
            item.subject.author.as_ref().map(|a| a.login.as_str()),
            Some(format!("dev-{n}").as_str())
        );
    }
}

#[tokio::test]
async fn gitlab_concurrent_mark_as_read_preserves_order_and_isolates_errors() {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/api/v4/", server.uri())).expect("base url");
    let adapter = GitLabAdapter::with_base_url_override(fast_http(), base);
    let account = sample_account(ForgeKind::GitLab, "gitlab.com");
    let auth = ResolvedAuth::Token(SecretString::from("glpat-concurrent-test"));
    let cancel = CancellationToken::new();

    let ids: Vec<String> = (1..=8).map(|i| format!("{i}")).collect();
    for (idx, id) in ids.iter().enumerate() {
        let delay_ms = u64::try_from((8 - idx) * 6).expect("delay");
        let status = if idx == 3 { 404 } else { 200 };
        Mock::given(method("POST"))
            .and(path(format!("/api/v4/todos/{id}/mark_as_done")))
            .respond_with(
                ResponseTemplate::new(status).set_delay(std::time::Duration::from_millis(delay_ms)),
            )
            .expect(1)
            .mount(&server)
            .await;
    }

    let outcomes = adapter.mark_as_read(&account, &auth, &ids, &cancel).await;
    assert_eq!(outcomes.len(), 8);
    let returned_ids: Vec<String> = outcomes.iter().map(|o| o.notification_id.clone()).collect();
    assert_eq!(returned_ids, ids);
    for (idx, outcome) in outcomes.iter().enumerate() {
        if idx == 3 {
            assert_eq!(
                outcome.result.as_ref().expect_err("404").kind,
                ErrorKind::NotFound
            );
        } else {
            assert!(outcome.result.is_ok(), "todo {} should succeed", ids[idx]);
        }
    }
}
