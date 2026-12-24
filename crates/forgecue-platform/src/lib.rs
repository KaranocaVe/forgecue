//! Cross-platform operating system abstractions for ForgeCue Core.

pub mod browser;
pub mod clock;
pub mod credentials;
pub mod directories;
pub mod network;

pub use browser::{RecordingUrlOpener, SystemUrlOpener, UrlOpener, sanitize_external_url};
pub use clock::{Clock, MockClock, SystemClock};
pub use credentials::{
    CredentialStore, DEFAULT_KEYRING_SERVICE, InMemoryCredentialStore, OsCredentialStore,
};
pub use directories::AppPaths;
pub use network::{AtomicNetworkMonitor, NetworkMonitor};
