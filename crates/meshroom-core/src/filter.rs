//! The expressions that `SfMFilter` selects views with: upstream's
//! `SafeFilterParser`, a few things of Python's syntax evaluated over a view.
//!
//! Comparisons (chained as in Python), `and`, `or`, parentheses, numbers,
//! strings, `True`, `False`, `None`, the variables of a view and the functions
//! `contains(str, sub)`, `match(str, regex)` and `lower(str)`. Anything else
//! is refused, as upstream refuses it.

use std::{cmp::Ordering, collections::BTreeSet, fmt};

/// A value as Python has it.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    None,
}

impl Value {
    fn truthy(&self) -> bool {
        match self {
            Value::Int(n) => *n != 0,
            Value::Float(x) => *x != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::Bool(b) => *b,
            Value::None => false,
        }
    }

    /// As a number, for comparing: Python's `bool` is an `int`.
    fn number(&self) -> Option<f64> {
        match self {
            Value::Int(n) => Some(*n as f64),
            Value::Float(x) => Some(*x),
            Value::Bool(b) => Some(f64::from(u8::from(*b))),
            _ => None,
        }
    }

    fn type_name(&self) -> &'static str {
        match self {
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Str(_) => "str",
            Value::Bool(_) => "bool",
            Value::None => "NoneType",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn error<T>(text: impl Into<String>) -> Result<T, Error> {
    Err(Error(text.into()))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Op {
    Gt,
    Lt,
    Ge,
    Le,
    Eq,
    Ne,
}

#[derive(Debug, Clone, PartialEq)]
enum Expr {
    Constant(Value),
    Name(String),
    /// `a.b`: upstream reads `b` of the view, whatever `a` is.
    Attribute(String),
    Compare(Box<Expr>, Vec<(Op, Expr)>),
    And(Vec<Expr>),
    Or(Vec<Expr>),
    Call {
        function: String,
        args: Vec<Expr>,
        keywords: Vec<(String, Expr)>,
    },
}

/// A parsed expression.
#[derive(Debug, Clone, PartialEq)]
pub struct Filter(Expr);

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(Value),
    Str(String),
    Name(String),
    Op(Op),
    /// `(`, `)`, `,`, `.`, `=`, or another sign upstream does not evaluate.
    Sign(char),
}

fn tokens(text: &str) -> Result<Vec<Token>, Error> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || (c == '.' && next.is_some_and(|n| n.is_ascii_digit())) {
            let start = i;
            while let Some(&d) = chars.get(i) {
                let exponent_sign = matches!(d, '+' | '-') && matches!(chars[i - 1], 'e' | 'E');
                if !(d.is_ascii_alphanumeric() || d == '.' || d == '_' || exponent_sign) {
                    break;
                }
                i += 1;
            }
            let word: String = chars[start..i].iter().filter(|&&c| c != '_').collect();
            let value = match word.parse::<i64>() {
                Ok(n) => Value::Int(n),
                Err(_) => match word.parse::<f64>() {
                    Ok(x) if !word.contains(['x', 'X', 'o', 'O', 'b', 'B']) => Value::Float(x),
                    _ => return error(format!("invalid number: {word}")),
                },
            };
            tokens.push(Token::Number(value));
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let quote = chars.get(i).copied().filter(|q| matches!(q, '\'' | '"'));
            match (word.to_ascii_lowercase().as_str(), quote) {
                ("r", Some(_)) => {
                    let (text, end) = string(&chars, i, true)?;
                    tokens.push(Token::Str(text));
                    i = end;
                }
                ("u", Some(_)) => {
                    let (text, end) = string(&chars, i, false)?;
                    tokens.push(Token::Str(text));
                    i = end;
                }
                (_, Some(_)) => return error(format!("unsupported string prefix: {word}")),
                _ => tokens.push(Token::Name(word)),
            }
        } else if c == '\'' || c == '"' {
            let (text, end) = string(&chars, i, false)?;
            tokens.push(Token::Str(text));
            i = end;
        } else {
            let two = next.map(|n| [c, n]);
            let op = match two {
                Some(['>', '=']) => Some(Op::Ge),
                Some(['<', '=']) => Some(Op::Le),
                Some(['=', '=']) => Some(Op::Eq),
                Some(['!', '=']) => Some(Op::Ne),
                _ => None,
            };
            if let Some(op) = op {
                tokens.push(Token::Op(op));
                i += 2;
            } else {
                tokens.push(match c {
                    '>' => Token::Op(Op::Gt),
                    '<' => Token::Op(Op::Lt),
                    c => Token::Sign(c),
                });
                i += 1;
            }
        }
    }
    Ok(tokens)
}

