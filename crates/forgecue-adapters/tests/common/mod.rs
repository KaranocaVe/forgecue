//! Shared helpers for adapter contract tests.
#![allow(dead_code, clippy::expect_used)]

use chrono::Utc;
use forgecue_adapters::{
    AuthenticatedAccountInfo, ForgeHttpClient, ListNotificationsOptions, RetryPolicy,
};
use forgecue_models::{Account, AccountId, AuthMethod, AuthenticatedUser, ForgeKind, PlatformKind};

pub(crate) fn fast_http() -> ForgeHttpClient {
    fast_http_with_retries(1)
}

pub(crate) fn fast_http_no_retry() -> ForgeHttpClient {
    fast_http_with_retries(0)
}

pub(crate) fn fast_http_with_retries(max_retries: u32) -> ForgeHttpClient {
    ForgeHttpClient::new(RetryPolicy {
        max_retries,
        base_delay: std::time::Duration::from_millis(10),
        max_delay: std::time::Duration::from_millis(50),
    })
    .expect("http client")
}

pub(crate) fn default_list_opts() -> ListNotificationsOptions {
    ListNotificationsOptions {
        fetch_all_pages: true,
        fetch_read: false,
        participating: false,
        max_pages: 5,
        if_none_match: None,
        if_modified_since: None,
    }
}

pub(crate) fn make_account(
    forge: ForgeKind,
    hostname: &str,
    method: AuthMethod,
    platform: PlatformKind,
    user: AuthenticatedUser,
) -> Account {
    Account {
        id: AccountId::generate(&forge, hostname, &user.id, method),
        forge,
        method,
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

pub(crate) fn make_account_from_info(
    forge: ForgeKind,
    hostname: &str,
    info: AuthenticatedAccountInfo,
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
