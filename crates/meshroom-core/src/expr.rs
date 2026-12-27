//! The expressions of the node descriptions, in place of the Python lambdas of
//! upstream: a small subset of Python, over the values of a node's attributes.

use serde_json::Value;

use crate::python;

/// A parsed expression.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Literal(Value),
    /// The value of an attribute, named like `group.child`.
    Name(String),
    List(Vec<Expr>),
    Not(Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Compare(Comparison, Box<Expr>, Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    If {
        then: Box<Expr>,
        condition: Box<Expr>,
        otherwise: Box<Expr>,
    },
    /// `enabled(attribute)`
    Enabled(String),
    Call(Function, Vec<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    In,
    NotIn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Function {
    StartsWith,
    /// `os.path.basename`
    Name,
    /// `os.path.splitext(x)[1]`
    Extension,
    /// `os.path.splitext(x)[0]`
    WithoutExtension,
    Lower,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("expression `{0}`: {1}")]
    Syntax(String, String),
    #[error("expression: {0}")]
    Value(String),
}

/// What an expression can ask about the node it belongs to.
pub trait Scope {
    fn value(&mut self, attribute: &str) -> Result<Value, Error>;
    fn enabled(&mut self, attribute: &str) -> Result<bool, Error>;
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Word(String),
    Text(String),
    Number(Value),
    Symbol(&'static str),
}

const SYMBOLS: [&str; 12] = [
    "==", "!=", "<=", ">=", "<", ">", "+", "(", ")", "[", "]", ",",
];

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let mut out = Vec::new();
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        let length = if first == '\'' {
            let mut value = String::new();
            let mut chars = rest.char_indices().skip(1);
            let end = loop {
                match chars.next() {
                    Some((_, '\\')) => match chars.next() {
                        Some((_, 'n')) => value.push('\n'),
                        Some((_, c)) => value.push(c),
                        None => return Err("unterminated string".into()),
                    },
                    Some((at, '\'')) => break at + 1,
                    Some((_, c)) => value.push(c),
                    None => return Err("unterminated string".into()),
                }
            };
            out.push(Token::Text(value));
            end
        } else if first.is_ascii_digit() || first == '-' {
            let end = rest[1..]
                .find(|c: char| !(c.is_ascii_digit() || ".e+-".contains(c)))
                .map_or(rest.len(), |at| at + 1);
            let number = serde_json::from_str(&rest[..end]).map_err(|_| "bad number")?;
            out.push(Token::Number(number));
            end
        } else if first.is_alphabetic() || first == '_' {
            let end = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
                .unwrap_or(rest.len());
            out.push(Token::Word(rest[..end].into()));
            end
        } else {
            let symbol = SYMBOLS
                .iter()
                .find(|s| rest.starts_with(**s))
                .ok_or_else(|| format!("unexpected `{first}`"))?;
            out.push(Token::Symbol(symbol));
            symbol.len()
        };
        rest = rest[length..].trim_start();
    }
    Ok(out)
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
}

impl Parser {
    fn eat_word(&mut self, word: &str) -> bool {
        let found = matches!(self.tokens.get(self.at), Some(Token::Word(w)) if w == word);
        self.at += usize::from(found);
        found
    }

    fn eat(&mut self, symbol: &str) -> bool {
        let found = matches!(self.tokens.get(self.at), Some(Token::Symbol(s)) if *s == symbol);
        self.at += usize::from(found);
        found
    }

    fn expect(&mut self, symbol: &str) -> Result<(), String> {
        match self.eat(symbol) {
            true => Ok(()),
            false => Err(format!("expected `{symbol}`")),
        }
    }

    fn conditional(&mut self) -> Result<Expr, String> {
        let then = self.or()?;
        if !self.eat_word("if") {
            return Ok(then);
        }
        let condition = self.or()?;
        if !self.eat_word("else") {
            return Err("expected `else`".into());
        }
        Ok(Expr::If {
            then: then.into(),
            condition: condition.into(),
            otherwise: self.conditional()?.into(),
        })
    }

    fn or(&mut self) -> Result<Expr, String> {
        let mut left = self.and()?;
        while self.eat_word("or") {
            left = Expr::Or(left.into(), self.and()?.into());
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Expr, String> {
        let mut left = self.not()?;
        while self.eat_word("and") {
            left = Expr::And(left.into(), self.not()?.into());
        }
        Ok(left)
    }

    fn not(&mut self) -> Result<Expr, String> {
        match self.eat_word("not") {
            true => Ok(Expr::Not(self.not()?.into())),
            false => self.comparison(),
        }
    }

    fn comparison(&mut self) -> Result<Expr, String> {
        let left = self.sum()?;
        let comparison = if self.eat("==") {
            Comparison::Equal
        } else if self.eat("!=") {
            Comparison::NotEqual
        } else if self.eat("<=") {
            Comparison::LessOrEqual
        } else if self.eat(">=") {
            Comparison::GreaterOrEqual
        } else if self.eat("<") {
            Comparison::Less
        } else if self.eat(">") {
            Comparison::Greater
        } else if self.eat_word("in") {
            Comparison::In
        } else if self.eat_word("not") {
            if !self.eat_word("in") {
                return Err("expected `in`".into());
            }
            Comparison::NotIn
        } else {
            return Ok(left);
        };
        Ok(Expr::Compare(comparison, left.into(), self.sum()?.into()))
    }

    fn sum(&mut self) -> Result<Expr, String> {
        let mut left = self.atom()?;
        while self.eat("+") {
            left = Expr::Add(left.into(), self.atom()?.into());
        }
        Ok(left)
    }

    fn items(&mut self, end: &str) -> Result<Vec<Expr>, String> {
        let mut items = Vec::new();
        while !self.eat(end) {
            if !items.is_empty() {
                self.expect(",")?;
            }
            items.push(self.conditional()?);
        }
        Ok(items)
    }

    fn atom(&mut self) -> Result<Expr, String> {
        let token = self.tokens.get(self.at).cloned().ok_or("unexpected end")?;
        self.at += 1;
        Ok(match token {
            Token::Text(text) => Expr::Literal(Value::String(text)),
            Token::Number(number) => Expr::Literal(number),
            Token::Symbol("(") => {
                let inner = self.conditional()?;
                self.expect(")")?;
                inner
            }
            Token::Symbol("[") => Expr::List(self.items("]")?),
            Token::Symbol(symbol) => return Err(format!("unexpected `{symbol}`")),
            Token::Word(word) => match word.as_str() {
                "true" => Expr::Literal(true.into()),
                "false" => Expr::Literal(false.into()),
                "none" => Expr::Literal(Value::Null),
                _ if self.eat("(") => self.call(&word)?,
                _ => Expr::Name(word),
            },
        })
    }

    fn call(&mut self, function: &str) -> Result<Expr, String> {
        let arguments = self.items(")")?;
        if function == "enabled" {
            return match &arguments[..] {
                [Expr::Name(name)] => Ok(Expr::Enabled(name.clone())),
                _ => Err("enabled() takes an attribute".into()),
            };
        }
        let (function, count) = match function {
            "startswith" => (Function::StartsWith, 2),
            "name" => (Function::Name, 1),
            "extension" => (Function::Extension, 1),
            "withoutExtension" => (Function::WithoutExtension, 1),
            "lower" => (Function::Lower, 1),
            _ => return Err(format!("unknown function {function}")),
        };
        match arguments.len() == count {
            true => Ok(Expr::Call(function, arguments)),
            false => Err("wrong number of arguments".into()),
        }
    }
}

impl Expr {
    pub fn parse(text: &str) -> Result<Self, Error> {
        let error = |message| Error::Syntax(text.into(), message);
        let mut parser = Parser {
            tokens: tokens(text).map_err(error)?,
            at: 0,
        };
        let expr = parser.conditional().map_err(error)?;
        match parser.at == parser.tokens.len() {
            true => Ok(expr),
            false => Err(error("trailing text".into())),
        }
    }

    /// Evaluates the expression with Python's rules: `and` and `or` give one of
    /// their operands.
    pub fn evaluate(&self, scope: &mut dyn Scope) -> Result<Value, Error> {
        Ok(match self {
            Expr::Literal(value) => value.clone(),
            Expr::Name(name) => scope.value(name)?,
            Expr::Enabled(name) => scope.enabled(name)?.into(),
            Expr::List(items) => Value::Array(
                items
                    .iter()
                    .map(|item| item.evaluate(scope))
                    .collect::<Result<_, _>>()?,
            ),
            Expr::Not(inner) => (!truthy(&inner.evaluate(scope)?)).into(),
            Expr::And(left, right) => {
                let left = left.evaluate(scope)?;
                if truthy(&left) {
                    right.evaluate(scope)?
                } else {
                    left
                }
            }
            Expr::Or(left, right) => {
                let left = left.evaluate(scope)?;
                if truthy(&left) {
                    left
                } else {
                    right.evaluate(scope)?
                }
            }
            Expr::If {
                then,
                condition,
                otherwise,
            } => match truthy(&condition.evaluate(scope)?) {
                true => then.evaluate(scope)?,
                false => otherwise.evaluate(scope)?,
            },
            Expr::Add(left, right) => {
                let (left, right) = (left.evaluate(scope)?, right.evaluate(scope)?);
                match (left.as_str(), right.as_str()) {
                    (Some(a), Some(b)) => Value::String(format!("{a}{b}")),
                    _ => return Err(Error::Value("`+` joins strings only".into())),
                }
            }
            Expr::Compare(comparison, left, right) => {
                let (left, right) = (left.evaluate(scope)?, right.evaluate(scope)?);
                compare(*comparison, &left, &right)?.into()
            }
            Expr::Call(function, arguments) => {
                let arguments: Vec<String> = arguments
                    .iter()
                    .map(|a| Ok(python::str(&a.evaluate(scope)?)))
                    .collect::<Result<_, Error>>()?;
                let text = &arguments[0];
                match function {
                    Function::StartsWith => text.starts_with(&arguments[1]).into(),
                    Function::Name => text.rsplit('/').next().unwrap_or_default().into(),
                    Function::Extension => split_extension(text).1.into(),
                    Function::WithoutExtension => split_extension(text).0.into(),
                    Function::Lower => text.to_lowercase().into(),
                }
            }
        })
    }
}

/// `os.path.splitext`: leading dots of a file name start no extension.
fn split_extension(path: &str) -> (&str, &str) {
    let name = path.rfind('/').map_or(0, |at| at + 1);
    let dots = path[name..].len() - path[name..].trim_start_matches('.').len();
    match path[name + dots..].rfind('.') {
        Some(at) => path.split_at(name + dots + at),
        None => (path, ""),
    }
}

/// Python's truth value.
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(entries) => !entries.is_empty(),
    }
}

fn equal(left: &Value, right: &Value) -> bool {
    match (left.as_f64(), right.as_f64()) {
        (Some(a), Some(b)) => a == b,
        _ => left == right,
    }
}

fn compare(comparison: Comparison, left: &Value, right: &Value) -> Result<bool, Error> {
    let contains = || match right {
        Value::Array(items) => Ok(items.iter().any(|item| equal(left, item))),
        Value::String(text) => left
            .as_str()
            .map(|part| text.contains(part))
            .ok_or_else(|| Error::Value("only a string can be in a string".into())),
        _ => Err(Error::Value("`in` needs a list or a string".into())),
    };
    let order = || match (left.as_f64(), right.as_f64()) {
        (Some(a), Some(b)) => Ok((a, b)),
        _ => Err(Error::Value("only numbers are ordered".into())),
    };
    Ok(match comparison {
        Comparison::Equal => equal(left, right),
        Comparison::NotEqual => !equal(left, right),
        Comparison::In => contains()?,
        Comparison::NotIn => !contains()?,
        Comparison::Less => order().map(|(a, b)| a < b)?,
        Comparison::LessOrEqual => order().map(|(a, b)| a <= b)?,
        Comparison::Greater => order().map(|(a, b)| a > b)?,
        Comparison::GreaterOrEqual => order().map(|(a, b)| a >= b)?,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    struct Values;

    impl Scope for Values {
        fn value(&mut self, attribute: &str) -> Result<Value, Error> {
            Ok(match attribute {
                "method" => json!("VocabularyTree"),
                "a.b" => json!(2),
                "input" => json!("/x/.hidden/file.tar.sfm"),
                _ => return Err(Error::Value(format!("no {attribute}"))),
            })
        }
        fn enabled(&mut self, attribute: &str) -> Result<bool, Error> {
            Ok(attribute == "a")
        }
    }

    fn evaluate(text: &str) -> Value {
        Expr::parse(text).unwrap().evaluate(&mut Values).unwrap()
    }

    #[test]
    fn python_rules() {
        assert_eq!(
            evaluate("'Tree' in method and not (a.b != 2.0)"),
            json!(true)
        );
        assert_eq!(
            evaluate("method not in ['Exhaustive', 'Sequential']"),
            json!(true)
        );
        assert_eq!(evaluate("'' or 'sfmData'"), json!("sfmData"));
        assert_eq!(
            evaluate("'x' if enabled(a) and a.b > 1 else none"),
            json!("x")
        );
        assert_eq!(evaluate("name(input)"), json!("file.tar.sfm"));
        assert_eq!(evaluate("extension(input)"), json!(".sfm"));
        assert_eq!(
            evaluate("withoutExtension(name(input)) + '.usda'"),
            json!("file.tar.usda")
        );
        assert_eq!(evaluate("extension('/a/.hidden')"), json!(""));
        assert!(Expr::parse("a b").is_err());
        assert!(Expr::parse("open('x')").is_err());
    }
}
