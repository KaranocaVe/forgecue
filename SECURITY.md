# Security Policy

Security is a primary engineering priority in **ForgeCue** because the client handles Personal Access Tokens, OAuth credentials, GitHub CLI token lookups, and external forge URLs across multiple accounts and self-hosted enterprise instances.

See [docs/SECURITY_MODEL.md](docs/SECURITY_MODEL.md) for ForgeCue's full threat model and security controls.

## Supported Versions

ForgeCue is currently in pre-1.0 (`0.x`) active development:

| Version | Supported |
| --- | --- |
| `0.1.x` / `main` | Yes |

## Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub issues, pull requests, or discussions.**

- **Preferred Channel**: Once the ForgeCue repository is published on GitHub, use **GitHub Private Vulnerability Reporting** (*Security → Advisories → Report a vulnerability*).
- *(Note: No external security email address or PGP key has been provisioned yet for this pre-publication repository. Do not assume any unverified email address is monitored; repository maintainers will publish an official security contact alongside the first public release.)*

### What to Include in a Report

To help us reproduce and remediate quickly, please include:

- Affected component (`forgecue` Core/SDK, specific Forge adapter, `forgecue-cli`, `forgecue-ffi`, or `apps/macos`)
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
