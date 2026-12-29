//! Pure-Rust binary GNU gettext `.mo` parser (little-endian & big-endian).

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;

const MO_MAGIC_LE: u32 = 0x9504_12de;
const MO_MAGIC_BE: u32 = 0xde12_0495;
const CONTEXT_SEPARATOR: u8 = 0x04;
const PLURAL_SEPARATOR: u8 = 0x00;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CatalogKey {
    context: Option<Cow<'static, str>>,
    msgid: Cow<'static, str>,
    plural: Option<Cow<'static, str>>,
}

/// Parse error returned when a binary GNU `.mo` file is malformed or truncated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MoParseError {
    Truncated,
    InvalidMagic(u32),
    UnsupportedRevision(u32),
    InvalidUtf8,
}

impl fmt::Display for MoParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => {
                f.write_str("GNU .mo catalog is truncated or has out-of-bounds offsets")
            }
            Self::InvalidMagic(magic) => write!(f, "invalid GNU .mo magic: 0x{magic:08x}"),
            Self::UnsupportedRevision(rev) => {
                write!(f, "unsupported GNU .mo major revision: {rev}")
            }
            Self::InvalidUtf8 => f.write_str("GNU .mo catalog contains invalid UTF-8 bytes"),
        }
    }
}

/// Parsed in-memory GNU gettext `.mo` catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MoCatalog {
    #[cfg_attr(not(test), allow(dead_code))]
    header: String,
    entries: HashMap<CatalogKey, Vec<String>>,
}

struct MoHeader {
    big_endian: bool,
    n_strings: usize,
    orig_table_offset: usize,
    trans_table_offset: usize,
}

impl MoCatalog {
    /// Parse a binary GNU gettext `.mo` buffer (supports both little-endian and big-endian).
    pub(crate) fn parse(data: &[u8]) -> Result<Self, MoParseError> {
        let meta = parse_mo_header(data)?;
        let mut header = String::new();
        let mut entries = HashMap::with_capacity(meta.n_strings);

        for idx in 0..meta.n_strings {
            let (orig_bytes, trans_bytes) = read_entry_slices(data, &meta, idx)?;
            if orig_bytes.is_empty() {
                header = std::str::from_utf8(trans_bytes)
                    .map_err(|_| MoParseError::InvalidUtf8)?
                    .to_string();
                continue;
            }
            let (key, forms) = decode_entry(orig_bytes, trans_bytes)?;
            entries.insert(key, forms);
        }

        Ok(Self { header, entries })
    }

    /// Return the metadata header block stored under the empty `""` `msgid`.
    #[cfg(test)]
    pub(super) fn header(&self) -> &str {
        &self.header
    }

    /// Return the number of translated entries (excluding the metadata header).
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    /// Look up a static key without allocating on the heap.
    pub(super) fn lookup_static(
        &self,
        context: Option<&'static str>,
        msgid: &'static str,
        plural: Option<&'static str>,
        form_index: usize,
    ) -> Option<&str> {
        let key = CatalogKey {
            context: context.map(Cow::Borrowed),
            msgid: Cow::Borrowed(msgid),
            plural: plural.map(Cow::Borrowed),
        };
        let forms = self.entries.get(&key)?;
        forms
            .get(form_index)
            .or_else(|| forms.first())
            .map(String::as_str)
            .filter(|s| !s.is_empty())
    }

    /// Look up all stored plural forms for a dynamically allocated key (used by verification tests).
    #[cfg(test)]
    pub(super) fn lookup_forms_dyn(
        &self,
        context: Option<&str>,
        msgid: &str,
        plural: Option<&str>,
    ) -> Option<&[String]> {
        let key = CatalogKey {
            context: context.map(|s| Cow::Owned(s.to_string())),
            msgid: Cow::Owned(msgid.to_string()),
            plural: plural.map(|s| Cow::Owned(s.to_string())),
        };
        self.entries.get(&key).map(Vec::as_slice)
    }
}

