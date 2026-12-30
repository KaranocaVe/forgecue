//! State snapshots, revisioned reliable events, and coalescing progress updates.

use std::collections::HashMap;
use std::fmt;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::account::{Account, AccountId};
use crate::error::{ActionFailure, ErrorInfo};
use crate::notification::{AccountNotifications, Notification};

/// Overall inbox synchronization status matching Gitify's state machine.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxStatus {
    /// Engine created or waiting with no recent sync result.
    Idle,
    /// Synchronization in progress.
    Loading,
    /// Host network connectivity is offline.
    Offline,
    /// Background polling paused (e.g. system sleep).
    Paused,
    /// Most recent sync succeeded for at least one account (or no accounts enrolled).
    Success,
    /// All enrolled accounts failed or a global error occurred.
    Error,
}

impl InboxStatus {
    /// Canonical `snake_case` wire identifier matching Serde serialization.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Loading => "loading",
            Self::Offline => "offline",
            Self::Paused => "paused",
            Self::Success => "success",
            Self::Error => "error",
        }
    }
}

impl fmt::Display for InboxStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Configuration file health surfaced to frontends.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigStatus {
    /// Active configuration file path or `":memory:"`.
    pub path: String,
    /// Whether the active configuration parsed and validated cleanly.
    pub valid: bool,
    /// Whether writes are disallowed (file read-only or authored by a newer schema).
    pub read_only: bool,
    /// Whether the on-disk file declares a newer `schemaVersion`.
    pub newer_schema: bool,
    /// Optional sanitized error message if loading or validation failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl ConfigStatus {
    /// Construct a healthy writable configuration status.
    pub fn ok(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            valid: true,
            read_only: false,
            newer_schema: false,
            error: None,
        }
    }

    /// Construct a configuration status with explicit health flags.
    pub fn new(
        path: impl Into<String>,
        valid: bool,
        read_only: bool,
        newer_schema: bool,
        error: Option<String>,
    ) -> Self {
        Self {
            path: path.into(),
            valid,
            read_only,
            newer_schema,
            error,
        }
    }
}

/// Complete, immutable snapshot of engine state at a monotonic `revision`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineStateSnapshot {
    /// Monotonic state revision incremented on every visible state change.
    pub revision: u64,
    /// High-level inbox synchronization status.
    pub status: InboxStatus,
    /// Current host network connectivity flag.
    pub is_online: bool,
    /// Whether polling is paused (e.g., during OS sleep).
    pub is_paused: bool,
    /// Whether the engine is inside its post-wake / reconnect recovery window.
    pub is_recovering: bool,
    /// Optional global error when all accounts fail or lose connectivity.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub global_error: Option<ErrorInfo>,
    /// Enrolled accounts in display order (index 0 = primary).
    pub accounts: Vec<Account>,
    /// Per-account notification buckets and sync/error status.
    pub account_notifications: Vec<AccountNotifications>,
    /// Total filtered notification count across active accounts.
    pub total_count: usize,
    /// Total unread filtered notification count across active accounts.
    pub unread_count: usize,
    /// Unread count respecting `local_account_filters` and each account's `include_in_badge` policy.
    #[serde(default)]
    pub badge_count: usize,
    /// Unread count of high/urgent notifications passing active filters.
    #[serde(default)]
    pub urgent_unread_count: usize,
    /// Number of enrolled accounts currently reporting a sync/auth error (prevents healthy low-noise
    /// feeds from hiding failures on primary work accounts).
    #[serde(default)]
    pub failed_account_count: usize,
    /// Filtered unread counts broken down per enrolled account.
    #[serde(default)]
    pub per_account_unread: HashMap<AccountId, usize>,
    /// Session-local action failures pending recovery or dismissal.
    pub action_failures: Vec<ActionFailure>,
    /// Health and writability of the active configuration file.
    pub config_status: ConfigStatus,
    /// Timestamp of the most recent successful account sync.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_sync_at: Option<DateTime<Utc>>,
}

impl EngineStateSnapshot {
    /// Construct an empty snapshot at the given revision and status.
    ///
    /// Core populates the remaining fields using the builder helpers below.
    pub fn empty(revision: u64, status: InboxStatus, config_status: ConfigStatus) -> Self {
        Self {
            revision,
            status,
            is_online: true,
            is_paused: false,
            is_recovering: false,
            global_error: None,
            accounts: Vec::new(),
            account_notifications: Vec::new(),
            total_count: 0,
            unread_count: 0,
            badge_count: 0,
            urgent_unread_count: 0,
            failed_account_count: 0,
            per_account_unread: HashMap::new(),
            action_failures: Vec::new(),
            config_status,
            last_sync_at: None,
        }
    }
}

