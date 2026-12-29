//! Shared validation, serde deserialization, and string-formatting helpers for adapters.

use forgecue_models::CoreError;
use serde::Deserializer;

/// Validate that an access token or API key is non-empty and free of whitespace/control chars.
pub fn validate_non_empty_token(token: &str, label: &str) -> Result<(), CoreError> {
    let trimmed = token.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::validation(format!(
            "{label} token must be non-empty without whitespace or control characters"
        )));
    }
    Ok(())
}

/// Deserialize a JSON identifier that an upstream API may encode as either a string or an integer.
pub fn deserialize_id_to_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    struct IdVisitor;

    impl serde::de::Visitor<'_> for IdVisitor {
        type Value = String;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a string or integer identifier")
        }

        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(v.to_string())
        }

        fn visit_string<E: serde::de::Error>(self, v: String) -> Result<Self::Value, E> {
            Ok(v)
        }

        fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
            Ok(v.to_string())
        }

        fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
            Ok(v.to_string())
        }
    }

    deserializer.deserialize_any(IdVisitor)
}

/// Truncate `input` to at most `max_chars` Unicode scalar values, appending `'…'` when shortened.
pub fn truncate_chars(input: &str, max_chars: usize) -> String {
    let mut chars = input.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() && max_chars > 1 {
        let mut truncated: String = prefix.chars().take(max_chars - 1).collect();
        truncated.push('…');
        truncated
    } else {
        prefix
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct SampleId {
        #[serde(deserialize_with = "deserialize_id_to_string")]
        id: String,
    }

    #[test]
    fn validate_non_empty_token_accepts_clean_and_rejects_blank_or_whitespace() {
        assert!(validate_non_empty_token("tok_123", "Test").is_ok());
        assert!(validate_non_empty_token("  tok_123  ", "Test").is_ok());
        assert!(validate_non_empty_token("", "Test").is_err());
        assert!(validate_non_empty_token("   ", "Test").is_err());
        assert!(validate_non_empty_token("tok 123", "Test").is_err());
        assert!(validate_non_empty_token("tok\n123", "Test").is_err());
    }

    #[test]
    fn deserialize_id_to_string_handles_strings_and_integers() {
        let s: SampleId = serde_json::from_str(r#"{"id":"abc-1"}"#).expect("str id");
        assert_eq!(s.id, "abc-1");
        let u: SampleId = serde_json::from_str(r#"{"id":42}"#).expect("u64 id");
        assert_eq!(u.id, "42");
        let i: SampleId = serde_json::from_str(r#"{"id":-7}"#).expect("i64 id");
        assert_eq!(i.id, "-7");
    }

    #[test]
    fn truncate_chars_respects_unicode_boundaries() {
        assert_eq!(truncate_chars("hello", 10), "hello");
        assert_eq!(truncate_chars("hello", 5), "hello");
        assert_eq!(truncate_chars("hello world", 5), "hell…");
        assert_eq!(truncate_chars("你好世界和平", 4), "你好世…");
        assert_eq!(truncate_chars("abcdef", 1), "a");
    }
}
