pub fn parse_https_url(url: &str) -> Result<(String, String), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or("Only HTTPS URLs are allowed.")?;
    let split = rest.find(['/', '?']).unwrap_or(rest.len());
    let host = &rest[..split];
    if host.is_empty()
        || host.contains('@')
        || host.contains(':')
        || host.contains('\\')
        || host.contains('#')
        || host.chars().any(char::is_whitespace)
    {
        return Err("The HTTPS source URL has an invalid host.".into());
    }
    let suffix = &rest[split..];
    if suffix.contains('#') {
        return Err("Remove URL fragments from the source URL.".into());
    }
    let path = if suffix.is_empty() {
        "/".to_string()
    } else if suffix.starts_with('?') {
        format!("/{suffix}")
    } else {
        suffix.to_string()
    };
    Ok((host.to_string(), path))
}

pub fn json_strings(json: &str, keys: &[&str]) -> Vec<String> {
    let bytes = json.as_bytes();
    let mut result = Vec::new();
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] != b'"' {
            cursor += 1;
            continue;
        }
        let Some((key, after_key)) = read_string(bytes, cursor) else {
            cursor += 1;
            continue;
        };
        cursor = after_key;
        if !keys.contains(&key.as_str()) {
            continue;
        }
        let mut value_start = cursor;
        while value_start < bytes.len() && bytes[value_start].is_ascii_whitespace() {
            value_start += 1;
        }
        if value_start >= bytes.len() || bytes[value_start] != b':' {
            continue;
        }
        value_start += 1;
        while value_start < bytes.len() && bytes[value_start].is_ascii_whitespace() {
            value_start += 1;
        }
        if value_start < bytes.len()
            && bytes[value_start] == b'"'
            && let Some((value, after_value)) = read_string(bytes, value_start)
        {
            if !value.is_empty() {
                result.push(value);
            }
            cursor = after_value;
        }
    }
    result
}

fn read_string(bytes: &[u8], quote: usize) -> Option<(String, usize)> {
    if bytes.get(quote) != Some(&b'"') {
        return None;
    }
    let mut output = String::new();
    let mut cursor = quote + 1;
    while cursor < bytes.len() {
        match bytes[cursor] {
            b'"' => return Some((output, cursor + 1)),
            b'\\' => {
                cursor += 1;
                let escape = *bytes.get(cursor)?;
                cursor += 1;
                match escape {
                    b'"' => output.push('"'),
                    b'\\' => output.push('\\'),
                    b'/' => output.push('/'),
                    b'b' => output.push('\u{0008}'),
                    b'f' => output.push('\u{000c}'),
                    b'n' => output.push('\n'),
                    b'r' => output.push('\r'),
                    b't' => output.push('\t'),
                    b'u' => {
                        let code = parse_hex4(bytes.get(cursor..cursor + 4)?)?;
                        cursor += 4;
                        if let Some(character) = char::from_u32(code) {
                            output.push(character);
                        } else {
                            output.push('\u{fffd}');
                        }
                    }
                    _ => return None,
                }
            }
            _ => {
                let rest = std::str::from_utf8(bytes.get(cursor..)?).ok()?;
                let character = rest.chars().next()?;
                output.push(character);
                cursor += character.len_utf8();
            }
        }
    }
    None
}

fn parse_hex4(bytes: &[u8]) -> Option<u32> {
    if bytes.len() != 4 {
        return None;
    }
    bytes.iter().try_fold(0u32, |value, byte| {
        let digit = match byte {
            b'0'..=b'9' => u32::from(byte - b'0'),
            b'a'..=b'f' => u32::from(byte - b'a' + 10),
            b'A'..=b'F' => u32::from(byte - b'A' + 10),
            _ => return None,
        };
        Some(value * 16 + digit)
    })
}

#[cfg(test)]
mod tests {
    use super::{json_strings, parse_https_url};

    #[test]
    fn extracts_selected_json_string_fields_and_unescapes_urls() {
        let json = r#"{"data":[{"path":"https:\/\/images.example\/one.jpg","name":"one"},{"path":"https://images.example/two.jpg"}]}"#;
        assert_eq!(
            json_strings(json, &["path"]),
            [
                "https://images.example/one.jpg",
                "https://images.example/two.jpg"
            ]
        );
    }

    #[test]
    fn ignores_non_string_values_for_requested_fields() {
        assert!(json_strings(r#"{"url":null,"url":5}"#, &["url"]).is_empty());
    }

    #[test]
    fn accepts_https_hosts_and_preserves_query_strings() {
        assert_eq!(
            parse_https_url("https://example.com?x=1"),
            Ok(("example.com".into(), "/?x=1".into()))
        );
    }

    #[test]
    fn rejects_non_https_and_ambiguous_authorities() {
        assert!(parse_https_url("http://example.com/image.jpg").is_err());
        assert!(parse_https_url("https://user@example.com/image.jpg").is_err());
        assert!(parse_https_url("https://example.com:8443/image.jpg").is_err());
    }
}
