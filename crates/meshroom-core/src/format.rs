//! The two kinds of placeholders in Meshroom's strings: `${VARIABLE}` of
//! `string.Template` and `{name}` of `str.format`.

/// Why `str.format` would have raised.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum FormatError {
    #[error("no value for {{{0}}}")]
    Missing(String),
    #[error("unmatched brace")]
    Brace,
}

/// `template.format(**variables)`, without format specifications.
pub fn format(
    template: &str,
    variables: impl Fn(&str) -> Option<String>,
) -> Result<String, FormatError> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let brace = rest.as_bytes()[at];
        rest = &rest[at + 1..];
        if rest.as_bytes().first() == Some(&brace) {
            out.push(brace as char);
            rest = &rest[1..];
        } else if brace == b'{' {
            let end = rest.find('}').ok_or(FormatError::Brace)?;
            let name = &rest[..end];
            out += &variables(name).ok_or_else(|| FormatError::Missing(name.into()))?;
            rest = &rest[end + 1..];
        } else {
            return Err(FormatError::Brace);
        }
    }
    out.push_str(rest);
    Ok(out)
}

/// `Template(text).safe_substitute(environment)`: unknown variables stay.
pub fn substitute(text: &str, environment: impl Fn(&str) -> Option<String>) -> String {
    let is_start = |c: char| c == '_' || c.is_ascii_alphabetic();
    let is_part = |c: char| c == '_' || c.is_ascii_alphanumeric();
    let name_length = |text: &str| {
        if text.starts_with(is_start) {
            text.find(|c| !is_part(c)).unwrap_or(text.len())
        } else {
            0
        }
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let after = &rest[1..];
        if let Some(tail) = after.strip_prefix('$') {
            out.push('$');
            rest = tail;
            continue;
        }
        let (name, length) = match after.strip_prefix('{') {
            Some(braced) => {
                let length = name_length(braced);
                match braced[length..].starts_with('}') && length > 0 {
                    true => (&braced[..length], length + 3),
                    false => ("", 1),
                }
            }
            None => {
                let length = name_length(after);
                (&after[..length], length + 1)
            }
        };
        match environment(name).filter(|_| !name.is_empty()) {
            Some(value) => out += &value,
            None => out.push_str(&rest[..length]),
        }
        rest = &rest[length..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn braces() {
        let value = |name: &str| (name == "a").then(|| "1".to_string());
        assert_eq!(format("x {a} {{a}}", value).unwrap(), "x 1 {a}");
        assert_eq!(format("{b}", value), Err(FormatError::Missing("b".into())));
        assert_eq!(format("{a", value), Err(FormatError::Brace));
        assert_eq!(format("a}", value), Err(FormatError::Brace));
    }

    #[test]
    fn variables() {
        let value = |name: &str| (name == "A_1").then(|| "x".to_string());
        assert_eq!(
            substitute("$A_1/${A_1}/$$/$B/${B}/$", value),
            "x/x/$/$B/${B}/$"
        );
        assert_eq!(substitute("${A_1", value), "${A_1");
    }
}
