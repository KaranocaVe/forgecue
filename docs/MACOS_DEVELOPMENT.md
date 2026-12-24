# macOS Native Frontend Development Guide

## Requirements

- macOS 15.0+ (runtime baseline); macOS 26.0+ SDK / Xcode for native Liquid Glass chrome, fused toolbar capsules, and scroll edge effects
- Rust stable toolchain (`rustup` + `aarch64-apple-darwin`; add `x86_64-apple-darwin` for Universal Binary)
- Xcode 16+ / Swift 6.0+ (Xcode 26+ recommended to stamp the macOS 26/27 SDK version and compile `AppIcon.icon`)

## Architecture Overview

`apps/macos/` is a pure **SwiftUI** macOS application (`@main struct ForgeCueApp: App`) modeled directly after Apple's first-party macOS 26/27 apps (Mail, Finder, System Settings) and Apple's Human Interface Guidelines (`designing-for-macos`, `liquid-glass`, `sidebars`, `toolbars`, `popovers`, `settings`, `lists-and-tables`, `dark-mode`, `accessibility`), powered in-process by `ForgeCueFFI.xcframework` (`bindings/swift`).

- **Zero duplicated business logic:** Swift owns presentation, native SwiftUI scenes & commands, `UNUserNotificationCenter` delivery, `SMAppService` Launch at Login, `NWPathMonitor`, `NSWorkspace` sleep/wake hooks, sound playback, global hotkey registration, and `Localizable.xcstrings` localization (`en` + `zh-Hans`).
- **Core owns all state:** `AppStore` (`@Observable @MainActor`) subscribes to `FfiEngine` via `FfiEventObserver` and reacts to revisioned `FfiStateEvent` callbacks without polling.

### Three Pure SwiftUI Scenes (`ForgeCueApp.swift`)

1. **Menu Bar Floating Inbox (`MenuBarExtra(..., style: .window)` + `MenuBarInboxView`):**
   - Resident menu bar status item (`LSUIElement = YES`, zero Dock clutter by default) opening a genuine translucent Liquid Glass window.
   - Rapid triage layout: uniform header actions (Filter, Refresh, Open Full Window, More), pure SwiftUI capsule search bar (`⌘F`), native segmented scope picker (`All` · `Unread` · `Reviews`), collapsible account/repository groups, trackpad swipe actions, context menus, and inline expandable detail trays (never nested popovers).
2. **Main 3-Column Inbox Window (`Window(id: "inbox")` + `MainInboxView`):**
   - Resizable, full-screen-capable 3-column `NavigationSplitView` modeled after macOS 27 Apple Mail:
     - Whisper-quiet floating Liquid Glass sidebar (Smart Inbox views, Accounts, Repositories with tabular counts).
     - Editorial notification list with Apple Mail's expanding Category Capsule Bar (`All`, `Reviews`, `Mentions`, `Checks & Alerts`, `Unread`), dynamic `.navigationTitle` + `.navigationSubtitle`, and clean box-free `SF Mono` inline code.
     - Spacious Detail Reader pane with circular actor avatar, Mail-style left-accent-bar contextual status callouts (CI checks, PR review status, errors), Finder Preview-style aligned Information table, Reviewers, and `FlowLayout` Labels & Reactions.
   - Unified floating Liquid Glass `.toolbar` with logical fused groups (`ToolbarItemGroup` + `ToolbarSpacer`) and trailing `.searchable(placement: .toolbar)`, plus full macOS Main Menu Bar (`ForgeCueCommands`).
   - Promotes activation policy to `.regular` while visible and returns quietly to `.accessory` when closed.
3. **Native Tabbed Settings Window (`Settings` scene + `SettingsWindowView`):**
   - Native macOS `TabView` inside SwiftUI's `Settings` scene (`General`, `Notifications`, `Filters`, `Accounts`, `Advanced`) — automatically rendering macOS 26/27's floating Liquid Glass active tab pill, pane-synced title, dimmed minimize/maximize controls, and `.formStyle(.grouped)` cards.
   - `Accounts` tab provides an Apple Internet Accounts-style grouped list drilling cleanly into an Apple Account-style detail view (centered avatar + Forge badge hero, Identity, SSO, Token Permissions, Web Shortcuts, Sign Out) and a serene modal `AddAccountSheet` (`Cancel` / `Esc` + prominent `Sign In` / `Return`).

## Liquid Glass, SDK Linkage & Accessibility

- **SDK Version Linkage (`scripts/build-macos.sh`):** SwiftPM defaults `LC_BUILD_VERSION.sdk` to the deployment target (`15.0`) unless explicitly passed `-Xlinker -platform_version -Xlinker macos -Xlinker 15.0 -Xlinker "$SDK_VERSION"`. Stamping the host SDK version preserves macOS 15 runtime compatibility while unlocking macOS 26/27's full native Liquid Glass chrome (detached floating sidebars, fused glass toolbar pills, continuous window corners, Liquid Glass Settings tab pills).
- **Two-Layer Liquid Glass Discipline:** Liquid Glass lives exclusively on the floating functional layer; content rows, lists, and reader views stay calm and un-glassed, with `.scrollEdgeEffectStyle(.soft, for: .top)` on macOS 26+.
- **macOS 15 CI Compatibility:** All macOS 26+ SwiftUI APIs (`GlassEffectContainer`, `.buttonStyle(.glass)`, `ToolbarSpacer`, `.scrollEdgeEffectStyle`) are guarded behind `#if compiler(>=6.2)` and `if #available(macOS 26.0, *)` so Xcode 16 / `macos-15` CI builds and tests cleanly.
- **System-Respecting Accessibility:** Follows macOS Light/Dark Mode, Increase Contrast, Reduce Transparency, and Reduce Motion automatically with zero redundant app-level appearance toggles, native `.primary` selection vibrancy, `>= 10 pt` typography, full VoiceOver labels, and zero hover-only essential controls.

## Building & Testing Locally

```bash
# 1. Regenerate Swift bindings & XCFramework
./scripts/generate-swift-bindings.sh

# 2. Run Swift FFI integration tests
cd bindings/swift && swift test

# 3. Run macOS app Swift Testing suite
cd apps/macos && swift test

# 4. Build standalone ForgeCue.app bundle (set FORGECUE_UNIVERSAL=1 for arm64 + x86_64)
./scripts/build-macos.sh
```
