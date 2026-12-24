# macOS Native Frontend Development Guide

## Requirements

- macOS 15.0+ (runtime baseline); macOS 26.0+ SDK / Xcode for native Liquid Glass and scroll edge effects
- Rust stable toolchain (`rustup` + `aarch64-apple-darwin`; add `x86_64-apple-darwin` for Universal Binary)
- Xcode 16+ / Swift 6.0+ (Xcode 26+ recommended for `.icon` Liquid Glass asset compilation)

## Architecture Overview

`apps/macos/` is a pure native **SwiftUI + AppKit** macOS application designed strictly around Apple's Human Interface Guidelines (`designing-for-macos`, `popovers`, `windows`, `settings`, `the-menu-bar`, `liquid-glass`, `accessibility`), powered in-process by `ForgeCueFFI.xcframework` (`bindings/swift`).

- **Zero duplicated business logic:** Swift owns presentation, native macOS surfaces, `UNUserNotificationCenter` delivery, `SMAppService` Launch at Login, `NWPathMonitor`, `NSWorkspace` sleep/wake hooks, sound playback, global hotkey registration, and `Localizable.xcstrings` localization (`en` + `zh-Hans`).
- **Core owns all state:** `AppStore` (`@Observable @MainActor`) subscribes to `FfiEngine` via `FfiEventObserver` and reacts to revisioned `FfiStateEvent` callbacks without polling.

### Three Native Surfaces

1. **Menu Bar Popover (`MenuBarCoordinator` + `MenuBarPopoverView`):**
   - Resident `NSStatusItem` (`LSUIElement = YES`, does not occupy the Dock by default) paired with a real detachable `NSPopover` anchored to the status icon.
   - Focused on rapid glance and triage: native `NSSearchField` (`⌘F`), contextual filter menu, collapsible repository/account groups, inline disclosure details (never nested popovers), trackpad swipe actions, context menus, and quick launch into the full Inbox Window (`⌘1`) or Settings (`⌘,`).
2. **Main Inbox Window (`MainWindowController` + `MainInboxWindowView`):**
   - Resizable, full-screen-capable 3-column `NavigationSplitView` (Sidebar + Notification List + Inspector Detail Pane) with unified macOS `.toolbar` and trailing `.searchable(placement: .toolbar)`.
   - Promotes activation policy to `.regular` while visible so the macOS Main Menu Bar (`MainMenuBuilder`) and Command-Tab work seamlessly, returning quietly to `.accessory` when closed.
3. **Preferences Settings Window (`SettingsWindowController` + `SettingsPanesView` + `AccountsSettingsPane`):**
   - Dedicated noncustomizable `.preference` `NSToolbar` window with dimmed minimize/maximize buttons, pane-synced window title, persisted last-viewed pane, and native `.formStyle(.grouped)` panes (`General`, `Notifications`, `Filters`, `Accounts`, `Advanced`).
   - Account enrollment runs in a standard modal macOS sheet (`AddAccountSheet`) with explicit Cancel (`Esc`) and primary CTA (`Return`).

## Liquid Glass, Dark Mode & Accessibility

- **System-first Liquid Glass:** Liquid Glass stays strictly on the functional layer (system popovers, sidebars, toolbars, sheets, menus) with `.scrollEdgeEffectStyle(.soft, for: .top)` on macOS 26+ and zero custom glass overlays in content rows or cards.
- **System-respecting appearance:** Follows macOS Light/Dark Mode, Increase Contrast, Reduce Transparency, and Reduce Motion automatically without redundant app-level overrides.
- **Typography & Input:** Uses macOS built-in text styles (`>= 10 pt` everywhere), full VoiceOver labels, Full Keyboard Access, standard Command shortcuts across the macOS Main Menu Bar (`ForgeCue`, `File`, `Edit`, `View`, `Notification`, `Window`, `Help`), and zero hover-only essential controls.

## Building & Testing Locally

```bash
# 1. Regenerate Swift bindings & XCFramework
./scripts/generate-swift-bindings.sh

# 2. Run Swift FFI integration tests
cd bindings/swift && swift test

# 3. Run macOS app unit, menu, settings, and localization tests
cd apps/macos && swift test

# 4. Build standalone ForgeCue.app bundle (set FORGECUE_UNIVERSAL=1 for arm64 + x86_64)
./scripts/build-macos.sh
```