fn parse_mo_header(data: &[u8]) -> Result<MoHeader, MoParseError> {
    if data.len() < 20 {
        return Err(MoParseError::Truncated);
    }

    let raw_magic = read_u32(data, 0, false)?;
    let big_endian = match raw_magic {
        MO_MAGIC_LE => false,
        MO_MAGIC_BE => true,
        other => return Err(MoParseError::InvalidMagic(other)),
    };

    let revision = read_u32(data, 4, big_endian)?;
    let major_rev = revision >> 16;
    if major_rev > 1 {
        return Err(MoParseError::UnsupportedRevision(major_rev));
    }

    let n_strings =
        usize::try_from(read_u32(data, 8, big_endian)?).map_err(|_| MoParseError::Truncated)?;
    let orig_table_offset =
        usize::try_from(read_u32(data, 12, big_endian)?).map_err(|_| MoParseError::Truncated)?;
    let trans_table_offset =
        usize::try_from(read_u32(data, 16, big_endian)?).map_err(|_| MoParseError::Truncated)?;

    let table_bytes = n_strings.checked_mul(8).ok_or(MoParseError::Truncated)?;
    if orig_table_offset
        .checked_add(table_bytes)
        .is_none_or(|end| end > data.len())
        || trans_table_offset
            .checked_add(table_bytes)
            .is_none_or(|end| end > data.len())
    {
        return Err(MoParseError::Truncated);
    }

    Ok(MoHeader {
        big_endian,
        n_strings,
        orig_table_offset,
        trans_table_offset,
    })
}

fn read_entry_slices<'a>(
    data: &'a [u8],
    meta: &MoHeader,
    idx: usize,
) -> Result<(&'a [u8], &'a [u8]), MoParseError> {
    let slot_delta = idx * 8;
    let orig_len = usize::try_from(read_u32(
        data,
        meta.orig_table_offset + slot_delta,
        meta.big_endian,
    )?)
    .map_err(|_| MoParseError::Truncated)?;
    let orig_off = usize::try_from(read_u32(
        data,
        meta.orig_table_offset + slot_delta + 4,
        meta.big_endian,
    )?)
    .map_err(|_| MoParseError::Truncated)?;
    let trans_len = usize::try_from(read_u32(
        data,
        meta.trans_table_offset + slot_delta,
        meta.big_endian,
    )?)
    .map_err(|_| MoParseError::Truncated)?;
    let trans_off = usize::try_from(read_u32(
        data,
        meta.trans_table_offset + slot_delta + 4,
        meta.big_endian,
    )?)
    .map_err(|_| MoParseError::Truncated)?;

    let orig_end = orig_off
        .checked_add(orig_len)
        .ok_or(MoParseError::Truncated)?;
    let trans_end = trans_off
        .checked_add(trans_len)
        .ok_or(MoParseError::Truncated)?;
    let orig_bytes = data
        .get(orig_off..orig_end)
        .ok_or(MoParseError::Truncated)?;
    let trans_bytes = data
        .get(trans_off..trans_end)
        .ok_or(MoParseError::Truncated)?;
    Ok((orig_bytes, trans_bytes))
}

fn decode_entry(
    orig_bytes: &[u8],
    trans_bytes: &[u8],
) -> Result<(CatalogKey, Vec<String>), MoParseError> {
    let (context, rest) = match orig_bytes.iter().position(|&b| b == CONTEXT_SEPARATOR) {
        Some(pos) => {
            let ctx_str =
                std::str::from_utf8(&orig_bytes[..pos]).map_err(|_| MoParseError::InvalidUtf8)?;
            (
                Some(Cow::Owned(ctx_str.to_string())),
                &orig_bytes[pos + 1..],
            )
        }
        None => (None, orig_bytes),
    };

    let (msgid, plural) = if let Some(pos) = rest.iter().position(|&b| b == PLURAL_SEPARATOR) {
        let singular_str =
            std::str::from_utf8(&rest[..pos]).map_err(|_| MoParseError::InvalidUtf8)?;
        let plural_str =
            std::str::from_utf8(&rest[pos + 1..]).map_err(|_| MoParseError::InvalidUtf8)?;
        (
            Cow::Owned(singular_str.to_string()),
            Some(Cow::Owned(plural_str.to_string())),
        )
    } else {
        let singular_str = std::str::from_utf8(rest).map_err(|_| MoParseError::InvalidUtf8)?;
        (Cow::Owned(singular_str.to_string()), None)
    };

    let mut forms = Vec::new();
    for part in trans_bytes.split(|&b| b == PLURAL_SEPARATOR) {
        let text = std::str::from_utf8(part).map_err(|_| MoParseError::InvalidUtf8)?;
        forms.push(text.to_string());
    }

    Ok((
        CatalogKey {
            context,
            msgid,
            plural,
        },
        forms,
    ))
}

