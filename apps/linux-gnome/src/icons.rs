//! Bundled GNOME symbolic SVG icons and ForgeCue scalable application icon.
//!
//! Pruned `adwaita-icon-theme` 46–48 distributions omit many developer & legacy icon names.
//! Every icon referenced by ForgeCue — including all 15 built-in notification providers — is
//! bundled directly as a crisp 16×16 GNOME symbolic SVG (`*-symbolic.svg`) and registered via
//! `gtk4::IconTheme::add_search_path`, guaranteeing zero missing-icon placeholders across all
//! Linux desktops while inheriting Light/Dark/High-Contrast foreground recoloring natively.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use forgecue::{ForgeKind, InboxCategory, SourceCategory, SubjectState, SubjectType};
use gtk4::gdk;
use tracing::warn;

const APP_LOGO_SVG: &str =
    include_str!("../data/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg");

/// All bundled `fc-*-symbolic` icons (16×16 viewBox, GNOME symbolic `#241f31` fill/stroke).
const SYMBOLIC_ICONS: &[(&str, &str)] = &[
    // ---- Navigation & Smart View icons ----
    (
        "fc-inbox-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M3 2C1.9 2 1 2.9 1 4v8c0 1.1.9 2 2 2h10c1.1 0 2-.9 2-2V4c0-1.1-.9-2-2-2H3zm0 2h10v5h-2.5c-.3 0-.5.2-.6.5-.3.9-1.1 1.5-1.9 1.5s-1.6-.6-1.9-1.5c-.1-.3-.3-.5-.6-.5H3V4z"/></svg>"##,
    ),
    (
        "fc-unread-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><circle cx="12.75" cy="3.75" r="2.25" fill="#241f31"/><path fill="#241f31" d="M3 3.5A1.5 1.5 0 0 0 1.5 5v7A1.5 1.5 0 0 0 3 13.5h10a1.5 1.5 0 0 0 1.5-1.5V7.5H13V12H3V5h6V3.5H3zm.3 1.7-.8 1.2L8 10.1l3-2-.8-1.2L8 8.4 3.3 5.2z"/></svg>"##,
    ),
    (
        "fc-review-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M4.5 1.5a2 2 0 1 0 .75 3.85v5.3a2 2 0 1 0 1.5 0v-5.3A2 2 0 0 0 4.5 1.5zm0 1.25a.75.75 0 1 1 0 1.5.75.75 0 0 1 0-1.5zm0 9a.75.75 0 1 1 0 1.5.75.75 0 0 1 0-1.5zM9.2 3.5l1.3-1.3-1-1-2.5 2.5 2.5 2.5 1-1-1.3-1.2H11c.55 0 1 .45 1 1v4.65a2 2 0 1 0 1.5 0V5c0-1.38-1.12-2.5-2.5-2.5H9.2zm3.55 8.25a.75.75 0 1 1 0 1.5.75.75 0 0 1 0-1.5z"/></svg>"##,
    ),
    (
        "fc-mention-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.5a6.5 6.5 0 1 0 3.7 11.84.75.75 0 1 0-.86-1.23A5 5 0 1 1 13 8v.75a1.25 1.25 0 0 1-2.5 0V5.25a.75.75 0 0 0-1.46-.24A3.25 3.25 0 1 0 9.6 10.6 2.75 2.75 0 0 0 14.5 8.75V8A6.5 6.5 0 0 0 8 1.5zm0 4.75a1.75 1.75 0 1 1 0 3.5 1.75 1.75 0 0 1 0-3.5z"/></svg>"##,
    ),
    (
        "fc-alert-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M7.13 2.02 1.2 12.25A1 1 0 0 0 2.07 13.75h11.86a1 1 0 0 0 .87-1.5L8.87 2.02a1 1 0 0 0-1.74 0zM7.25 5.5h1.5v4h-1.5v-4zm0 5.25h1.5v1.5h-1.5v-1.5z"/></svg>"##,
    ),
    (
        "fc-task-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M3 2a1.5 1.5 0 0 0-1.5 1.5v9A1.5 1.5 0 0 0 3 14h10a1.5 1.5 0 0 0 1.5-1.5v-9A1.5 1.5 0 0 0 13 2H3zm0 1.5h10v9H3v-9zm7.8 2.2L6.9 9.6 5.2 7.9 4.1 9l2.8 2.8 5-5-1.1-1.1z"/></svg>"##,
    ),
    (
        "fc-feed-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><circle cx="3.5" cy="12.5" r="1.75" fill="#241f31"/><path fill="#241f31" d="M2 7.25v1.75A5 5 0 0 1 7 14h1.75A6.75 6.75 0 0 0 2 7.25zm0-4.5V4.5A9.5 9.5 0 0 1 11.5 14h1.75A11.25 11.25 0 0 0 2 2.75z"/></svg>"##,
    ),
    // ---- Subject icons ----
    (
        "fc-pr-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M4.25 1.5a2.25 2.25 0 0 0-.75 4.37v4.26a2.25 2.25 0 1 0 1.5 0V5.87A2.25 2.25 0 0 0 4.25 1.5zm0 1.5a.75.75 0 1 1 0 1.5.75.75 0 0 1 0-1.5zm0 8.5a.75.75 0 1 1 0 1.5.75.75 0 0 1 0-1.5zm7.5-1.37V5.75A2.75 2.75 0 0 0 9 3H7.5v1.5H9c.69 0 1.25.56 1.25 1.25v4.38a2.25 2.25 0 1 0 1.5 0zm-.75 1.37a.75.75 0 1 1 0 1.5.75.75 0 0 1 0-1.5z"/></svg>"##,
    ),
    (
        "fc-pr-merged-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M4.25 1.5a2.25 2.25 0 0 0-.75 4.37v4.26a2.25 2.25 0 1 0 1.5 0V7.4c.78.95 1.96 1.6 3.3 1.6h1.33a2.25 2.25 0 1 0 0-1.5H8.3c-1.52 0-2.8-1.08-3.22-2.5A2.25 2.25 0 0 0 4.25 1.5zm0 1.5a.75.75 0 1 1 0 1.5.75.75 0 0 1 0-1.5zm0 8.5a.75.75 0 1 1 0 1.5.75.75 0 0 1 0-1.5zm7.5-4a.75.75 0 1 1 0 1.5.75.75 0 0 1 0-1.5z"/></svg>"##,
    ),
    (
        "fc-issue-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zm0 1.5a5 5 0 1 1 0 10 5 5 0 0 1 0-10z"/><circle cx="8" cy="8" r="1.75" fill="#241f31"/></svg>"##,
    ),
    (
        "fc-ci-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zm0 1.5a5 5 0 1 1 0 10 5 5 0 0 1 0-10zm-1.5 2.5v5l4.25-2.5L6.5 5.5z"/></svg>"##,
    ),
    (
        "fc-ci-pass-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zm3.3 4.45-4.1 4.1-2.5-2.5 1.06-1.06 1.44 1.44 3.04-3.04 1.06 1.06z"/></svg>"##,
    ),
    (
        "fc-ci-fail-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zm2.95 4.6-1.9 1.9 1.9 1.9-1.05 1.05L8 9.05l-1.9 1.9L5.05 9.9 6.95 8l-1.9-1.9L6.1 5.05 8 6.95l1.9-1.9 1.05 1.05z"/></svg>"##,
    ),
    (
        "fc-ci-pending-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zm0 1.5a5 5 0 1 1 0 10 5 5 0 0 1 0-10zm-.75 1.75v3.75l2.75 1.75.8-1.25-2.05-1.3V4.75h-1.5z"/></svg>"##,
    ),
    (
        "fc-discussion-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M2.5 2A1.5 1.5 0 0 0 1 3.5v7A1.5 1.5 0 0 0 2.5 12H4v2.5L7.25 12h6.25A1.5 1.5 0 0 0 15 10.5v-7A1.5 1.5 0 0 0 13.5 2h-11zm0 1.5h11v7H6.7L5.5 11.4v-.9h-3v-7z"/></svg>"##,
    ),
    (
        "fc-release-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M2.5 2A1.5 1.5 0 0 0 1 3.5v4.38c0 .4.16.78.44 1.06l5.62 5.62a1.5 1.5 0 0 0 2.12 0l4.38-4.38a1.5 1.5 0 0 0 0-2.12L7.94 2.44A1.5 1.5 0 0 0 6.88 2H2.5zm2.25 2.5a1.25 1.25 0 1 1 0 2.5 1.25 1.25 0 0 1 0-2.5z"/></svg>"##,
    ),
    (
        "fc-commit-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 4.75a3.25 3.25 0 0 0-3.16 2.5H1v1.5h3.84a3.25 3.25 0 0 0 6.32 0H15v-1.5h-3.84A3.25 3.25 0 0 0 8 4.75zm0 1.5a1.75 1.75 0 1 1 0 3.5 1.75 1.75 0 0 1 0-3.5z"/></svg>"##,
    ),
    (
        "fc-security-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.25 2 3.75v4.1c0 3.55 2.55 6.3 6 7.15 3.45-.85 6-3.6 6-7.15v-4.1L8 1.25zm-.75 3.5h1.5v3.75h-1.5V4.75zm0 4.75h1.5v1.5h-1.5V9.5z"/></svg>"##,
    ),
    (
        "fc-bell-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.5a4.5 4.5 0 0 0-4.5 4.5v2.8L2 11v1h12v-1l-1.5-2.2V6A4.5 4.5 0 0 0 8 1.5zm-1.75 11.5a1.75 1.75 0 0 0 3.5 0h-3.5z"/></svg>"##,
    ),
    // ---- UI chrome & action icons ----
    (
        "fc-repo-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M3.5 1.5A1.5 1.5 0 0 0 2 3v10a1.5 1.5 0 0 0 1.5 1.5H13v-1.5H3.75a.75.75 0 0 1 0-1.5H13.5V1.5H3.5zm1.5 2h7v6.5H5V3.5z"/></svg>"##,
    ),
    (
        "fc-refresh-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 2a6 6 0 1 0 5.65 8h-1.66a4.5 4.5 0 1 1-.64-4.75L9.5 7H14V2.5l-1.58 1.58A5.97 5.97 0 0 0 8 2z"/></svg>"##,
    ),
    (
        "fc-search-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M6.75 1.5a5.25 5.25 0 1 0 3.16 9.45l3.32 3.32 1.06-1.06-3.32-3.32A5.25 5.25 0 0 0 6.75 1.5zm0 1.5a3.75 3.75 0 1 1 0 7.5 3.75 3.75 0 0 1 0-7.5z"/></svg>"##,
    ),
    (
        "fc-menu-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M2 3.5h12v1.5H2V3.5zm0 3.75h12v1.5H2v-1.5zM2 11h12v1.5H2V11z"/></svg>"##,
    ),
    (
        "fc-more-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><circle cx="3.25" cy="8" r="1.35" fill="#241f31"/><circle cx="8" cy="8" r="1.35" fill="#241f31"/><circle cx="12.75" cy="8" r="1.35" fill="#241f31"/></svg>"##,
    ),
    (
        "fc-sidebar-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M2.5 2A1.5 1.5 0 0 0 1 3.5v9A1.5 1.5 0 0 0 2.5 14h11a1.5 1.5 0 0 0 1.5-1.5v-9A1.5 1.5 0 0 0 13.5 2h-11zm0 1.5H5.5v9H2.5v-9zm4.5 0h6.5v9H7v-9z"/></svg>"##,
    ),
    (
        "fc-add-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M7.25 2.5v4.75H2.5v1.5h4.75v4.75h1.5V8.75h4.75v-1.5H8.75V2.5h-1.5z"/></svg>"##,
    ),
    (
        "fc-close-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M4.22 3.16 3.16 4.22 6.94 8l-3.78 3.78 1.06 1.06L8 9.06l3.78 3.78 1.06-1.06L9.06 8l3.78-3.78-1.06-1.06L8 6.94 4.22 3.16z"/></svg>"##,
    ),
    (
        "fc-check-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M13.3 4.2 6.5 11 2.7 7.2 1.64 8.26l4.86 4.86 7.86-7.86L13.3 4.2z"/></svg>"##,
    ),
    (
        "fc-done-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M2 2.5A1.5 1.5 0 0 0 .5 4v1.5h15V4A1.5 1.5 0 0 0 14 2.5H2zM2 7v5.5A1.5 1.5 0 0 0 3.5 14h9a1.5 1.5 0 0 0 1.5-1.5V7H2zm4 2h4v1.5H6V9z"/></svg>"##,
    ),
    (
        "fc-trash-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M6 1.5a1 1 0 0 0-1 1V3H2v1.5h12V3h-3v-.5a1 1 0 0 0-1-1H6zm-2.5 4V13A1.5 1.5 0 0 0 5 14.5h6a1.5 1.5 0 0 0 1.5-1.5V5.5h-9zm2.5 2h1.5v5H6v-5zm2.5 0H10v5H8.5v-5z"/></svg>"##,
    ),
    (
        "fc-resolve-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zm0 1.5a5 5 0 1 1 0 10 5 5 0 0 1 0-10zm2.8 2.95L7 9.75 5.2 7.95 4.14 9 7 11.86l4.86-4.86-1.06-1.05z"/></svg>"##,
    ),
    (
        "fc-external-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M9 2v1.5h2.44L6.72 8.22l1.06 1.06 4.72-4.72V7H14V2H9zM3.5 4A1.5 1.5 0 0 0 2 5.5v7A1.5 1.5 0 0 0 3.5 14h7a1.5 1.5 0 0 0 1.5-1.5V9h-1.5v3.5h-7v-7H7V4H3.5z"/></svg>"##,
    ),
    (
        "fc-copy-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M5.5 1.5A1.5 1.5 0 0 0 4 3v8a1.5 1.5 0 0 0 1.5 1.5h7A1.5 1.5 0 0 0 14 11V3a1.5 1.5 0 0 0-1.5-1.5h-7zm0 1.5h7v8h-7V3zM2 5v8a1.5 1.5 0 0 0 1.5 1.5H11V13H3.5V5H2z"/></svg>"##,
    ),
    (
        "fc-mute-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M2.22 1.16 1.16 2.22l2.53 2.53A4.5 4.5 0 0 0 3.5 6v2.8L2 11v1h8.88l2.9 2.9 1.06-1.06L2.22 1.16zM8 1.5a4.48 4.48 0 0 0-3.13 1.28l7.63 7.63V6A4.5 4.5 0 0 0 8 1.5zM6.25 13a1.75 1.75 0 0 0 3.5 0h-3.5z"/></svg>"##,
    ),
    (
        "fc-filter-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M2 2.5h12v1.5L9.5 8.8v4.7l-3-1.5V8.8L2 4V2.5z"/></svg>"##,
    ),
    (
        "fc-settings-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M6.8 1.5 6.4 3.2c-.4.15-.78.36-1.12.63l-1.65-.56-1.2 2.08 1.27 1.17c-.06.32-.1.65-.1.98s.04.66.1.98l-1.27 1.17 1.2 2.08 1.65-.56c.34.27.72.48 1.12.63l.4 1.7h2.4l.4-1.7c.4-.15.78-.36 1.12-.63l1.65.56 1.2-2.08-1.27-1.17c.06-.32.1-.65.1-.98s-.04-.66-.1-.98l1.27-1.17-1.2-2.08-1.65.56a4.7 4.7 0 0 0-1.12-.63l-.4-1.7H6.8zM8 5.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5z"/></svg>"##,
    ),
    (
        "fc-key-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M5.5 2.5a4 4 0 1 0 3.63 5.69L11 10.06V12h2v2h2v-2.62L9.47 5.85A4 4 0 0 0 5.5 2.5zm-.75 2.5a1.25 1.25 0 1 1 0 2.5 1.25 1.25 0 0 1 0-2.5z"/></svg>"##,
    ),
    (
        "fc-user-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><circle cx="8" cy="5" r="3" fill="#241f31"/><path fill="#241f31" d="M2.5 13.5c0-2.5 2.46-4 5.5-4s5.5 1.5 5.5 4v.5h-11v-.5z"/></svg>"##,
    ),
    (
        "fc-bot-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M7.25 1.5v2H4A2 2 0 0 0 2 5.5v6a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2v-6a2 2 0 0 0-2-2H8.75v-2h-1.5zM5.75 7.25a1.25 1.25 0 1 1 0 2.5 1.25 1.25 0 0 1 0-2.5zm4.5 0a1.25 1.25 0 1 1 0 2.5 1.25 1.25 0 0 1 0-2.5z"/></svg>"##,
    ),
    (
        "fc-stack-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.5 1.5 5 8 8.5 14.5 5 8 1.5zm-5.25 6L1.5 8.2 8 11.7l6.5-3.5-1.25-.7L8 10.3 2.75 7.5zm0 3L1.5 11.2 8 14.7l6.5-3.5-1.25-.7L8 13.3l-5.25-2.8z"/></svg>"##,
    ),
    (
        "fc-milestone-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M7.25 1.5V3H2.5v4.5h4.75V14.5h1.5V7.5h3.5L14.5 5.25 12.25 3h-3.5V1.5h-1.5z"/></svg>"##,
    ),
    (
        "fc-label-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M2 3.5A1.5 1.5 0 0 1 3.5 2h5.38c.4 0 .78.16 1.06.44l4.12 4.12a1.5 1.5 0 0 1 0 2.12l-4.12 4.12a1.5 1.5 0 0 1-1.06.44H3.5A1.5 1.5 0 0 1 2 11.75V3.5zm2.75 2.75a1.25 1.25 0 1 0 0 2.5 1.25 1.25 0 0 0 0-2.5z"/></svg>"##,
    ),
    (
        "fc-error-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zm-.75 3h1.5v4.5h-1.5V4.5zm0 5.75h1.5v1.5h-1.5v-1.5z"/></svg>"##,
    ),
    (
        "fc-globe-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zm0 1.4c1.1 0 2.1 1.75 2.35 4.35H5.65C5.9 4.65 6.9 2.9 8 2.9zm-3.85 4.35a5.1 5.1 0 0 1 2.35-3.8c-.65 1.1-1.05 2.4-1.15 3.8h-1.2zm1.2 1.5c.1 1.4.5 2.7 1.15 3.8a5.1 5.1 0 0 1-2.35-3.8h1.2zm2.65 4.35c-1.1 0-2.1-1.75-2.35-4.35h4.7c-.25 2.6-1.25 4.35-2.35 4.35zm1.5-.55c.65-1.1 1.05-2.4 1.15-3.8h1.2a5.1 5.1 0 0 1-2.35 3.8zm1.15-5.3c-.1-1.4-.5-2.7-1.15-3.8a5.1 5.1 0 0 1 2.35 3.8h-1.2z"/></svg>"##,
    ),
    (
        "fc-terminal-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M2.5 2A1.5 1.5 0 0 0 1 3.5v9A1.5 1.5 0 0 0 2.5 14h11a1.5 1.5 0 0 0 1.5-1.5v-9A1.5 1.5 0 0 0 13.5 2h-11zm0 1.5h11v9h-11v-9zm1.7 1.7L3.14 6.26 5.13 8.25 3.14 10.24 4.2 11.3l3.05-3.05L4.2 5.2zm3.55 4.55v1.5H12v-1.5H7.75z"/></svg>"##,
    ),
    (
        "fc-arrow-right-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M6.2 3.2 5.14 4.26 8.88 8l-3.74 3.74L6.2 12.8 11 8 6.2 3.2z"/></svg>"##,
    ),
    (
        "fc-chevron-down-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M3.2 5.7 4.26 4.64 8 8.38l3.74-3.74L12.8 5.7 8 10.5 3.2 5.7z"/></svg>"##,
    ),
    (
        "fc-chevron-right-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M5.7 3.2 4.64 4.26 8.38 8l-3.74 3.74L5.7 12.8 10.5 8 5.7 3.2z"/></svg>"##,
    ),
    (
        "fc-sliders-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M2 3.5h6v1.5H2V3.5zm9 0h3v1.5h-3V3.5zM8.5 2.25h2v4h-2v-4zM2 7.25h2v1.5H2v-1.5zm5 0h7v1.5H7v-1.5zM4.5 6h2v4h-2V6zM2 11h8v1.5H2V11zm11 0h1v1.5h-1V11zm-2.5-1.25h2v4h-2v-4z"/></svg>"##,
    ),
    (
        "fc-star-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.5 9.95 5.45 14.3 6.08 11.15 9.15 11.9 13.5 8 11.45 4.1 13.5 4.85 9.15 1.7 6.08 6.05 5.45 8 1.5z"/></svg>"##,
    ),
    (
        "fc-forge-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M5.2 4.2 1.4 8l3.8 3.8 1.06-1.06L3.52 8l2.74-2.74L5.2 4.2zm5.6 0L9.74 5.26 12.48 8l-2.74 2.74 1.06 1.06L14.6 8l-3.8-3.8zM8.7 3l-2.4 10h1.45l2.4-10H8.7z"/></svg>"##,
    ),
    // ---- Bespoke 16×16 GNOME symbolic provider icons (all 15 built-in sources) ----
    (
        "fc-provider-github-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.5a6.5 6.5 0 0 0-2.05 12.67c.33.06.45-.14.45-.31v-1.2c-1.82.4-2.2-.78-2.2-.78-.3-.76-.73-.96-.73-.96-.6-.4.04-.4.04-.4.66.05 1 .68 1 .68.59 1 1.54.71 1.92.54.06-.42.23-.71.41-.88-1.45-.16-2.98-.73-2.98-3.24 0-.71.26-1.3.68-1.75-.07-.17-.3-.83.06-1.73 0 0 .56-.18 1.82.67a6.3 6.3 0 0 1 3.32 0c1.26-.85 1.82-.67 1.82-.67.36.9.13 1.56.06 1.73.42.45.68 1.04.68 1.75 0 2.52-1.53 3.07-2.99 3.24.24.2.44.6.44 1.22v1.8c0 .17.12.38.45.31A6.5 6.5 0 0 0 8 1.5z"/></svg>"##,
    ),
    (
        "fc-provider-gitlab-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M14.7 8.5 13 3.2a.5.5 0 0 0-.95 0L10.7 7H5.3L3.95 3.2a.5.5 0 0 0-.95 0L1.3 8.5a1 1 0 0 0 .36 1.12L8 14.2l6.34-4.58a1 1 0 0 0 .36-1.12z"/></svg>"##,
    ),
    (
        "fc-provider-gitea-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M2 4v5.5A3.5 3.5 0 0 0 5.5 13h3A3.5 3.5 0 0 0 12 9.5V9h1a2.5 2.5 0 0 0 0-5H2zm2 2h6v3.5A1.5 1.5 0 0 1 8.5 11h-3A1.5 1.5 0 0 1 4 9.5V6zm8 0h1a.75.75 0 0 1 0 1.5h-1V6zM6.25 7v2.75h1.2V8.7l.95.95.85-.85-1.4-1.4V7h-1.6z"/></svg>"##,
    ),
    (
        "fc-provider-bitbucket-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M2 2.5a.75.75 0 0 0-.74.88l1.62 9.8A1 1 0 0 0 3.86 14h8.28a1 1 0 0 0 .98-.82l1.62-9.8A.75.75 0 0 0 14 2.5H2zm3.4 3.5h5.2l-.7 4.25H6.1L5.4 6z"/></svg>"##,
    ),
    (
        "fc-provider-bitbucket-dc-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M2.5 1.5a.7.7 0 0 0-.69.82l1.2 6.86a.9.9 0 0 0 .88.72h8.22a.9.9 0 0 0 .88-.72l1.2-6.86a.7.7 0 0 0-.69-.82h-11zm3.2 2.5h4.6l-.48 3H6.18l-.48-3zM2 11.5h12a1 1 0 0 1 1 1V13a1 1 0 0 1-1 1H2a1 1 0 0 1-1-1v-.5a1 1 0 0 1 1-1zm2 1v1h1.5v-1H4z"/></svg>"##,
    ),
    (
        "fc-provider-gitee-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zm-.4 3.25h4.15v1.6H7.6a1.1 1.1 0 0 0-1.1 1.1v2.2h3.65v-1.2H7.6v-1.5h4.15v3.3a1 1 0 0 1-1 1H5.8a1 1 0 0 1-1-1V7.45a2.7 2.7 0 0 1 2.8-2.7z"/></svg>"##,
    ),
    (
        "fc-provider-gitcode-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 1.25 2 4.75v6.5l6 3.5 6-3.5v-6.5L8 1.25zm0 2.1 4.2 2.45v4.4L8 12.65 3.8 10.2V5.8L8 3.35z"/><circle cx="8" cy="8" r="2" fill="#241f31"/></svg>"##,
    ),
    (
        "fc-provider-huggingface-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8 2a5.5 5.5 0 1 0 0 11A5.5 5.5 0 0 0 8 2zm0 1.75a3.75 3.75 0 1 1 0 7.5 3.75 3.75 0 0 1 0-7.5zM6.25 6.2a.85.85 0 1 0 0 1.7.85.85 0 0 0 0-1.7zm3.5 0a.85.85 0 1 0 0 1.7.85.85 0 0 0 0-1.7zM5.8 8.8c.45.95 1.3 1.45 2.2 1.45s1.75-.5 2.2-1.45H5.8zM1.25 10.2c0-1.1.75-1.95 1.75-1.95.65 0 1.15.4 1.35.95l-1.2 1.8c-.35.5-.05 1.25.6 1.25h.9v1.5h-1c-1.45 0-2.4-1.1-2.4-2.45v-1.1zm13.5 0v1.1c0 1.35-.95 2.45-2.4 2.45h-1v-1.5h.9c.65 0 .95-.75.6-1.25l-1.2-1.8c.2-.55.7-.95 1.35-.95 1 0 1.75.85 1.75 1.95z"/></svg>"##,
    ),
    (
        "fc-provider-gerrit-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M2 2.5h12v1.75H2V2.5zm0 3.75h8.5V8H2V6.25zm0 3.75h5.5v1.75H2V10zm12.3-1.45-4.1 4.1-1.95-1.95-1.2 1.2 3.15 3.15 5.3-5.3-1.2-1.2z"/></svg>"##,
    ),
    (
        "fc-provider-linear-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8.5 1.52A6.5 6.5 0 0 1 14.48 7.5a6.5 6.5 0 0 1-5.12 6.86L1.64 6.64A6.5 6.5 0 0 1 8.5 1.52zM1.5 8.85l5.65 5.65a6.55 6.55 0 0 1-1.95-.55L2.05 10.8a6.55 6.55 0 0 1-.55-1.95zm.65 3.1 2.9 2.9a6.6 6.6 0 0 1-2.9-2.9z"/></svg>"##,
    ),
    (
        "fc-provider-discourse-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8.1 1.5A6.4 6.4 0 0 0 1.7 7.9v6.6l6.4-.01A6.4 6.4 0 1 0 8.1 1.5zm0 2.5a3.9 3.9 0 1 1-1.95 7.28l-2 .47.52-1.9A3.9 3.9 0 0 1 8.1 4zm0 2a1.9 1.9 0 1 0 0 3.8 1.9 1.9 0 0 0 0-3.8z"/></svg>"##,
    ),
    (
        "fc-provider-sentry-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M8.87 2.25a1 1 0 0 0-1.74 0L5.1 5.75l1.35.78 1.55-2.7 4.78 8.27h-1.85a6.1 6.1 0 0 0-3.05-5.28l-.78 1.35A4.55 4.55 0 0 1 9.4 12.1H7.9a3 3 0 0 0-1.5-2.6l-.78 1.35A1.45 1.45 0 0 1 6.35 12.1H3.22l1.2-2.08-1.35-.78-1.8 3.11a1 1 0 0 0 .86 1.5h11.74a1 1 0 0 0 .86-1.5L8.87 2.25z"/></svg>"##,
    ),
    (
        "fc-provider-gotify-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><circle cx="8" cy="7" r="2" fill="#241f31"/><path fill="#241f31" d="M7.1 9.5h1.8l1.1 5H6l1.1-5zM4.1 3.1a5.5 5.5 0 0 0 0 7.8l1.15-1.15a3.9 3.9 0 0 1 0-5.5L4.1 3.1zm7.8 0-1.15 1.15a3.9 3.9 0 0 1 0 5.5L11.9 10.9a5.5 5.5 0 0 0 0-7.8z"/></svg>"##,
    ),
    (
        "fc-provider-ntfy-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#241f31" d="M2.5 2A1.5 1.5 0 0 0 1 3.5v7.5A1.5 1.5 0 0 0 2.5 12.5H4V15l3.2-2.5h6.3A1.5 1.5 0 0 0 15 11V3.5A1.5 1.5 0 0 0 13.5 2h-11zm0 1.75h11V10.75H6.6L5.5 11.6v-.85H2.5v-7zm2 1.2-1.1 1.1L5.1 7.75 3.4 9.45l1.1 1.1 2.8-2.8-2.8-2.8zm3.5 4v1.5h4.25v-1.5H8z"/></svg>"##,
    ),
    (
        "fc-provider-feed-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><circle cx="3.5" cy="12.5" r="1.75" fill="#241f31"/><path fill="#241f31" d="M2 7v2a5 5 0 0 1 5 5h2a7 7 0 0 0-7-7zm0-5v2a10 10 0 0 1 10 10h2A12 12 0 0 0 2 2z"/></svg>"##,
    ),
];

