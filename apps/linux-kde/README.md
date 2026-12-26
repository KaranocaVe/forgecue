# ForgeCue for KDE Plasma 6 (`apps/linux-kde/`)

Native Linux KDE Plasma 6 frontend for ForgeCue built with **C++20**, **Qt 6**, **Kirigami 6**, **Kirigami Addons**, and **KDE Frameworks 6 (KF6)** over `libforgecue_cabi.so`.

## Architecture

- **Zero duplicated business logic:** All notification sync, filtering, grouping, capability discovery, search token validation, and configuration persistence run in Rust Core via `crates/forgecue-cabi/include/forgecue_cabi.h`.
- **Thread-safe C++20 `CoreBridge` (`src/core/`):** Marshals all Rust async callbacks and subscription events onto Qt's GUI thread via `Qt::QueuedConnection` using a `std::shared_ptr<CallbackGuard>` released strictly once inside `on_drop`.
- **Reactive Qt Models (`src/core/`):** `NotificationListModel` (grouped section roles for `ListView.section`), `AccountListModel`, `ProviderListModel` (all 15 sources), and `ContainerListModel`.
- **Native Plasma 6 Integration (`src/platform/`):** `KStatusNotifierItem`, `KNotification` (`forgecue.notifyrc`), `KColorSchemeManager` (Breeze Light / Breeze Dark / System), `QNetworkInformation`, `org.freedesktop.login1` `PrepareForSleep` D-Bus signal, and live 12-language `KF6::I18n` (`KI18n`) localization (`po/`).
- **Authentic Kirigami 6 UI (`qml/`):** `org.kde.desktop` QQC2 style + `breeze` QStyle + Breeze semantic theme tokens (`Kirigami.Theme.*`, `Kirigami.Units.*`), adaptive `Kirigami.PageRow` (`DynamicColumns` / `SingleColumn`), `Settings.ConfigurationView` + `FormCard.FormCardPage`, and `AddAccountDialog`.

## Building & Testing

```bash
# 1. Build ForgeCue C ABI shared library
cargo build -p forgecue-cabi --release

# 2. Configure & build KDE Plasma 6 app
cmake -S apps/linux-kde -B build-kde -G Ninja \
  -DFORGECUE_CABI_LIB_DIR=$PWD/target/release \
  -DFORGECUE_CABI_INCLUDE_DIR=$PWD/crates/forgecue-cabi/include
cmake --build build-kde

# 3. Run Qt Test suite
ctest --test-dir build-kde --output-on-failure

# 4. Run deterministic real-engine visual QA capture
./build-kde/bin/forgecue-kde --screenshot-demo ./screenshots
```
