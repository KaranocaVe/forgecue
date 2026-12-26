<!--
  PR title example: `feat(macos): ...`, `fix(windows): ...`, `fix(gnome): ...`, `feat(kde): ...`
-->

## Summary

<!-- Describe the UI change, user workflow improvement, or visual bug fixed. -->

## Related Issues

<!-- e.g., Fixes #123 -->

## Target Native Frontend(s)

- [ ] macOS (`apps/macos` — SwiftUI / AppKit / Liquid Glass)
- [ ] Windows 11 (`apps/windows` — WinUI 3 / Fluent 2)
- [ ] Linux GNOME (`apps/linux-gnome` — GTK 4 / Libadwaita)
- [ ] Linux KDE Plasma 6 (`apps/linux-kde` — Qt 6 / Kirigami 6 / Breeze)

## Native Design & Architecture Checklist

- [ ] Follows the target platform's native HIG and uses genuine system materials, controls, typography, and icons.
- [ ] Zero business logic duplicated from Rust Core (filtering, sorting, sync, auth, and state live in `forgecue`).
- [ ] Tested in both **Light** and **Dark** appearance modes.
- [ ] Verified keyboard navigation, focus management, and screen reader labels / accessibility metadata.
- [ ] Respects Reduced Motion / Reduced Transparency / High Contrast where applicable.
- [ ] All new or modified user-facing strings localized across all 12 supported languages and checked with `just check-l10n`.

## Visual Evidence (Required for UI Changes)

<!-- Attach real screenshots (Light & Dark, or Before & After) from the running app. Ensure no secrets or private repo details appear. -->

| Before | After |
| --- | --- |
| <!-- screenshot --> | <!-- screenshot --> |

## Verification

- [ ] `just check-repo`
- [ ] `just test-macos` / `just build-macos` (macOS)
- [ ] `just test-windows-core` / WinUI build & visual check (Windows 11)
- [ ] `just test-gnome` / `just gnome-check-metadata` (Linux GNOME)
- [ ] `just test-kde` / `just kde-check-metadata` (Linux KDE Plasma 6)
