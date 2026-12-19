//! The parts of Python whose exact output ends up in cache folder names and
//! project files: `str()` of a value, `hashlib.sha1` of it, and `json.dump`.

use std::fmt::Write;

use serde_json::Value;
use sha1::{Digest, Sha1};

/// `repr(float)`.
pub fn float(value: f64) -> String {
    if value.is_nan() {
        return "nan".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.into();
    }
    // Rust finds the same shortest digits; only the layout differs.
    let scientific = format!("{value:e}");
    let (mantissa, exponent) = scientific.split_once('e').expect("an exponent");
    let exponent: i32 = exponent.parse().expect("a number");
    if !(-4..16).contains(&exponent) {
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{mantissa}e{sign}{:02}", exponent.abs());
    }
    let (sign, mantissa) = match mantissa.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", mantissa),
    };
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    if exponent < 0 {
        let zeros = "0".repeat((-exponent - 1) as usize);
        return format!("{sign}0.{zeros}{digits}");
    }
    let whole = exponent as usize + 1;
    if digits.len() <= whole {
        format!("{sign}{digits}{}.0", "0".repeat(whole - digits.len()))
    } else {
        format!("{sign}{}.{}", &digits[..whole], &digits[whole..])
    }
}

/// Python's JSON writes floats that are not finite, which JSON has no way to
/// say. A [`Value`] holds each as a string starting with a NUL: the token in a
/// file, and `repr` of the float.
const NON_FINITE: [(&str, &str, &str); 3] = [
    ("\0NaN", "NaN", "nan"),
    ("\0Infinity", "Infinity", "inf"),
    ("\0-Infinity", "-Infinity", "-inf"),
];

/// The token and `repr` of a float that is not finite, if `text` stands for one.
pub fn non_finite(text: &str) -> Option<(&'static str, &'static str)> {
    let found = NON_FINITE.iter().find(|(stands, ..)| *stands == text)?;
    Some((found.1, found.2))
}

/// `json.loads`.
pub fn parse_json(text: &str) -> serde_json::Result<Value> {
    serde_json::from_str(text).or_else(|error| match quote_non_finite(text) {
        Some(quoted) => serde_json::from_str(&quoted),
        None => Err(error),
    })
}

/// The text with each non-finite token outside a string turned into the string
/// that stands for it, or `None` without any.
fn quote_non_finite(text: &str) -> Option<String> {
    let (mut out, mut copied) = (String::new(), 0);
    let (mut quoted, mut escaped) = (false, false);
    let mut at = 0;
    while at < text.len() {
        let byte = text.as_bytes()[at];
        if quoted {
            quoted = escaped || byte != b'"';
            escaped = !escaped && byte == b'\\';
        } else if byte == b'"' {
            quoted = true;
        } else if let Some((_, token, _)) = NON_FINITE
            .iter()
            .find(|(_, token, _)| text.as_bytes()[at..].starts_with(token.as_bytes()))
        {
            out.push_str(&text[copied..at]);
            let _ = write!(out, "\"\\u0000{token}\"");
            at += token.len();
            copied = at;
            continue;
        }
        at += 1;
    }
    (copied > 0).then(|| {
        out.push_str(&text[copied..]);
        out
    })
}

/// `str(value)`. Strings inside a list are quoted like `repr` quotes them.
pub fn str(value: &Value) -> String {
    match value {
        Value::String(text) if non_finite(text).is_none() => text.clone(),
        other => repr(other),
    }
}

/// `repr(value)`.
pub fn repr(value: &Value) -> String {
    match value {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(number) => match (number.as_i64(), number.as_u64()) {
            (Some(integer), _) => integer.to_string(),
            (None, Some(integer)) => integer.to_string(),
            _ => float(number.as_f64().expect("a float")),
        },
        Value::String(text) => match non_finite(text) {
            Some((_, float)) => float.into(),
            None => repr_str(text),
        },
        Value::Array(items) => list(items.iter().map(repr)),
        Value::Object(entries) => {
            let entries: Vec<String> = entries
                .iter()
                .map(|(key, value)| format!("{}: {}", repr_str(key), repr(value)))
                .collect();
            format!("{{{}}}", entries.join(", "))
        }
    }
}

