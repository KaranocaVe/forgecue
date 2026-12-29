# ADR-0012: Native Per-Platform Localization with Shared Core Language Metadata

- **Status:** Accepted
- **Date:** 2026-12-26

## Context

ForgeCue ships four first-party native desktop frontends (macOS SwiftUI/AppKit, Windows 11 WinUI 3, Linux GNOME GTK 4/Libadwaita, and Linux KDE Plasma 6 Qt 6/Kirigami 6) alongside an English-only headless CLI (`forgecue-cli`).

When expanding UI localization from 2 languages (`en`, `zh-Hans`) to **12 LTR languages** (`en`, `zh-Hans`, `zh-Hant`, `ja`, `ko`, `de`, `fr`, `es`, `pt-BR`, `ru`, `it`, `pl`), we evaluated two architectures:

1. **Core-hosted localization (Mozilla Fluent `.ftl` inside Rust Core):** Deduplicates shared strings into one catalog, but forces every platform to share one copy phrasing (flattening platform-specific idioms such as macOS Title Case vs Windows Fluent 2 sentence case, "Keychain" vs "Credential Manager" vs "Secret Service", "Menu Bar" vs "System Tray", "Settings" vs "Preferences"), introduces runtime FFI formatting dependencies, and contradicts [ADR-0002](0002-native-frontends.md) ("Core must never leak localized user strings into business logic").
2. **Native per-platform localization with shared Core language metadata & unified CI governance:** Each desktop frontend owns its native OS localization format and idioms, while Rust Core acts as the single source of truth for the supported language roster and BCP-47/POSIX locale resolution, and a single repository governance gate (`just check-l10n`) enforces 12-language completeness, key parity, and placeholder safety across all four apps.

## Decision

Keep user-facing localization strictly in each native frontend using each platform's first-class localization toolchain, while centralizing **language metadata, BCP-47/POSIX locale matching, and cross-platform catalog verification**:

1. **Shared Core metadata & CLDR plural rules (`crates/forgecue-models`, `forgecue-bridge`, `forgecue-ffi`, `forgecue-cabi`):**
   - `Language` enumerates the 12 supported LTR languages (`en`, `zh-Hans`, `zh-Hant`, `ja`, `ko`, `de`, `fr`, `es`, `pt-BR`, `ru`, `it`, `pl`) with `LanguageDescriptor` metadata (`code`, `nativeName`, `englishName`, `posixLocale`, `windowsTag`, `isRtl`).
   - `Language::match_locale_tag` and `Language::resolve_tag` provide one authoritative BCP-47 + POSIX locale resolver (including `.UTF-8` / `@euro` stripping, `zh-TW`/`zh-HK`/`zh-MO`/`zh-Hant` -> `zh-Hant`, `zh-CN`/`zh-SG`/`zh-Hans`/`zh` -> `zh-Hans`, `pt`/`pt-PT`/`pt-BR` -> `pt-BR`).
   - `Language::plural_category(count)` implements CLDR cardinal plural classification (`PluralCategory::{One, Few, Many, Other}`, including Russian and Polish Slavic rules), powering Windows `.resw` plural keys, macOS, and GNOME without duplicating plural math in foreign frontends.
   - Exposed statelessly through `forgecue-bridge`, `ForgeCueFFI` (`supportedLanguages`, `resolveLanguage`, `ffiPluralCategory`), and `forgecue_cabi` (`forgecue_supported_languages`, `forgecue_resolve_language`, `forgecue_plural_category`), eliminating duplicated locale-tag matching, plural rules, and hardcoded language pickers across Swift, C#, Rust/GTK, and C++/QML.
   - Core continues to emit structured domain identifiers (`ErrorKind`, `NotificationReason`, `SubjectType`, `SubjectState`, `Urgency`, `DoneSemantics`, `InboxStatus`) with zero translated UI copy.

2. **First-class native localization on each desktop platform:**
   - **macOS (`apps/macos/`):** Xcode String Catalog (`Resources/Localizable.xcstrings`) with Apple-native `variations.plural` (CLDR `one`/`few`/`many`/`other` for Russian & Polish) and Core `ffiPluralCategory`, plus all 12 `CFBundleLocalizations` + `.lproj` bundle entries for native AppKit menus/panels.
   - **Windows 11 (`apps/windows/`):** WinUI 3 MRT Core (`Strings/<bcp47>/Resources.resw` compiled into `ForgeCue.pri` for unpackaged self-contained builds), loaded at runtime via `ResourceManager` + per-language `ResourceContext.QualifierValues["Language"]` and Core `forgecue_plural_category` — eliminating duplicated C# string dictionaries.
   - **Linux GNOME (`apps/linux-gnome/`):** Standard GNU gettext (`po/LINGUAS`, `po/forgecue-gnome.pot`, `po/<posix>.po` with standard `Plural-Forms:` headers), compiled via `msgfmt` into `.mo` catalogs installed to `share/locale/<posix>/LC_MESSAGES/forgecue-gnome.mo` and read safely without `unsafe` (preserving `#![forbid(unsafe_code)]`) with embedded `.mo` fallback for uninstalled tests and portable runs, alongside Core `Language::plural_category`.
   - **Linux KDE Plasma 6 (`apps/linux-kde/`):** Native `KF6::I18n` (`po/<posix>/forgecue-kde.po` compiled & installed via `ki18n_install(po)`), switched live at runtime via `KLocalizedString::setLanguages(...)` and queried via `ki18nd` / `ki18ndc` / `ki18ndp`.

3. **CLI boundary (`crates/forgecue-cli`):**
   - `forgecue-cli` remains 100% English for a lean binary and deterministic scriptable stdout/stderr output.

4. **Unified governance (`just check-l10n`, backed by `crates/xtask` and enforced in `ci-governance.yml`):**
   - Validates all four native catalogs against `Language::ALL` in `crates/forgecue-models`: exact 12-language coverage, 100% key parity vs English, zero empty entries, format placeholder parity (`%@`/`%d`, `{0}`/`{1}`, `{name}`, `%1`/`%2`), and `msgfmt --check --strict` validation on every `.po` file.

## Consequences

- Each desktop app sounds genuinely native to its OS (preserving macOS HIG, Windows Fluent 2, GNOME HIG, and KDE HIG terminology and casing conventions) and integrates seamlessly with platform translators (Xcode, Visual Studio/WinUI MRT, Poedit/Lokalize/Weblate).
- Core stays lean, headless, and free of UI copy or translation crate dependencies.
- Adding a 13th language or a new UI string is guarded mechanically by `just check-l10n` in CI so no platform can silently drift out of parity.
