<!--
  PR title example: `fix(l10n): refine Japanese inbox action labels` or `feat(l10n): add <language> localization`
  Architecture reference: docs/adr/0012-native-per-platform-localization.md
-->

## Summary

<!-- Describe which language(s) and strings were added or improved. -->

## Related Issues

<!-- e.g., Fixes #123 -->

## Language(s) Updated

<!-- e.g., `ja`, `de`, `zh-Hans`, or new language BCP-47 tag -->

## Native Catalogs Updated

- [ ] Rust Core language registry (`crates/forgecue-models/src/config/mod.rs` — only when adding a new language)
- [ ] macOS Xcode String Catalog (`apps/macos/Sources/ForgeCueAppCore/Resources/Localizable.xcstrings`)
- [ ] Windows 11 MRT Core resources (`apps/windows/ForgeCue.App/Strings/<bcp47>/Resources.resw`)
- [ ] Linux GNOME GNU gettext catalog (`apps/linux-gnome/po/<posix>.po` & `LINGUAS`)
- [ ] Linux KDE Plasma 6 `KI18n` catalog (`apps/linux-kde/po/<posix>/forgecue-kde.po`)

## Quality & Parity Checklist

- [ ] `just check-l10n` passes with zero missing keys, untranslated placeholders, or format specifier mismatches.
- [ ] `just check-repo` passes cleanly.
- [ ] Placeholders (`%@`, `%lld`, `{0}`, `%1`, `%s`, `%u`) preserve exact count and types.
- [ ] Plural forms follow CLDR / gettext rules for the target language (`one`/`few`/`many`/`other` where required).
- [ ] Terminology matches native OS conventions (macOS / Windows / GNOME / KDE) rather than literal word-for-word translation.
- [ ] Checked for truncation or clipping in compact UI surfaces (menu bar popover, tray flyout, buttons, settings labels).

## Screenshots (Optional)

<!-- Attach screenshots if verifying layout fit for longer translations or a new language. -->
