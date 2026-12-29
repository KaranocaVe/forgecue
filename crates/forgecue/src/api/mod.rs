//! Domain-scoped borrowed API facades exposed by [`crate::Engine`].

mod accounts;
mod capabilities;
mod config;
mod events;
mod notifications;

pub use accounts::AccountsApi;
pub use capabilities::CapabilitiesApi;
pub use config::ConfigApi;
pub use events::EventsApi;
pub use notifications::NotificationsApi;
