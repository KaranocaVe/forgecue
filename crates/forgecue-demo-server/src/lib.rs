//! Unified loopback HTTP/1.1 mock server for ForgeCue visual QA and screenshot harnesses.
//!
//! Serves deterministic, realistic multi-forge fixtures over `127.0.0.1` for GNOME, KDE,
//! Windows, and macOS screenshot runners and interactive QA:
//! - GitHub REST + GraphQL (`FetchMergedNotifications`) + OAuth Device Flow
//! - GitLab API v4
//! - Bitbucket Data Center REST API v1.0 & servlet endpoints (both `/bbdc/...` and unprefixed)
//! - Sentry API v0
//! - Gotify push relay (both `/gotify/...` and unprefixed root paths)
//! - Atom 1.0 & RSS 2.0 feeds

#![forbid(unsafe_code)]

mod fixtures;
mod http;

use std::fmt;
use std::io;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// Fixture profile selecting platform-tuned visual QA datasets.
///
/// Every profile serves all 6 protocol families (GitHub REST + GraphQL + OAuth Device Flow,
/// GitLab, Bitbucket Data Center, Sentry, Gotify, and Atom/RSS Feeds) so any client or test
/// harness can enroll any combination of accounts against any profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DemoProfile {
    /// Cross-platform superset combining canonical showcase fixtures across all forges.
    #[default]
    Unified,
    /// GNOME (GTK 4 / Libadwaita) visual QA dataset (`alice-dev`, PR `#1936`, `BILL-404`, NAS 82°C).
    Gnome,
    /// KDE Plasma 6 (Kirigami) visual QA dataset (`elena`, PR `#666`, `AUTH-999`, Cat force-push).
    Kde,
    /// Windows 11 (WinUI 3) visual QA dataset (`alice`, PR `#1337`, `BILL-404`, NAS 82°C).
    Windows,
}

impl DemoProfile {
    /// All supported profiles in canonical order.
    pub const ALL: [Self; 4] = [Self::Unified, Self::Gnome, Self::Kde, Self::Windows];

    /// Lowercase wire/CLI representation of this profile.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unified => "unified",
            Self::Gnome => "gnome",
            Self::Kde => "kde",
            Self::Windows => "windows",
        }
    }
}

impl fmt::Display for DemoProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Error returned when parsing a [`DemoProfile`] from a string fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseProfileError {
    input: String,
}

impl fmt::Display for ParseProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown demo profile '{}'; expected one of: unified, gnome, kde, windows",
            self.input
        )
    }
}

impl std::error::Error for ParseProfileError {}

impl FromStr for DemoProfile {
    type Err = ParseProfileError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "unified" => Ok(Self::Unified),
            "gnome" => Ok(Self::Gnome),
            "kde" => Ok(Self::Kde),
            "windows" => Ok(Self::Windows),
            _ => Err(ParseProfileError {
                input: s.to_string(),
            }),
        }
    }
}

/// Entrypoint for starting an ephemeral loopback mock server.
#[derive(Debug, Clone, Copy)]
pub struct DemoMockServer;

impl DemoMockServer {
    /// Bind an ephemeral `127.0.0.1:0` loopback port and serve the requested [`DemoProfile`].
    pub async fn start(profile: DemoProfile) -> io::Result<DemoServerHandle> {
        Self::start_on_port(profile, 0).await
    }

    /// Bind `127.0.0.1:<port>` (`0` selects an OS-assigned ephemeral port) and serve `profile`.
    pub async fn start_on_port(profile: DemoProfile, port: u16) -> io::Result<DemoServerHandle> {
        let spawned = http::spawn_server(profile, port).await?;
        Ok(DemoServerHandle {
            profile,
            port: spawned.port,
            base_url: spawned.base_url,
            shutdown_tx: Some(spawned.shutdown_tx),
            accept_task: Some(spawned.accept_task),
        })
    }
}

/// Running loopback mock server handle.
///
/// Dropping this handle immediately signals shutdown and aborts the accept loop so no sockets or
/// tasks leak. For deterministic awaiting of socket teardown, call [`Self::shutdown`].
#[derive(Debug)]
pub struct DemoServerHandle {
    profile: DemoProfile,
    port: u16,
    base_url: String,
    shutdown_tx: Option<watch::Sender<bool>>,
    accept_task: Option<JoinHandle<()>>,
}

impl DemoServerHandle {
    /// Loopback base URL without trailing slash (e.g., `http://127.0.0.1:54321`).
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Bound TCP port on `127.0.0.1`.
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Active fixture profile served by this instance.
    pub const fn profile(&self) -> DemoProfile {
        self.profile
    }

    /// Gracefully stop the accept loop and wait for the bound listener to close.
    pub async fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(true);
        }
        if let Some(task) = self.accept_task.take() {
            let _ = task.await;
        }
    }
}

impl Drop for DemoServerHandle {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(true);
        }
        if let Some(task) = self.accept_task.take() {
            task.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_roundtrips_case_insensitively() {
        for profile in DemoProfile::ALL {
            assert_eq!(profile.as_str().parse::<DemoProfile>(), Ok(profile));
            assert_eq!(
                profile.as_str().to_ascii_uppercase().parse::<DemoProfile>(),
                Ok(profile)
            );
            assert_eq!(profile.to_string(), profile.as_str());
        }
        assert!("macos-invalid".parse::<DemoProfile>().is_err());
    }
}
