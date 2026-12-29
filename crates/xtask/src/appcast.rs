//! Sparkle 2 macOS `appcast.xml` generator, signer, merger, and post-write verifier.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use chrono::Utc;
use clap::Args;
use tempfile::NamedTempFile;

use crate::checksums::{non_empty_path, normalize_version};
use crate::xml_util::{XmlElement, XmlNode, parse_xml, write_xml};

const SPARKLE_NS: &str = "http://www.andymatuschak.org/xml-namespaces/sparkle";
const DC_NS: &str = "http://purl.org/dc/elements/1.1/";

#[derive(Debug, Args)]
pub(crate) struct AppcastArgs {
    #[arg(long)]
    pub version: String,

    #[arg(long)]
    pub dmg: PathBuf,

    #[arg(long)]
    pub output: PathBuf,

    #[arg(long, default_value = "")]
    pub existing: String,

    #[arg(long, default_value = "")]
    pub sign_update_bin: String,

    #[arg(long, default_value = "")]
    pub ed_signature: String,

    #[arg(
        long,
        default_value = "https://karanocave.github.io/forgecue/macos/appcast.xml"
    )]
    pub feed_url: String,

    #[arg(long, default_value = "15.0")]
    pub min_system_version: String,

    #[arg(long, default_value_t = 10)]
    pub max_items: usize,
}

pub(crate) fn run(args: &AppcastArgs) -> Result<(), String> {
    let version = normalize_version(&args.version)?;
    if args.max_items < 1 {
        return Err("max_items must be >= 1".to_string());
    }
    if !args.dmg.is_file() {
        return Err(format!("DMG not found: {}", args.dmg.display()));
    }
    let file_length = fs::metadata(&args.dmg)
        .map_err(|err| format!("failed to stat {}: {err}", args.dmg.display()))?
        .len();
    if file_length == 0 {
        return Err(format!("DMG file is empty: {}", args.dmg.display()));
    }

    let dmg_name = args
        .dmg
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("invalid DMG filename: {}", args.dmg.display()))?;
    let repo = env::var("GITHUB_REPOSITORY")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "KaranocaVe/forgecue".to_string());
    let download_url = env::var("FORGECUE_DOWNLOAD_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            format!("https://github.com/{repo}/releases/download/v{version}/{dmg_name}")
        });
    let release_url = env::var("FORGECUE_RELEASE_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("https://github.com/{repo}/releases/tag/v{version}"));

    let ed_signature = resolve_signature(args)?;
    validate_ed25519_signature(&ed_signature)?;

    let existing_xml = match non_empty_path(&args.existing) {
        Some(path) if path.is_file() => {
            let meta = fs::metadata(path).map_err(|err| {
                format!("failed to stat existing appcast {}: {err}", path.display())
            })?;
            if meta.len() > 0 {
                Some(fs::read_to_string(path).map_err(|err| {
                    format!("failed to read existing appcast {}: {err}", path.display())
                })?)
            } else {
                None
            }
        }
        _ => None,
    };

    let pub_date = Utc::now().to_rfc2822();
    let rendered = render_appcast(
        &AppcastItemInput {
            version: &version,
            download_url: &download_url,
            release_url: &release_url,
            feed_url: &args.feed_url,
            min_system_version: &args.min_system_version,
            ed_signature: &ed_signature,
            file_length,
            pub_date: &pub_date,
            max_items: args.max_items,
        },
        existing_xml.as_deref(),
    )?;

    let item_count = write_and_verify_atomic(&args.output, &rendered, &ed_signature, file_length)?;

    println!(
        "==> Wrote verified Sparkle appcast ({item_count} item(s)): {}",
        args.output.display()
    );
    Ok(())
}

fn resolve_signature(args: &AppcastArgs) -> Result<String, String> {
    let explicit = args.ed_signature.trim();
    if !explicit.is_empty() {
        return Ok(explicit.to_string());
    }

    let private_key = env::var("SPARKLE_EDDSA_PRIVATE_KEY")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "SPARKLE_EDDSA_PRIVATE_KEY environment variable is required".to_string())?;
    let sign_bin = non_empty_path(&args.sign_update_bin)
        .ok_or_else(|| "--sign-update-bin or --ed-signature is required".to_string())?;

    let mut child = Command::new(sign_bin)
        .args(["-p", "--ed-key-file", "-"])
        .arg(&args.dmg)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("failed to spawn {}: {err}", sign_bin.display()))?;

    if let Some(mut stdin) = child.stdin.take() {
        writeln!(stdin, "{private_key}")
            .map_err(|err| format!("failed to write key to sign_update stdin: {err}"))?;
    }

    let output = child
        .wait_with_output()
        .map_err(|err| format!("failed waiting for sign_update: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("sign_update failed: {stderr}"));
    }

    let sig: String = String::from_utf8_lossy(&output.stdout)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if sig.is_empty() {
        return Err("sign_update produced an empty EdDSA signature".to_string());
    }
    Ok(sig)
}