/// RAII guard owning the ephemeral `0700` runtime icon theme directory so temporary files are
/// always cleaned up on exit.
pub(crate) struct IconThemeGuard {
    _temp_dir: Option<tempfile::TempDir>,
}

/// Create a private (`0700` on Unix) runtime icon theme directory, preferring `XDG_RUNTIME_DIR`
/// when available and falling back to a secure `tempfile::TempDir`.
fn create_secure_icon_dir(xdg_runtime_dir: Option<&Path>) -> io::Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("forgecue-gnome-icons-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }

    if let Some(base) = xdg_runtime_dir.filter(|p| !p.as_os_str().is_empty() && p.is_dir())
        && let Ok(dir) = builder.tempdir_in(base)
    {
        return Ok(dir);
    }
    builder.tempdir()
}

fn materialize_icon_theme(root: &Path) -> io::Result<()> {
    let actions_dir = root.join("hicolor/scalable/actions");
    let apps_dir = root.join("hicolor/scalable/apps");
    fs::create_dir_all(&actions_dir)?;
    fs::create_dir_all(&apps_dir)?;

    for &(name, svg) in SYMBOLIC_ICONS {
        let path = actions_dir.join(format!("{name}.svg"));
        if let Err(err) = fs::write(&path, svg) {
            warn!(icon = name, error = %err, "failed to write bundled symbolic icon");
        }
    }

    let app_icon_path = apps_dir.join("io.forgecue.Gnome.svg");
    if let Err(err) = fs::write(&app_icon_path, APP_LOGO_SVG) {
        warn!(error = %err, "failed to write bundled app icon");
    }

    Ok(())
}

