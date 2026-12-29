//! Fluent builder for configuring and constructing an [`crate::Engine`].

use std::fmt;
use std::sync::Arc;

use forgecue_adapters::{AdapterRegistry, default_registry};
use forgecue_core::{CoreEngine, CoreEngineOptions};
use url::Url;

use crate::{
    Clock, CredentialStore, Engine, EngineConfig, EnginePaths, ForgeAdapter, ForgeCueError,
    ForgeHttpClient, HttpClientConfig, NetworkMonitor, UrlOpener,
};

type AdapterFactory = Box<dyn FnOnce(&ForgeHttpClient) -> Arc<dyn ForgeAdapter> + Send>;

/// Fluent builder for creating a configured [`Engine`].
pub struct EngineBuilder {
    config: EngineConfig,
    explicit_paths: Option<EnginePaths>,
    credential_store: Option<Arc<dyn CredentialStore>>,
    include_default_adapters: bool,
    custom_adapters: Vec<Arc<dyn ForgeAdapter>>,
    adapter_factories: Vec<AdapterFactory>,
    github_api_base_override: Option<Url>,
    clock: Option<Arc<dyn Clock>>,
    url_opener: Option<Arc<dyn UrlOpener>>,
    network_monitor: Option<Arc<dyn NetworkMonitor>>,
}

impl fmt::Debug for EngineBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EngineBuilder")
            .field("config", &self.config)
            .field("explicit_paths", &self.explicit_paths)
            .field("include_default_adapters", &self.include_default_adapters)
            .field("custom_adapters_count", &self.custom_adapters.len())
            .field("adapter_factories_count", &self.adapter_factories.len())
            .field(
                "has_github_api_base_override",
                &self.github_api_base_override.is_some(),
            )
            .field(
                "has_custom_credential_store",
                &self.credential_store.is_some(),
            )
            .field("has_custom_clock", &self.clock.is_some())
            .field("has_custom_url_opener", &self.url_opener.is_some())
            .field(
                "has_custom_network_monitor",
                &self.network_monitor.is_some(),
            )
            .finish_non_exhaustive()
    }
}

