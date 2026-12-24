//! A small JSON reader. Returns parts of the original string without copying.
//! It only reads replies from our own Lambda, so any unknown shape can simply be "unreadable" (None).

/// The value of the outermost `key` in a JSON object `{...}` (as in the original, including `"..."` and `{...}`).
/// Nothing after the match is read, so the caller must check that the whole is well formed
pub fn field<'a>(obj: &'a str, key: &str) -> Option<&'a str> {
    let b = obj.as_bytes();
    let mut i = skip_ws(b, 0);
    if b.get(i) != Some(&b'{') {
        return None;
    }
    i = skip_ws(b, i + 1);
    if b.get(i) == Some(&b'}') {
        return None;
    }
    loop {
        if b.get(i) != Some(&b'"') {
            return None;
        }
        let (k_end, next) = string_end(b, i)?;
        let k = &obj[i + 1..k_end];
        i = skip_ws(b, next);
        if b.get(i) != Some(&b':') {
            return None;
        }
        i = skip_ws(b, i + 1);
        let end = value_end(b, i)?;
        if k == key {
            return Some(&obj[i..end]);
        }
        i = skip_ws(b, end);
        match b.get(i)? {
            b',' => i = skip_ws(b, i + 1),
            _ => return None,
        }
    }
}

pub fn as_bool(v: &str) -> Option<bool> {
    match v {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

pub fn as_f32(v: &str) -> Option<f32> {
    let x: f32 = v.parse().ok()?;
    x.is_finite().then_some(x)
}

/// Integers only (refuses decimals and exponents)
pub fn as_i64(v: &str) -> Option<i64> {
    v.parse().ok()
}

/// Only strings without escapes (\)
pub fn as_str(v: &str) -> Option<&str> {
    let s = v.strip_prefix('"')?.strip_suffix('"')?;
    (!s.contains('\\')).then_some(s)
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while matches!(b.get(i), Some(b' ' | b'\t' | b'\r' | b'\n')) {
        i += 1;
    }
    i
}

/// `b[start]` is `"`. Returns the position of the closing `"` and the one after it
fn string_end(b: &[u8], start: usize) -> Option<(usize, usize)> {
    let mut j = start + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 2,
            b'"' => return Some((j, j + 1)),
            _ => j += 1,
        }
    }
    None
}

fn value_end(b: &[u8], i: usize) -> Option<usize> {
    match *b.get(i)? {
        b'"' => Some(string_end(b, i)?.1),
        b'{' | b'[' => {
            let mut depth = 0u32;
            let mut j = i;
            while j < b.len() {
                match b[j] {
                    b'"' => {
                        j = string_end(b, j)?.1;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(j + 1);
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            None
        }
        _ => {
            let mut j = i;
            while j < b.len() && !matches!(b[j], b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n') {
                j += 1;
            }
            (j > i).then_some(j)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_top_level_fields() {
        let s = r#" { "a": 1, "s":"x,}{y", "o": {"a": 2, "n": [1, {"b": "]"}]}, "t" : true , "z":null } "#;
        assert_eq!(field(s, "a"), Some("1"));
        assert_eq!(field(s, "s").and_then(as_str), Some("x,}{y"));
        assert_eq!(field(s, "o"), Some(r#"{"a": 2, "n": [1, {"b": "]"}]}"#));
        assert_eq!(field(field(s, "o").unwrap(), "a"), Some("2"));
        assert_eq!(field(s, "t").and_then(as_bool), Some(true));
        assert_eq!(field(s, "z"), Some("null"));
        assert_eq!(field(s, "b"), None); // inner keys are not looked at
        assert_eq!(field(s, "missing"), None);
    }

    #[test]
    fn escaped_quote_in_string() {
        let s = r#"{"m":"a\"b","k":5}"#;
        assert_eq!(field(s, "k"), Some("5"));
        assert_eq!(field(s, "m").and_then(as_str), None);
    }

    #[test]
    fn broken_input_is_none() {
        for bad in ["", "[]", "{", r#"{"a""#, r#"{"a":}"#, r#"{"b":1"#, r#"{"a":"x}"#, "{}"] {
            assert_eq!(field(bad, "a"), None, "{bad}");
        }
    }

    #[test]
    fn numbers() {
        assert_eq!(as_f32("23.5"), Some(23.5));
        assert_eq!(as_f32("NaN"), None);
        assert_eq!(as_f32("inf"), None);
        assert_eq!(as_i64("1797804000"), Some(1_797_804_000));
        assert_eq!(as_i64("1.5"), None);
        assert_eq!(as_bool("null"), None);
    }
}