/// Materialize all bundled symbolic SVGs and the app logo into a runtime `hicolor` theme tree
/// and register it with GTK 4's `IconTheme` for the active display.
pub(crate) fn install_icon_theme() -> IconThemeGuard {
    let xdg = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let temp_dir = match create_secure_icon_dir(xdg.as_deref()) {
        Ok(dir) => dir,
        Err(err) => {
            warn!(error = %err, "failed to create secure runtime icon theme directory");
            return IconThemeGuard { _temp_dir: None };
        }
    };

    if let Err(err) = materialize_icon_theme(temp_dir.path()) {
        warn!(error = %err, "failed to populate runtime icon theme directory");
        return IconThemeGuard { _temp_dir: None };
    }

    if let Some(display) = gdk::Display::default() {
        let theme = gtk4::IconTheme::for_display(&display);
        theme.add_search_path(temp_dir.path());
    }

    IconThemeGuard {
        _temp_dir: Some(temp_dir),
    }
}

/// Symbolic icon name for a Smart View (`InboxCategory`).
pub(crate) fn smart_view_icon(cat: InboxCategory) -> &'static str {
    match cat {
        InboxCategory::Unread => "fc-unread-symbolic",
        InboxCategory::Reviews => "fc-review-symbolic",
        InboxCategory::Mentions => "fc-mention-symbolic",
        InboxCategory::Alerts => "fc-alert-symbolic",
        InboxCategory::Tasks => "fc-task-symbolic",
        InboxCategory::Feeds => "fc-feed-symbolic",
        // `InboxCategory::All` and any future category use the inbox icon.
        _ => "fc-inbox-symbolic",
    }
}

