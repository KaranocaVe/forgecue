# macOS Native Frontend Development Guide

## Requirements

- macOS 15.0+ (runtime baseline); macOS 26.0+ SDK / Xcode for native Liquid Glass APIs (`glassEffect`, `GlassEffectContainer`)
- Rust stable toolchain (`rustup` + `aarch64-apple-darwin`; add `x86_64-apple-darwin` for Universal Binary)
- Xcode 26+ / Swift 6+

## Architecture Overview

`apps/macos/` is a pure native **SwiftUI + AppKit** menu bar application (`LSUIElement = YES` — no Dock icon by default) powered in-process by `ForgeCueFFI.xcframework` (`bindings/swift`).

- **Zero duplicated business logic:** Swift owns UI layout, macOS window/popover focus behavior, native Liquid Glass / material styling, `UNUserNotificationCenter` delivery, `SMAppService` login items, `NWPathMonitor`, `NSWorkspace` sleep/wake hooks, sound playback, global hotkey registration, and `Localizable.xcstrings` localization (`en` + `zh-Hans`).
- **Core owns all state:** `AppModel` (`@Observable @MainActor`) subscribes to `FfiEngine` via `FfiEventObserver` and reacts to revisioned `FfiStateEvent` callbacks without polling.

## Liquid Glass & Accessibility

- On macOS 26+, views apply `.glassEffect(.regular, in: ...)` inside `GlassEffectContainer` gated by `@available(macOS 26.0, *)` and respecting `accessibilityReduceTransparency`, `accessibilityReduceMotion`, and `colorSchemeContrast == .increased`.
- On macOS 15, surfaces gracefully fall back to native `.ultraThinMaterial` / `.regularMaterial` with crisp system borders.
- All interactive elements expose VoiceOver accessibility labels, hints, and full keyboard navigation (`h`, `n`, `w`, `f`, `i`, `p`, `r`, `s`, `a`, `q`, `Cmd+C`, `Esc`).

## Building & Testing Locally

```bash
# 1. Regenerate Swift bindings & XCFramework
./scripts/generate-swift-bindings.sh

# 2. Run Swift FFI integration tests
cd bindings/swift && swift test

# 3. Run macOS app unit & localization tests
cd apps/macos && swift test

# 4. Build standalone ForgeCue.app bundle
./scripts/build-macos.sh
```
