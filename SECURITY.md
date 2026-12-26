# Security Policy

Security is a primary engineering priority in **ForgeCue** because the client handles Personal Access Tokens, OAuth credentials, GitHub CLI token lookups, and external forge URLs across multiple accounts and self-hosted enterprise instances.

See [docs/SECURITY_MODEL.md](docs/SECURITY_MODEL.md) for ForgeCue's full threat model and security controls.

## Supported Versions

ForgeCue is currently in pre-1.0 (`0.x`) active development:

| Version | Supported |
| --- | --- |
| `0.6.x` / `main` | Yes |
| `< 0.6.0` | No (upgrade to latest `0.6.x`) |

## Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub issues, pull requests, or discussions.**

- **Preferred Channel**: Report vulnerabilities privately via [GitHub Private Vulnerability Reporting](https://github.com/KaranocaVe/forgecue/security/advisories/new) (*Security → Advisories → Report a vulnerability*).

### What to Include in a Report

To help us reproduce and remediate quickly, please include:

- Affected component (`forgecue` Core/SDK, specific source adapter, `forgecue-cli`, `forgecue-ffi`, `forgecue-cabi`, `apps/macos`, `apps/windows`, `apps/linux-gnome`, or `apps/linux-kde`)
- ForgeCue version / commit SHA, operating system, and architecture
- Clear reproduction steps or proof-of-concept
- Potential impact (e.g., credential leakage, SSRF/origin bypass, cross-account isolation breach, TLS bypass)

### Response Expectations

As an early-stage open-source project maintained by a small team:

- We aim to acknowledge vulnerability reports within **72 hours**.
- We will coordinate a fix, regression test, and disclosure timeline before publishing details.
- Security fixes will be credited to reporters unless anonymity is requested.

## Security Hygiene for Bug Reports

Before attaching logs, `config.json`, or CLI outputs to any public issue:

- Verify no `Authorization`, `PRIVATE-TOKEN`, `GH_TOKEN`, or Basic Auth credentials appear.
- Redact internal enterprise hostnames or private repository names if sensitive.
- ForgeCue never writes tokens into `config.json` or SQLite; credentials reside exclusively in OS secure storage (`Keychain`, `Credential Manager`, `Secret Service`) or caller-provided ephemeral stores.
