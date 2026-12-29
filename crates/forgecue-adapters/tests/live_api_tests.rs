//! Live production API verification tests (strictly gated behind `#[ignore]`).
//!
//! Run manually with:
//! `cargo test -p forgecue-adapters --test live_api_tests -- --ignored --nocapture`
//!
//! Optional read-only live credentials via environment variables (never printed or mutated):
//! - `FORGECUE_LIVE_HF_TOKEN`
//! - `FORGECUE_LIVE_GITEE_TOKEN`
//! - `FORGECUE_LIVE_GITCODE_TOKEN`
//! - `FORGECUE_LIVE_LINEAR_TOKEN`
//! - `FORGECUE_LIVE_SENTRY_TOKEN`
//!
//! Normal offline CI (`cargo test`) skips every test in this file automatically.
#![allow(clippy::expect_used)]

use chrono::Utc;
use forgecue_adapters::{
    AuthVerifyRequest, DiscourseAdapter, FeedAdapter, ForgeAdapter, ForgeHttpClient, GerritAdapter,
    GitCodeAdapter, GiteeAdapter, HuggingFaceAdapter, LinearAdapter, ListNotificationsOptions,
    ListNotificationsOutcome, NtfyAdapter, ResolvedAuth, RetryPolicy, SentryAdapter,
};
use forgecue_models::{Account, AccountId, AuthMethod, ErrorKind, ForgeKind, SubjectType};
use secrecy::SecretString;
use tokio_util::sync::CancellationToken;

fn live_http() -> ForgeHttpClient {
    ForgeHttpClient::new(RetryPolicy::default()).expect("http client")
}

fn read_only_list_opts() -> ListNotificationsOptions {
    ListNotificationsOptions {
        fetch_all_pages: false,
        fetch_read: true,
        participating: false,
        max_pages: 1,
        if_none_match: None,
        if_modified_since: None,
    }
}