impl Default for EngineBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineBuilder {
    /// Construct a new builder initialized with [`EngineConfig::default()`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            config: EngineConfig::default(),
            explicit_paths: None,
            credential_store: None,
            include_default_adapters: true,
            custom_adapters: Vec::new(),
            adapter_factories: Vec::new(),
            github_api_base_override: None,
            clock: None,
            url_opener: None,
            network_monitor: None,
        }
    }

    /// Supply an [`EngineConfig`].
    #[must_use]
    pub fn config(mut self, config: EngineConfig) -> Self {
        self.config = config;
        self
    }

    /// Override outbound HTTP client configuration (timeouts, retry policy, proxy, custom CA certs).
    #[must_use]
    pub fn http_config(mut self, http: HttpClientConfig) -> Self {
        self.config.http = http;
        self
    }

    /// Supply pre-resolved [`EnginePaths`] directly (bypasses `config.resolve_paths()`).
    #[must_use]
    pub fn paths(mut self, paths: EnginePaths) -> Self {
        self.explicit_paths = Some(paths);
        self
    }

    /// Override the OS keyring service/namespace used by the default credential store.
    #[must_use]
    pub fn credential_namespace(mut self, namespace: impl Into<String>) -> Self {
        self.config.credential_namespace = Some(namespace.into());
        self
    }

    /// Provide a custom [`CredentialStore`] (recommended for headless environments without an OS keyring).
    #[must_use]
    pub fn credential_store(mut self, store: Arc<dyn CredentialStore>) -> Self {
        self.credential_store = Some(store);
        self
    }

    /// Start with an empty adapter registry instead of registering the compiled-in default adapters.
    ///
    /// Combine with [`Self::with_adapter`] or [`Self::with_adapter_factory`] to embed strictly the
    /// exact sources your application needs.
    #[must_use]
    pub const fn without_default_adapters(mut self) -> Self {
        self.include_default_adapters = false;
        self
    }

    /// Register or override a [`ForgeAdapter`] implementation (experimental during `0.x`).
    #[must_use]
    pub fn with_adapter(mut self, adapter: Arc<dyn ForgeAdapter>) -> Self {
        self.custom_adapters.push(adapter);
        self
    }

    /// Register a [`ForgeAdapter`] constructed with the engine's configured [`ForgeHttpClient`]
    /// so custom adapters automatically inherit proxy, TLS root CA, timeout, and retry settings
    /// (experimental during `0.x`).
    #[must_use]
    pub fn with_adapter_factory<F>(mut self, factory: F) -> Self
    where
        F: FnOnce(&ForgeHttpClient) -> Arc<dyn ForgeAdapter> + Send + 'static,
    {
        self.adapter_factories.push(Box::new(factory));
        self
    }

    /// Configure a loopback-only HTTP base URL override for the built-in GitHub adapter.
    ///
    /// Strictly gated for ephemeral in-memory FFI/C-ABI integration tests (`127.0.0.1` / `[::1]`
    /// with explicit non-zero port, `http://`, and zero persistent paths); rejected otherwise.
    #[doc(hidden)]
    #[must_use]
    pub fn with_github_api_base_override(mut self, base_url: Url) -> Self {
        self.github_api_base_override = Some(base_url);
        self
    }

    /// Provide a custom [`Clock`] implementation (useful for deterministic scheduling tests).
    #[must_use]
    pub fn clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = Some(clock);
        self
    }

    /// Provide a custom [`UrlOpener`] implementation.
    #[must_use]
    pub fn url_opener(mut self, opener: Arc<dyn UrlOpener>) -> Self {
        self.url_opener = Some(opener);
        self
    }

    /// Provide a custom [`NetworkMonitor`] implementation.
    #[must_use]
    pub fn network_monitor(mut self, monitor: Arc<dyn NetworkMonitor>) -> Self {
        self.network_monitor = Some(monitor);
        self
    }

    /// Build the [`Engine`] (does not start background timers until [`Engine::start`] is called).
    pub fn build(self) -> Result<Engine, ForgeCueError> {
        if let Some(ns) = &self.config.credential_namespace
            && ns.trim().is_empty()
        {
            return Err(ForgeCueError::validation(
                "credential_namespace must not be empty",
            ));
        }

        if let Some(override_url) = &self.github_api_base_override {
            validate_loopback_github_override(
                override_url,
                &self.config,
                self.explicit_paths.is_some(),
            )?;
        }

        let in_memory_config = self.config.uses_in_memory_config();
        let has_custom_data_dir = self.explicit_paths.is_some()
            || self.config.storage_dir.is_some()
            || self.config.database_path.is_some();
        let paths = match self.explicit_paths {
            Some(p) => p,
            None => self.config.resolve_paths()?,
        };
        let http = ForgeHttpClient::with_config(&self.config.http)?;
        let mut registry: AdapterRegistry = if self.include_default_adapters {
            default_registry(&http)
        } else {
            AdapterRegistry::new()
        };

        if let Some(override_url) = &self.github_api_base_override {
            #[cfg(feature = "git-forges")]
            {
                registry.register(Arc::new(
                    forgecue_adapters::GitHubAdapter::with_base_url_override(
                        http.clone(),
                        override_url.clone(),
                    ),
                ));
            }
            #[cfg(not(feature = "git-forges"))]
            {
                let _ = override_url;
                return Err(ForgeCueError::unsupported(
                    "with_github_api_base_override requires the `git-forges` Cargo feature",
                ));
            }
        }

        for adapter in self.custom_adapters {
            registry.register(adapter);
        }
        for factory in self.adapter_factories {
            registry.register(factory(&http));
        }

        let keyring_dir_override =
            (has_custom_data_dir && !self.config.in_memory_storage).then(|| {
                self.config
                    .storage_dir
                    .as_deref()
                    .or_else(|| {
                        paths
                            .database_file
                            .parent()
                            .filter(|p| !p.as_os_str().is_empty())
                    })
                    .unwrap_or(paths.cache_dir.as_path())
                    .to_path_buf()
            });

        let default_noop_url_opener = self.config.is_ephemeral_mode();
        let mut opts = CoreEngineOptions::with_paths(paths);
        opts.in_memory_storage = self.config.in_memory_storage;
        opts.in_memory_config = in_memory_config;
        opts.in_memory_credentials = self.config.in_memory_credentials;
        opts.credential_namespace = self.config.credential_namespace;
        opts.keyring_dir_override = keyring_dir_override;
        opts.default_noop_url_opener = default_noop_url_opener;
        opts.credential_store = self.credential_store;
        opts.registry = Some(registry);
        opts.http_client = Some(http);
        opts.clock = self.clock;
        opts.url_opener = self.url_opener;
        opts.network_monitor = self.network_monitor;
        opts.event_channel_capacity = self.config.event_channel_capacity;
        opts.enable_background_scheduler = self.config.enable_background_scheduler;
        opts.github_api_base_override = self.github_api_base_override;

        let inner = CoreEngine::build(opts)?;
        Ok(Engine::from_core(inner))
    }
}

fn validate_loopback_github_override(
    parsed: &Url,
    config: &EngineConfig,
    has_explicit_paths: bool,
) -> Result<(), ForgeCueError> {
    if !config.in_memory_storage || !config.in_memory_credentials {
        return Err(ForgeCueError::validation(
            "github_api_base_override requires both in_memory_storage and in_memory_credentials",
        ));
    }
    if has_explicit_paths
        || config.storage_dir.is_some()
        || config.config_path.is_some()
        || config.database_path.is_some()
    {
        return Err(ForgeCueError::validation(
            "github_api_base_override cannot be combined with persistent storage paths",
        ));
    }
    if parsed.scheme() != "http" {
        return Err(ForgeCueError::validation(
            "github_api_base_override must use http:// on a loopback address",
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ForgeCueError::validation(
            "github_api_base_override must not contain embedded credentials",
        ));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(ForgeCueError::validation(
            "github_api_base_override must not contain query parameters or fragments",
        ));
    }
    if parsed.port().is_none() || parsed.port() == Some(0) {
        return Err(ForgeCueError::validation(
            "github_api_base_override must specify an explicit non-zero port",
        ));
    }
    let is_numeric_loopback = matches!(
        parsed.host(),
        Some(url::Host::Ipv4(ip)) if ip.is_loopback()
    ) || matches!(
        parsed.host(),
        Some(url::Host::Ipv6(ip)) if ip.is_loopback()
    );
    if !is_numeric_loopback {
        return Err(ForgeCueError::validation(
            "github_api_base_override must target a numeric loopback IP (127.0.0.1 or [::1])",
        ));
    }
    Ok(())
}