fn read_u32(data: &[u8], offset: usize, big_endian: bool) -> Result<u32, MoParseError> {
    let end = offset.checked_add(4).ok_or(MoParseError::Truncated)?;
    let slice = data.get(offset..end).ok_or(MoParseError::Truncated)?;
    let bytes: [u8; 4] = slice.try_into().map_err(|_| MoParseError::Truncated)?;
    Ok(if big_endian {
        u32::from_be_bytes(bytes)
    } else {
        u32::from_le_bytes(bytes)
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    fn build_synthetic_mo(big_endian: bool, pairs: &[(&[u8], &[u8])]) -> Vec<u8> {
        let put_u32 = |buf: &mut Vec<u8>, v: u32| {
            let bytes = if big_endian {
                v.to_be_bytes()
            } else {
                v.to_le_bytes()
            };
            buf.extend_from_slice(&bytes);
        };

        let n = pairs.len() as u32;
        let orig_table_off = 28_u32;
        let trans_table_off = orig_table_off + n * 8;
        let mut string_offset = trans_table_off + n * 8;

        let mut orig_meta = Vec::new();
        let mut trans_meta = Vec::new();
        let mut blob = Vec::new();

        for &(orig, _trans) in pairs {
            orig_meta.push((orig.len() as u32, string_offset));
            blob.extend_from_slice(orig);
            blob.push(0);
            string_offset += orig.len() as u32 + 1;
        }
        for &(_, trans) in pairs {
            trans_meta.push((trans.len() as u32, string_offset));
            blob.extend_from_slice(trans);
            blob.push(0);
            string_offset += trans.len() as u32 + 1;
        }

        let mut buf = Vec::new();
        put_u32(&mut buf, MO_MAGIC_LE);
        put_u32(&mut buf, 0);
        put_u32(&mut buf, n);
        put_u32(&mut buf, orig_table_off);
        put_u32(&mut buf, trans_table_off);
        put_u32(&mut buf, 0);
        put_u32(&mut buf, 0);
        for (len, off) in orig_meta {
            put_u32(&mut buf, len);
            put_u32(&mut buf, off);
        }
        for (len, off) in trans_meta {
            put_u32(&mut buf, len);
            put_u32(&mut buf, off);
        }
        buf.extend_from_slice(&blob);
        buf
    }

    #[test]
    fn mo_parser_supports_le_and_be_and_rejects_corrupt_inputs() {
        let pairs: &[(&[u8], &[u8])] = &[
            (b"", b"Content-Type: text/plain; charset=UTF-8\n"),
            (b"Hello", "Hallo".as_bytes()),
            (b"ctx\x04Open", "Ge\u{00f6}ffnet".as_bytes()),
            (
                b"{n} item\x00{n} items",
                "{n} Element\x00{n} Elemente".as_bytes(),
            ),
        ];

        for big_endian in [false, true] {
            let bytes = build_synthetic_mo(big_endian, pairs);
            let cat = MoCatalog::parse(&bytes).expect("valid synthetic .mo");
            assert!(cat.header().contains("charset=UTF-8"));
            assert_eq!(cat.len(), 3);
            assert_eq!(cat.lookup_static(None, "Hello", None, 0), Some("Hallo"));
            assert_eq!(
                cat.lookup_static(Some("ctx"), "Open", None, 0),
                Some("Ge\u{00f6}ffnet")
            );
            assert_eq!(
                cat.lookup_static(None, "{n} item", Some("{n} items"), 0),
                Some("{n} Element")
            );
            assert_eq!(
                cat.lookup_static(None, "{n} item", Some("{n} items"), 1),
                Some("{n} Elemente")
            );
        }

        assert_eq!(MoCatalog::parse(&[]), Err(MoParseError::Truncated));
        assert_eq!(
            MoCatalog::parse(&[0u8; 20]),
            Err(MoParseError::InvalidMagic(0))
        );
    }
}
