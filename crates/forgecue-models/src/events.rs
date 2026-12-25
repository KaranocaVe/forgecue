//! State snapshots, revisioned reliable events, and coalescing progress updates.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::account::{Account, AccountId};
use crate::error::{ActionFailure, ErrorInfo};
use crate::notification::{AccountNotifications, Notification};

/// Overall inbox synchronization status matching Gitify's state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxStatus {
    Idle,
    Loading,
    Offline,
    Paused,
    Success,
    Error,
}

/// Configuration file health surfaced to frontends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigStatus {
    pub path: String,
    pub valid: bool,
    pub read_only: bool,
    pub newer_schema: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Complete, immutable snapshot of engine state at a monotonic `revision`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineStateSnapshot {
    pub revision: u64,
    pub status: InboxStatus,
    pub is_online: bool,
    pub is_paused: bool,
    pub is_recovering: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub global_error: Option<ErrorInfo>,
    pub accounts: Vec<Account>,
    pub account_notifications: Vec<AccountNotifications>,
    pub total_count: usize,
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
    pub action_failures: Vec<ActionFailure>,
    pub config_status: ConfigStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_sync_at: Option<DateTime<Utc>>,
}

/// Reliable state-change event delivered over the bounded event stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StateEvent {
    EngineStarted {
        revision: u64,
    },
    EngineStopped {
        revision: u64,
    },
    StatusChanged {
        revision: u64,
        status: InboxStatus,
        is_online: bool,
        is_paused: bool,
        global_error: Option<ErrorInfo>,
    },
    AccountsChanged {
        revision: u64,
        account_ids: Vec<AccountId>,
    },
    NotificationsUpdated {
        revision: u64,
        account_id: Option<AccountId>,
        total_count: usize,
        unread_count: usize,
    },
    /// Newly arrived unread notifications passing active filters (for OS alerts & sound).
    NewNotificationsArrived {
        revision: u64,
        notifications: Vec<Notification>,
    },
    /// Notification IDs that became read or left the inbox (for OS notification cleanup).
    NotificationsCleared {
        revision: u64,
        composite_keys: Vec<String>,
    },
    ActionFailed {
        revision: u64,
        failure: ActionFailure,
    },
    ConfigChanged {
        revision: u64,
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EventStreamItem {
    Event(StateEvent),
    /// Consumer fell behind the bounded queue and must re-read a fresh snapshot.
    ResyncRequired {
        latest_revision: u64,
    },
}

/// Coalescing progress state (latest-wins `watch` channel; safe to drop intermediate ticks).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncProgress {
    pub in_progress: bool,
    pub completed_accounts: usize,
    pub total_accounts: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_account: Option<AccountId>,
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
