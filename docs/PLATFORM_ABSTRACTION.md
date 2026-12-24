# Platform Abstraction (`forgecue-platform`)

ForgeCue Core contains **zero Apple-specific or GUI-specific assumptions**. Every operating system capability sits behind explicit traits in `crates/forgecue-platform`:

| Capability | Trait / Type | Default Implementation | Headless / Test Implementation |
| --- | --- | --- | --- |
| Secure Credential Storage | `CredentialStore` | `OsCredentialStore` (`keyring`: macOS Keychain, Windows Credential Manager, Linux Secret Service; fail-closed if unavailable) | `InMemoryCredentialStore` or caller-provided `Arc<dyn CredentialStore>` |
| Application Directories | `AppPaths` | `directories::ProjectDirs` + `FORGECUE_CONFIG_PATH` / `FORGECUE_DATA_DIR` overrides | `AppPaths::in_directory(temp_dir)` |
| Wall Clock | `Clock` | `SystemClock` (`Utc::now()`) | `MockClock` (deterministic advance/set for recovery & throttle tests) |
| External Browser Launching | `UrlOpener` | `SystemUrlOpener` (`open` crate with `sanitize_external_url` guard) | `RecordingUrlOpener` |
| Network Availability | `NetworkMonitor` | `AtomicNetworkMonitor` (driven by frontend `NWPathMonitor` / OS network events) | `AtomicNetworkMonitor::new(bool)` |

## Capabilities Owned by Native Frontends

Some OS features belong natively to the GUI process rather than headless Rust Core:
- **System Notification Delivery & Quick Actions:** `UNUserNotificationCenter` on macOS (driven by `StateEvent::NewNotificationsArrived` and `StateEvent::NotificationsCleared`).
- **Launch at Startup:** `SMAppService.mainApp` on macOS, Startup Task / Registry on Windows, XDG Autostart on Linux.
- **System Sleep / Wake & Network Observers:** `NSWorkspace.willSleepNotification` / `didWakeNotification` and `NWPathMonitor` on macOS call `engine.notify_system_sleep()`, `notify_system_wake()`, and `notify_network_change(bool)`.
- **Localization:** Core returns structured error/reason/state identifiers; frontends localize display strings natively (`Localizable.xcstrings` on macOS).