/// A string literal from its opening quote: its text and where it ends.
fn string(chars: &[char], start: usize, raw: bool) -> Result<(String, usize), Error> {
    let quote = chars[start];
    if chars.get(start + 1) == Some(&quote) && chars.get(start + 2) == Some(&quote) {
        return error("triple-quoted strings are not supported");
    }
    let mut text = String::new();
    let mut i = start + 1;
    loop {
        let Some(&c) = chars.get(i) else {
            return error("unterminated string");
        };
        i += 1;
        if c == quote {
            return Ok((text, i));
        }
        if c != '\\' {
            text.push(c);
            continue;
        }
        let Some(&escaped) = chars.get(i) else {
            return error("unterminated string");
        };
        i += 1;
        if raw {
            text.push('\\');
            text.push(escaped);
            continue;
        }
        let hex = |i: usize, n: usize| -> Result<char, Error> {
            let digits: String = chars.get(i..i + n).unwrap_or_default().iter().collect();
            u32::from_str_radix(&digits, 16)
                .ok()
                .filter(|_| digits.len() == n)
                .and_then(char::from_u32)
                .ok_or_else(|| Error(format!("invalid escape: \\{escaped}{digits}")))
        };
        match escaped {
            '\n' => {}
            '\\' | '\'' | '"' => text.push(escaped),
            'n' => text.push('\n'),
            't' => text.push('\t'),
            'r' => text.push('\r'),
            '0' => text.push('\0'),
            'a' => text.push('\x07'),
            'b' => text.push('\x08'),
            'f' => text.push('\x0c'),
            'v' => text.push('\x0b'),
            'x' => {
                text.push(hex(i, 2)?);
                i += 2;
            }
            'u' => {
                text.push(hex(i, 4)?);
                i += 4;
            }
            'U' => {
                text.push(hex(i, 8)?);
                i += 8;
            }
            // Python keeps an unknown escape as it is.
            other => {
                text.push('\\');
                text.push(other);
            }
        }
    }
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        token
    }

    fn is_word(&self, word: &str) -> bool {
        matches!(self.peek(), Some(Token::Name(w)) if w == word)
    }

    fn expect(&mut self, sign: char) -> Result<(), Error> {
        match self.next() {
            Some(Token::Sign(s)) if s == sign => Ok(()),
            other => error(format!("expected '{sign}', found {other:?}")),
        }
    }

    fn or(&mut self) -> Result<Expr, Error> {
        let mut items = vec![self.and()?];
        while self.is_word("or") {
            self.at += 1;
            items.push(self.and()?);
        }
        Ok(if items.len() == 1 {
            items.remove(0)
        } else {
            Expr::Or(items)
        })
    }

    fn and(&mut self) -> Result<Expr, Error> {
        let mut items = vec![self.not()?];
        while self.is_word("and") {
            self.at += 1;
            items.push(self.not()?);
        }
        Ok(if items.len() == 1 {
            items.remove(0)
        } else {
            Expr::And(items)
        })
    }

    fn not(&mut self) -> Result<Expr, Error> {
        if self.is_word("not") {
            return error("Unsupported node type: UnaryOp");
        }
        self.compare()
    }

    fn compare(&mut self) -> Result<Expr, Error> {
        let left = self.primary()?;
        let mut rest = Vec::new();
        loop {
            let op = match self.peek() {
                Some(Token::Op(op)) => *op,
                Some(Token::Name(w)) if w == "in" || w == "is" => {
                    return error(format!("Unsupported operator: {w}"));
                }
                _ => break,
            };
            self.at += 1;
            rest.push((op, self.primary()?));
        }
        Ok(if rest.is_empty() {
            left
        } else {
            Expr::Compare(Box::new(left), rest)
        })
    }

    fn primary(&mut self) -> Result<Expr, Error> {
        let mut expr = match self.next() {
            Some(Token::Number(value)) => Expr::Constant(value),
            Some(Token::Str(mut text)) => {
                // Strings side by side are one, as in Python.
                while let Some(Token::Str(more)) = self.peek() {
                    text.push_str(more);
                    self.at += 1;
                }
                Expr::Constant(Value::Str(text))
            }
            Some(Token::Name(name)) => match name.as_str() {
                "True" => Expr::Constant(Value::Bool(true)),
                "False" => Expr::Constant(Value::Bool(false)),
                "None" => Expr::Constant(Value::None),
                "and" | "or" | "not" | "in" | "is" | "if" | "else" | "lambda" => {
                    return error(format!("invalid syntax: {name}"));
                }
                _ if matches!(self.peek(), Some(Token::Sign('('))) => self.call(name)?,
                _ => Expr::Name(name),
            },
            Some(Token::Sign('(')) => {
                let inner = self.or()?;
                if matches!(self.peek(), Some(Token::Sign(','))) {
                    return error("Unsupported node type: Tuple");
                }
                self.expect(')')?;
                inner
            }
            Some(Token::Sign(sign)) => return error(format!("unsupported: '{sign}'")),
            Some(Token::Op(op)) => return error(format!("invalid syntax: {op:?}")),
            None => return error("unexpected end of expression"),
        };
        while matches!(self.peek(), Some(Token::Sign('.'))) {
            self.at += 1;
            match self.next() {
                Some(Token::Name(attribute)) => {
                    if matches!(self.peek(), Some(Token::Sign('('))) {
                        return error("Only simple function calls are supported");
                    }
                    expr = Expr::Attribute(attribute);
                }
                other => return error(format!("invalid syntax after '.': {other:?}")),
            }
        }
        if matches!(self.peek(), Some(Token::Sign('(' | '['))) {
            return error("Only simple function calls are supported");
        }
        Ok(expr)
    }

    fn call(&mut self, function: String) -> Result<Expr, Error> {
        self.expect('(')?;
        let (mut args, mut keywords) = (Vec::new(), Vec::new());
        while !matches!(self.peek(), Some(Token::Sign(')'))) {
            let keyword = match (self.peek(), self.tokens.get(self.at + 1)) {
                (Some(Token::Name(name)), Some(Token::Sign('='))) => Some(name.clone()),
                _ => None,
            };
            if let Some(name) = keyword {
                self.at += 2;
                keywords.push((name, self.or()?));
            } else if keywords.is_empty() {
                args.push(self.or()?);
            } else {
                return error("positional argument follows keyword argument");
            }
            if !matches!(self.peek(), Some(Token::Sign(')'))) {
                self.expect(',')?;
            }
        }
        self.expect(')')?;
        Ok(Expr::Call {
            function,
            args,
            keywords,
        })
    }
}

