//! Cross-platform operating system abstractions for ForgeCue Core.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod browser;
pub mod clock;
pub mod credentials;
pub mod directories;
pub mod network;

#[cfg(feature = "browser-open")]
pub use browser::SystemUrlOpener;
pub use browser::{NoopUrlOpener, RecordingUrlOpener, UrlOpener, sanitize_external_url};
pub use clock::{Clock, MockClock, SystemClock};
#[cfg(feature = "os-keyring")]
pub use credentials::OsCredentialStore;
pub use credentials::{
    CredentialStore, DEFAULT_KEYRING_SERVICE, InMemoryCredentialStore, UnavailableCredentialStore,
    derive_keyring_service_for_dir,
};
pub use directories::AppPaths;
pub use network::{AtomicNetworkMonitor, NetworkMonitor};
