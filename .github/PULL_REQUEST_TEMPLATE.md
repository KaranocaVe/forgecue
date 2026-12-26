<!--
  Use Conventional Commits for the PR title, e.g. `feat(core): ...`, `fix(macos): ...`, `docs: ...`.
  Specialized templates are also available via query parameter:
    ?template=forge_adapter.md  (new or updated notification source adapter)
    ?template=frontend_ui.md    (native macOS / Windows 11 / GNOME / KDE UI changes)
    ?template=localization.md   (translation updates or new UI language)
-->

## Problem Description

<!-- Clearly describe what problem this PR solves or what capability it adds. -->

## Solution

<!-- Summarize the implementation and key design trade-offs. -->

## Related Issues

<!-- e.g., Fixes #123, Closes #456 -->

## Architecture Impact

- [ ] Business logic stays in Rust Core / Adapters / Platform without duplicating rules in frontends.
- [ ] Public Rust SDK (`forgecue`) surface remains minimal and does not leak `rusqlite`, `reqwest`, or GUI internals.
- [ ] `forgecue-cli` and `apps/linux-gnome` depend strictly on the public `forgecue` SDK.
- [ ] UniFFI bindings (`forgecue-ffi` / `bindings/swift`) or C99 ABI (`forgecue-cabi` / `include/forgecue_cabi.h`) regenerated cleanly if FFI contracts changed.
- [ ] ADR added/updated under `docs/adr/` (if introducing or revising an architectural decision).

## Cross-Platform & Localization Impact

- [ ] Verified on macOS
- [ ] Verified on Windows 11 (or Rust Core cross-platform compatible)
- [ ] Verified on Linux (GNOME / KDE Plasma 6, or Rust Core cross-platform compatible)
- [ ] Native localization catalogs updated across all 12 languages and verified with `just check-l10n` (if user-facing UI strings changed)

## Testing

<!-- List exact commands executed and new unit / property / contract / concurrency / UI tests added. -->

- [ ] `just check-repo` (governance, manifests, YAML/XML/JSON, `just check-l10n`, `actionlint`)
- [ ] `just verify-rust` (`fmt-check`, `lint`, `test`, `test-features`, `examples`, `docs`)
- [ ] `just test-ffi-swift` (if `forgecue-ffi` or Swift bindings changed)
- [ ] `just test-macos` (if `apps/macos` changed)
- [ ] `just test-windows-core` / `dotnet test apps/windows/ForgeCue.Core.Tests/ForgeCue.Core.Tests.csproj -c Release` (if `apps/windows` or `forgecue-cabi` changed)
- [ ] `just test-gnome` (if `apps/linux-gnome` changed)
- [ ] `just test-kde` (if `apps/linux-kde` or `forgecue-cabi` changed)

## Documentation

- [ ] Updated Rustdoc / `docs/` / `docs/FEATURE_PARITY.md` as applicable.
- [ ] Release notes follow Conventional Commits (Release Please manages `CHANGELOG.md`).

## Screenshots (Desktop UI Changes)

<!-- Attach real Light & Dark mode screenshots from the running native app when changing UI views. -->

## Breaking Changes

- [ ] No breaking changes to `forgecue` public Rust SDK, CLI JSON output, `config.json` schema, or FFI / C ABI contracts.
- [ ] Contains breaking changes (explained above with migration notes).

## Security Considerations

- [ ] No tokens, secrets, or sensitive headers are logged or persisted in plaintext.
- [ ] TLS verification, redirect auth stripping, and URL/origin validation invariants remain intact.
