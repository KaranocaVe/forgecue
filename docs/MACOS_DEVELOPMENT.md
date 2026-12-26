# macOS Native Frontend Development Guide

## Requirements

- macOS 15.0+ (runtime baseline); macOS 26.0+ SDK / Xcode for native Liquid Glass chrome, fused toolbar capsules, and scroll edge effects
- Rust stable toolchain (`rustup` + `aarch64-apple-darwin`; add `x86_64-apple-darwin` for Universal Binary)
- Xcode 16+ / Swift 6.0+ (Xcode 26+ recommended to stamp the macOS 26/27 SDK version and compile `AppIcon.icon`)

## Architecture Overview

`apps/macos/` is a pure **SwiftUI** macOS application (`@main struct ForgeCueApp: App`) modeled directly after Apple's first-party macOS 26/27 apps (Mail, Finder, System Settings) and Apple's Human Interface Guidelines (`designing-for-macos`, `liquid-glass`, `sidebars`, `toolbars`, `popovers`, `settings`, `lists-and-tables`, `dark-mode`, `accessibility`), powered in-process by `ForgeCueFFI.xcframework` (`bindings/swift`).

- **Zero duplicated business logic:** Swift owns presentation, native SwiftUI scenes & commands, `UNUserNotificationCenter` delivery, `SMAppService` Launch at Login, `NWPathMonitor`, `NSWorkspace` sleep/wake hooks, sound playback, global hotkey registration, and `Localizable.xcstrings` localization across all 12 supported languages (delegating language metadata & locale matching to `ForgeCueFFI`).
- **Core owns all state:** `AppStore` (`@Observable @MainActor`) subscribes to `FfiEngine` via `FfiEventObserver` and reacts to revisioned `FfiStateEvent` callbacks without polling.

### Three Pure SwiftUI Scenes (`ForgeCueApp.swift`)

1. **Menu Bar Floating Inbox (`MenuBarExtra(..., style: .window)` + `MenuBarInboxView`):**
   - Resident menu bar status item (`LSUIElement = YES`, zero Dock clutter by default) opening a genuine translucent Liquid Glass window.
   - Rapid triage layout with `16 pt` borderless translucent modules: unified `28×28 pt` circular icon header actions (Filter, Refresh, Open Full Window, More), pure SwiftUI capsule search bar (`⌘F`), Apple Mail-style Category Capsule Bar (`All`, `Unread`, `Reviews`), all 5 grouping modes (`Repository`, `Date`, `Account`, `SourceCategory`, `Urgency`), partial-failure inline error banners above cached items, Calendar-style capsule footer with `.scrollEdgeEffectStyle(.soft)`, `doneSemantics`-safe actions (with Gotify remote-delete confirmation), explicit Sentry `Resolve` action, and inline expandable detail trays (never nested popovers).
2. **Main 3-Column Inbox Window (`Window(id: "inbox")` + `MainInboxView`):**
   - Resizable, full-screen-capable 3-column `NavigationSplitView` modeled after macOS 26/27 Apple Mail, Reminders, and Passwords:
     - Floating Liquid Glass sidebar with Apple Reminders/Passwords-style `2×3` Smart Tiles (`Inbox`, `Unread`, `Reviews`, `Mentions`, `Alerts`, `Tasks`) + `Feeds` row, source-colored circular `Accounts` badges, and generalized `Sources & Projects` container rows with tabular counts.
     - Editorial notification list with Reminders-style bold section headers, partial-failure inline error banner (or real error `ContentUnavailableView` when uncached), dynamic `.navigationTitle` + `.navigationSubtitle`, and clean box-free `SF Mono` inline code.
     - Apple Passwords-style centered Hero Detail Card (`NotificationDetailView`) with borderless grouped `Summary`, `Information` (semantic container label: `Project` / `Team` / `Forum` / `Repository`), `Reviewers`, `Labels`, and `Reactions` cards, plus Mail-style left-accent-bar contextual status callouts.
   - Unified floating Liquid Glass `.toolbar` with logical fused groups (`ToolbarItemGroup` + `ToolbarSpacer`) and trailing `.searchable(placement: .toolbar)`, plus full macOS Main Menu Bar (`ForgeCueCommands`).
   - Promotes activation policy to `.regular` while visible and returns quietly to `.accessory` when closed.
3. **Native Tabbed Settings Window (`Settings` scene + `SettingsWindowView`):**
   - Native macOS `TabView` inside SwiftUI's `Settings` scene (`General`, `Notifications`, `Filters`, `Accounts`, `Advanced`) — automatically rendering macOS 26/27's floating Liquid Glass active tab pill, pane-synced title, dimmed minimize/maximize controls, and `.formStyle(.grouped)` cards.
   - `Accounts` tab uses an Apple Mail/Xcode-style two-pane master-detail split (left source list with grouped 15-provider `+` menu and `−` footer strip; right grouped detail form with centered hero, `Sync Issue` inline error & hostname-preserving re-auth, `Read State`, `Delivery Policy` with `"low"`–`"urgent"` + `"Use Source Default"` reset, `Token Permissions`, and `Web Shortcuts`) plus a serene modal `AddAccountSheet` (`Cancel` / `Esc` + prominent `Sign In` / `Return`).

## Liquid Glass, SDK Linkage & Accessibility

- **SDK Version Linkage (`just/macos.just`):** SwiftPM defaults `LC_BUILD_VERSION.sdk` to the deployment target (`15.0`) unless explicitly passed `-Xlinker -platform_version -Xlinker macos -Xlinker 15.0 -Xlinker "$SDK_VERSION"`. Stamping the host SDK version preserves macOS 15 runtime compatibility while unlocking macOS 26/27's full native Liquid Glass chrome (detached floating sidebars, fused glass toolbar pills, continuous window corners, Liquid Glass Settings tab pills).
- **Two-Layer Liquid Glass Discipline:** Liquid Glass lives exclusively on the floating functional layer; content rows, lists, and reader views stay calm and un-glassed, with `.scrollEdgeEffectStyle(.soft)` on macOS 26+.
- **macOS 15 Deployment Target & CI:** GitHub Actions (`ci-macos.yml` and `release.yml`) builds and tests on `macos-26` targeting `MACOSX_DEPLOYMENT_TARGET=15.0`. All macOS 26+ SwiftUI APIs (`ToolbarSpacer`, `.scrollEdgeEffectStyle`) are guarded behind `#if compiler(>=6.2)` and `if #available(macOS 26.0, *)` so the app runs cleanly on macOS 15 while also building locally on Xcode 16.
- **System-Respecting Accessibility:** Follows macOS Light/Dark Mode, Increase Contrast, Reduce Transparency, and Reduce Motion automatically with zero redundant app-level appearance toggles, native `.primary` selection vibrancy, `>= 10 pt` typography, full VoiceOver labels, and zero hover-only essential controls.

## Building & Testing Locally

```bash
# 1. Regenerate Swift bindings & XCFramework
just swift-bindings

# 2. Run Swift FFI integration tests
just test-ffi-swift

# 3. Run macOS app Swift Testing suite
just test-macos

# 4. Build standalone ForgeCue.app bundle (pass "release 1 1" for universal DMG)
just build-macos
```
