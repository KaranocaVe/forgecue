# Privacy Policy

**Effective date:** January 1, 2027  
**Applies to:** ForgeCue desktop applications (Windows, macOS, Linux GNOME, Linux KDE Plasma) and ForgeCue CLI (`KaranocaVe.ForgeCue`, `KaranocaVe.ForgeCue.CLI`).

ForgeCue is an open-source, local-first developer notification client. We do not operate any first-party backend server, user account system, cloud sync service, telemetry pipeline, crash reporting service, or advertising/analytics SDK.

## 1. Data We Do Not Collect

ForgeCue's maintainers do not collect, receive, store, sell, or share any personal data, authentication credentials, repository names, notification content, or usage analytics.

## 2. Data Stored Locally on Your Device

To function as an offline-capable notification inbox, ForgeCue stores the following data strictly on your local device:

- **Authentication Credentials (OS Secure Storage Only):** Personal Access Tokens (PATs), OAuth access tokens (including tokens obtained via GitHub Device Flow), Basic Auth credentials, and private feed or push-relay URLs containing embedded query secrets are stored exclusively in your operating system's native credential vault:
  - **Windows:** Windows Credential Manager
  - **macOS:** macOS Keychain
  - **Linux:** freedesktop.org Secret Service (for example, GNOME Keyring or KWallet)
  - ForgeCue never writes plaintext tokens or URL query secrets to `config.json` or SQLite and fails closed if OS credential storage is unavailable.
  - When you opt into **GitHub CLI (`gh`)** authentication, ForgeCue invokes your local `gh` CLI on demand to retrieve the active token rather than copying it into ForgeCue's own vault.
- **Local Notification Cache (`forgecue.sqlite`):** An embedded SQLite database (`0o600` permissions on Unix) managed by ForgeCue to cache:
  - Enrolled account metadata (provider type, hostname, username/handle, account ID — with URL query secrets stripped prior to storage).
  - Notification, issue, pull request, alert, push message, and feed item metadata and excerpts fetched from your enrolled services (titles, identifiers, repository/project names, authors, avatar URLs, labels, reviewer states, CI check summaries, timestamps, and read/done status).
  - Subject enrichment data, HTTP sync state (ETags, `Last-Modified`, poll intervals, rate-limit timestamps), and bounded local read/dismiss watermarks (up to 5,000 most recent entries per account).
- **Portable Configuration (`config.json`):** A local JSON file (`0o600` permissions on Unix) storing non-secret preferences such as appearance, language, polling interval, filter rules, notification toggles, update policy, and keyboard shortcuts. Accounts and credentials are never stored in `config.json`.

Default local storage locations:

| Platform | Configuration (`config.json`) | SQLite Cache (`forgecue.sqlite`) & Local Cache |
| --- | --- | --- |
| **Windows** | `%APPDATA%\forgecue\ForgeCue\config\config.json` | `%LOCALAPPDATA%\KaranocaVe\ForgeCue\data\forgecue.sqlite` and `%LOCALAPPDATA%\KaranocaVe\ForgeCue\cache\` |
| **macOS** | `~/.config/forgecue/config.json` | `~/Library/Application Support/io.forgecue.ForgeCue/forgecue.sqlite` and `~/Library/Caches/io.forgecue.ForgeCue/` |
| **Linux** | `$XDG_CONFIG_HOME/forgecue/config.json` (`~/.config/forgecue/config.json`) | `$XDG_DATA_HOME/forgecue/forgecue.sqlite` (`~/.local/share/forgecue/forgecue.sqlite`) and `$XDG_CACHE_HOME/forgecue/` |

Paths may be overridden by the user via `FORGECUE_CONFIG_PATH` or `FORGECUE_DATA_DIR`.

## 3. Direct Network Connections and Third-Party Services

ForgeCue makes network requests only in the following circumstances:

- **Enrolled Notification Providers:** ForgeCue communicates directly over HTTPS (with TLS certificate verification enabled and cross-origin credential forwarding on HTTP redirects blocked) with the third-party or self-hosted endpoints you explicitly add — such as GitHub / GitHub Enterprise Server, GitLab, Gitea, Forgejo, Codeberg, Bitbucket Cloud / Data Center, Azure DevOps, Gerrit, GitCode, Linear, Sentry, Gotify, ntfy, and Atom/RSS feeds. Credentials for an account are transmitted only to that account's configured origin. Data processed by those providers is governed by each provider's own privacy policy.
- **Avatar Images:** Desktop frontends may load user or repository avatar images directly from the avatar URLs returned by your enrolled providers.
- **Optional Update Checks:** Depending on your installation method and update preference (*Settings → Advanced → Updates*, which can be disabled):
  - **Windows and Linux AppImage (Velopack):** Queries GitHub Releases (`https://github.com/KaranocaVe/forgecue/releases`) to check for and download signed/checksummed updates.
  - **macOS (Sparkle 2):** Queries GitHub Pages (`https://karanocave.github.io/forgecue/macos/appcast.xml`) and downloads updates from GitHub Releases.
  - **Package-manager installations** (WinGet, Scoop, Homebrew, APT, DNF, Nix, AUR, Flatpak): In-app self-update is disabled or deferred to your package manager.
  - Update requests send only standard HTTP metadata (such as IP address and User-Agent) to GitHub / GitHub Pages under GitHub's Privacy Statement; no ForgeCue account data, tokens, or notifications are ever transmitted.
- **Opening Links in Your Browser:** When you open a notification or support link, ForgeCue validates that it is an `http://` or `https://` URL without embedded credentials and hands it to your operating system's default browser.

## 4. Security Safeguards

ForgeCue protects local credentials and network transport using OS keychains, in-memory secret zeroization (`secrecy::SecretString`), pure-Rust TLS (`rustls`), strict same-origin redirect guards, and URL sanitization. See [SECURITY.md](SECURITY.md) and [docs/SECURITY_MODEL.md](docs/SECURITY_MODEL.md) for full details.

## 5. Data Retention, Deletion, and Your Controls

All locally stored data remains under your control for as long as you keep it:

- **Remove an account:** Removing an account in *Settings → Accounts* (or via `forgecue accounts remove`) deletes its credential entry from the OS vault and cascades (`ON DELETE CASCADE`) deletion of all associated notifications, enrichment cache, sync state, local filters, and watermarks from `forgecue.sqlite`.
- **Reset data in-app:** *Settings → Advanced* provides *Reset Settings*, *Reset Config File*, and *Full Reset* (which clears accounts, stored credentials, cached notifications, and settings).
- **Complete removal:** Uninstalling ForgeCue and removing the local directories listed in Section 2 permanently deletes all local application data.

## 6. Changes to This Policy

Updates to this privacy policy are version-controlled in this repository at [`PRIVACY.md`](https://github.com/KaranocaVe/forgecue/blob/main/PRIVACY.md) with the effective date updated accordingly.

## 7. Contact

- General questions or privacy inquiries: [GitHub Issues](https://github.com/KaranocaVe/forgecue/issues)
- Security or credential-handling concerns: [GitHub Private Vulnerability Reporting](https://github.com/KaranocaVe/forgecue/security/advisories/new) (see [SECURITY.md](SECURITY.md))
