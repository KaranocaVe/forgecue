//! Stateful notification engine, SQLite persistence, configuration service, and state/event bus.

#![forbid(unsafe_code)]

pub mod config_service;
pub mod engine;
pub mod state;
pub mod storage;

pub use config_service::{ConfigCheckReport, ConfigService, apply_merge_patch};
pub use engine::{
    BulkActionReport, CoreEngine, CoreEngineOptions, DeviceFlowPollResult, LifecycleState,
};
pub use forgecue_models::DOMAIN_SCHEMA_VERSION;
pub use state::{
    DEFAULT_EVENT_CHANNEL_CAPACITY, EventSubscription, ProgressSubscription, StateStore,
};
pub use storage::{LATEST_DB_SCHEMA_VERSION, Storage, SyncCheckpoint};