/// `[a, b]` of already represented items.
pub fn list(items: impl IntoIterator<Item = String>) -> String {
    let items: Vec<String> = items.into_iter().collect();
    format!("[{}]", items.join(", "))
}

/// `repr(str)`. Characters Python would call unprintable beyond the ASCII and
/// Latin-1 control codes are written as they are.
pub fn repr_str(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::from(quote);
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || (0x7f..0xa1).contains(&(c as u32)) || c as u32 == 0xad => {
                let _ = write!(out, "\\x{:02x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// The hex SHA-1 of an already formatted value.
pub fn hash(text: &str) -> String {
    let mut out = String::with_capacity(40);
    for byte in Sha1::digest(text.as_bytes()) {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// `json.dumps(value)`, on one line.
pub fn json_line(value: &Value) -> String {
    match value {
        Value::Array(items) => list(items.iter().map(json_line)),
        Value::Object(entries) => {
            let entries: Vec<String> = entries
                .iter()
                .map(|(key, value)| {
                    let mut out = String::new();
                    write_json_string(key, &mut out);
                    format!("{out}: {}", json_line(value))
                })
                .collect();
            format!("{{{}}}", entries.join(", "))
        }
        other => json(other),
    }
}

/// `json.dumps(value, indent=4)`: how Meshroom writes its files.
pub fn json(value: &Value) -> String {
    let mut out = String::new();
    write_json(value, 0, &mut out);
    out
}

fn write_json(value: &Value, depth: usize, out: &mut String) {
    let newline = |depth: usize, out: &mut String| {
        out.push('\n');
        out.extend(std::iter::repeat_n(' ', 4 * depth));
    };
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        Value::Number(_) => out.push_str(&repr(value)),
        Value::String(text) => match non_finite(text) {
            Some((token, _)) => out.push_str(token),
            None => write_json_string(text, out),
        },
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(depth + 1, out);
                write_json(item, depth + 1, out);
            }
            if !items.is_empty() {
                newline(depth, out);
            }
            out.push(']');
        }
        Value::Object(entries) => {
            out.push('{');
            for (i, (key, item)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(depth + 1, out);
                write_json_string(key, out);
                out.push_str(": ");
                write_json(item, depth + 1, out);
            }
            if !entries.is_empty() {
                newline(depth, out);
            }
            out.push('}');
        }
    }
}

/// A string as `json.dump` escapes it, everything beyond ASCII included.
fn write_json_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            ' '..='~' => out.push(c),
            _ => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    // The expected strings were printed by Python 3.12.
    #[test]
    fn floats_json_cannot_say() {
        let text = "[\n    NaN,\n    \"NaN \\\" Infinity\",\n    -Infinity,\n    Infinity\n]";
        let value = parse_json(text).unwrap();
        assert_eq!(json(&value), text);
        assert_eq!(repr(&value), "[nan, 'NaN \" Infinity', -inf, inf]");
        assert_eq!(str(&value[0]), "nan");
        assert!(parse_json("[Nan]").is_err());
    }

    #[test]
    fn floats() {
        for (value, expected) in [
            (1000.0, "1000.0"),
            (0.8, "0.8"),
            (-1.0, "-1.0"),
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (0.0001, "0.0001"),
            (0.00001, "1e-05"),
            (1.5e-7, "1.5e-07"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e+16"),
            (123456.789, "123456.789"),
            (1.0 / 3.0, "0.3333333333333333"),
            (1e100, "1e+100"),
        ] {
            assert_eq!(float(value), expected);
        }
    }

    #[test]
    fn containers() {
        assert_eq!(
            repr(&json!([1, 1.0, true, null, "a'b", "é\n"])),
            r#"[1, 1.0, True, None, "a'b", 'é\n']"#
        );
        assert_eq!(str(&json!("a b")), "a b");
    }

    #[test]
    fn sha1_of_text() {
        assert_eq!(hash("abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }

    #[test]
    fn json_like_python() {
        let value = json!({"a": [1, 0.00001], "b": {}, "c": [], "d": "é\u{1F600}\u{7f}"});
        assert_eq!(
            json(&value),
            "{\n    \"a\": [\n        1,\n        1e-05\n    ],\n    \"b\": {},\n    \"c\": [],\n    \"d\": \"\\u00e9\\ud83d\\ude00\\u007f\"\n}"
        );
    }
}