pub(crate) fn validate_ed25519_signature(ed_signature: &str) -> Result<(), String> {
    let sig_bytes = BASE64_STANDARD
        .decode(ed_signature)
        .map_err(|err| format!("invalid base64 EdDSA signature: {err}"))?;
    if sig_bytes.len() != 64 {
        return Err(format!(
            "expected 64-byte Ed25519 signature, got {} bytes",
            sig_bytes.len()
        ));
    }
    Ok(())
}

pub(crate) struct AppcastItemInput<'a> {
    pub version: &'a str,
    pub download_url: &'a str,
    pub release_url: &'a str,
    pub feed_url: &'a str,
    pub min_system_version: &'a str,
    pub ed_signature: &'a str,
    pub file_length: u64,
    pub pub_date: &'a str,
    pub max_items: usize,
}

pub(crate) fn render_appcast(
    input: &AppcastItemInput<'_>,
    existing_xml: Option<&str>,
) -> Result<String, String> {
    validate_ed25519_signature(input.ed_signature)?;
    if input.max_items < 1 {
        return Err("max_items must be >= 1".to_string());
    }
    if input.file_length == 0 {
        return Err("DMG file length must be > 0".to_string());
    }

    let mut channel = XmlElement::new("channel");
    channel.push_child(XmlElement::new("title").with_text("ForgeCue"));
    channel.push_child(XmlElement::new("link").with_text(input.feed_url));
    channel.push_child(XmlElement::new("description").with_text("ForgeCue macOS release updates."));
    channel.push_child(XmlElement::new("language").with_text("en"));

    let mut new_item = XmlElement::new("item");
    new_item.push_child(XmlElement::new("title").with_text(format!("Version {}", input.version)));
    new_item.push_child(XmlElement::new("pubDate").with_text(input.pub_date));
    new_item.push_child(XmlElement::new("sparkle:version").with_text(input.version));
    new_item.push_child(XmlElement::new("sparkle:shortVersionString").with_text(input.version));
    new_item.push_child(
        XmlElement::new("sparkle:minimumSystemVersion").with_text(input.min_system_version),
    );
    new_item.push_child(XmlElement::new("sparkle:releaseNotesLink").with_text(input.release_url));
    new_item.push_child(
        XmlElement::new("enclosure")
            .with_attr("url", input.download_url)
            .with_attr("sparkle:edSignature", input.ed_signature)
            .with_attr("length", input.file_length.to_string())
            .with_attr("type", "application/octet-stream"),
    );
    channel.push_child(new_item);

    let mut seen_versions = BTreeSet::new();
    seen_versions.insert(input.version.to_string());
    let mut preserved = 0usize;
    let mut uses_dc = false;

    if let Some(existing_str) = existing_xml {
        let existing_root = parse_xml(existing_str)
            .map_err(|err| format!("failed to parse existing appcast XML: {err}"))?;
        if let Some(existing_channel) = existing_root.find_child("channel") {
            for old_item in existing_channel
                .child_elements()
                .filter(|el| el.name == "item")
            {
                if 1 + preserved >= input.max_items {
                    break;
                }
                if let Some(old_ver) = extract_item_version(old_item)
                    && !seen_versions.insert(old_ver)
                {
                    continue;
                }
                if element_uses_prefix(old_item, "dc:") {
                    uses_dc = true;
                }
                channel.push_child(old_item.clone());
                preserved += 1;
            }
        }
    }

    let mut rss = XmlElement::new("rss")
        .with_attr("version", "2.0")
        .with_attr("xmlns:sparkle", SPARKLE_NS);
    if uses_dc {
        rss = rss.with_attr("xmlns:dc", DC_NS);
    }
    rss.push_child(channel);

    write_xml(&rss)
}

