//! Configuration, RFC 7396 merge patching, schema validation, Gitify import, and reset API facade.

use std::path::Path;
use std::sync::Arc;

use forgecue_core::CoreEngine;

#[cfg(feature = "schema")]
use crate::JsonValue;
use crate::{AccountId, ConfigCheck, ConfigStatus, ForgeCueConfig, ForgeCueError};

/// Configuration, schema validation, Gitify import, and reset API.
#[derive(Debug, Clone, Copy)]
pub struct ConfigApi<'a> {
    inner: &'a Arc<CoreEngine>,
}

impl<'a> ConfigApi<'a> {
    pub(crate) const fn new(inner: &'a Arc<CoreEngine>) -> Self {
        Self { inner }
    }

    /// Return a clone of the currently active [`ForgeCueConfig`].
    #[must_use]
    pub fn get(&self) -> ForgeCueConfig {
        self.inner.config()
    }

    /// Return the current [`ConfigStatus`] metadata (validity, read-only, newer-schema flags).
    #[must_use]
    pub fn status(&self) -> ConfigStatus {
        self.inner.config_status()
    }

    /// Return the active configuration file path (or `:memory:` for ephemeral engines).
    #[must_use]
    pub fn path(&self) -> &Path {
        self.inner.config_path()
    }

    /// Return the JSON Schema describing [`ForgeCueConfig`].
    #[cfg(feature = "schema")]
    #[must_use]
    pub fn schema_json(&self) -> JsonValue {
        ForgeCueConfig::json_schema()
    }

    /// Run strict schema & unknown-key validation against the on-disk configuration file.
    #[must_use]
    pub fn check_strict(&self) -> ConfigCheck {
        self.inner.config_check_strict()
    }

    /// Normalize, validate, atomically persist (off-thread via `spawn_blocking`), and apply `config`.
    pub async fn update(&self, config: &ForgeCueConfig) -> Result<ForgeCueConfig, ForgeCueError> {
        self.inner.update_config(config).await
    }

    /// Atomically read, mutate, validate, persist (off-thread), and apply configuration under a
    /// single async serialization lock, eliminating lost-update races across concurrent writers.
    pub async fn modify<F>(&self, mutate: F) -> Result<ForgeCueConfig, ForgeCueError>
    where
        F: FnOnce(&mut ForgeCueConfig),
    {
        self.inner.modify_config(mutate).await
    }

    /// Apply an RFC 7396 JSON Merge Patch asynchronously, preserving unknown forward-compatible
    /// keys on disk and validating before atomic persistence.
    pub async fn patch_json(&self, patch_json: &str) -> Result<ForgeCueConfig, ForgeCueError> {
        self.inner.patch_config_json(patch_json).await
    }

    /// Reload configuration from disk asynchronously, surfacing parse/validation errors in [`ConfigStatus`].
    pub async fn reload(&self) -> (ForgeCueConfig, ConfigStatus) {
        self.inner.reload_config().await
    }

    /// Return device-local account filter IDs (empty means all accounts are shown).
    #[must_use]
    pub fn local_account_filters(&self) -> Vec<AccountId> {
        self.inner.local_account_filters()
    }

    /// Persist and apply device-local account filter IDs.
    pub async fn set_local_account_filters(
        &self,
        account_ids: Vec<AccountId>,
    ) -> Result<(), ForgeCueError> {
        self.inner.set_local_account_filters(account_ids).await
    }

    /// Import non-sensitive settings and filters from a Gitify `config.json` file asynchronously.
    pub async fn import_gitify(
        &self,
        gitify_config_path: &Path,
    ) -> Result<(ForgeCueConfig, Vec<String>), ForgeCueError> {
        self.inner.import_gitify_config(gitify_config_path).await
    }

    /// Level 1 Reset: reset preferences to defaults while preserving language, filters, and accounts.
    pub async fn reset_settings(&self) -> Result<ForgeCueConfig, ForgeCueError> {
        self.inner.reset_settings().await
    }

    /// Level 2 Reset: reset `config.json` to defaults while keeping enrolled accounts.
    pub async fn reset_file(&self) -> Result<ForgeCueConfig, ForgeCueError> {
        self.inner.reset_config_file().await
    }

    /// Level 3 Full Reset: sign out all accounts, delete stored credentials, wipe SQLite, and
    /// reset writable configuration.
    pub async fn full_reset(&self) -> Result<(), ForgeCueError> {
        self.inner.full_reset().await
    }
}
