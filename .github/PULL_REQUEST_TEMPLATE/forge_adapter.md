<!--
  PR title example: `feat(adapters): add <source> notification adapter`
  Guide: docs/ADDING_A_FORGE.md
-->

## Source / Forge Summary

<!-- Name the notification source, supported deployments (cloud / self-hosted), and link official API docs. -->

## Related Issues

<!-- e.g., Closes #123 -->

## Supported Capabilities

- [ ] Account identity & credential validation
- [ ] Notification listing & pagination
- [ ] Conditional requests (`ETag` / `If-Modified-Since`) or incremental sync
- [ ] Notification detail enrichment
- [ ] Mark as read
- [ ] Mark as done / archive / resolve
- [ ] Unsubscribe / mute thread
- [ ] Custom self-hosted instance URL support
- [ ] Authentication method(s): <!-- PAT / OAuth / Device Flow / CLI / API Key / Feed URL -->

## Architecture & Security Checklist

- [ ] Implemented as an isolated `ForgeAdapter` in `crates/forgecue-adapters/` without scattering forge-specific branches through `forgecue-core`.
- [ ] Respects `ForgeCapabilities` honestly (unsupported actions return structured errors rather than silent no-ops).
- [ ] Enforces URL/origin validation, TLS verification, and strips auth headers on cross-origin redirects.
- [ ] Maps HTTP `401`/`403`/`404`/`429`/`5xx` and rate-limit headers (`Retry-After`, `X-RateLimit-*`) into structured Core errors.
- [ ] Zero real tokens, private hostnames, or unredacted customer payloads in test fixtures.

## Testing

- [ ] `wiremock` contract tests cover identity, sync, pagination, actions, error mapping, and redirect/URL safety.
- [ ] `just verify-rust` passes cleanly.
- [ ] `just check-repo` passes cleanly.
- [ ] Optional live smoke test performed (describe sanitized result below, if run):

## Documentation & UI Integration

- [ ] Updated `README.md` / `README.zh-CN.md` source table (if adding a new built-in source).
- [ ] Updated `docs/FEATURE_PARITY.md` / `docs/ADDING_A_FORGE.md` if applicable.
- [ ] Updated FFI / C ABI enums and native desktop account wizards + 12-language strings (`just check-l10n`) if adding a built-in `ForgeKind`.