/// Symbolic icon name for a `SourceCategory`.
pub(crate) fn source_category_icon(cat: SourceCategory) -> &'static str {
    match cat {
        SourceCategory::GitForge => "fc-forge-symbolic",
        SourceCategory::CodeReview => "fc-review-symbolic",
        SourceCategory::IssueTracker => "fc-task-symbolic",
        SourceCategory::Community => "fc-discussion-symbolic",
        SourceCategory::Observability => "fc-alert-symbolic",
        SourceCategory::PushRelay => "fc-bell-symbolic",
        SourceCategory::Feed => "fc-feed-symbolic",
        _ => "fc-globe-symbolic",
    }
}

/// Bespoke per-provider 16×16 GNOME symbolic icon name for every `ForgeKind`.
pub(crate) fn forge_icon(forge: &ForgeKind) -> &'static str {
    match forge {
        ForgeKind::GitHub => "fc-provider-github-symbolic",
        ForgeKind::GitLab => "fc-provider-gitlab-symbolic",
        ForgeKind::Gitea => "fc-provider-gitea-symbolic",
        ForgeKind::Bitbucket => "fc-provider-bitbucket-symbolic",
        ForgeKind::BitbucketDataCenter => "fc-provider-bitbucket-dc-symbolic",
        ForgeKind::Gitee => "fc-provider-gitee-symbolic",
        ForgeKind::GitCode => "fc-provider-gitcode-symbolic",
        ForgeKind::HuggingFace => "fc-provider-huggingface-symbolic",
        ForgeKind::Gerrit => "fc-provider-gerrit-symbolic",
        ForgeKind::Linear => "fc-provider-linear-symbolic",
        ForgeKind::Discourse => "fc-provider-discourse-symbolic",
        ForgeKind::Sentry => "fc-provider-sentry-symbolic",
        ForgeKind::Gotify => "fc-provider-gotify-symbolic",
        ForgeKind::Ntfy => "fc-provider-ntfy-symbolic",
        ForgeKind::Feed => "fc-provider-feed-symbolic",
        _ => source_category_icon(forge.category()),
    }
}

