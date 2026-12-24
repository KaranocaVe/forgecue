# ADR-0002: Shared Core, Native Frontends

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

Upstream Gitify delivers cross-platform UI via Electron + Chromium + React, trading high baseline memory, bundle size, and emulated platform styling for a single web UI codebase.

## Decision

Adopt a **Shared Core, Native Frontends** architecture. All business logic lives in the Rust Core (`forgecue` SDK). Each OS frontend uses its native toolkit (SwiftUI + AppKit on macOS; future WinUI 3 on Windows; future GTK/Qt on Linux) strictly as a thin view and OS-integration layer.

## Rationale

- Truly native platform ergonomics (macOS Liquid Glass on macOS 26+, native menu bar behavior, VoiceOver, system fonts, SF Symbols, native `UserNotifications` and `SMAppService`).
- Dramatically smaller memory footprint and binary distribution size compared to bundled Chromium.
- Strict separation of concerns: the Core can be tested headlessly and consumed by the CLI or third-party Rust applications even if `apps/macos/` is deleted entirely.

## Consequences

- Each future platform requires a dedicated native UI implementation.
- Core must never leak GUI assumptions, localized user strings, or platform-specific UI state into business logic.
