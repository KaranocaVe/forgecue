# Platform Abstraction (`forgecue-platform`)

ForgeCue Core contains **zero Apple-specific or GUI-specific assumptions**. Every operating system capability sits behind explicit traits in `crates/forgecue-platform` (re-exported through `forgecue`):

| Capability | Trait / Type | Default Implementation | Headless / Test Implementation |
| --- | --- | --- | --- |
| Secure Credential Storage | `CredentialStore` | `OsCredentialStore` *(feature `os-keyring`)* — macOS Keychain & Windows Credential Manager (`keyring`), Linux freedesktop.org Secret Service (`secret-service` 6 / `zbus` 6 pure-Rust crypto); `for_storage_dir()` isolates custom directories; fail-closed `UnavailableCredentialStore` when feature disabled | `InMemoryCredentialStore` or caller-provided `Arc<dyn CredentialStore>` |
| Application Directories | `AppPaths` (`EnginePaths`) | `directories::ProjectDirs` + `FORGECUE_CONFIG_PATH` / `FORGECUE_DATA_DIR` overrides | `EnginePaths::in_directory(temp_dir)` |
| Wall Clock | `Clock` | `SystemClock` (`Utc::now()`) | `MockClock` (`advance`, `advance_std`, `set`) |
| External Browser Launching | `UrlOpener` | `SystemUrlOpener` *(feature `browser-open`)* — `open` crate / `/usr/bin/open` with `sanitize_external_url` guard | `NoopUrlOpener` (default for `EngineConfig::ephemeral()` & `--no-default-features`) or `RecordingUrlOpener` |
| Network Availability | `NetworkMonitor` | `AtomicNetworkMonitor` (driven by frontend `NWPathMonitor` / OS network events) | `AtomicNetworkMonitor::new(bool)` |

## Headless & Fail-Closed Security Guarantees

- Disabling default features (`default-features = false`) strips OS keyring and browser crates cleanly for headless Linux servers, containers, and CI environments.
- Without `os-keyring`, `EngineBuilder` defaults to `UnavailableCredentialStore` (returning `ErrorKind::CredentialStoreUnavailable`) rather than ever silently degrading to plaintext file storage. Callers explicitly opt into `InMemoryCredentialStore` or inject a custom `CredentialStore` (e.g., HashiCorp Vault, AWS Secrets Manager, encrypted keyring).
- `OsCredentialStore::for_storage_dir(dir)` (and `derive_keyring_service_for_dir(dir)`) hash the canonical storage path into a distinct keyring service name so multiple concurrent `Engine` instances with separate `storage_dir`s never overwrite each other's secrets.
- `EngineConfig::ephemeral()` defaults to `NoopUrlOpener`, validating URL safety (`http`/`https`, no embedded credentials) without launching a desktop browser.

## Capabilities Owned by Native Frontends

Some OS features belong natively to the GUI process rather than headless Rust Core:
- **System Notification Delivery & Quick Actions:** `UNUserNotificationCenter` on macOS (driven by `StateEvent::NewNotificationsArrived` and `StateEvent::NotificationsCleared`).
- **Launch at Startup:** `SMAppService.mainApp` on macOS, Startup Task / Registry on Windows, XDG Autostart on Linux.
- **System Sleep / Wake & Network Observers:** `NSWorkspace.willSleepNotification` / `didWakeNotification` and `NWPathMonitor` on macOS call `engine.notify_system_sleep()`, `notify_system_wake()`, and `notify_network_change(bool)`.
- **Localization:** Core provides canonical 12-language metadata (`Language`, `LanguageDescriptor`), BCP-47/POSIX locale resolution, and CLDR cardinal plural classification (`Language::plural_category`) plus structured error/reason/state identifiers; each native desktop frontend owns user-facing copy via its OS-native localization toolchain (`Localizable.xcstrings` on macOS, WinUI 3 MRT Core `Resources.resw` → `ForgeCue.pri` on Windows 11, GNU gettext `.po`/`.mo` on Linux GNOME, and `KF6::I18n` `.po`/`.mo` on Linux KDE Plasma 6 — see [ADR-0012](adr/0012-native-per-platform-localization.md)).
