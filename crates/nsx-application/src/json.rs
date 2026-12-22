/// Validate before editing. Only replace whitespace outside strings so even
/// repeated keys, very large integers and escape spellings are preserved.
pub fn pretty_json(source: &str) -> Result<String, String> {
    serde_json::from_str::<serde::de::IgnoredAny>(source).map_err(|e| e.to_string())?;
    let mut out = String::with_capacity(source.len());
    let (mut indent, mut string, mut escaped, mut previous) = (0usize, false, false, ' ');
    let line = |out: &mut String, n: usize| {
        out.push('\n');
        out.extend(std::iter::repeat_n(' ', 2 * n));
    };
    for c in source.chars() {
        if string {
            out.push(c);
            if !escaped && c == '"' {
                string = false;
            }
            escaped = !escaped && c == '\\';
            continue;
        }
        if c.is_whitespace() {
            continue;
        }
        let close = matches!(c, ']' | '}');
        let opened = matches!(previous, '{' | '[');
        if close {
            indent -= 1;
        }
        if (close != opened) || previous == ',' {
            line(&mut out, indent);
        }
        if matches!(c, '{' | '[') {
            indent += 1;
            if indent > 128 {
                return Err("Nesting exceeds 128 levels".into());
            }
        }
        out.push(c);
        if c == ':' {
            out.push(' ');
        }
        if c == '"' {
            string = true;
        }
        previous = c;
        if out.len() > 64 * 1024 * 1024 {
            return Err("Formatted output exceeds 64 MiB".into());
        }
    }
    if source.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    #[test]
    fn preserves_duplicate_keys_number_precision_and_quoted_syntax() {
        let s = r#"{"a":900000000000000000000001,"a":["} , \" x",{}]}"#;
        let formatted = super::pretty_json(s).unwrap();
        assert_eq!(
            formatted,
            "{\n  \"a\": 900000000000000000000001,\n  \"a\": [\n    \"} , \\\" x\",\n    {}\n  ]\n}"
        );
        assert!(super::pretty_json("{oops}").is_err());
    }
}