#[tokio::test]
#[ignore = "live network test; run explicitly with -- --ignored"]
async fn live_atom_and_rss_feeds_with_conditional_304() {
    let adapter = FeedAdapter::new(live_http());
    let cancel = CancellationToken::new();

    for feed_url in [
        "https://github.com/rust-lang/rust/releases.atom",
        "https://blog.rust-lang.org/feed.xml",
    ] {
        let info = adapter
            .fetch_authenticated_user(
                &AuthVerifyRequest {
                    forge: ForgeKind::Feed,
                    hostname: feed_url.to_string(),
                    method: AuthMethod::None,
                    auth: ResolvedAuth::None,
                    client_id: None,
                },
                &cancel,
            )
            .await
            .expect("live feed verify");
        assert_ne!(info.user.login, "");

        let acct = Account {
            id: AccountId::generate(&ForgeKind::Feed, feed_url, &info.user.id, AuthMethod::None),
            forge: ForgeKind::Feed,
            method: AuthMethod::None,
            platform: info.platform,
            hostname: feed_url.to_string(),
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

        let first = adapter
            .list_notifications(&acct, &ResolvedAuth::None, &read_only_list_opts(), &cancel)
            .await
            .expect("live feed fetch");

        let ListNotificationsOutcome::Fetched {
            notifications,
            etag,
            last_modified,
            ..
        } = first
        else {
            panic!("expected Fetched on initial request");
        };
        assert!(
            !notifications.is_empty(),
            "expected entries from {feed_url}"
        );
        if feed_url.ends_with("releases.atom") {
            assert_eq!(notifications[0].subject.subject_type, SubjectType::Release);
        }
        eprintln!(
            "[LIVE Feed] {} -> {} entries (first: '{}', etag={:?}, last_modified={:?})",
            feed_url,
            notifications.len(),
            notifications[0].subject.title,
            etag,
            last_modified
        );

        // Verify live HTTP 304 Not Modified when server returned ETag or Last-Modified
        if etag.is_some() || last_modified.is_some() {
            let mut cond = read_only_list_opts();
            cond.if_none_match = etag;
            cond.if_modified_since = last_modified;
            let second = adapter
                .list_notifications(&acct, &ResolvedAuth::None, &cond, &cancel)
                .await
                .expect("live conditional feed fetch");
            assert!(
                matches!(second, ListNotificationsOutcome::NotModified { .. }),
                "expected 304 NotModified from {feed_url}"
            );
            eprintln!("[LIVE Feed] {feed_url} -> 304 Not Modified verified!");
        }
    }
}

#[tokio::test]
#[ignore = "live network test; run explicitly with -- --ignored"]
async fn live_ntfy_public_topic_publish_verify_and_ndjson_poll() {
    let http = live_http();
    let adapter = NtfyAdapter::new(http.clone());
    let cancel = CancellationToken::new();

    let suffix = Utc::now().timestamp_nanos_opt().unwrap_or(0);
    let topic = format!("forgecue-live-verify-{suffix}");
    let topic_url = format!("https://ntfy.sh/{topic}");

    // 1. Publish a real ephemeral message to ntfy.sh
    let mut pub_headers = reqwest::header::HeaderMap::new();
    pub_headers.insert(
        "Title",
        reqwest::header::HeaderValue::from_static("ForgeCue Live Verification"),
    );
    pub_headers.insert("Priority", reqwest::header::HeaderValue::from_static("4"));
    pub_headers.insert(
        "Tags",
        reqwest::header::HeaderValue::from_static("rocket,white_check_mark"),
    );
    pub_headers.insert(
        "Click",
        reqwest::header::HeaderValue::from_static("https://github.com/KaranocaVe/forgecue"),
    );
    let publish_resp = http
        .send(
            reqwest::Method::POST,
            url::Url::parse(&topic_url).expect("ntfy topic url"),
            pub_headers,
            Some(b"Live NDJSON poll verification payload".to_vec()),
            &cancel,
        )
        .await
        .expect("publish ntfy");
    assert!(
        publish_resp.status().is_success(),
        "ntfy publish failed: {}",
        publish_resp.status()
    );

    // 2. Verify topic via GET /{topic}/auth (unauthenticated)
    let info = adapter
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Ntfy,
                hostname: topic_url.clone(),
                method: AuthMethod::None,
                auth: ResolvedAuth::None,
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect("ntfy auth verify");

    let acct = Account {
        id: AccountId::generate(
            &ForgeKind::Ntfy,
            &topic_url,
            &info.user.id,
            AuthMethod::None,
        ),
        forge: ForgeKind::Ntfy,
        method: AuthMethod::None,
        platform: info.platform,
        hostname: topic_url.clone(),
        version: None,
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

    // 3. Poll NDJSON messages (allow up to 3s for ntfy.sh's asynchronous cache batch flush)
    let mut notifications = Vec::new();
    for attempt in 0..6 {
        let outcome = adapter
            .list_notifications(&acct, &ResolvedAuth::None, &read_only_list_opts(), &cancel)
            .await
            .expect("ntfy list");
        let ListNotificationsOutcome::Fetched {
            notifications: batch,
            ..
        } = outcome
        else {
            panic!("expected Fetched from ntfy");
        };
        if !batch.is_empty() {
            notifications = batch;
            break;
        }
        if attempt < 5 {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    }
    assert_eq!(notifications.len(), 1);
    assert_eq!(notifications[0].subject.title, "ForgeCue Live Verification");
    assert_eq!(notifications[0].subject.subject_type, SubjectType::Message);
    assert_eq!(
        notifications[0]
            .subject
            .html_url
            .as_ref()
            .map(url::Url::as_str),
        Some("https://github.com/KaranocaVe/forgecue")
    );
    assert_eq!(notifications[0].subject.labels.len(), 2);
    eprintln!(
        "[LIVE ntfy] {topic_url} -> verified 1 real message (id={})",
        notifications[0].id
    );
}

#[tokio::test]
#[ignore = "live network test; run explicitly with -- --ignored"]
async fn live_production_endpoints_auth_classification_and_gerrit_xssi() {
    let http = live_http();
    let cancel = CancellationToken::new();
    let bogus = ResolvedAuth::Token(SecretString::from("forgecue_invalid_probe_token_0000"));

    // 1. Gerrit live XSSI check against Google Gerrit + standard OpenDev Gerrit 401 classification
    for host in [
        "https://gerrit-review.googlesource.com",
        "https://review.opendev.org",
    ] {
        let ver_resp = http
            .send(
                reqwest::Method::GET,
                url::Url::parse(&format!("{host}/config/server/version")).expect("gerrit url"),
                reqwest::header::HeaderMap::new(),
                None,
                &cancel,
            )
            .await
            .expect("live gerrit version");
        assert!(ver_resp.status().is_success());
        let raw_bytes = ver_resp.bytes().await.expect("bytes");
        assert!(
            raw_bytes.starts_with(b")]}'\n"),
            "expected Gerrit XSSI prefix from {host}"
        );
        let stripped = forgecue_adapters::gerrit::strip_gerrit_xssi_prefix(&raw_bytes);
        let version: String = serde_json::from_slice(stripped).expect("valid gerrit version JSON");
        assert_ne!(version, "");
        eprintln!("[LIVE Gerrit] {host} version = {version}");
    }

    let gerrit = GerritAdapter::new(http.clone());
    let gerrit_err = gerrit
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Gerrit,
                hostname: "https://review.opendev.org".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: ResolvedAuth::Basic {
                    username: "forgecue_invalid_probe".to_string(),
                    token: SecretString::from("invalid_secret"),
                },
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect_err("gerrit bogus creds must fail");
    assert_eq!(gerrit_err.kind, ErrorKind::BadCredentials);
    eprintln!(
        "[LIVE Gerrit] review.opendev.org invalid auth -> {:?}",
        gerrit_err.kind
    );

    // 2. Discourse live check against users.rust-lang.org
    let discourse = DiscourseAdapter::new(http.clone());
    let disc_err = discourse
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Discourse,
                hostname: "https://users.rust-lang.org".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: bogus.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect_err("discourse bogus key must fail");
    assert_eq!(disc_err.kind, ErrorKind::BadCredentials);
    eprintln!(
        "[LIVE Discourse] users.rust-lang.org invalid key -> {:?}",
        disc_err.kind
    );

    // 3. Gitee live check
    let gitee = GiteeAdapter::new(http.clone());
    let gitee_err = gitee
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Gitee,
                hostname: "gitee.com".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: bogus.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect_err("gitee bogus token must fail");
    assert_eq!(gitee_err.kind, ErrorKind::BadCredentials);
    eprintln!(
        "[LIVE Gitee] gitee.com invalid token -> {:?}",
        gitee_err.kind
    );

    // 4. GitCode live check
    let gitcode = GitCodeAdapter::new(http.clone());
    let gitcode_err = gitcode
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::GitCode,
                hostname: "gitcode.com".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: bogus.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect_err("gitcode bogus token must fail");
    assert_eq!(gitcode_err.kind, ErrorKind::BadCredentials);
    eprintln!(
        "[LIVE GitCode] api.gitcode.com invalid token -> {:?}",
        gitcode_err.kind
    );

    // 5. Linear live check
    let linear = LinearAdapter::new(http.clone());
    let linear_err = linear
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Linear,
                hostname: "linear.app".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: bogus.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect_err("linear bogus key must fail");
    assert_eq!(linear_err.kind, ErrorKind::BadCredentials);
    eprintln!(
        "[LIVE Linear] api.linear.app invalid key -> {:?}",
        linear_err.kind
    );

    // 6. Sentry live check
    let sentry = SentryAdapter::new(http.clone());
    let sentry_err = sentry
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::Sentry,
                hostname: "sentry.io".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: bogus.clone(),
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect_err("sentry bogus token must fail");
    assert_eq!(sentry_err.kind, ErrorKind::BadCredentials);
    eprintln!(
        "[LIVE Sentry] sentry.io invalid token -> {:?}",
        sentry_err.kind
    );

    // 7. Hugging Face Hub live invalid token check
    let hf = HuggingFaceAdapter::new(http);
    let hf_err = hf
        .fetch_authenticated_user(
            &AuthVerifyRequest {
                forge: ForgeKind::HuggingFace,
                hostname: "huggingface.co".to_string(),
                method: AuthMethod::PersonalAccessToken,
                auth: bogus,
                client_id: None,
            },
            &cancel,
        )
        .await
        .expect_err("hf bogus token must fail");
    assert_eq!(hf_err.kind, ErrorKind::BadCredentials);
    eprintln!(
        "[LIVE HuggingFace] huggingface.co invalid token -> {:?}",
        hf_err.kind
    );
}

#[tokio::test]
#[ignore = "live network test; run explicitly with -- --ignored"]
async fn live_huggingface_authenticated_readonly_sync_when_env_present() {
    let Ok(raw_token) = std::env::var("FORGECUE_LIVE_HF_TOKEN") else {
        eprintln!("[LIVE HuggingFace] skipped (FORGECUE_LIVE_HF_TOKEN unset)");
        return;
    };
    let trimmed = raw_token.trim().to_string();
    if trimmed.is_empty() {
        return;
    }

    let adapter = HuggingFaceAdapter::new(live_http());
    let cancel = CancellationToken::new();
    let auth = ResolvedAuth::Token(SecretString::from(trimmed));

    let verify = adapter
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
        .await;
    let info = match verify {
        Ok(i) => i,
        Err(err) if err.kind == ErrorKind::MissingScopes => {
            eprintln!(
                "[LIVE HuggingFace] OAuth CLI token cleanly rejected with MissingScopes: {err}"
            );
            return;
        }
        Err(err) => panic!("unexpected live HF whoami error: {err}"),
    };
    assert_ne!(info.user.id, "");
    assert_ne!(info.user.login, "");
    eprintln!(
        "[LIVE HuggingFace] authenticated as @{} (id={}, avatar={:?})",
        info.user.login, info.user.id, info.user.avatar_url
    );

    let acct = Account {
        id: AccountId::generate(
            &ForgeKind::HuggingFace,
            "huggingface.co",
            &info.user.id,
            AuthMethod::PersonalAccessToken,
        ),
        forge: ForgeKind::HuggingFace,
        method: AuthMethod::PersonalAccessToken,
        platform: info.platform,
        hostname: "huggingface.co".to_string(),
        version: None,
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

    // Strictly READ-ONLY call (never mutates real user notifications!)
    let outcome = adapter
        .list_notifications(&acct, &auth, &read_only_list_opts(), &cancel)
        .await;
    match outcome {
        Ok(ListNotificationsOutcome::Fetched { notifications, .. }) => {
            eprintln!(
                "[LIVE HuggingFace] GET /api/notifications -> 200 OK ({} notifications)",
                notifications.len()
            );
        }
        Ok(ListNotificationsOutcome::NotModified { .. }) => {
            eprintln!("[LIVE HuggingFace] GET /api/notifications -> 304 NotModified");
        }
        Err(err) if err.kind == ErrorKind::ActionForbidden => {
            // Fine-grained HF tokens without notification read permission cleanly return 403
            eprintln!(
                "[LIVE HuggingFace] GET /api/notifications -> ActionForbidden (token scope lacks notifications read): {err}"
            );
        }
        Err(err) => panic!("unexpected live HF error: {err}"),
        Ok(_) => panic!("unexpected ListNotificationsOutcome"),
    }
}