/// Symbolic icon name for a notification's subject type and optional state.
pub(crate) fn subject_icon(subject_type: SubjectType, state: Option<SubjectState>) -> &'static str {
    match subject_type {
        SubjectType::PullRequest => match state {
            Some(SubjectState::Merged) => "fc-pr-merged-symbolic",
            _ => "fc-pr-symbolic",
        },
        SubjectType::Issue | SubjectType::GitLabTodo => "fc-issue-symbolic",
        SubjectType::CheckSuite | SubjectType::WorkflowRun => match state {
            Some(SubjectState::Success) => "fc-ci-pass-symbolic",
            Some(
                SubjectState::Failure
                | SubjectState::TimedOut
                | SubjectState::Cancelled
                | SubjectState::ActionRequired,
            ) => "fc-ci-fail-symbolic",
            Some(SubjectState::InProgress | SubjectState::Pending | SubjectState::Queued) => {
                "fc-ci-pending-symbolic"
            }
            _ => "fc-ci-symbolic",
        },
        SubjectType::Discussion | SubjectType::Topic => "fc-discussion-symbolic",
        SubjectType::Release => "fc-release-symbolic",
        SubjectType::Commit => "fc-commit-symbolic",
        SubjectType::Alert => "fc-alert-symbolic",
        SubjectType::RepositoryAdvisory
        | SubjectType::RepositoryDependabotAlertsThread
        | SubjectType::RepositoryVulnerabilityAlert => "fc-security-symbolic",
        SubjectType::FeedEntry => "fc-feed-symbolic",
        SubjectType::Message => "fc-bell-symbolic",
        SubjectType::Task | SubjectType::ProjectUpdate => "fc-task-symbolic",
        SubjectType::ChangeList => "fc-review-symbolic",
        _ => "fc-inbox-symbolic",
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use std::collections::HashSet;

    use super::*;

    #[test]
    fn all_bundled_symbolic_icons_are_valid_svgs() {
        assert!(SYMBOLIC_ICONS.len() >= 53);
        let names: HashSet<&str> = SYMBOLIC_ICONS.iter().map(|(name, _)| *name).collect();
        assert!(
            names.contains("fc-close-symbolic"),
            "fc-close-symbolic must be bundled"
        );
        for &(name, svg) in SYMBOLIC_ICONS {
            assert!(
                name.ends_with("-symbolic"),
                "{name} must end with -symbolic"
            );
            assert!(svg.starts_with("<svg"), "{name} must be an SVG document");
            assert!(svg.ends_with("</svg>"), "{name} must close </svg>");
        }
        assert!(APP_LOGO_SVG.contains("<svg"));
    }

    #[test]
    fn all_fifteen_builtin_providers_have_distinct_bundled_icons() {
        let bundled: HashSet<&str> = SYMBOLIC_ICONS.iter().map(|(name, _)| *name).collect();
        let mut seen = HashSet::new();
        for forge in ForgeKind::ALL {
            let icon = forge_icon(forge);
            assert!(
                bundled.contains(icon),
                "provider {forge:?} icon {icon} must be bundled in SYMBOLIC_ICONS"
            );
            assert!(
                seen.insert(icon),
                "provider {forge:?} must have a unique icon, duplicate {icon}"
            );
        }
        assert_eq!(seen.len(), 15);
    }

    #[test]
    fn secure_icon_dir_prefers_xdg_runtime_and_cleans_up_on_drop() {
        let fake_xdg = tempfile::tempdir().expect("fake xdg runtime dir");
        let created =
            create_secure_icon_dir(Some(fake_xdg.path())).expect("icon dir inside xdg runtime");
        assert!(created.path().starts_with(fake_xdg.path()));
        materialize_icon_theme(created.path()).expect("materialize svgs");
        assert!(
            created
                .path()
                .join("hicolor/scalable/apps/io.forgecue.Gnome.svg")
                .is_file()
        );
        assert!(
            created
                .path()
                .join("hicolor/scalable/actions/fc-inbox-symbolic.svg")
                .is_file()
        );
        assert!(
            created
                .path()
                .join("hicolor/scalable/actions/fc-close-symbolic.svg")
                .is_file()
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(created.path())
                .expect("metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o700, "runtime icon dir must be private 0700");
        }

        let created_path = created.path().to_path_buf();
        drop(created);
        assert!(
            !created_path.exists(),
            "icon dir must be cleaned up when IconThemeGuard drops"
        );

        // Fallback when XDG_RUNTIME_DIR is unset or invalid must also succeed with 0700.
        let fallback = create_secure_icon_dir(None).expect("fallback tempdir");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(fallback.path())
                .expect("metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o700, "fallback icon dir must be private 0700");
        }
    }
}
