//! Shared SHA-256 checksum parsing, version/date validation, and CLI flag helpers.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use regex::Regex;
use sha2::{Digest, Sha256};

/// Normalize a version string by stripping an optional leading `v`/`V` and validating SemVer shape.
pub(crate) fn normalize_version(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let ver = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let version_re = Regex::new(r"^[0-9]+(\.[0-9]+){1,3}(-[0-9A-Za-z.-]+)?$")
        .map_err(|err| format!("regex error: {err}"))?;
    if !version_re.is_match(ver) {
        return Err(format!(
            "Invalid version string: {raw:?} (expected e.g. 0.6.4)"
        ));
    }
    Ok(ver.to_string())
}

/// Validate an optional `YYYY-MM-DD` release date string.
pub(crate) fn normalize_date(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let date_re =
        Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$").map_err(|err| format!("regex error: {err}"))?;
    if !date_re.is_match(trimmed) {
        return Err("release_date must be formatted as YYYY-MM-DD".to_string());
    }
    Ok(Some(trimmed.to_string()))
}

/// Parse a `0`/`1`/`true`/`false` boolean CLI flag (supports `just` positional `"0"`/`"1"` args).
pub(crate) fn parse_bool_flag(raw: &str) -> Result<bool, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "0" | "false" | "no" => Ok(false),
        "1" | "true" | "yes" => Ok(true),
        other => Err(format!(
            "invalid boolean flag {other:?} (expected 0, 1, true, or false)"
        )),
    }
}

/// Parse a `SHA256SUMS.txt` file into a map of basename -> lowercase 64-char hex digest.
pub(crate) fn parse_checksums_file(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let content = fs::read_to_string(path)
        .map_err(|err| format!("failed to read checksums file {}: {err}", path.display()))?;
    parse_checksums_str(&content, &path.display().to_string())
}

/// Parse `SHA256SUMS.txt` contents into a map of basename -> lowercase 64-char hex digest.
pub(crate) fn parse_checksums_str(
    content: &str,
    source_label: &str,
) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(2, char::is_whitespace);
        let digest = parts.next().map(str::trim).ok_or_else(|| {
            format!("{source_label}:{line_no}: malformed checksum line: {raw_line:?}")
        })?;
        let rest = parts
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                format!("{source_label}:{line_no}: malformed checksum line: {raw_line:?}")
            })?;

        if !is_valid_sha256(digest) {
            return Err(format!(
                "{source_label}:{line_no}: invalid SHA256 digest: {digest:?}"
            ));
        }

        let clean_name = rest.strip_prefix('*').unwrap_or(rest).replace('\\', "/");
        let basename = clean_name
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("{source_label}:{line_no}: invalid filename: {rest:?}"))?;
        map.insert(basename.to_string(), digest.to_ascii_lowercase());
    }
    Ok(map)
}

/// Return `true` when `digest` is a 64-character hexadecimal SHA-256 digest.
pub(crate) fn is_valid_sha256(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Compute a deterministic lowercase SHA-256 sample digest for dry-run/sample mode.
pub(crate) fn sample_sha256(filename: &str) -> String {
    let input = format!("forgecue-sample:{filename}");
    let digest = Sha256::digest(input.as_bytes());
    hex::encode(digest)
}

/// Look up a required artifact's SHA-256 digest (falling back to deterministic sample digest when enabled).
pub(crate) fn require_checksum(
    checksums: &BTreeMap<String, String>,
    filename: &str,
    use_sample: bool,
    uppercase: bool,
) -> Result<String, String> {
    let lower = if let Some(found) = checksums.get(filename) {
        found.clone()
    } else if use_sample {
        sample_sha256(filename)
    } else {
        return Err(format!(
            "Missing required artifact in checksums file: {filename}"
        ));
    };
    if uppercase {
        Ok(lower.to_ascii_uppercase())
    } else {
        Ok(lower)
    }
}

/// Check if an optional non-empty string path was provided.
pub(crate) fn non_empty_path(raw: &str) -> Option<&Path> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(Path::new(trimmed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_and_binary_checksum_lines() -> Result<(), String> {
        let sha_a = "a".repeat(64);
        let sha_b = "B".repeat(64);
        let text = format!(
            "# comment\n\n{sha_a}  ./dist/ForgeCue-win-x64-Setup.exe\n{sha_b} *subdir\\forgecue.zip\n"
        );
        let parsed = parse_checksums_str(&text, "SHA256SUMS.txt")?;
        assert_eq!(parsed.get("ForgeCue-win-x64-Setup.exe"), Some(&sha_a));
        assert_eq!(parsed.get("forgecue.zip"), Some(&"b".repeat(64)));
        Ok(())
    }

    #[test]
    fn rejects_invalid_checksum_digest() {
        let bad = "deadbeef  file.tar.gz\n";
        assert!(parse_checksums_str(bad, "SHA256SUMS.txt").is_err());
    }

    #[test]
    fn normalizes_versions_and_dates() -> Result<(), String> {
        assert_eq!(normalize_version("v0.6.4")?, "0.6.4");
        assert_eq!(normalize_version("0.6.4-rc.1")?, "0.6.4-rc.1");
        assert!(normalize_version("not-a-version").is_err());
        assert_eq!(normalize_date("")?, None);
        assert_eq!(
            normalize_date("2026-12-29")?,
            Some("2026-12-29".to_string())
        );
        assert!(normalize_date("2026/12/29").is_err());
        Ok(())
    }
}