/// The variables of a view that filters can use.
pub struct View<'a> {
    pub id: i64,
    pub frame_id: i64,
    pub path: &'a str,
    pub observed_landmarks: i64,
}

impl View<'_> {
    fn get(&self, name: &str) -> Result<Value, Error> {
        Ok(match name {
            "id" => Value::Int(self.id),
            "frameId" => Value::Int(self.frame_id),
            "path" => Value::Str(self.path.to_owned()),
            "observedLandmarks" => Value::Int(self.observed_landmarks),
            _ => return error(format!("'ViewInfo' object has no attribute '{name}'")),
        })
    }
}

impl Filter {
    pub fn parse(text: &str) -> Result<Self, Error> {
        let mut parser = Parser {
            tokens: tokens(text)?,
            at: 0,
        };
        let expr = parser.or()?;
        match parser.peek() {
            None => Ok(Self(expr)),
            Some(token) => error(format!("invalid syntax at {token:?}")),
        }
    }

    /// The names it uses, functions included, as upstream's `get_variables`.
    pub fn variables(&self) -> BTreeSet<String> {
        fn collect(expr: &Expr, names: &mut BTreeSet<String>) {
            match expr {
                Expr::Constant(_) | Expr::Attribute(_) => {}
                Expr::Name(name) => {
                    names.insert(name.clone());
                }
                Expr::Compare(left, rest) => {
                    collect(left, names);
                    rest.iter().for_each(|(_, e)| collect(e, names));
                }
                Expr::And(items) | Expr::Or(items) => items.iter().for_each(|e| collect(e, names)),
                Expr::Call {
                    function,
                    args,
                    keywords,
                } => {
                    names.insert(function.clone());
                    args.iter().for_each(|e| collect(e, names));
                    keywords.iter().for_each(|(_, e)| collect(e, names));
                }
            }
        }
        let mut names = BTreeSet::new();
        collect(&self.0, &mut names);
        names
    }