fn extract_item_version(item: &XmlElement) -> Option<String> {
    for tag in ["sparkle:version", "sparkle:shortVersionString"] {
        if let Some(el) = item.find_child(tag) {
            let text = el.text_content();
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    if let Some(enc) = item.find_child("enclosure") {
        for attr in ["sparkle:version", "sparkle:shortVersionString"] {
            if let Some(val) = enc.attr(attr).map(str::trim).filter(|s| !s.is_empty()) {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn element_uses_prefix(el: &XmlElement, prefix: &str) -> bool {
    if el.name.starts_with(prefix) || el.attrs.iter().any(|(k, _)| k.starts_with(prefix)) {
        return true;
    }
    el.children.iter().any(|node| match node {
        XmlNode::Element(child) => element_uses_prefix(child, prefix),
        XmlNode::Text(_) => false,
    })
}

fn write_and_verify_atomic(
    output: &Path,
    xml_content: &str,
    expected_sig: &str,
    expected_length: u64,
) -> Result<usize, String> {
    let out_dir = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(out_dir)
        .map_err(|err| format!("failed to create directory {}: {err}", out_dir.display()))?;

    let mut tmp = NamedTempFile::new_in(out_dir)
        .map_err(|err| format!("failed to create temp file in {}: {err}", out_dir.display()))?;
    tmp.write_all(xml_content.as_bytes())
        .map_err(|err| format!("failed to write temp appcast: {err}"))?;
    tmp.flush()
        .map_err(|err| format!("failed to flush temp appcast: {err}"))?;

    let raw = fs::read_to_string(tmp.path())
        .map_err(|err| format!("failed to re-read temp appcast: {err}"))?;
    let item_count = verify_appcast_xml(&raw, expected_sig, expected_length)?;

    tmp.persist(output)
        .map_err(|err| format!("failed to persist {}: {err}", output.display()))?;
    Ok(item_count)
}

pub(crate) fn verify_appcast_xml(
    xml: &str,
    expected_sig: &str,
    expected_length: u64,
) -> Result<usize, String> {
    let root = parse_xml(xml)?;
    let channel = root
        .find_child("channel")
        .ok_or_else(|| "generated appcast missing <channel>".to_string())?;
    let items: Vec<&XmlElement> = channel
        .child_elements()
        .filter(|el| el.name == "item")
        .collect();
    if items.is_empty() {
        return Err("generated appcast contains no <item> elements".to_string());
    }
    let first_enc = items[0]
        .find_child("enclosure")
        .ok_or_else(|| "generated appcast first <item> missing <enclosure>".to_string())?;
    if first_enc.attr("sparkle:edSignature") != Some(expected_sig) {
        return Err("generated appcast missing verified sparkle:edSignature attribute".to_string());
    }
    if first_enc.attr("length") != Some(expected_length.to_string().as_str()) {
        return Err("generated appcast enclosure length mismatch".to_string());
    }
    Ok(items.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_sig(byte: u8) -> String {
        BASE64_STANDARD.encode([byte; 64])
    }

    #[test]
    fn merges_deduplicates_orders_and_caps_existing_items() -> Result<(), String> {
        let sig_old = valid_sig(0x11);
        let sig_new = valid_sig(0x22);
        let existing = format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="{SPARKLE_NS}">
  <channel>
    <title>ForgeCue</title>
    <item>
      <title>Version 0.6.4</title>
      <sparkle:version>0.6.4</sparkle:version>
      <sparkle:shortVersionString>0.6.4</sparkle:shortVersionString>
      <enclosure url="https://example.invalid/old-0.6.4.dmg" sparkle:edSignature="{sig_old}" length="100" type="application/octet-stream"/>
    </item>
    <item>
      <title>Version 0.6.3</title>
      <sparkle:version>0.6.3</sparkle:version>
      <sparkle:shortVersionString>0.6.3</sparkle:shortVersionString>
      <enclosure url="https://example.invalid/0.6.3.dmg" sparkle:edSignature="{sig_old}" length="99" type="application/octet-stream"/>
    </item>
    <item>
      <title>Version 0.6.2</title>
      <sparkle:version>0.6.2</sparkle:version>
      <sparkle:shortVersionString>0.6.2</sparkle:shortVersionString>
      <enclosure url="https://example.invalid/0.6.2.dmg" sparkle:edSignature="{sig_old}" length="98" type="application/octet-stream"/>
    </item>
  </channel>
</rss>"#
        );

        let rendered = render_appcast(
            &AppcastItemInput {
                version: "0.6.4",
                download_url: "https://example.invalid/ForgeCue-0.6.4-macos.dmg",
                release_url: "https://example.invalid/releases/tag/v0.6.4",
                feed_url: "https://karanocave.github.io/forgecue/macos/appcast.xml",
                min_system_version: "15.0",
                ed_signature: &sig_new,
                file_length: 42_000,
                pub_date: "Tue, 29 Dec 2026 14:40:00 +0000",
                max_items: 2,
            },
            Some(&existing),
        )?;

        assert_eq!(verify_appcast_xml(&rendered, &sig_new, 42_000)?, 2);
        let parsed = parse_xml(&rendered)?;
        let channel = parsed
            .find_child("channel")
            .ok_or_else(|| "missing channel".to_string())?;
        let versions: Vec<Option<String>> = channel
            .child_elements()
            .filter(|e| e.name == "item")
            .map(extract_item_version)
            .collect();
        assert_eq!(
            versions,
            vec![Some("0.6.4".to_string()), Some("0.6.3".to_string())]
        );
        // Ensure new 0.6.4 replaced old 0.6.4 and 0.6.2 was truncated by max_items=2
        assert!(rendered.contains("ForgeCue-0.6.4-macos.dmg"));
        assert!(!rendered.contains("old-0.6.4.dmg"));
        assert!(!rendered.contains("0.6.2.dmg"));
        Ok(())
    }

    #[test]
    fn rejects_invalid_signature_length_or_base64() {
        assert!(validate_ed25519_signature("not!base64").is_err());
        let short_sig = BASE64_STANDARD.encode([0u8; 32]);
        assert!(validate_ed25519_signature(&short_sig).is_err());
    }
}
