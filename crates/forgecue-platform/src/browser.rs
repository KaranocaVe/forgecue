//! Safe external browser launching with strict URL sanitization.

use std::sync::Mutex;

use forgecue_models::{CoreError, ErrorKind, OpenPreference};
use url::Url;

/// Validate and sanitize an untrusted external URL before handing it to the OS browser.
///
/// Enforces:
/// - Scheme strictly `http` or `https` (blocks `file://`, `javascript:`, `ssh:`, etc.)
/// - Non-empty host
/// - Empty username and password (blocks embedded credential phishing)
pub fn sanitize_external_url(raw: &str) -> Result<Url, CoreError> {
    let parsed = Url::parse(raw.trim())
        .map_err(|e| CoreError::new(ErrorKind::Validation, format!("invalid external URL: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(CoreError::new(
            ErrorKind::Validation,
            format!("disallowed URL scheme '{}'", parsed.scheme()),
        ));
    }
    if parsed.host_str().is_none_or(str::is_empty) {
        return Err(CoreError::new(
            ErrorKind::Validation,
            "external URL must have a non-empty host",
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::new(
            ErrorKind::Validation,
            "external URL must not contain embedded credentials",
        ));
    }
    Ok(parsed)
}

/// Abstract browser URL opener.
pub trait UrlOpener: Send + Sync {
    /// Open `url` respecting `preference` (`Foreground` vs `Background`).
    fn open_url(&self, url: &Url, preference: OpenPreference) -> Result<(), CoreError>;
}

/// Headless no-op URL opener that validates URL safety without spawning a browser or retaining history.
///
/// Used as the default opener for `EngineConfig::ephemeral()` and when the `browser-open`
/// Cargo feature is disabled.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopUrlOpener;

impl UrlOpener for NoopUrlOpener {
    fn open_url(&self, url: &Url, _preference: OpenPreference) -> Result<(), CoreError> {
        let _ = sanitize_external_url(url.as_str())?;
        Ok(())
    }
}

/// Native OS browser launcher (`/usr/bin/open` on macOS, `open` crate on Linux/Windows).
#[cfg(feature = "browser-open")]
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemUrlOpener;

#[cfg(feature = "browser-open")]
impl UrlOpener for SystemUrlOpener {
    fn open_url(&self, url: &Url, preference: OpenPreference) -> Result<(), CoreError> {
        let safe = sanitize_external_url(url.as_str())?;
        #[cfg(target_os = "macos")]
        {
            let mut cmd = std::process::Command::new("/usr/bin/open");
            if preference == OpenPreference::Background {
                cmd.arg("-g");
            }
            cmd.arg(safe.as_str());
            let status = cmd.status().map_err(|e| {
                CoreError::new(
                    ErrorKind::Unknown,
                    format!("failed to open external URL: {e}"),
                )
            })?;
            if !status.success() {
                return Err(CoreError::new(
                    ErrorKind::Unknown,
                    format!("macOS `open` exited with status {status}"),
                ));
            }
            Ok(())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = preference;
            open::that_detached(safe.as_str()).map_err(|e| {
                CoreError::new(
                    ErrorKind::Unknown,
                    format!("failed to open external URL: {e}"),
                )
            })
        }
    }
}

/// Recording opener for automated tests.
#[derive(Debug, Default)]
pub struct RecordingUrlOpener {
    opened: Mutex<Vec<(Url, OpenPreference)>>,
}

impl RecordingUrlOpener {
    /// Construct an empty recording URL opener.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return all URLs opened so far in invocation order.
    pub fn opened(&self) -> Vec<(Url, OpenPreference)> {
        self.opened.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl UrlOpener for RecordingUrlOpener {
    fn open_url(&self, url: &Url, preference: OpenPreference) -> Result<(), CoreError> {
        let safe = sanitize_external_url(url.as_str())?;
        if let Ok(mut guard) = self.opened.lock() {
            guard.push((safe, preference));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_dangerous_schemes_and_userinfo() {
        assert!(sanitize_external_url("https://github.com/org/repo").is_ok());
        assert!(sanitize_external_url("file:///etc/passwd").is_err());
        assert!(sanitize_external_url("javascript:alert(1)").is_err());
        assert!(sanitize_external_url("https://user:pass@github.com/org").is_err());
    }
}