/// Reliable state-change event delivered over the bounded event stream.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StateEvent {
    /// Engine finished startup and activated schedulers.
    EngineStarted {
        /// Revision produced by this event.
        revision: u64,
    },
    /// Engine shut down gracefully.
    EngineStopped {
        /// Revision produced by this event.
        revision: u64,
    },
    /// High-level connectivity, pause, loading, or error status changed.
    StatusChanged {
        /// Revision produced by this event.
        revision: u64,
        /// Updated inbox status.
        status: InboxStatus,
        /// Updated online flag.
        is_online: bool,
        /// Updated paused flag.
        is_paused: bool,
        /// Optional updated global error.
        global_error: Option<ErrorInfo>,
    },
    /// Enrolled accounts list, ordering, metadata, or delivery policy changed.
    AccountsChanged {
        /// Revision produced by this event.
        revision: u64,
        /// Current ordered list of enrolled account IDs.
        account_ids: Vec<AccountId>,
    },
    /// Cached notifications changed after sync or user mutation.
    NotificationsUpdated {
        /// Revision produced by this event.
        revision: u64,
        /// Specific account affected, or `None` for global updates.
        account_id: Option<AccountId>,
        /// Updated total filtered notification count.
        total_count: usize,
        /// Updated unread filtered notification count.
        unread_count: usize,
    },
    /// Newly arrived unread notifications passing active filters and account delivery policy
    /// (for OS alerts & sound).
    NewNotificationsArrived {
        /// Revision produced by this event.
        revision: u64,
        /// Newly arrived notifications eligible for OS alerts.
        notifications: Vec<Notification>,
    },
    /// Notification IDs that became read or left the inbox (for OS notification cleanup).
    NotificationsCleared {
        /// Revision produced by this event.
        revision: u64,
        /// Composite keys (`<account_id>:<notification_id>`) cleared from unread inbox.
        composite_keys: Vec<String>,
    },
    /// A notification mutation failed on a remote source.
    ActionFailed {
        /// Revision produced by this event.
        revision: u64,
        /// Failure metadata.
        failure: ActionFailure,
    },
    /// Configuration was updated, reloaded, imported, or reset.
    ConfigChanged {
        /// Revision produced by this event.
        revision: u64,
        /// Updated configuration status.
        status: ConfigStatus,
    },
}

impl StateEvent {
    /// Monotonic state revision produced by this event.
    pub const fn revision(&self) -> u64 {
        match self {
            Self::EngineStarted { revision }
            | Self::EngineStopped { revision }
            | Self::StatusChanged { revision, .. }
            | Self::AccountsChanged { revision, .. }
            | Self::NotificationsUpdated { revision, .. }
            | Self::NewNotificationsArrived { revision, .. }
            | Self::NotificationsCleared { revision, .. }
            | Self::ActionFailed { revision, .. }
            | Self::ConfigChanged { revision, .. } => *revision,
        }
    }
}

/// Wrapper returned by reliable event subscribers so lag is explicit, never silent.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EventStreamItem {
    /// Ordered state change event strictly newer than the initial snapshot.
    Event(StateEvent),
    /// Consumer fell behind the bounded queue and must re-read a fresh snapshot.
    ResyncRequired {
        /// Latest known state revision when lag occurred.
        latest_revision: u64,
    },
}

/// Coalescing progress state (latest-wins `watch` channel; safe to drop intermediate ticks).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncProgress {
    /// True while one or more synchronization passes are active.
    pub in_progress: bool,
    /// Number of accounts completed in the active sync cycle.
    pub completed_accounts: usize,
    /// Total accounts scheduled in the active sync cycle.
    pub total_accounts: usize,
    /// Currently syncing account, if applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_account: Option<AccountId>,
    /// Timestamp of the last progress update.
    pub updated_at: DateTime<Utc>,
}

impl Default for SyncProgress {
    fn default() -> Self {
        Self {
            in_progress: false,
            completed_accounts: 0,
            total_accounts: 0,
            active_account: None,
            updated_at: Utc::now(),
        }
    }
}

impl SyncProgress {
    /// Construct a synchronization progress update.
    pub const fn new(
        in_progress: bool,
        completed_accounts: usize,
        total_accounts: usize,
        active_account: Option<AccountId>,
        updated_at: DateTime<Utc>,
    ) -> Self {
        Self {
            in_progress,
            completed_accounts,
            total_accounts,
            active_account,
            updated_at,
        }
    }
}
