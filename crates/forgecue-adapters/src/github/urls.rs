//! GitHub API endpoint routing, notification URL resolution, referrer tagging, and web shortcuts.

use base64::Engine as _;
use forgecue_models::{Account, AuthMethod, CoreError, ForgeKind, Notification, PlatformKind};
use secrecy::ExposeSecret;
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use url::Url;

use super::{GitHubAdapter, auth};
use crate::http::{append_path_segments, ensure_same_origin, parse_safe_web_url, static_url};
use crate::traits::{AccountWebUrls, ResolvedAuth, UrlResolveIntent};

/// Compute GitHub's `notification_referrer_id` parameter (`base64("018:NotificationThread{id}:{user_id}")`).
pub fn notification_referrer_id(notification_id: &str, user_id: &str) -> String {
    let raw = format!("018:NotificationThread{notification_id}:{user_id}");
    base64::engine::general_purpose::STANDARD.encode(raw)
}

impl GitHubAdapter {
    pub(super) fn rest_base_url(&self, hostname: &str) -> Result<Url, CoreError> {
        if let Some(ov) = &self.api_base_override {
            return Ok(ov.clone());
        }
        let host = auth::validate_github_hostname(hostname)?;
        let raw = match PlatformKind::detect(&ForgeKind::GitHub, &host) {
            PlatformKind::GitHubCloud => "https://api.github.com/".to_string(),
            PlatformKind::GitHubEnterpriseCloudDataResidency => format!("https://api.{host}/"),
            _ => format!("https://{host}/api/v3/"),
        };
        Url::parse(&raw).map_err(|e| CoreError::validation(format!("invalid REST base URL: {e}")))
    }

    pub(super) fn graphql_url(&self, hostname: &str) -> Result<Url, CoreError> {
        if let Some(ov) = &self.api_base_override {
            return ov
                .join("graphql")
                .map_err(|e| CoreError::validation(format!("invalid GraphQL URL: {e}")));
        }
        let host = auth::validate_github_hostname(hostname)?;
        let raw = match PlatformKind::detect(&ForgeKind::GitHub, &host) {
            PlatformKind::GitHubCloud => "https://api.github.com/graphql".to_string(),
            PlatformKind::GitHubEnterpriseCloudDataResidency => {
                format!("https://api.{host}/graphql")
            }
            _ => format!("https://{host}/api/graphql"),
        };
        Url::parse(&raw).map_err(|e| CoreError::validation(format!("invalid GraphQL URL: {e}")))
    }

    pub(super) async fn resolve_notification_url_impl(
        &self,
        account: &Account,
        auth_val: &ResolvedAuth,
        notification: &Notification,
        intent: UrlResolveIntent,
        cancel: &CancellationToken,
    ) -> Result<Url, CoreError> {
        if cancel.is_cancelled() {
            return Err(CoreError::cancelled());
        }
        let mut resolved = if let Some(html) = &notification.subject.html_url {
            Ok(html.clone())
        } else {
            let cache_key =
                Self::gh_cli_cache_key(&account.hostname, Some(&account.user.id), auth_val);
            let auth_header = self
                .resolve_auth_header(&account.hostname, Some(&account.user.id), auth_val, cancel)
                .await;
            match auth_header {
                Ok(h) => {
                    let mut candidate = None;
                    if let Some(comment_url) = &notification.subject.latest_comment_api_url {
                        match self
                            .follow_json(
                                account,
                                h.expose_secret(),
                                cache_key.as_ref(),
                                comment_url,
                                cancel,
                            )
                            .await
                        {
                            Ok(val) => {
                                if let Some(u) = val
                                    .get("html_url")
                                    .and_then(Value::as_str)
                                    .and_then(parse_safe_web_url)
                                {
                                    candidate = Some(Ok(u));
                                }
                            }
                            Err(err)
                                if matches!(err.http_status, Some(404 | 410))
                                    && notification.subject.api_url.as_ref()
                                        != Some(comment_url) =>
                            {
                                // Deleted comment: fall through to subject API URL for BOTH Open and Copy
                            }
                            Err(err) => {
                                candidate = Some(Err(err));
                            }
                        }
                    }

                    if candidate.is_none()
                        && let Some(api_url) = &notification.subject.api_url
                    {
                        match self
                            .follow_json(
                                account,
                                h.expose_secret(),
                                cache_key.as_ref(),
                                api_url,
                                cancel,
                            )
                            .await
                        {
                            Ok(val) => {
                                if let Some(u) = val
                                    .get("html_url")
                                    .and_then(Value::as_str)
                                    .and_then(parse_safe_web_url)
                                {
                                    candidate = Some(Ok(u));
                                }
                            }
                            Err(err) => {
                                candidate = Some(Err(err));
                            }
                        }
                    }

                    candidate.unwrap_or_else(|| Ok(notification.default_web_url()))
                }
                Err(e) => Err(e),
            }
        };

        if let Err(err) = resolved {
            if err.is_cancelled() {
                return Err(err);
            }
            match intent {
                UrlResolveIntent::Open => resolved = Ok(notification.default_web_url()),
                UrlResolveIntent::Copy => return Err(err),
            }
        }

        let mut url = resolved?;
        apply_url_intent(account, notification, &mut url, intent);
        Ok(url)
    }

    pub(super) fn account_web_urls_impl(account: &Account) -> AccountWebUrls {
        let origin =
            Url::parse(&account.origin_url()).unwrap_or_else(|_| static_url("https://github.com"));
        let mk =
            |segs: &[&str]| append_path_segments(&origin, segs).unwrap_or_else(|_| origin.clone());
        let settings = match account.method {
            AuthMethod::CustomOAuthApp => match account.client_id.as_deref() {
                Some(cid) => mk(&["settings", "connections", "applications", cid]),
                None => mk(&["settings", "developers"]),
            },
            AuthMethod::GitHubCli | AuthMethod::OAuthDeviceFlow => {
                mk(&["settings", "applications"])
            }
            AuthMethod::PersonalAccessToken | AuthMethod::None | _ => mk(&["settings", "tokens"]),
        };
        AccountWebUrls {
            profile: Some(mk(&[account.user.login.as_str()])),
            settings: Some(settings),
            issues: Some(mk(&["issues"])),
            pull_requests: Some(mk(&["pulls"])),
            notifications: Some(mk(&["notifications"])),
            pat_settings: Some(mk(&["settings", "tokens"])),
        }
    }
}

fn apply_url_intent(
    account: &Account,
    notification: &Notification,
    url: &mut Url,
    intent: UrlResolveIntent,
) {
    let existing: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(k, _)| k != "notification_referrer_id")
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();

    match intent {
        UrlResolveIntent::Open => {
            // Only attach GitHub notification_referrer_id when URL matches the account's web origin
            let same_web_origin = Url::parse(&account.origin_url())
                .is_ok_and(|orig| ensure_same_origin(&orig, url, false).is_ok());
            if !same_web_origin {
                return;
            }
            let referrer = notification_referrer_id(&notification.id, &account.user.id);
            let mut qp = url.query_pairs_mut();
            qp.clear();
            for (k, v) in existing {
                qp.append_pair(&k, &v);
            }
            qp.append_pair("notification_referrer_id", &referrer);
        }
        UrlResolveIntent::Copy => {
            if existing.is_empty() {
                url.set_query(None);
            } else {
                let mut qp = url.query_pairs_mut();
                qp.clear();
                for (k, v) in existing {
                    qp.append_pair(&k, &v);
                }
            }
        }
    }
}
