# Support

Need help building, configuring, or using **ForgeCue**? Here is where to start.

## Documentation First

- **Getting Started & CLI**: [README.md](README.md) / [README.zh-CN.md](README.zh-CN.md)
- **Feature Parity & Behavior**: [docs/FEATURE_PARITY.md](docs/FEATURE_PARITY.md)
- **Authentication & Scopes (PAT / OAuth / `gh` CLI / SSO)**: [docs/AUTHENTICATION.md](docs/AUTHENTICATION.md)
- **Public Rust SDK Integration**: [docs/CORE_API.md](docs/CORE_API.md)
- **macOS Build & Troubleshooting**: [docs/MACOS_DEVELOPMENT.md](docs/MACOS_DEVELOPMENT.md)
- **Adding a Forge or Frontend**: [docs/ADDING_A_FORGE.md](docs/ADDING_A_FORGE.md) · [docs/ADDING_A_FRONTEND.md](docs/ADDING_A_FRONTEND.md)

## Quick Troubleshooting Checks

1. **Validate your config file:**
   ```bash
   forgecue --config-check
   forgecue config path
   ```
2. **Inspect account health & sync status (machine-readable):**
   ```bash
   forgecue status --json
   ```
3. **GitHub CLI (`gh`) accounts:** verify `gh auth status --hostname <host>` works outside ForgeCue and has the `notifications` or `repo` scope (`gh auth refresh -s notifications`).
4. **Headless Linux / CI environments:** OS Secret Service (`keyring`) fails closed when no desktop keyring daemon is running. Pass `--memory-credentials` in ephemeral CI scripts or implement a custom `CredentialStore` when embedding the Rust SDK.

## Opening Issues

- **Bug Reports**: Use the **Bug Report** issue form and remember to scrub all tokens and private hostnames from logs.
- **Feature Requests**: Use the **Feature Request** form and describe your workflow/problem statement.
- **New Git Forge Support**: Use the **Forge Adapter Request** form.
- **New Native Platform GUI**: Use the **Platform Frontend Request** form.
- **Security Vulnerabilities**: Follow [SECURITY.md](SECURITY.md) — never open a public issue.
