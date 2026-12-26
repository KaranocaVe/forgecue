## Problem Description

<!-- Clearly describe what problem this PR solves or what feature it adds. -->

## Solution

<!-- Summarize the implementation and key design trade-offs. -->

## Related Issues

<!-- e.g., Fixes #123, Closes #456 -->

## Architecture Impact

- [ ] Changes are confined to Rust Core / Adapters / Platform without duplicating logic in frontends.
- [ ] Public Rust SDK (`forgecue`) surface remains minimal and does not leak `rusqlite`, `reqwest`, or GUI internals.
- [ ] `forgecue-cli` continues to depend strictly on the public `forgecue` SDK.
- [ ] UniFFI bindings (`forgecue-ffi` / `bindings/swift`) or C99 ABI (`forgecue-cabi` / `include/forgecue_cabi.h`) updated cleanly if FFI contracts changed.
- [ ] ADR added/updated under `docs/adr/` (if architectural decision changed).

## Cross-Platform Impact

- [ ] Verified on macOS
- [ ] Verified on Linux (or Rust Core cross-platform compatible without Apple-only assumptions)
- [ ] Verified on Windows (or Rust Core cross-platform compatible)

## Testing

<!-- Describe exact commands executed and new unit / property / contract / concurrency / Swift tests added. -->

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings -W clippy::cognitive_complexity`
- [ ] `cargo test --workspace --exclude forgecue-benchmarks && cargo test --doc -p forgecue`
- [ ] `swift test --package-path bindings/swift` (if Swift FFI changed)
- [ ] `swift test --package-path apps/macos` (if macOS app changed)
- [ ] `dotnet test apps/windows/ForgeCue.Core.Tests/ForgeCue.Core.Tests.csproj -c Release` (if Windows app or `forgecue-cabi` changed)
- [ ] `cargo test --manifest-path apps/linux-gnome/Cargo.toml` (if GNOME app changed)
- [ ] `ctest --test-dir build-kde --output-on-failure` (if KDE Plasma 6 app or `forgecue-cabi` changed)

## Documentation

- [ ] Updated Rustdoc / `docs/` / `docs/FEATURE_PARITY.md` as applicable.
- [ ] Updated `CHANGELOG.md` (if user-facing).

## Screenshots (Desktop UI Changes)

<!-- Attach real screenshots from the running native app (macOS, Windows 11, Linux GNOME, or Linux KDE Plasma 6) when changing UI views. -->

## Breaking Changes

- [ ] No breaking changes to `forgecue` public Rust SDK, CLI JSON output, `config.json` schema, or FFI contract.
- [ ] Contains breaking changes (explained above with migration notes).

## Security Considerations

- [ ] No tokens, secrets, or sensitive headers are logged or persisted in plaintext.
- [ ] TLS verification, redirect auth stripping, and URL/origin validation invariants remain intact.