    /// Whether the view is selected.
    pub fn selects(&self, view: &View) -> Result<bool, Error> {
        Ok(evaluate(&self.0, view)?.truthy())
    }
}

fn evaluate(expr: &Expr, view: &View) -> Result<Value, Error> {
    Ok(match expr {
        Expr::Constant(value) => value.clone(),
        Expr::Name(name) | Expr::Attribute(name) => view.get(name)?,
        Expr::Compare(left, rest) => {
            let mut left = evaluate(left, view)?;
            for (op, right) in rest {
                let right = evaluate(right, view)?;
                if !compare(*op, &left, &right)? {
                    return Ok(Value::Bool(false));
                }
                left = right;
            }
            Value::Bool(true)
        }
        Expr::And(items) => {
            for item in items {
                if !evaluate(item, view)?.truthy() {
                    return Ok(Value::Bool(false));
                }
            }
            Value::Bool(true)
        }
        Expr::Or(items) => {
            for item in items {
                if evaluate(item, view)?.truthy() {
                    return Ok(Value::Bool(true));
                }
            }
            Value::Bool(false)
        }
        Expr::Call {
            function,
            args,
            keywords,
        } => {
            let parameters: &[&str] = match function.as_str() {
                "contains" => &["input", "txt"],
                "match" => &["input", "regex"],
                "lower" => &["input"],
                _ => return error(format!("Unknown function: {function}")),
            };
            let mut values: Vec<Option<Value>> = vec![None; parameters.len()];
            if args.len() > parameters.len() {
                return error(format!("{function}() takes {} arguments", parameters.len()));
            }
            for (slot, arg) in values.iter_mut().zip(args) {
                *slot = Some(evaluate(arg, view)?);
            }
            for (name, arg) in keywords {
                let Some(i) = parameters.iter().position(|p| p == name) else {
                    return error(format!(
                        "{function}() got an unexpected keyword argument '{name}'"
                    ));
                };
                if values[i].is_some() {
                    return error(format!(
                        "{function}() got multiple values for argument '{name}'"
                    ));
                }
                values[i] = Some(evaluate(arg, view)?);
            }
            let values: Vec<Value> = values
                .into_iter()
                .zip(parameters)
                .map(|(v, p)| {
                    v.ok_or_else(|| Error(format!("{function}() missing argument '{p}'")))
                })
                .collect::<Result<_, _>>()?;
            call(function, &values)?
        }
    })
}

