//! Lightweight HTML tag and entity sanitization for plain-text notification titles and excerpts.

/// Strip simple HTML tags and common HTML entities from untrusted content for plain-text titles
/// and excerpts while preserving non-tag angle brackets (e.g., `"latency < 5ms"`).
pub fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'<'
            && let Some(tag_len) = find_html_tag_len(&input[i..])
        {
            let tag_inner = &input[i + 1..i + tag_len - 1];
            if is_block_or_break_tag(tag_inner) {
                out.push(' ');
            }
            i += tag_len;
            continue;
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }

    let decoded = decode_basic_html_entities(&out);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn find_html_tag_len(slice: &str) -> Option<usize> {
    let rest = slice.strip_prefix('<')?;
    let first = rest.chars().next()?;
    if !(first.is_ascii_alphabetic() || matches!(first, '/' | '!' | '?')) {
        return None;
    }
    let close = rest.find('>')?;
    Some(close + 2)
}

fn is_block_or_break_tag(tag_inner: &str) -> bool {
    let name: String = tag_inner
        .trim_start_matches('/')
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    matches!(
        name.as_str(),
        "br" | "p" | "div" | "li" | "tr" | "td" | "th" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
    )
}

fn decode_basic_html_entities(input: &str) -> String {
    input
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}