fn call(function: &str, values: &[Value]) -> Result<Value, Error> {
    let text = |value: &Value| match value {
        Value::Str(s) => Ok(s.clone()),
        other => error(format!(
            "{function}(): a str is needed, not {}",
            other.type_name()
        )),
    };
    Ok(match function {
        "contains" => Value::Bool(text(&values[0])?.contains(&text(&values[1])?)),
        "match" => {
            let pattern = regex::Regex::new(&text(&values[1])?)
                .map_err(|e| Error(format!("match(): {e}")))?;
            Value::Bool(pattern.is_match(&text(&values[0])?))
        }
        _ => Value::Str(text(&values[0])?.to_lowercase()),
    })
}

fn compare(op: Op, left: &Value, right: &Value) -> Result<bool, Error> {
    let ordering = match (left.number(), right.number(), left, right) {
        (Some(a), Some(b), ..) => a.partial_cmp(&b),
        (.., Value::Str(a), Value::Str(b)) => Some(a.cmp(b)),
        (.., Value::None, Value::None) => Some(Ordering::Equal),
        // Python: values of other types are not equal, and have no order.
        _ => match op {
            Op::Eq => return Ok(false),
            Op::Ne => return Ok(true),
            _ => {
                return error(format!(
                    "'{op:?}' not supported between instances of '{}' and '{}'",
                    left.type_name(),
                    right.type_name()
                ));
            }
        },
    };
    let Some(ordering) = ordering else {
        // NaN: unequal and unordered.
        return Ok(op == Op::Ne);
    };
    Ok(match op {
        Op::Gt => ordering == Ordering::Greater,
        Op::Lt => ordering == Ordering::Less,
        Op::Ge => ordering != Ordering::Less,
        Op::Le => ordering != Ordering::Greater,
        Op::Eq => ordering == Ordering::Equal,
        Op::Ne => ordering != Ordering::Equal,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> View<'static> {
        View {
            id: 42,
            frame_id: 7,
            path: "/data/Cam_A/IMG_0007.JPG",
            observed_landmarks: 150,
        }
    }

    fn selects(text: &str) -> Result<bool, Error> {
        Filter::parse(text)?.selects(&view())
    }

    #[test]
    fn as_upstream_evaluates() {
        for (text, expected) in [
            ("True", true),
            ("False", false),
            ("id == 42", true),
            ("id != 42", false),
            ("5 < frameId <= 7", true),
            ("1 < 2 > 3", false),
            ("observedLandmarks >= 100 and frameId > 3", true),
            ("observedLandmarks < 100 or contains(path, 'Cam_A')", true),
            ("(id == 1 or id == 42) and frameId == 7", true),
            (r#"match(path, r"IMG_\d{4}\.JPG$")"#, true),
            ("match(input=path, regex='cam_a')", false),
            ("contains(lower(path), \"cam_a\")", true),
            ("contains(txt='JPG', input=path)", true),
            ("lower(path) == '/data/cam_a/img_0007.jpg'", true),
            ("path", true),
            ("id == '42'", false),
            ("id != '42'", true),
            ("True == 1", true),
            ("frameId == 7.0", true),
            ("'a' 'b' == 'ab'", true),
            ("x.path == path", true),
            ("1e1 == 10", true),
            ("'\\x41' == 'A'", true),
        ] {
            assert_eq!(selects(text), Ok(expected), "{text}");
        }
    }

    #[test]
    fn as_upstream_refuses() {
        for text in [
            "not True",
            "id + 1 == 43",
            "-1 < id",
            "id in [1, 2]",
            "id < 'a'",
            "unknown == 1",
            "open('x')",
            "path.lower() == 'a'",
            "lower(path, 'x')",
            "id ==",
            "(1, 2)",
            "'open",
        ] {
            assert!(selects(text).is_err(), "{text}");
        }
    }

    #[test]
    fn variables_and_functions() {
        let filter = Filter::parse("contains(path, 'a') and observedLandmarks > 3").unwrap();
        let names: Vec<String> = filter.variables().into_iter().collect();
        assert_eq!(names, ["contains", "observedLandmarks", "path"]);
    }
}
